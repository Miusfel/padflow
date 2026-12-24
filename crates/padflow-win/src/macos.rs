//! Native macOS backend using Apple's official CoreGraphics, CoreFoundation, and
//! Accessibility (AXUIElement) frameworks. Zero code injection into target apps.

#![cfg(target_os = "macos")]

use anyhow::{Result, anyhow};
use padflow_core::{Action, KeyCode, Modifier, PresetAction};
use std::ffi::c_void;
use std::ptr;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use crate::foreground::ForegroundWindowInfo;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct CGSize {
    width: f64,
    height: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct CGRect {
    origin: CGPoint,
    size: CGSize,
}

const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const K_CF_NUMBER_SINT32_TYPE: i32 = 3;
const K_CG_HID_EVENT_TAP: u32 = 0;
const K_CG_SCROLL_EVENT_UNIT_LINE: u32 = 1;
const K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY: u32 = 1 << 0;
const K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS: u32 = 1 << 4;

const K_CG_EVENT_FLAG_MASK_SHIFT: u64 = 0x0002_0000;
const K_CG_EVENT_FLAG_MASK_ALTERNATE: u64 = 0x0008_0000;
const K_CG_EVENT_FLAG_MASK_COMMAND: u64 = 0x0010_0000;

const K_AX_VALUE_CGPOINT_TYPE: i32 = 1;
const K_AX_VALUE_CGSIZE_TYPE: i32 = 2;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: *const c_void;
    fn CFStringCreateWithBytes(
        alloc: *const c_void,
        bytes: *const u8,
        num_bytes: isize,
        encoding: u32,
        is_external: bool,
    ) -> *const c_void;
    fn CFStringGetLength(the_string: *const c_void) -> isize;
    fn CFStringGetCString(
        the_string: *const c_void,
        buffer: *mut u8,
        buffer_size: isize,
        encoding: u32,
    ) -> bool;
    fn CFArrayGetCount(the_array: *const c_void) -> isize;
    fn CFArrayGetValueAtIndex(the_array: *const c_void, idx: isize) -> *const c_void;
    fn CFDictionaryGetValue(the_dict: *const c_void, key: *const c_void) -> *const c_void;
    fn CFNumberGetValue(number: *const c_void, the_type: i32, value_ptr: *mut c_void) -> bool;
    fn CFGetTypeID(cf: *const c_void) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFArrayGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFRetain(cf: *const c_void) -> *const c_void;
    fn CFRelease(cf: *const c_void);
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreate(source: *const c_void) -> *mut c_void;
    fn CGEventGetLocation(event: *mut c_void) -> CGPoint;
    fn CGWarpMouseCursorPosition(new_cursor_position: CGPoint) -> i32;
    fn CGEventCreateKeyboardEvent(
        source: *const c_void,
        virtual_key: u16,
        key_down: bool,
    ) -> *mut c_void;
    fn CGEventSetFlags(event: *mut c_void, flags: u64);
    fn CGEventKeyboardSetUnicodeString(
        event: *mut c_void,
        string_length: usize,
        unicode_string: *const u16,
    );
    fn CGEventCreateScrollWheelEvent(
        source: *const c_void,
        units: u32,
        wheel_count: u32,
        wheel1: i32,
        ...
    ) -> *mut c_void;
    fn CGEventPost(tap: u32, event: *mut c_void);
    fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> *const c_void;
    fn CGRectMakeWithDictionaryRepresentation(dict: *const c_void, rect: *mut CGRect) -> bool;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXUIElementCreateApplication(pid: i32) -> *const c_void;
    fn AXUIElementCopyAttributeValue(
        element: *const c_void,
        attribute: *const c_void,
        value: *mut *const c_void,
    ) -> i32;
    fn AXUIElementSetAttributeValue(
        element: *const c_void,
        attribute: *const c_void,
        value: *const c_void,
    ) -> i32;
    fn AXUIElementPerformAction(element: *const c_void, action: *const c_void) -> i32;
    fn AXValueGetValue(value: *const c_void, the_type: i32, value_ptr: *mut c_void) -> bool;
}

struct CfGuard(*const c_void);

impl CfGuard {
    fn new(ptr: *const c_void) -> Option<Self> {
        if ptr.is_null() {
            None
        } else {
            Some(Self(ptr))
        }
    }
    fn as_ptr(&self) -> *const c_void {
        self.0
    }
}

