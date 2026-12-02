//! Tell every window when the Windows appearance changes (light/dark mode, accent color,
//! transparency), instead of each window asking on a timer.
//!
//! One thread waits on the two registry keys Windows writes when you change these settings
//! (`Themes\Personalize` and `DWM`) and emits:
//! * `snow-windows-palette`: the taskbar colours (used by the docked bar's "Match Windows" look),
//! * `snow-windows-appearance`: the app light/dark mode, accent and transparency (themes).

use tauri::{AppHandle, Emitter};

#[cfg(windows)]
pub fn start(app: AppHandle) {
    use std::ptr::null;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_FAILED};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegNotifyChangeKeyValue, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_NOTIFY,
        REG_NOTIFY_CHANGE_LAST_SET,
    };
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForMultipleObjects, INFINITE};

    const KEYS: [&str; 2] = [
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        r"Software\Microsoft\Windows\DWM",
    ];

    std::thread::spawn(move || unsafe {
        let mut keys: Vec<HKEY> = Vec::new();
        let mut events: Vec<HANDLE> = Vec::new();
        for path in KEYS {
            let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
            let mut key: HKEY = std::ptr::null_mut();
            if RegOpenKeyExW(HKEY_CURRENT_USER, wide.as_ptr(), 0, KEY_NOTIFY, &mut key) != 0 {
                continue;
            }
            let event = CreateEventW(null(), 0, 0, null());
            if event.is_null() {
                RegCloseKey(key);
                continue;
            }
            keys.push(key);
            events.push(event);
        }
        if keys.is_empty() {
            return;
        }
        let arm = |i: usize| {
            RegNotifyChangeKeyValue(keys[i], 0, REG_NOTIFY_CHANGE_LAST_SET, events[i], 1);
        };
        for i in 0..keys.len() {
            arm(i);
        }
        loop {
            let r = WaitForMultipleObjects(events.len() as u32, events.as_ptr(), 0, INFINITE);
            if r == WAIT_FAILED || crate::app::EXITING.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            let i = r as usize;
            if i < keys.len() {
                arm(i);
            }
            // Windows writes several values in a row; let them settle, then report once.
            std::thread::sleep(Duration::from_millis(200));
            let _ = app.emit(
                "snow-windows-palette",
                crate::appbar::windows_taskbar_theme(),
            );
            let _ = app.emit(
                "snow-windows-appearance",
                crate::appearance::windows_appearance(),
            );
        }
        for (k, e) in keys.into_iter().zip(events) {
            RegCloseKey(k);
            CloseHandle(e);
        }
    });
}

#[cfg(not(windows))]
pub fn start(_app: AppHandle) {}
