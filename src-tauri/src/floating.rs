//! Non-reserving floating widget bar; independent of the shell AppBar and Start companion HWNDs.
use std::cell::Cell;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
const ID: usize = 0x534e464c;
#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(
        h: HWND,
        cb: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT>,
        id: usize,
        data: usize,
    ) -> i32;
    fn RemoveWindowSubclass(
        h: HWND,
        cb: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT>,
        id: usize,
    ) -> i32;
    fn DefSubclassProc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT;
}
thread_local! {static LAST:Cell<u8>=const{Cell::new(255)};}
unsafe extern "system" fn proc(
    h: HWND,
    m: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if m == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE as LRESULT;
    }
    if m == WM_NCDESTROY {
        RemoveWindowSubclass(h, Some(proc), ID);
    }
    DefSubclassProc(h, m, w, l)
}
pub fn install(h: HWND) {
    unsafe {
        // Windows 11: round the bar's corners like other windows (ignored on Windows 10).
        use windows_sys::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
        };
        let round = DWMWCP_ROUND;
        DwmSetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &round as *const _ as *const core::ffi::c_void,
            std::mem::size_of_val(&round) as u32,
        );
        let ex = GetWindowLongW(h, GWL_EXSTYLE);
        SetWindowLongW(
            h,
            GWL_EXSTYLE,
            ex | WS_EX_NOACTIVATE as i32 | WS_EX_TOOLWINDOW as i32,
        );
        SetWindowSubclass(h, Some(proc), ID, 0);
    }
}
pub fn place(h: HWND, r: [i32; 4], layer: &str) -> bool {
    unsafe {
        let level = match layer {
            "top" => 1,
            "bottom" => 2,
            _ => 0,
        };
        let visible = IsWindowVisible(h) != 0;
        let mut now: RECT = std::mem::zeroed();
        let valid = GetWindowRect(h, &mut now) != 0;
        let moved = !valid
            || [
                now.left,
                now.top,
                now.right - now.left,
                now.bottom - now.top,
            ] != r;
        let old = LAST.with(|v| v.get());
        if !visible || moved || old != level {
            let after = match level {
                1 => HWND_TOPMOST,
                2 => HWND_BOTTOM,
                _ => HWND_NOTOPMOST,
            };
            let flags =
                SWP_NOACTIVATE | SWP_SHOWWINDOW | if !moved { SWP_NOMOVE | SWP_NOSIZE } else { 0 };
            if SetWindowPos(h, after, r[0], r[1], r[2], r[3], flags) != 0 {
                LAST.with(|v| v.set(level));
                return true;
            }
        }
        false
    }
}
pub fn hide(h: HWND) -> bool {
    unsafe {
        if IsWindowVisible(h) == 0 {
            return false;
        }
        ShowWindow(h, SW_HIDE);
        true
    }
}
// Use the actual painted window bounds; maximized borderless games can report IsZoomed.
// Inspect Z order on the selected monitor, not just the foreground monitor.
pub fn fullscreen(screen: [i32; 4]) -> bool {
    unsafe {
        use windows_sys::Win32::Graphics::Dwm::{
            DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
        };
        let [x, y, w, h] = screen;
        let cx = x + w / 2;
        let cy = y + h / 2;
        let mut candidate = GetTopWindow(std::ptr::null_mut());
        // Walk top-level Z order. A normal window covering the center means the game is not
        // the visible foreground surface on that display. Skip Snow and transient shell UI.
        for _ in 0..2048 {
            if candidate.is_null() {
                break;
            }
            let current = candidate;
            candidate = GetWindow(current, GW_HWNDNEXT);
            if IsWindowVisible(current) == 0 || IsIconic(current) != 0 {
                continue;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(current, &mut pid);
            if pid == std::process::id() {
                continue;
            }
            let ex = GetWindowLongW(current, GWL_EXSTYLE) as u32;
            if ex & WS_EX_TOOLWINDOW != 0 || ex & WS_EX_TRANSPARENT != 0 {
                continue;
            }
            let mut cls = [0u16; 256];
            let n = GetClassNameW(current, cls.as_mut_ptr(), 256);
            let c = String::from_utf16_lossy(&cls[..n.max(0) as usize]);
            if matches!(
                c.as_str(),
                "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "Progman"
                    | "WorkerW"
                    | "Windows.UI.Core.CoreWindow"
                    | "XamlExplorerHostIslandWindow"
                    | "MultitaskingViewFrame"
                    | "TaskSwitcherWnd"
            ) {
                continue;
            }
            let mut cloak: u32 = 0;
            if DwmGetWindowAttribute(
                current,
                DWMWA_CLOAKED as u32,
                (&mut cloak as *mut u32).cast(),
                4,
            ) >= 0
                && cloak != 0
            {
                continue;
            }
            let mut r: RECT = std::mem::zeroed();
            if DwmGetWindowAttribute(
                current,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&mut r as *mut RECT).cast(),
                std::mem::size_of::<RECT>() as u32,
            ) < 0
                && GetWindowRect(current, &mut r) == 0
            {
                continue;
            }
            if !(r.left <= cx && r.right > cx && r.top <= cy && r.bottom > cy) {
                continue;
            }
            let covers =
                r.left <= x + 2 && r.top <= y + 2 && r.right >= x + w - 2 && r.bottom >= y + h - 2;
            let style = GetWindowLongW(current, GWL_STYLE) as u32;
            return covers && !(IsZoomed(current) != 0 && style & WS_CAPTION == WS_CAPTION);
        }
        false
    }
}