impl Drop for CfGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CFRelease(self.0);
            }
        }
    }
}

fn cf_str(s: &str) -> Option<CfGuard> {
    let ptr = unsafe {
        CFStringCreateWithBytes(
            ptr::null(),
            s.as_ptr(),
            s.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
            false,
        )
    };
    CfGuard::new(ptr)
}

unsafe fn cf_to_string(cf: *const c_void) -> Option<String> {
    if cf.is_null() || unsafe { CFGetTypeID(cf) != CFStringGetTypeID() } {
        return None;
    }
    let len = unsafe { CFStringGetLength(cf) };
    let cap = (len as usize).saturating_mul(4) + 16;
    let mut buf = vec![0u8; cap];
    let ok = unsafe {
        CFStringGetCString(
            cf,
            buf.as_mut_ptr(),
            buf.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
        )
    };
    if !ok {
        return None;
    }
    let nul = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    Some(String::from_utf8_lossy(&buf[..nul]).to_string())
}

unsafe fn cf_to_i32(cf: *const c_void) -> Option<i32> {
    if cf.is_null() || unsafe { CFGetTypeID(cf) != CFNumberGetTypeID() } {
        return None;
    }
    let mut val: i32 = 0;
    let ok = unsafe {
        CFNumberGetValue(
            cf,
            K_CF_NUMBER_SINT32_TYPE,
            (&mut val as *mut i32) as *mut c_void,
        )
    };
    if ok { Some(val) } else { None }
}

struct FrontWindowDetail {
    pid: i32,
    process_name: String,
    window_title: String,
    bounds: CGRect,
}

fn query_frontmost_window() -> Option<FrontWindowDetail> {
    unsafe {
        let list_ptr = CGWindowListCopyWindowInfo(
            K_CG_WINDOW_LIST_OPTION_ON_SCREEN_ONLY | K_CG_WINDOW_LIST_EXCLUDE_DESKTOP_ELEMENTS,
            0,
        );
        let list = CfGuard::new(list_ptr)?;
        let count = CFArrayGetCount(list.as_ptr());

        let k_layer = cf_str("kCGWindowLayer")?;
        let k_owner = cf_str("kCGWindowOwnerName")?;
        let k_name = cf_str("kCGWindowName")?;
        let k_pid = cf_str("kCGWindowOwnerPID")?;
        let k_bounds = cf_str("kCGWindowBounds")?;

        for i in 0..count {
            let dict = CFArrayGetValueAtIndex(list.as_ptr(), i);
            if dict.is_null() {
                continue;
            }
            let layer = cf_to_i32(CFDictionaryGetValue(dict, k_layer.as_ptr())).unwrap_or(-1);
            if layer != 0 {
                continue;
            }
            let pid = cf_to_i32(CFDictionaryGetValue(dict, k_pid.as_ptr())).unwrap_or(0);
            if pid <= 0 {
                continue;
            }
            let process_name =
                cf_to_string(CFDictionaryGetValue(dict, k_owner.as_ptr())).unwrap_or_default();
            if process_name.is_empty()
                || process_name == "Window Server"
                || process_name == "Control Center"
            {
                continue;
            }
            let window_title =
                cf_to_string(CFDictionaryGetValue(dict, k_name.as_ptr())).unwrap_or_default();
            let mut bounds = CGRect::default();
            let bounds_dict = CFDictionaryGetValue(dict, k_bounds.as_ptr());
            if !bounds_dict.is_null() {
                let _ = CGRectMakeWithDictionaryRepresentation(bounds_dict, &mut bounds);
            }
            if bounds.size.width < 120.0 || bounds.size.height < 80.0 {
                continue;
            }
            return Some(FrontWindowDetail {
                pid,
                process_name,
                window_title,
                bounds,
            });
        }
        None
    }
}

pub fn get_foreground_window_info() -> ForegroundWindowInfo {
    match query_frontmost_window() {
        Some(w) => ForegroundWindowInfo {
            process_name: w.process_name,
            window_title: w.window_title,
        },
        None => ForegroundWindowInfo::default(),
    }
}

