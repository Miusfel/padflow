use anyhow::Result;

#[cfg(windows)]
mod win_uia {
    use super::*;
    use anyhow::anyhow;
    use std::sync::Mutex;
    use std::thread;
    use std::time::Duration;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationExpandCollapsePattern,
        IUIAutomationInvokePattern, IUIAutomationScrollItemPattern,
        IUIAutomationSelectionItemPattern, TreeScope_Descendants, UIA_ButtonControlTypeId,
        UIA_ControlTypePropertyId, UIA_ExpandCollapsePatternId, UIA_HyperlinkControlTypeId,
        UIA_InvokePatternId, UIA_MenuItemControlTypeId, UIA_ScrollItemPatternId,
        UIA_SelectionItemPatternId,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

    #[derive(Default)]
    struct SidebarNavState {
        hwnd: isize,
        selected_idx: Option<usize>,
    }

    static SIDEBAR_STATE: Mutex<SidebarNavState> = Mutex::new(SidebarNavState {
        hwnd: 0,
        selected_idx: None,
    });

    const SKIP_NAMES: &[&str] = &[
        "暂无聊天",
        "Automations",
        "Plugins",
        "最近",
        "项目",
        "置顶",
        "插件",
        "打开个人资料菜单",
    ];

    struct SidebarItem {
        elem: IUIAutomationElement,
        name: String,
        rect: RECT,
        offscreen: bool,
    }

