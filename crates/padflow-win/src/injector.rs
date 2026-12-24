use anyhow::Result;
use padflow_core::Action;

/// Output backend abstraction.
/// Phase 1 uses user-mode Win32 `SendInput`; future phases can swap in a VHF Virtual HID driver
/// backend without changing core or UI logic.
pub trait InputInjector: Send {
    fn execute(&self, action: &Action) -> Result<()>;
    fn scroll_vertical(&self, delta_notches: i32) -> Result<()>;
    fn scroll_main_chat(&self, delta_notches: i32) -> Result<()>;
}

#[derive(Debug, Default, Clone)]
pub struct SendInputInjector;

impl SendInputInjector {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(windows)]
mod win_impl {
    use super::*;
    use padflow_core::{KeyCode, Modifier, PresetAction};
    use std::mem::size_of;
    use std::thread;
    use std::time::Duration;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
        KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC,
        MOUSEEVENTF_WHEEL, MOUSEINPUT, MapVirtualKeyW, SendInput, VIRTUAL_KEY, VK_A, VK_B,
        VK_BACK, VK_C, VK_CONTROL, VK_D, VK_DELETE, VK_DOWN, VK_E, VK_END, VK_ESCAPE, VK_F, VK_G,
        VK_H, VK_HOME, VK_I, VK_J, VK_K, VK_L, VK_LEFT, VK_LWIN, VK_M, VK_MENU, VK_N, VK_NEXT,
        VK_O, VK_P, VK_PRIOR, VK_Q, VK_R, VK_RETURN, VK_RIGHT, VK_S, VK_SHIFT, VK_SPACE, VK_T,
        VK_TAB, VK_U, VK_UP, VK_V, VK_W, VK_X, VK_Y, VK_Z,
    };

    fn vk_for_modifier(m: Modifier) -> VIRTUAL_KEY {
        match m {
            Modifier::Ctrl => VK_CONTROL,
            Modifier::Alt => VK_MENU,
            Modifier::Shift => VK_SHIFT,
            Modifier::Win => VK_LWIN,
        }
    }

    fn vk_for_key(k: KeyCode) -> VIRTUAL_KEY {
        match k {
            KeyCode::Enter => VK_RETURN,
            KeyCode::Escape => VK_ESCAPE,
            KeyCode::Backspace => VK_BACK,
            KeyCode::Delete => VK_DELETE,
            KeyCode::Tab => VK_TAB,
            KeyCode::Space => VK_SPACE,
            KeyCode::Home => VK_HOME,
            KeyCode::End => VK_END,
            KeyCode::PageUp => VK_PRIOR,
            KeyCode::PageDown => VK_NEXT,
            KeyCode::Up => VK_UP,
            KeyCode::Down => VK_DOWN,
            KeyCode::Left => VK_LEFT,
            KeyCode::Right => VK_RIGHT,
            KeyCode::A => VK_A,
            KeyCode::B => VK_B,
            KeyCode::C => VK_C,
            KeyCode::D => VK_D,
            KeyCode::E => VK_E,
            KeyCode::F => VK_F,
            KeyCode::G => VK_G,
            KeyCode::H => VK_H,
            KeyCode::I => VK_I,
            KeyCode::J => VK_J,
            KeyCode::K => VK_K,
            KeyCode::L => VK_L,
            KeyCode::M => VK_M,
            KeyCode::N => VK_N,
            KeyCode::O => VK_O,
            KeyCode::P => VK_P,
            KeyCode::Q => VK_Q,
            KeyCode::R => VK_R,
            KeyCode::S => VK_S,
            KeyCode::T => VK_T,
            KeyCode::U => VK_U,
            KeyCode::V => VK_V,
            KeyCode::W => VK_W,
            KeyCode::X => VK_X,
            KeyCode::Y => VK_Y,
            KeyCode::Z => VK_Z,
        }
    }

    fn is_extended_vk(vk: VIRTUAL_KEY) -> bool {
        matches!(
            vk,
            VK_LWIN
                | VK_UP
                | VK_DOWN
                | VK_LEFT
                | VK_RIGHT
                | VK_HOME
                | VK_END
                | VK_PRIOR
                | VK_NEXT
                | VK_DELETE
        )
    }

    fn key_input(vk: VIRTUAL_KEY, mut flags: KEYBD_EVENT_FLAGS) -> INPUT {
        let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) as u16 };
        if is_extended_vk(vk) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    fn send_inputs(inputs: &[INPUT]) {
        if inputs.is_empty() {
            return;
        }
        unsafe {
            SendInput(inputs, size_of::<INPUT>() as i32);
        }
    }

    pub fn send_chord(modifiers: &[Modifier], key: KeyCode) {
        if !modifiers.is_empty() {
            let mod_downs: Vec<INPUT> = modifiers
                .iter()
                .map(|&m| key_input(vk_for_modifier(m), KEYBD_EVENT_FLAGS(0)))
                .collect();
            send_inputs(&mod_downs);
            thread::sleep(Duration::from_millis(12));
        }

        let main_vk = vk_for_key(key);
        send_inputs(&[key_input(main_vk, KEYBD_EVENT_FLAGS(0))]);
        thread::sleep(Duration::from_millis(24));
        send_inputs(&[key_input(main_vk, KEYEVENTF_KEYUP)]);

        if !modifiers.is_empty() {
            thread::sleep(Duration::from_millis(12));
            let mod_ups: Vec<INPUT> = modifiers
                .iter()
                .rev()
                .map(|&m| key_input(vk_for_modifier(m), KEYEVENTF_KEYUP))
                .collect();
            send_inputs(&mod_ups);
        }
    }

    pub fn send_unicode_text(text: &str) {
        let mut inputs = Vec::with_capacity(text.len() * 2);
        for code_unit in text.encode_utf16() {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: code_unit,
                        dwFlags: KEYEVENTF_UNICODE,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: code_unit,
                        dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
        }
        send_inputs(&inputs);
    }

    pub fn send_wheel(delta_notches: i32) {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: (delta_notches * 120) as u32,
                    dwFlags: MOUSEEVENTF_WHEEL,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        send_inputs(&[input]);
    }

    /// Scroll the main conversation content area of the foreground window
    /// (temporarily targets the main center pane if the cursor is over the left sidebar,
    /// then restores the original cursor position so the mouse is never hijacked).
    pub fn send_wheel_main_chat(delta_notches: i32) {
        use windows::Win32::Foundation::{POINT, RECT};
        use windows::Win32::UI::WindowsAndMessaging::{
            GetCursorPos, GetForegroundWindow, GetWindowRect, SetCursorPos,
        };

        unsafe {
            let hwnd = GetForegroundWindow();
            let mut win_rect = RECT::default();
            let mut orig_pos = POINT::default();
            let has_window = !hwnd.0.is_null() && GetWindowRect(hwnd, &mut win_rect).is_ok();
            let has_cursor = GetCursorPos(&mut orig_pos).is_ok();

            let mut moved = false;
            if has_window && has_cursor {
                let win_w = win_rect.right - win_rect.left;
                let win_h = win_rect.bottom - win_rect.top;
                let sidebar_cutoff = win_rect.left + (win_w / 4).clamp(280, 460);
                let in_main_chat = orig_pos.x > sidebar_cutoff
                    && orig_pos.x < win_rect.right - 20
                    && orig_pos.y > win_rect.top + 60
                    && orig_pos.y < win_rect.bottom - 60;
                if !in_main_chat && win_w > 400 && win_h > 300 {
                    let target_x = win_rect.left + (win_w * 58) / 100;
                    let target_y = win_rect.top + win_h / 2;
                    let _ = SetCursorPos(target_x, target_y);
                    moved = true;
                }
            }

            send_wheel(delta_notches);

            if moved {
                let _ = SetCursorPos(orig_pos.x, orig_pos.y);
            }
        }
    }

    pub fn execute_preset(preset: PresetAction) -> Result<()> {
        match preset {
            PresetAction::SendEnter => send_chord(&[], KeyCode::Enter),
            PresetAction::DeleteWord => send_chord(&[Modifier::Ctrl], KeyCode::Backspace),
            PresetAction::DeleteChar => send_chord(&[], KeyCode::Backspace),
            PresetAction::DeleteLine => {
                send_chord(&[Modifier::Shift], KeyCode::Home);
                thread::sleep(Duration::from_millis(12));
                send_chord(&[], KeyCode::Backspace);
            }
            PresetAction::ClearInput => {
                send_chord(&[Modifier::Ctrl], KeyCode::A);
                thread::sleep(Duration::from_millis(12));
                send_chord(&[], KeyCode::Backspace);
            }
            PresetAction::Undo => send_chord(&[Modifier::Ctrl], KeyCode::Z),
            PresetAction::CancelOrStop => send_chord(&[], KeyCode::Escape),
            PresetAction::AppDictationToggle => {
                crate::uia::invoke_app_dictation_button()?;
            }
            PresetAction::VoiceWinDictation => send_chord(&[Modifier::Win], KeyCode::H),
            PresetAction::ChatGptSummon => send_chord(&[Modifier::Alt], KeyCode::Space),
            PresetAction::ChatGptNewChat => {
                send_chord(&[Modifier::Ctrl, Modifier::Shift], KeyCode::O)
            }
            PresetAction::ChatGptDictation => {
                crate::uia::invoke_app_dictation_button()?;
            }
            PresetAction::ChatGptFocusInput => send_chord(&[Modifier::Shift], KeyCode::Escape),
            PresetAction::ChatGptToggleMode => {
                crate::uia::toggle_chatgpt_mode()?;
            }
            PresetAction::AntigravityNewChat => send_chord(&[Modifier::Ctrl], KeyCode::N),
            PresetAction::SwitchWindow => send_chord(&[Modifier::Alt], KeyCode::Tab),
            PresetAction::Copy => send_chord(&[Modifier::Ctrl], KeyCode::C),
            PresetAction::Paste => send_chord(&[Modifier::Ctrl], KeyCode::V),
            PresetAction::ScrollUp => send_wheel(3),
            PresetAction::ScrollDown => send_wheel(-3),
            PresetAction::CursorUp => send_chord(&[], KeyCode::Up),
            PresetAction::CursorDown => send_chord(&[], KeyCode::Down),
            PresetAction::CursorLeft => send_chord(&[], KeyCode::Left),
            PresetAction::CursorRight => send_chord(&[], KeyCode::Right),
            PresetAction::SelectWordLeft => {
                send_chord(&[Modifier::Ctrl, Modifier::Shift], KeyCode::Left)
            }
            PresetAction::SidebarPrev => {
                crate::uia::sidebar_move_focus(-1)?;
            }
            PresetAction::SidebarNext => {
                crate::uia::sidebar_move_focus(1)?;
            }
            PresetAction::SidebarOpenSelected => {
                if crate::uia::sidebar_open_focused().is_err() {
                    send_chord(&[], KeyCode::Enter);
                }
            }
        }
        Ok(())
    }
}