fn mac_keycode(k: KeyCode) -> u16 {
    match k {
        KeyCode::Enter => 0x24,
        KeyCode::Escape => 0x35,
        KeyCode::Backspace => 0x33,
        KeyCode::Delete => 0x75,
        KeyCode::Tab => 0x30,
        KeyCode::Space => 0x31,
        KeyCode::Home => 0x73,
        KeyCode::End => 0x77,
        KeyCode::PageUp => 0x74,
        KeyCode::PageDown => 0x79,
        KeyCode::Up => 0x7E,
        KeyCode::Down => 0x7D,
        KeyCode::Left => 0x7B,
        KeyCode::Right => 0x7C,
        KeyCode::A => 0x00,
        KeyCode::S => 0x01,
        KeyCode::D => 0x02,
        KeyCode::F => 0x03,
        KeyCode::H => 0x04,
        KeyCode::G => 0x05,
        KeyCode::Z => 0x06,
        KeyCode::X => 0x07,
        KeyCode::C => 0x08,
        KeyCode::V => 0x09,
        KeyCode::B => 0x0B,
        KeyCode::Q => 0x0C,
        KeyCode::W => 0x0D,
        KeyCode::E => 0x0E,
        KeyCode::R => 0x0F,
        KeyCode::Y => 0x10,
        KeyCode::T => 0x11,
        KeyCode::O => 0x1F,
        KeyCode::U => 0x20,
        KeyCode::I => 0x22,
        KeyCode::P => 0x23,
        KeyCode::L => 0x25,
        KeyCode::J => 0x26,
        KeyCode::K => 0x28,
        KeyCode::N => 0x2D,
        KeyCode::M => 0x2E,
    }
}

fn mac_flags(modifiers: &[Modifier]) -> u64 {
    let mut flags = 0u64;
    for &m in modifiers {
        flags |= match m {
            // Map cross-platform Ctrl/Win intuitively to macOS Command (⌘)
            Modifier::Ctrl | Modifier::Win => K_CG_EVENT_FLAG_MASK_COMMAND,
            Modifier::Alt => K_CG_EVENT_FLAG_MASK_ALTERNATE,
            Modifier::Shift => K_CG_EVENT_FLAG_MASK_SHIFT,
        };
    }
    flags
}

fn post_key_with_flags(vk: u16, flags: u64) {
    unsafe {
        let down = CGEventCreateKeyboardEvent(ptr::null(), vk, true);
        if !down.is_null() {
            CGEventSetFlags(down, flags);
            CGEventPost(K_CG_HID_EVENT_TAP, down);
            CFRelease(down as *const c_void);
        }
        thread::sleep(Duration::from_millis(16));
        let up = CGEventCreateKeyboardEvent(ptr::null(), vk, false);
        if !up.is_null() {
            CGEventSetFlags(up, flags);
            CGEventPost(K_CG_HID_EVENT_TAP, up);
            CFRelease(up as *const c_void);
        }
    }
}

pub fn send_chord(modifiers: &[Modifier], key: KeyCode) {
    post_key_with_flags(mac_keycode(key), mac_flags(modifiers));
}

pub fn send_unicode_text(text: &str) {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    if utf16.is_empty() {
        return;
    }
    // Post in small chunks for maximum reliability across Electron / native apps.
    for chunk in utf16.chunks(16) {
        unsafe {
            let down = CGEventCreateKeyboardEvent(ptr::null(), 0, true);
            if !down.is_null() {
                CGEventKeyboardSetUnicodeString(down, chunk.len(), chunk.as_ptr());
                CGEventPost(K_CG_HID_EVENT_TAP, down);
                CFRelease(down as *const c_void);
            }
            let up = CGEventCreateKeyboardEvent(ptr::null(), 0, false);
            if !up.is_null() {
                CGEventKeyboardSetUnicodeString(up, chunk.len(), chunk.as_ptr());
                CGEventPost(K_CG_HID_EVENT_TAP, up);
                CFRelease(up as *const c_void);
            }
        }
        thread::sleep(Duration::from_millis(6));
    }
}

pub fn send_wheel(delta_lines: i32) {
    unsafe {
        let ev = CGEventCreateScrollWheelEvent(
            ptr::null(),
            K_CG_SCROLL_EVENT_UNIT_LINE,
            1,
            delta_lines,
        );
        if !ev.is_null() {
            CGEventPost(K_CG_HID_EVENT_TAP, ev);
            CFRelease(ev as *const c_void);
        }
    }
}

