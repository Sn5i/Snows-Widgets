//! Small Win32 helpers (only compiled on Windows).

use windows_sys::Win32::Foundation::{CloseHandle, RECT};
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_LWIN, VK_MENU, VK_RWIN, VK_TAB,
};
use windows_sys::Win32::UI::Shell::SHQueryUserNotificationState;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowRect,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetWindowPos, ShowWindowAsync,
    GW_HWNDPREV, HWND_NOTOPMOST, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE,
};

/// Re-assert "topmost" so a docked widget stays above the taskbar even after the
/// taskbar itself was clicked (both are topmost; the last one activated wins).
pub fn raise_topmost(hwnd: isize) {
    unsafe {
        SetWindowPos(
            hwnd as _,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// Only inspect shell navigation keys; no keyboard hook or key logging.
pub fn shell_navigation_pressed() -> bool {
    unsafe {
        let down = |key: u16| GetAsyncKeyState(key as i32) < 0;
        down(VK_LWIN) || down(VK_RWIN) || (down(VK_MENU) && down(VK_TAB))
    }
}

/// Reclaim the taskbar layer if Explorer or Start has moved above a tile.
/// A topmost tile can still be behind another topmost window.
pub fn restore_docked_tile(hwnd: isize) {
    unsafe {
        let h = hwnd as _;
        let class: Vec<u16> = "Shell_TrayWnd".encode_utf16().chain(Some(0)).collect();
        let tray = FindWindowW(class.as_ptr(), std::ptr::null());
        let mut above = GetWindow(h, GW_HWNDPREV);
        let mut tray_above = false;
        for _ in 0..4096 {
            if above.is_null() {
                break;
            }
            if above == tray {
                tray_above = true;
                break;
            }
            above = GetWindow(above, GW_HWNDPREV);
        }
        if IsIconic(h) != 0 {
            ShowWindowAsync(h, SW_SHOWNOACTIVATE);
        }
        let flags =
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
        if tray_above {
            SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, flags);
        }
        if tray_above || IsWindowVisible(h) == 0 {
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, flags | SWP_SHOWWINDOW);
        }
    }
}

/// Set visibility without stealing keyboard focus from Start or a game.
pub fn tile_visible(hwnd: isize) -> bool {
    unsafe { IsWindowVisible(hwnd as _) != 0 }
}

pub fn set_tile_visible(hwnd: isize, visible: bool) {
    unsafe {
        let h = hwnd as _;
        ShowWindowAsync(h, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}

/// Hide only when a fullscreen foreground app actually covers the primary taskbar.
/// Shell notification state alone can remain BUSY while Start is open.
pub fn fullscreen_app_active() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, &mut pid);
        if pid == std::process::id() {
            return false;
        }
        let mut class = [0u16; 256];
        let n = GetClassNameW(fg, class.as_mut_ptr(), class.len() as i32);
        let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
        if matches!(
            class.as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Progman"
                | "WorkerW"
                | "XamlExplorerHostIslandWindow"
                | "MultitaskingViewFrame"
                | "TaskSwitcherWnd"
        ) {
            return false;
        }
        let tray_class: Vec<u16> = "Shell_TrayWnd".encode_utf16().chain(Some(0)).collect();
        let tray = FindWindowW(tray_class.as_ptr(), std::ptr::null());
        if tray.is_null() {
            return false;
        }
        // A visible shell taskbar above the foreground window is not covered by it.
        if IsWindowVisible(tray) != 0 {
            let mut above = GetWindow(fg, GW_HWNDPREV);
            for _ in 0..4096 {
                if above.is_null() {
                    break;
                }
                if above == tray {
                    return false;
                }
                above = GetWindow(above, GW_HWNDPREV);
            }
        }
        let mut a: RECT = std::mem::zeroed();
        let mut b: RECT = std::mem::zeroed();
        if GetWindowRect(fg, &mut a) == 0 || GetWindowRect(tray, &mut b) == 0 {
            return false;
        }
        if b.right <= b.left || b.bottom <= b.top {
            return false;
        }
        // A normal maximized window does not cover the center of the taskbar.
        let x = b.left + (b.right - b.left) / 2;
        let y = b.top + (b.bottom - b.top) / 2;
        if x < a.left || x >= a.right || y < a.top || y >= a.bottom {
            return false;
        }
        let mut state: i32 = 0;
        if SHQueryUserNotificationState(&mut state) != 0 || (state != 2 && state != 3) {
            return false;
        }
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if !proc.is_null() {
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut len);
            CloseHandle(proc);
            if ok != 0 {
                let path = String::from_utf16_lossy(&buf[..len as usize]).to_ascii_lowercase();
                let exe = path.rsplit('\\').next().unwrap_or("");
                if matches!(
                    exe,
                    "explorer.exe"
                        | "startmenuexperiencehost.exe"
                        | "searchhost.exe"
                        | "searchapp.exe"
                        | "shellexperiencehost.exe"
                        | "shellhost.exe"
                        | "textinputhost.exe"
                ) {
                    return false;
                }
            }
        }
        true
    }
}

/// Diagnostic snapshot: no window titles, paths, or keyboard contents.
pub fn trace_window(hwnd: isize) -> String {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetAncestor, GetWindowLongW, WindowFromPoint, GA_ROOT, GWL_EXSTYLE, WS_EX_TOPMOST,
    };
    unsafe {
        let h = hwnd as _;
        let mut r: RECT = std::mem::zeroed();
        let ok = GetWindowRect(h, &mut r) != 0;
        let hit = if ok {
            GetAncestor(
                WindowFromPoint(POINT {
                    x: r.left + (r.right - r.left) / 2,
                    y: r.top + (r.bottom - r.top) / 2,
                }),
                GA_ROOT,
            )
        } else {
            std::ptr::null_mut()
        };
        format!("hwnd={hwnd:x} visible={} minimized={} topmost={} rect_ok={ok} rect={},{},{},{} hit={:x} hit_class={}", IsWindowVisible(h)!=0, IsIconic(h)!=0, (GetWindowLongW(h,GWL_EXSTYLE) as u32 & WS_EX_TOPMOST)!=0, r.left,r.top,r.right,r.bottom,hit as usize, trace_class(hit as isize))
    }
}
fn trace_class(hwnd: isize) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd as _, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}
pub fn trace_shell() -> String {
    unsafe {
        let fg = GetForegroundWindow();
        let class: Vec<u16> = "Shell_TrayWnd".encode_utf16().chain(Some(0)).collect();
        let tray = FindWindowW(class.as_ptr(), std::ptr::null());
        format!(
            "foreground={:x} class={} tray=[{}]",
            fg as usize,
            trace_class(fg as isize),
            trace_window(tray as isize)
        )
    }
}