    unsafe fn collect_sidebar_items(
        automation: &IUIAutomation,
        hwnd: windows::Win32::Foundation::HWND,
    ) -> Result<Vec<SidebarItem>> {
        let root = unsafe { automation.ElementFromHandle(hwnd)? };
        let win_rect: RECT = unsafe { root.CurrentBoundingRectangle()? };

        let btn_cond = unsafe {
            automation.CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_ButtonControlTypeId.0),
            )?
        };
        let link_cond = unsafe {
            automation.CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_HyperlinkControlTypeId.0),
            )?
        };
        let combined = unsafe { automation.CreateOrCondition(&btn_cond, &link_cond)? };
        let elements = unsafe { root.FindAll(TreeScope_Descendants, &combined)? };
        let count = unsafe { elements.Length()? };

        let mut items: Vec<SidebarItem> = Vec::new();
        for i in 0..count {
            let elem = unsafe { elements.GetElement(i)? };
            let rect: RECT = match unsafe { elem.CurrentBoundingRectangle() } {
                Ok(r) => r,
                Err(_) => continue,
            };
            let rel_x = rect.left - win_rect.left;
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;

            // Keep ALL sidebar items (including scrolled off-screen ones) so list indices stay
            // 100% stable during scrolling and never skip items.
            if rel_x < 0 || rel_x > 120 || width < 180 || !(22..=75).contains(&height) {
                continue;
            }

            let name = unsafe { elem.CurrentName() }
                .map(|b| b.to_string())
                .unwrap_or_default();
            let trimmed = name.trim();
            if trimmed.is_empty() || SKIP_NAMES.iter().any(|&s| trimmed.eq_ignore_ascii_case(s)) {
                continue;
            }

            let offscreen = unsafe { elem.CurrentIsOffscreen() }
                .map(|b| b.as_bool())
                .unwrap_or(false);

            items.push(SidebarItem {
                elem,
                name: trimmed.to_string(),
                rect,
                offscreen,
            });
        }

        items.sort_by_key(|c| c.rect.top);

        // Deduplicate overlapping controls on the exact same vertical row.
        let mut deduped: Vec<SidebarItem> = Vec::with_capacity(items.len());
        for cand in items {
            if let Some(last) = deduped.last()
                && (cand.rect.top - last.rect.top).abs() <= 10
            {
                continue;
            }
            deduped.push(cand);
        }

        Ok(deduped)
    }

    pub fn invoke_app_dictation_button() -> Result<String> {
        const PRIORITY_EXACT: &[&str] = &[
            "听写",
            "停止听写",
            "提交听写",
            "完成听写",
            "Dictate",
            "Stop dictation",
            "Submit dictation",
            "Record voice memo",
            "Stop recording",
            "Stop voice memo",
        ];
        const FALLBACK_CONTAINS: &[&str] = &[
            "听写",
            "dictat",
            "voice memo",
            "stop recording",
            "停止录音",
        ];

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return Err(anyhow!("未找到前台窗口"));
            }

            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let root = automation.ElementFromHandle(hwnd)?;

            let btn_cond = automation.CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_ButtonControlTypeId.0),
            )?;

            for attempt in 0..2 {
                let elements = root.FindAll(TreeScope_Descendants, &btn_cond)?;
                let count = elements.Length()?;

                let mut exact_match = None;
                let mut fallback_match = None;

                for i in 0..count {
                    let elem = elements.GetElement(i)?;
                    let name = elem
                        .CurrentName()
                        .map(|b| b.to_string())
                        .unwrap_or_default();
                    let trimmed = name.trim();
                    if trimmed.is_empty() {
                        continue;
                    }

                    if PRIORITY_EXACT
                        .iter()
                        .any(|&cand| trimmed.eq_ignore_ascii_case(cand))
                    {
                        exact_match = Some((elem, trimmed.to_string()));
                        break;
                    }

                    if fallback_match.is_none() {
                        let lower = trimmed.to_lowercase();
                        if FALLBACK_CONTAINS.iter().any(|&kw| lower.contains(kw)) {
                            fallback_match = Some((elem, trimmed.to_string()));
                        }
                    }
                }

                if let Some((target, matched_name)) = exact_match.or(fallback_match) {
                    let pattern: IUIAutomationInvokePattern =
                        target.GetCurrentPatternAs(UIA_InvokePatternId)?;
                    pattern.Invoke()?;
                    return Ok(matched_name);
                }

                if attempt == 0 && count <= 8 {
                    thread::sleep(Duration::from_millis(120));
                    continue;
                }
                break;
            }

            Err(anyhow!(
                "当前前台窗口未找到自带听写按钮（支持 Antigravity「Record voice memo」与 ChatGPT「听写」）"
            ))
        }
    }

    /// Move the native UI focus box up/down through left sidebar conversations
    /// WITHOUT moving the user's mouse cursor.
    pub fn sidebar_move_focus(delta: i32) -> Result<String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return Err(anyhow!("未找到前台窗口"));
            }
            let hwnd_val = hwnd.0 as isize;

            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let items = collect_sidebar_items(&automation, hwnd)?;
            if items.is_empty() {
                return Err(anyhow!("未检测到左侧对话列表（请确认左侧边栏已展开）"));
            }

            let mut nav = SIDEBAR_STATE
                .lock()
                .map_err(|_| anyhow!("侧边栏状态锁异常"))?;

            let target_idx = if nav.hwnd != hwnd_val || nav.selected_idx.is_none() {
                // Start at the first currently visible (on-screen) item rather than an off-screen item.
                items
                    .iter()
                    .position(|it| !it.offscreen)
                    .unwrap_or(0)
            } else {
                let cur = nav
                    .selected_idx
                    .unwrap_or(0)
                    .min(items.len().saturating_sub(1));
                let next = cur as isize + delta as isize;
                next.clamp(0, items.len().saturating_sub(1) as isize) as usize
            };

            let target = &items[target_idx];
            if let Ok(scroll) = target
                .elem
                .GetCurrentPatternAs::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId)
            {
                let _ = scroll.ScrollIntoView();
                if target.offscreen {
                    thread::sleep(Duration::from_millis(16));
                }
            }
            // Read post-scroll bounding rectangle and show our crisp, click-through blue highlight frame.
            let final_rect = target
                .elem
                .CurrentBoundingRectangle()
                .unwrap_or(target.rect);
            crate::overlay::show_highlight(crate::overlay::HighlightRect {
                left: final_rect.left,
                top: final_rect.top,
                right: final_rect.right,
                bottom: final_rect.bottom,
            });

            nav.hwnd = hwnd_val;
            nav.selected_idx = Some(target_idx);

            Ok(format!("[{}/{}] {}", target_idx + 1, items.len(), target.name))
        }
    }

    /// Toggle ChatGPT Desktop mode between ChatGPT and Codex (or Claude)
    /// via standard Windows UI Automation (ExpandCollapsePattern + MenuItem Invoke).
    pub fn toggle_chatgpt_mode() -> Result<String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return Err(anyhow!("未找到前台窗口"));
            }

            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let root = automation.ElementFromHandle(hwnd)?;

            let btn_cond = automation.CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_ButtonControlTypeId.0),
            )?;
            let buttons = root.FindAll(TreeScope_Descendants, &btn_cond)?;
            let btn_count = buttons.Length()?;

            let mut mode_btn: Option<(IUIAutomationElement, String)> = None;
            for i in 0..btn_count {
                let elem = buttons.GetElement(i)?;
                let name = elem
                    .CurrentName()
                    .map(|b| b.to_string())
                    .unwrap_or_default();
                let trimmed = name.trim();
                let lower = trimmed.to_lowercase();
                if trimmed.contains("切换模式") || lower.contains("switch mode") {
                    mode_btn = Some((elem, trimmed.to_string()));
                    break;
                }
            }

            let (trigger, trigger_name) =
                mode_btn.ok_or_else(|| anyhow!("当前窗口未找到「切换模式」按钮"))?;

            let currently_chatgpt = trigger_name.to_lowercase().contains("chatgpt");
            let target_keywords: &[&str] = if currently_chatgpt {
                &["codex", "claude"]
            } else {
                &["chatgpt"]
            };

            // Open the Radix dropdown via ExpandCollapsePattern (fallback to InvokePattern).
            if let Ok(exp) = trigger.GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                UIA_ExpandCollapsePatternId,
            ) {
                let _ = exp.Expand();
            } else if let Ok(inv) =
                trigger.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            {
                let _ = inv.Invoke();
            }

            let menu_cond = automation.CreatePropertyCondition(
                UIA_ControlTypePropertyId,
                &VARIANT::from(UIA_MenuItemControlTypeId.0),
            )?;

            // Wait briefly for the Radix popup MenuItems to mount and pick the target mode.
            // Searching strictly MenuItem avoids accidentally matching sidebar chat buttons
            // whose titles contain "Codex" (e.g. "连接 Codex 与 Google Cloud").
            for _ in 0..6 {
                thread::sleep(Duration::from_millis(55));
                let items = root.FindAll(TreeScope_Descendants, &menu_cond)?;
                let n = items.Length()?;
                let mut best: Option<(IUIAutomationElement, String)> = None;

                for i in 0..n {
                    let elem = items.GetElement(i)?;
                    let name = elem
                        .CurrentName()
                        .map(|b| b.to_string())
                        .unwrap_or_default();
                    let trimmed = name.trim();
                    if trimmed.is_empty() || trimmed == trigger_name {
                        continue;
                    }
                    let lower = trimmed.to_lowercase();
                    if target_keywords.iter().any(|&kw| lower == kw || lower.starts_with(kw)) {
                        best = Some((elem, trimmed.to_string()));
                        break;
                    }
                    if best.is_none() && target_keywords.iter().any(|&kw| lower.contains(kw)) {
                        best = Some((elem, trimmed.to_string()));
                    }
                }

                if let Some((elem, matched)) = best {
                    if let Ok(inv) = elem
                        .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    {
                        inv.Invoke()?;
                        return Ok(matched);
                    }
                    if let Ok(sel) = elem
                        .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                            UIA_SelectionItemPatternId,
                        )
                    {
                        sel.Select()?;
                        return Ok(matched);
                    }
                }
            }

            Err(anyhow!("已展开模式菜单，但未找到目标模式选项"))
        }
    }

    pub fn sidebar_open_focused() -> Result<String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return Err(anyhow!("未找到前台窗口"));
            }
            let hwnd_val = hwnd.0 as isize;

            let saved_idx = {
                let nav = SIDEBAR_STATE
                    .lock()
                    .map_err(|_| anyhow!("侧边栏状态锁异常"))?;
                if nav.hwnd != hwnd_val {
                    return Err(anyhow!("请先用左摇杆上下预选一个对话"));
                }
                nav.selected_idx
            };

            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let items = collect_sidebar_items(&automation, hwnd)?;
            if items.is_empty() {
                return Err(anyhow!("未检测到左侧对话列表"));
            }

            let target_idx = saved_idx
                .unwrap_or(0)
                .min(items.len().saturating_sub(1));
            let target = &items[target_idx];
            crate::overlay::hide_highlight();

            if let Ok(invoke) = target
                .elem
                .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            {
                invoke.Invoke()?;
                return Ok(target.name.clone());
            }

            // Ensure focus is on the target so caller's Enter fallback activates it.
            let _ = target.elem.SetFocus();
            Err(anyhow!("通过 Enter 激活当前预选对话"))
        }
    }
}

pub fn invoke_app_dictation_button() -> Result<String> {
    #[cfg(windows)]
    {
        win_uia::invoke_app_dictation_button()
    }
    #[cfg(target_os = "macos")]
    {
        crate::macos::invoke_app_dictation_button()
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        Ok("unsupported".to_string())
    }
}

pub fn sidebar_move_focus(delta: i32) -> Result<String> {
    #[cfg(windows)]
    {
        win_uia::sidebar_move_focus(delta)
    }
    #[cfg(target_os = "macos")]
    {
        crate::macos::sidebar_move_focus(delta)
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let _ = delta;
        Ok("unsupported".to_string())
    }
}

pub fn toggle_chatgpt_mode() -> Result<String> {
    #[cfg(windows)]
    {
        win_uia::toggle_chatgpt_mode()
    }
    #[cfg(target_os = "macos")]
    {
        crate::macos::toggle_chatgpt_mode()
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        Ok("unsupported".to_string())
    }
}

pub fn sidebar_open_focused() -> Result<String> {
    #[cfg(windows)]
    {
        win_uia::sidebar_open_focused()
    }
    #[cfg(target_os = "macos")]
    {
        crate::macos::sidebar_open_focused()
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        Ok("unsupported".to_string())
    }
}