pub fn send_wheel_main_chat(delta_lines: i32) {
    unsafe {
        let orig = {
            let ev = CGEventCreate(ptr::null());
            if ev.is_null() {
                None
            } else {
                let pt = CGEventGetLocation(ev);
                CFRelease(ev as *const c_void);
                Some(pt)
            }
        };

        let mut moved = false;
        if let (Some(orig_pt), Some(win)) = (orig, query_frontmost_window()) {
            let sidebar_cutoff = win.bounds.origin.x + (win.bounds.size.width * 0.25).clamp(240.0, 420.0);
            let in_main = orig_pt.x > sidebar_cutoff
                && orig_pt.x < win.bounds.origin.x + win.bounds.size.width - 20.0
                && orig_pt.y > win.bounds.origin.y + 50.0
                && orig_pt.y < win.bounds.origin.y + win.bounds.size.height - 50.0;
            if !in_main && win.bounds.size.width > 400.0 && win.bounds.size.height > 300.0 {
                let target = CGPoint {
                    x: win.bounds.origin.x + win.bounds.size.width * 0.58,
                    y: win.bounds.origin.y + win.bounds.size.height * 0.50,
                };
                let _ = CGWarpMouseCursorPosition(target);
                moved = true;
            }
        }

        send_wheel(delta_lines);

        if moved && let Some(orig_pt) = orig {
            let _ = CGWarpMouseCursorPosition(orig_pt);
        }
    }
}

pub fn execute_action(action: &Action) -> Result<()> {
    match action {
        Action::None => Ok(()),
        Action::Shortcut { modifiers, key } => {
            send_chord(modifiers, *key);
            Ok(())
        }
        Action::TypeText(text) => {
            send_unicode_text(text);
            Ok(())
        }
        Action::Preset(preset) => execute_preset(*preset),
    }
}

fn execute_preset(preset: PresetAction) -> Result<()> {
    match preset {
        PresetAction::SendEnter => send_chord(&[], KeyCode::Enter),
        // macOS word delete is Option + Backspace
        PresetAction::DeleteWord => {
            post_key_with_flags(mac_keycode(KeyCode::Backspace), K_CG_EVENT_FLAG_MASK_ALTERNATE)
        }
        PresetAction::DeleteChar => send_chord(&[], KeyCode::Backspace),
        // macOS delete to line start is Command + Backspace
        PresetAction::DeleteLine => {
            post_key_with_flags(mac_keycode(KeyCode::Backspace), K_CG_EVENT_FLAG_MASK_COMMAND)
        }
        PresetAction::ClearInput => {
            post_key_with_flags(mac_keycode(KeyCode::A), K_CG_EVENT_FLAG_MASK_COMMAND);
            thread::sleep(Duration::from_millis(14));
            send_chord(&[], KeyCode::Backspace);
        }
        PresetAction::Undo => {
            post_key_with_flags(mac_keycode(KeyCode::Z), K_CG_EVENT_FLAG_MASK_COMMAND)
        }
        PresetAction::CancelOrStop => send_chord(&[], KeyCode::Escape),
        PresetAction::AppDictationToggle | PresetAction::ChatGptDictation => {
            invoke_app_dictation_button()?;
        }
        PresetAction::VoiceWinDictation => {
            // macOS Control+Option+Space or built-in app dictation fallback
            let _ = invoke_app_dictation_button();
        }
        PresetAction::ChatGptSummon => {
            // Official ChatGPT macOS Companion Window shortcut: Option + Space
            post_key_with_flags(mac_keycode(KeyCode::Space), K_CG_EVENT_FLAG_MASK_ALTERNATE)
        }
        PresetAction::ChatGptNewChat => post_key_with_flags(
            mac_keycode(KeyCode::N),
            K_CG_EVENT_FLAG_MASK_COMMAND,
        ),
        PresetAction::ChatGptFocusInput => {
            post_key_with_flags(mac_keycode(KeyCode::Escape), K_CG_EVENT_FLAG_MASK_SHIFT)
        }
        PresetAction::ChatGptToggleMode => {
            toggle_chatgpt_mode()?;
        }
        PresetAction::AntigravityNewChat => {
            post_key_with_flags(mac_keycode(KeyCode::N), K_CG_EVENT_FLAG_MASK_COMMAND)
        }
        PresetAction::SwitchWindow => {
            post_key_with_flags(mac_keycode(KeyCode::Tab), K_CG_EVENT_FLAG_MASK_COMMAND)
        }
        PresetAction::Copy => {
            post_key_with_flags(mac_keycode(KeyCode::C), K_CG_EVENT_FLAG_MASK_COMMAND)
        }
        PresetAction::Paste => {
            post_key_with_flags(mac_keycode(KeyCode::V), K_CG_EVENT_FLAG_MASK_COMMAND)
        }
        PresetAction::ScrollUp => send_wheel(3),
        PresetAction::ScrollDown => send_wheel(-3),
        PresetAction::CursorUp => send_chord(&[], KeyCode::Up),
        PresetAction::CursorDown => send_chord(&[], KeyCode::Down),
        PresetAction::CursorLeft => send_chord(&[], KeyCode::Left),
        PresetAction::CursorRight => send_chord(&[], KeyCode::Right),
        PresetAction::SelectWordLeft => post_key_with_flags(
            mac_keycode(KeyCode::Left),
            K_CG_EVENT_FLAG_MASK_ALTERNATE | K_CG_EVENT_FLAG_MASK_SHIFT,
        ),
        PresetAction::SidebarPrev => {
            sidebar_move_focus(-1)?;
        }
        PresetAction::SidebarNext => {
            sidebar_move_focus(1)?;
        }
        PresetAction::SidebarOpenSelected => {
            if sidebar_open_focused().is_err() {
                send_chord(&[], KeyCode::Enter);
            }
        }
    }
    Ok(())
}

