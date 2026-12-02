//! Small Win32 helpers (only compiled on Windows).

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetClassNameW, GetForegroundWindow, GetWindowRect, IsIconic, IsWindowVisible,
    SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, GWLP_HWNDPARENT,
};

/// v0.9: in taskbar mode the popup is owned by the taskbar (so an auto-hide taskbar stays up
/// while it is open); in the other modes it has no owner.
pub fn own_by_taskbar(hwnd: isize, on: bool) {
    unsafe {
        let tray = if on {
            FindWindowW(windows_sys::core::w!("Shell_TrayWnd"), std::ptr::null()) as isize
        } else {
            0
        };
        if GetWindowLongPtrW(hwnd as _, GWLP_HWNDPARENT) != tray {
            SetWindowLongPtrW(hwnd as _, GWLP_HWNDPARENT, tray);
        }
    }
}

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
