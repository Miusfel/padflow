//! Native Win32 click-through, non-activating blue highlight frame overlay.
//! Renders a crisp blue border around the currently pre-selected sidebar conversation
//! without injecting any code into target apps, without moving the mouse, and without stealing focus.

#[derive(Debug, Clone, Copy)]
pub struct HighlightRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[cfg(windows)]
mod win_overlay {
    use super::HighlightRect;
    use std::sync::{Mutex, OnceLock};
    use std::thread;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, EndPaint, FillRect, GetStockObject,
        InvalidateRect, NULL_BRUSH, PAINTSTRUCT, PS_SOLID, RoundRect, SelectObject,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect,
        GetMessageW, HWND_TOPMOST, LWA_COLORKEY, MSG, PostMessageW, RegisterClassW, SW_HIDE,
        SWP_NOACTIVATE, SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetWindowPos, ShowWindow,
        TranslateMessage, WM_APP, WM_ERASEBKGND, WM_PAINT, WNDCLASSW, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };
    use windows::core::PCWSTR;

    const WM_UPDATE_OVERLAY: u32 = WM_APP + 101;
    const TRANSPARENT_KEY: u32 = 0x00FF00FF; // Magenta color-key -> 100% transparent
    const BORDER_BLUE: u32 = 0x00FF903B; // RGB(59, 144, 255) in BGR COLORREF

    static TARGET_RECT: Mutex<Option<HighlightRect>> = Mutex::new(None);
    static OVERLAY_HWND: OnceLock<isize> = OnceLock::new();

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe {
            match msg {
                WM_ERASEBKGND => LRESULT(1),
                WM_UPDATE_OVERLAY => {
                    let rect_opt = TARGET_RECT.lock().ok().and_then(|g| *g);
                    if let Some(r) = rect_opt {
                        let w = (r.right - r.left).max(12);
                        let h = (r.bottom - r.top).max(12);
                        let _ = SetWindowPos(
                            hwnd,
                            Some(HWND_TOPMOST),
                            r.left,
                            r.top,
                            w,
                            h,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                        let _ = InvalidateRect(Some(hwnd), None, true);
                    } else {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    }
                    LRESULT(0)
                }
                WM_PAINT => {
                    let mut ps = PAINTSTRUCT::default();
                    let hdc = BeginPaint(hwnd, &mut ps);
                    let mut rc = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rc);

                    let key_brush = CreateSolidBrush(COLORREF(TRANSPARENT_KEY));
                    FillRect(hdc, &rc, key_brush);
                    let _ = DeleteObject(key_brush.into());

                    let pen = CreatePen(PS_SOLID, 3, COLORREF(BORDER_BLUE));
                    let old_pen = SelectObject(hdc, pen.into());
                    let old_brush = SelectObject(hdc, GetStockObject(NULL_BRUSH));

                    let _ = RoundRect(hdc, 2, 2, rc.right - 2, rc.bottom - 2, 12, 12);

                    SelectObject(hdc, old_brush);
                    SelectObject(hdc, old_pen);
                    let _ = DeleteObject(pen.into());

                    let _ = EndPaint(hwnd, &ps);
                    LRESULT(0)
                }
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
    }

    fn ensure_overlay_window() -> Option<HWND> {
        if let Some(&raw) = OVERLAY_HWND.get() {
            return if raw != 0 {
                Some(HWND(raw as *mut _))
            } else {
                None
            };
        }

        let (tx, rx) = std::sync::mpsc::channel::<isize>();
        thread::spawn(move || unsafe {
            let hinstance = GetModuleHandleW(None).unwrap_or_default();
            let class_name: Vec<u16> = "PadFlowHighlightOverlay\0".encode_utf16().collect();
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&wc);

            let ex_style = WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOPMOST
                | WS_EX_NOACTIVATE
                | WS_EX_TOOLWINDOW;

            let hwnd = match CreateWindowExW(
                ex_style,
                PCWSTR(class_name.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                100,
                40,
                None,
                None,
                Some(hinstance.into()),
                None,
            ) {
                Ok(h) => h,
                Err(_) => {
                    let _ = tx.send(0);
                    return;
                }
            };

            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(TRANSPARENT_KEY), 0, LWA_COLORKEY);
            let _ = tx.send(hwnd.0 as isize);

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });

        let raw = rx.recv().unwrap_or(0);
        let _ = OVERLAY_HWND.set(raw);
        if raw != 0 {
            Some(HWND(raw as *mut _))
        } else {
            None
        }
    }

    pub fn show(rect: HighlightRect) {
        if let Ok(mut g) = TARGET_RECT.lock() {
            *g = Some(rect);
        }
        if let Some(hwnd) = ensure_overlay_window() {
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_UPDATE_OVERLAY, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn hide() {
        if let Ok(mut g) = TARGET_RECT.lock() {
            if g.is_none() {
                return;
            }
            *g = None;
        }
        if let Some(&raw) = OVERLAY_HWND.get()
            && raw != 0
        {
            unsafe {
                let hwnd = HWND(raw as *mut _);
                let _ = PostMessageW(Some(hwnd), WM_UPDATE_OVERLAY, WPARAM(0), LPARAM(0));
            }
        }
    }
}

pub fn show_highlight(rect: HighlightRect) {
    #[cfg(windows)]
    win_overlay::show(rect);
    #[cfg(not(windows))]
    let _ = rect;
}

pub fn hide_highlight() {
    #[cfg(windows)]
    win_overlay::hide();
}