// ---------------- macOS Accessibility (AXUIElement) ----------------

fn ensure_ax_trusted() -> Result<()> {
    if unsafe { AXIsProcessTrusted() } {
        Ok(())
    } else {
        Err(anyhow!(
            "请先在「系统设置 → 隐私与安全性 → 辅助功能」中授予 PadFlow 权限"
        ))
    }
}

unsafe fn ax_copy_attr(elem: *const c_void, attr_name: &str) -> Option<CfGuard> {
    let key = cf_str(attr_name)?;
    let mut out: *const c_void = ptr::null();
    let err = unsafe { AXUIElementCopyAttributeValue(elem, key.as_ptr(), &mut out) };
    if err == 0 {
        CfGuard::new(out)
    } else {
        None
    }
}

unsafe fn ax_string_attr(elem: *const c_void, attr_name: &str) -> Option<String> {
    let val = unsafe { ax_copy_attr(elem, attr_name)? };
    unsafe { cf_to_string(val.as_ptr()) }
}

unsafe fn ax_elem_label(elem: *const c_void) -> String {
    for attr in ["AXTitle", "AXDescription", "AXHelp"] {
        if let Some(s) = unsafe { ax_string_attr(elem, attr) } {
            let t = s.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    String::new()
}

unsafe fn ax_elem_rect(elem: *const c_void) -> Option<CGRect> {
    let pos_val = unsafe { ax_copy_attr(elem, "AXPosition")? };
    let size_val = unsafe { ax_copy_attr(elem, "AXSize")? };
    let mut pt = CGPoint::default();
    let mut sz = CGSize::default();
    let ok1 = unsafe {
        AXValueGetValue(
            pos_val.as_ptr(),
            K_AX_VALUE_CGPOINT_TYPE,
            (&mut pt as *mut CGPoint) as *mut c_void,
        )
    };
    let ok2 = unsafe {
        AXValueGetValue(
            size_val.as_ptr(),
            K_AX_VALUE_CGSIZE_TYPE,
            (&mut sz as *mut CGSize) as *mut c_void,
        )
    };
    if ok1 && ok2 {
        Some(CGRect {
            origin: pt,
            size: sz,
        })
    } else {
        None
    }
}

unsafe fn ax_press(elem: *const c_void) -> bool {
    if let Some(act) = cf_str("AXPress") {
        unsafe { AXUIElementPerformAction(elem, act.as_ptr()) == 0 }
    } else {
        false
    }
}

unsafe fn ax_collect_by_roles(
    root: *const c_void,
    roles: &[&str],
    max_nodes: usize,
) -> Vec<(CfGuard, String, Option<CGRect>)> {
    let mut found = Vec::new();
    let mut stack: Vec<(CfGuard, usize)> = Vec::new();
    unsafe {
        CFRetain(root);
    }
    if let Some(g) = CfGuard::new(root) {
        stack.push((g, 0));
    }

    let mut visited = 0usize;
    while let Some((node, depth)) = stack.pop() {
        visited += 1;
        if visited > max_nodes || depth > 24 {
            continue;
        }
        if let Some(role) = unsafe { ax_string_attr(node.as_ptr(), "AXRole") }
            && roles.iter().any(|&r| r == role)
        {
            let label = unsafe { ax_elem_label(node.as_ptr()) };
            let rect = unsafe { ax_elem_rect(node.as_ptr()) };
            unsafe {
                CFRetain(node.as_ptr());
            }
            if let Some(g) = CfGuard::new(node.as_ptr()) {
                found.push((g, label, rect));
            }
        }

        if let Some(children) = unsafe { ax_copy_attr(node.as_ptr(), "AXChildren") }
            && unsafe { CFGetTypeID(children.as_ptr()) == CFArrayGetTypeID() }
        {
            let count = unsafe { CFArrayGetCount(children.as_ptr()) };
            for i in (0..count).rev() {
                let child = unsafe { CFArrayGetValueAtIndex(children.as_ptr(), i) };
                if !child.is_null() {
                    unsafe {
                        CFRetain(child);
                    }
                    if let Some(cg) = CfGuard::new(child) {
                        stack.push((cg, depth + 1));
                    }
                }
            }
        }
    }
    found
}

pub fn invoke_app_dictation_button() -> Result<String> {
    ensure_ax_trusted()?;
    let win = query_frontmost_window().ok_or_else(|| anyhow!("未找到前台窗口"))?;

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
        let app = CfGuard::new(AXUIElementCreateApplication(win.pid))
            .ok_or_else(|| anyhow!("无法获取前台应用 Accessibility 句柄"))?;
        let buttons = ax_collect_by_roles(app.as_ptr(), &["AXButton"], 1200);

        let mut exact = None;
        let mut fallback = None;

        for (elem, label, _) in buttons {
            if label.is_empty() {
                continue;
            }
            if PRIORITY_EXACT.iter().any(|&c| label.eq_ignore_ascii_case(c)) {
                exact = Some((elem, label));
                break;
            }
            if fallback.is_none() {
                let lower = label.to_lowercase();
                if FALLBACK_CONTAINS.iter().any(|&kw| lower.contains(kw)) {
                    fallback = Some((elem, label));
                }
            }
        }

        if let Some((target, name)) = exact.or(fallback) {
            if ax_press(target.as_ptr()) {
                return Ok(name);
            }
            return Err(anyhow!("找到听写按钮「{name}」但触发失败"));
        }

        Err(anyhow!(
            "当前前台窗口未找到自带听写按钮（支持 Antigravity 与 ChatGPT）"
        ))
    }
}

pub fn toggle_chatgpt_mode() -> Result<String> {
    ensure_ax_trusted()?;
    let win = query_frontmost_window().ok_or_else(|| anyhow!("未找到前台窗口"))?;

    unsafe {
        let app = CfGuard::new(AXUIElementCreateApplication(win.pid))
            .ok_or_else(|| anyhow!("无法获取前台应用 Accessibility 句柄"))?;
        let buttons = ax_collect_by_roles(app.as_ptr(), &["AXButton", "AXPopUpButton"], 1200);

        let mut mode_btn = None;
        for (elem, label, _) in buttons {
            let lower = label.to_lowercase();
            if label.contains("切换模式") || lower.contains("switch mode") {
                mode_btn = Some((elem, label));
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

        let _ = ax_press(trigger.as_ptr());

        for _ in 0..6 {
            thread::sleep(Duration::from_millis(55));
            let items = ax_collect_by_roles(app.as_ptr(), &["AXMenuItem"], 600);
            let mut best = None;
            for (elem, label, _) in items {
                if label.is_empty() || label == trigger_name {
                    continue;
                }
                let lower = label.to_lowercase();
                if target_keywords.iter().any(|&kw| lower == kw || lower.starts_with(kw)) {
                    best = Some((elem, label));
                    break;
                }
                if best.is_none() && target_keywords.iter().any(|&kw| lower.contains(kw)) {
                    best = Some((elem, label));
                }
            }
            if let Some((elem, matched)) = best {
                if ax_press(elem.as_ptr()) {
                    return Ok(matched);
                }
            }
        }

        Err(anyhow!("已展开模式菜单，但未找到目标模式选项"))
    }
}

#[derive(Default)]
struct MacSidebarState {
    pid: i32,
    selected_idx: Option<usize>,
}

static MAC_SIDEBAR_STATE: Mutex<MacSidebarState> = Mutex::new(MacSidebarState {
    pid: 0,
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

unsafe fn collect_mac_sidebar_items(
    app_ptr: *const c_void,
    win_bounds: CGRect,
) -> Vec<(CfGuard, String, CGRect)> {
    let raw = unsafe { ax_collect_by_roles(app_ptr, &["AXButton", "AXLink"], 1600) };
    let mut items = Vec::new();
    for (elem, label, rect_opt) in raw {
        let Some(rect) = rect_opt else {
            continue;
        };
        let rel_x = rect.origin.x - win_bounds.origin.x;
        if rel_x < 0.0
            || rel_x > 140.0
            || rect.size.width < 160.0
            || !(20.0..=75.0).contains(&rect.size.height)
        {
            continue;
        }
        if label.is_empty() || SKIP_NAMES.iter().any(|&s| label.eq_ignore_ascii_case(s)) {
            continue;
        }
        items.push((elem, label, rect));
    }

    items.sort_by(|a, b| {
        a.2.origin
            .y
            .partial_cmp(&b.2.origin.y)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut deduped: Vec<(CfGuard, String, CGRect)> = Vec::with_capacity(items.len());
    for cand in items {
        if let Some(last) = deduped.last()
            && (cand.2.origin.y - last.2.origin.y).abs() <= 10.0
        {
            continue;
        }
        deduped.push(cand);
    }
    deduped
}

pub fn sidebar_move_focus(delta: i32) -> Result<String> {
    ensure_ax_trusted()?;
    let win = query_frontmost_window().ok_or_else(|| anyhow!("未找到前台窗口"))?;

    unsafe {
        let app = CfGuard::new(AXUIElementCreateApplication(win.pid))
            .ok_or_else(|| anyhow!("无法获取前台应用 Accessibility 句柄"))?;
        let items = collect_mac_sidebar_items(app.as_ptr(), win.bounds);
        if items.is_empty() {
            return Err(anyhow!("未检测到左侧对话列表（请确认左侧边栏已展开）"));
        }

        let mut nav = MAC_SIDEBAR_STATE
            .lock()
            .map_err(|_| anyhow!("侧边栏状态锁异常"))?;

        let target_idx = if nav.pid != win.pid || nav.selected_idx.is_none() {
            items
                .iter()
                .position(|(_, _, r)| {
                    r.origin.y >= win.bounds.origin.y + 50.0
                        && r.origin.y <= win.bounds.origin.y + win.bounds.size.height - 60.0
                })
                .unwrap_or(0)
        } else {
            let cur = nav
                .selected_idx
                .unwrap_or(0)
                .min(items.len().saturating_sub(1));
            let next = cur as isize + delta as isize;
            next.clamp(0, items.len().saturating_sub(1) as isize) as usize
        };

        let (target, name, _) = &items[target_idx];
        if let Some(scroll_act) = cf_str("AXScrollToVisible") {
            let _ = AXUIElementPerformAction(target.as_ptr(), scroll_act.as_ptr());
        }
        if let Some(focus_attr) = cf_str("AXFocused") {
            let _ = AXUIElementSetAttributeValue(target.as_ptr(), focus_attr.as_ptr(), kCFBooleanTrue);
        }

        nav.pid = win.pid;
        nav.selected_idx = Some(target_idx);
        Ok(format!("[{}/{}] {}", target_idx + 1, items.len(), name))
    }
}

pub fn sidebar_open_focused() -> Result<String> {
    ensure_ax_trusted()?;
    let win = query_frontmost_window().ok_or_else(|| anyhow!("未找到前台窗口"))?;

    let saved_idx = {
        let nav = MAC_SIDEBAR_STATE
            .lock()
            .map_err(|_| anyhow!("侧边栏状态锁异常"))?;
        if nav.pid != win.pid {
            return Err(anyhow!("请先用左摇杆上下预选一个对话"));
        }
        nav.selected_idx
    };

    unsafe {
        let app = CfGuard::new(AXUIElementCreateApplication(win.pid))
            .ok_or_else(|| anyhow!("无法获取前台应用 Accessibility 句柄"))?;
        let items = collect_mac_sidebar_items(app.as_ptr(), win.bounds);
        if items.is_empty() {
            return Err(anyhow!("未检测到左侧对话列表"));
        }
        let idx = saved_idx.unwrap_or(0).min(items.len().saturating_sub(1));
        let (target, name, _) = &items[idx];
        if ax_press(target.as_ptr()) {
            Ok(name.clone())
        } else {
            Err(anyhow!("通过 Enter 激活当前预选对话"))
        }
    }
}
