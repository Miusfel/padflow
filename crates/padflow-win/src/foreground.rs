#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForegroundWindowInfo {
    pub process_name: String,
    pub window_title: String,
}

#[cfg(windows)]
pub fn get_foreground_window_info() -> ForegroundWindowInfo {
    use std::path::Path;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    };
    use windows::core::PWSTR;

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return ForegroundWindowInfo::default();
        }

        let mut title_buf = [0u16; 512];
        let title_len = GetWindowTextW(hwnd, &mut title_buf);
        let window_title = if title_len > 0 {
            String::from_utf16_lossy(&title_buf[..title_len as usize])
        } else {
            String::new()
        };

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));

        let mut process_name = String::new();
        if pid != 0
            && let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
        {
            let mut path_buf = [0u16; 1024];
            let mut size = path_buf.len() as u32;
            if QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(path_buf.as_mut_ptr()),
                &mut size,
            )
            .is_ok()
                && size > 0
            {
                let full_path = String::from_utf16_lossy(&path_buf[..size as usize]);
                if let Some(name) = Path::new(&full_path).file_name().and_then(|s| s.to_str()) {
                    process_name = name.to_string();
                }
            }
            let _ = CloseHandle(handle);
        }

        ForegroundWindowInfo {
            process_name,
            window_title,
        }
    }
}

#[cfg(target_os = "macos")]
pub fn get_foreground_window_info() -> ForegroundWindowInfo {
    crate::macos::get_foreground_window_info()
}

#[cfg(all(not(windows), not(target_os = "macos")))]
pub fn get_foreground_window_info() -> ForegroundWindowInfo {
    ForegroundWindowInfo::default()
}