impl InputInjector for SendInputInjector {
    fn execute(&self, action: &Action) -> Result<()> {
        #[cfg(windows)]
        {
            match action {
                Action::None => {}
                Action::Preset(preset) => win_impl::execute_preset(*preset)?,
                Action::Shortcut { modifiers, key } => win_impl::send_chord(modifiers, *key),
                Action::TypeText(text) => win_impl::send_unicode_text(text),
            }
        }
        #[cfg(target_os = "macos")]
        {
            crate::macos::execute_action(action)?;
        }
        #[cfg(all(not(windows), not(target_os = "macos")))]
        {
            let _ = action;
        }
        Ok(())
    }

    fn scroll_vertical(&self, delta_notches: i32) -> Result<()> {
        #[cfg(windows)]
        {
            win_impl::send_wheel(delta_notches);
        }
        #[cfg(target_os = "macos")]
        {
            crate::macos::send_wheel(delta_notches);
        }
        #[cfg(all(not(windows), not(target_os = "macos")))]
        {
            let _ = delta_notches;
        }
        Ok(())
    }

    fn scroll_main_chat(&self, delta_notches: i32) -> Result<()> {
        #[cfg(windows)]
        {
            win_impl::send_wheel_main_chat(delta_notches);
        }
        #[cfg(target_os = "macos")]
        {
            crate::macos::send_wheel_main_chat(delta_notches);
        }
        #[cfg(all(not(windows), not(target_os = "macos")))]
        {
            let _ = delta_notches;
        }
        Ok(())
    }
}
