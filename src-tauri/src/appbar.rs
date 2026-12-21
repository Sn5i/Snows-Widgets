//! AppBar registration on the actual shared WebView HWND. All calls run on its UI thread.
use std::{
    cell::RefCell,
    mem::size_of,
    ptr::null,
    sync::atomic::{AtomicIsize, AtomicU32, Ordering},
};
use std::{
    fs::{self, OpenOptions},
    io::{Seek, SeekFrom, Write},
    path::Path,
    sync::Mutex,
};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::UI::Shell::{
    SHAppBarMessage, ABE_BOTTOM, ABM_ACTIVATE, ABM_GETSTATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETSTATE,
    ABM_SETPOS, ABM_WINDOWPOSCHANGED, ABN_FULLSCREENAPP, ABN_POSCHANGED, ABN_WINDOWARRANGE,
    ABS_AUTOHIDE, APPBARDATA,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
const ID: usize = 0x534e4f57;
/// Fast timer used only while the taskbar auto-hides and the cursor (or a popup) holds the bar up.
const HOLD_ID: usize = 0x534e4f58;
/// Taskbar auto-hide: the bar, the taskbar it slides with, and our refresh message (for the hook).
static BAR_HWND: AtomicIsize = AtomicIsize::new(0);
/// The bar window (0 before it exists).
pub fn bar_hwnd() -> isize {
    BAR_HWND.load(Ordering::Relaxed)
}
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static REFRESH_MSG: AtomicU32 = AtomicU32::new(0);
static CALLBACK_MSG: AtomicU32 = AtomicU32::new(0);
static RESTART_MSG: AtomicU32 = AtomicU32::new(0);
/// Glass bar: we hid the Windows taskbar and must show it again (mode change, exit, crash).
static HID_TRAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static STARTUP_CHECKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Bring the Windows taskbar back if the Glass bar hid it. Safe from any thread, any time.
pub fn restore_taskbar() {
    if HID_TRAY.swap(false, Ordering::SeqCst) {
        unsafe {
            let tray = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null());
            if !tray.is_null() {
                ShowWindow(tray, SW_SHOWNA);
                tray_clear(tray, false);
            }
        }
    }
}
const LOG_LIMIT: u64 = 1024 * 1024;
const LOG_HEADER: &[u8] = b"Snow's Widgets AppBar log\n";
const LOG_RESTART: &[u8] = b"Snow's Widgets AppBar log (session log size limit reached)\n";
static LOG_WRITE: Mutex<()> = Mutex::new(());
static LOG_PATH: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);

/// Add a line to appbar.log from other modules.
pub fn log(message: &str) {
    let path = LOG_PATH.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(p) = path {
        let _ = append_log(&p, message);
    }
}
/// The Glass dock's pills, in window pixels (the frontend measures them).
static GLASS_REGION: Mutex<Vec<[i32; 4]>> = Mutex::new(Vec::new());

/// The frontend measured the dock's pills (physical pixels inside the bar window).
pub fn set_glass_region(rects: Vec<[i32; 4]>) {
    *GLASS_REGION.lock().unwrap_or_else(|e| e.into_inner()) = rects;
    let bar = BAR_HWND.load(Ordering::Relaxed) as HWND;
    if !bar.is_null() {
        unsafe { PostMessageW(bar, REFRESH_MSG.load(Ordering::Relaxed), 0, 0) };
    }
}

fn append_log(path: &Path, message: &str) -> std::io::Result<()> {
    let entry_size = message.len() as u64 + 1;
    if entry_size > LOG_LIMIT {
        return Ok(());
    }

    let Ok(_guard) = LOG_WRITE.lock() else {
        return Ok(());
    };
    let mut log = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)?;

    if log.metadata()?.len() > LOG_LIMIT - entry_size {
        log.set_len(0)?;
        if entry_size <= LOG_LIMIT - LOG_RESTART.len() as u64 {
            log.write_all(LOG_RESTART)?;
        }
    } else {
        log.seek(SeekFrom::End(0))?;
    }

    writeln!(log, "{message}")
}
// RegisterWindowMessage gives us unique message numbers, avoiding conflicts with Tao/WebView2.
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
#[link(name = "user32")]
extern "system" {
    fn GetDpiForWindow(h: HWND) -> u32;
    // The WinEvent callback is delivered on the installing thread (WINEVENT_OUTOFCONTEXT).
    fn SetWinEventHook(
        event_min: u32,
        event_max: u32,
        module: *mut core::ffi::c_void,
        callback: Option<
            unsafe extern "system" fn(*mut core::ffi::c_void, u32, HWND, i32, i32, u32, u32),
        >,
        process_id: u32,
        thread_id: u32,
        flags: u32,
    ) -> *mut core::ffi::c_void;
    fn UnhookWinEvent(hook: *mut core::ffi::c_void) -> i32;
}

/// The taskbar moved (its auto-hide slide): move the bar with it right away.
unsafe extern "system" fn on_tray_moved(
    _: *mut core::ffi::c_void,
    _: u32,
    hwnd: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if object == OBJID_WINDOW && hwnd as isize == TRAY_HWND.load(Ordering::Relaxed) {
        let bar = BAR_HWND.load(Ordering::Relaxed) as HWND;
        if !bar.is_null() {
            PostMessageW(bar, REFRESH_MSG.load(Ordering::Relaxed), 0, 0);
        }
    }
}
struct Bar {
    h: HWND,
    callback: u32,
    restart: u32,
    refresh: u32,
    registered: bool,
    enabled: bool,
    height: i32,
    hide: bool,
    full: bool,
    arrange: bool,
    rect: Option<[i32; 4]>,
    tray: HWND,
    applied_layer: Option<bool>,
    /// Windows "Automatically hide the taskbar" is on: the bar keeps its space but slides down
    /// and up together with the taskbar.
    autohide: bool,
    /// Hook on the taskbar's movement (installed per taskbar window).
    tray_hook: *mut core::ffi::c_void,
    /// The fast hold timer is running.
    holding: bool,
    /// v1.0 Glass bar: hide the Windows taskbar and sit exactly where it was.
    glass: bool,
    /// Auto-hide: the edge catcher window (see `catcher`).
    catcher: HWND,
    /// The window region now applied: the dock's pills, or None for the whole strip.
    applied_rgn: Option<Vec<[i32; 4]>>,
    /// Auto-hide: keep the dock up until then (a short grace after the mouse leaves).
    keep_until: Option<std::time::Instant>,
    log: std::path::PathBuf,
    last_trace: String,
    app: AppHandle,
}
thread_local! { static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) }; }
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
impl Bar {
    fn note(&self, s: &str) {
        let _ = append_log(&self.log, s);
    }
    unsafe fn data(&self) -> APPBARDATA {
        let mut a: APPBARDATA = std::mem::zeroed();
        a.cbSize = size_of::<APPBARDATA>() as u32;
        a.hWnd = self.h;
        a
    }
    unsafe fn remove(&mut self) {
        if self.registered {
            let mut a = self.data();
            let result = SHAppBarMessage(ABM_REMOVE, &mut a);
            self.note(&format!("ABM_REMOVE result={result}"));
        }
        self.registered = false;
        self.rect = None;
        self.applied_layer = None;
    }
    unsafe fn sync(&mut self) {
        if !self.enabled || !self.glass {
            if !self.catcher.is_null() && IsWindowVisible(self.catcher) != 0 {
                ShowWindow(self.catcher, SW_HIDE);
            }
            if self.applied_rgn.is_some() {
                windows_sys::Win32::Graphics::Gdi::SetWindowRgn(self.h, std::ptr::null_mut(), 1);
                self.applied_rgn = None;
            }
            crate::glass::AUTOHIDE.store(false, Ordering::Relaxed);
            crate::glass::BEHIND_VISIBLE.store(false, Ordering::Relaxed);
            if crate::glass::GLASS_ON.swap(false, Ordering::Relaxed) {
                crate::glass::reset_quick();
            }
            restore_taskbar();
            // A force-closed Glass bar (Task Manager, power cut) couldn't show the taskbar again:
            // the first time we run outside Glass mode, bring it back if it's still hidden.
            if !STARTUP_CHECKED.swap(true, Ordering::SeqCst) {
                let tray = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null());
                if !tray.is_null() && IsWindowVisible(tray) == 0 {
                    ShowWindow(tray, SW_SHOWNA);
                    self.note("STARTUP taskbar was hidden, shown again");
                }
                if !tray.is_null() && tray_clear(tray, false) {
                    self.note("STARTUP taskbar was see-through, made solid again");
                }
            }
        }
        if !self.enabled {
            if self.registered {
                self.remove();
            }
            if IsWindowVisible(self.h) != 0 {
                ShowWindow(self.h, SW_HIDE);
            }
            return;
        }
        let tray = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null());
        if tray != self.tray {
            self.remove();
            self.tray = tray;
            self.full = false;
            self.arrange = false;
            self.watch_tray(tray);
        }
        if tray.is_null() {
            ShowWindow(self.h, SW_HIDE);
            return;
        }
        if self.glass {
            crate::glass::GLASS_ON.store(true, Ordering::Relaxed);
            crate::glass::watch_overflow();
            crate::appbar::log("GLASS apps watcher requested");
        crate::glass_apps::watch(self.app.clone());
            self.sync_glass(tray);
            return;
        }
        // The Snow bar isn't owned by the taskbar (only the Glass bar is).
        crate::win::own_by_taskbar(self.h as isize, false);
        if !self.registered {
            let mut a = self.data();
            a.uCallbackMessage = self.callback;
            self.registered = SHAppBarMessage(ABM_NEW, &mut a) != 0;
            self.note(if self.registered {
                "ABM_NEW OK"
            } else {
                "ABM_NEW FAILED"
            });
            if !self.registered {
                ShowWindow(self.h, SW_HIDE);
                return;
            }
        }
        let dpi = GetDpiForWindow(tray).max(96);
        let height = (self.height * dpi as i32 + 48) / 96;
        let mut a = self.data();
        a.uEdge = ABE_BOTTOM;
        a.rc = RECT {
            left: 0,
            top: GetSystemMetrics(SM_CYSCREEN) - height,
            right: GetSystemMetrics(SM_CXSCREEN),
            bottom: GetSystemMetrics(SM_CYSCREEN),
        };
        SHAppBarMessage(ABM_QUERYPOS, &mut a);
        // Windows "Automatically hide the taskbar": the taskbar reserves no space, so Windows
        // would put the bar at the screen edge, where the taskbar slides in over it. Keep it in
        // its usual spot instead (just above where the taskbar sits) and keep its space, so Start
        // and every taskbar pop-up open above the bar exactly like with the normal taskbar.
        let mut st = self.data();
        let autohide = SHAppBarMessage(ABM_GETSTATE, &mut st) as u32 & ABS_AUTOHIDE != 0;
        if autohide != self.autohide {
            self.autohide = autohide;
            self.applied_layer = None;
            self.note(&format!("TASKBAR autohide={autohide}"));
        }
        if autohide {
            let mut t: RECT = std::mem::zeroed();
            if GetWindowRect(tray, &mut t) != 0 {
                a.rc.bottom = GetSystemMetrics(SM_CYSCREEN) - (t.bottom - t.top).max(0);
            }
        }
        a.rc.top = a.rc.bottom - height;
        let proposed = [a.rc.left, a.rc.top, a.rc.right, a.rc.bottom];
        if self.rect != Some(proposed) {
            if SHAppBarMessage(ABM_SETPOS, &mut a) == 0 {
                self.note("ABM_SETPOS FAILED");
                self.remove();
                ShowWindow(self.h, SW_HIDE);
                return;
            }
            let r = [a.rc.left, a.rc.top, a.rc.right, a.rc.bottom];
            self.rect = Some(r);
            self.note(&format!("ABM_SETPOS {:?}", r));
        }
        let low = self.full && self.hide;
        if self.autohide {
            if let Some(r) = self.rect {
                self.slide_with_taskbar(r, low);
            }
            return;
        }
        self.hold(false);
        if let Some(r) = self.rect {
            let mut actual: RECT = std::mem::zeroed();
            let valid = GetWindowRect(self.h, &mut actual) != 0;
            let moved = !valid || [actual.left, actual.top, actual.right, actual.bottom] != r;
            if moved || self.applied_layer != Some(low) {
                let flags = SWP_NOACTIVATE | if moved { 0 } else { SWP_NOMOVE | SWP_NOSIZE };
                if SetWindowPos(
                    self.h,
                    if low { HWND_BOTTOM } else { HWND_TOPMOST },
                    r[0],
                    r[1],
                    r[2] - r[0],
                    r[3] - r[1],
                    flags,
                ) != 0
                {
                    self.applied_layer = Some(low);
                    if moved {
                        let mut a = self.data();
                        SHAppBarMessage(ABM_WINDOWPOSCHANGED, &mut a);
                    }
                } else {
                    self.note("SetWindowPos failed; retry on next timer");
                    self.applied_layer = None;
                }
            }
        }
        if self.arrange {
            if IsWindowVisible(self.h) != 0 {
                ShowWindow(self.h, SW_HIDE);
            }
        } else if IsWindowVisible(self.h) == 0 {
            ShowWindow(self.h, SW_SHOWNOACTIVATE);
        }
        let trace = format!(
            "full={} hide={} {} bar=[{}]",
            self.full,
            self.hide,
            crate::win::trace_shell(),
            crate::win::trace_window(self.h as isize)
        );
        if trace != self.last_trace {
            self.note(&trace);
            self.last_trace = trace;
        }
    }
}
impl Bar {
    /// Glass bar: cover the Windows taskbar's spot. The taskbar keeps running underneath (never
    /// hidden), so its hidden icons (Win+B), quick settings and calendar still work, and Start and
    /// maximized windows behave as before. The bar is owned by the taskbar, which keeps it above
    /// it. We register as an AppBar without a position only to hear about fullscreen apps.
    ///
    /// With Windows "Automatically hide the taskbar" on, the bar hides too and comes back when
    /// the cursor touches the bottom edge; it stays while the cursor, a popup or a menu is on it.
    unsafe fn sync_glass(&mut self, tray: HWND) {
        // Earlier test builds hid the taskbar itself (and a force-closed one left it hidden);
        // this one only covers it, so make sure it is showing.
        if IsWindowVisible(tray) == 0 {
            ShowWindow(tray, SW_SHOWNA);
            self.note("GLASS taskbar was hidden, shown again");
        }
        // Make Windows' taskbar see-through (it keeps working underneath: Start, hidden icons,
        // quick settings). Windows sometimes lifts it above the dock for a few frames (closing
        // Start, the bottom edge); see-through, there is nothing grey to see.
        // (Also when an earlier copy that crashed left it see-through.)
        start_taskbar_guard();
        if tray_clear(tray, true) {
            HID_TRAY.store(true, Ordering::SeqCst);
            self.note("GLASS taskbar made see-through");
        }
        if !self.registered {
            let mut a = self.data();
            a.uCallbackMessage = self.callback;
            self.registered = SHAppBarMessage(ABM_NEW, &mut a) != 0;
            self.note(if self.registered {
                "GLASS ABM_NEW OK"
            } else {
                "GLASS ABM_NEW FAILED"
            });
        }
        let mut t: RECT = std::mem::zeroed();
        let mut mi: windows_sys::Win32::Graphics::Gdi::MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<windows_sys::Win32::Graphics::Gdi::MONITORINFO>() as u32;
        if GetWindowRect(tray, &mut t) == 0
            || t.right <= t.left
            || windows_sys::Win32::Graphics::Gdi::GetMonitorInfoW(
                windows_sys::Win32::Graphics::Gdi::MonitorFromWindow(
                    tray,
                    windows_sys::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST,
                ),
                &mut mi,
            ) == 0
        {
            ShowWindow(self.h, SW_HIDE);
            self.hold(false);
            return;
        }
        let m = mi.rcMonitor;
        // The taskbar's spot when it's up (with auto-hide it may be slid down right now).
        let th = (t.bottom - t.top).max(24);
        let want = [m.left, m.bottom - th, m.right, m.bottom];
        let mut st = self.data();
        let autohide = SHAppBarMessage(ABM_GETSTATE, &mut st) as u32 & ABS_AUTOHIDE != 0;
        if autohide != self.autohide {
            self.autohide = autohide;
            self.note(&format!("GLASS autohide={autohide}"));
        }
        crate::glass::AUTOHIDE.store(autohide, Ordering::Relaxed);
        // A fullscreen game (with "hide in fullscreen" on): step out of the way. Windows also says
        // "fullscreen" for see-through overlays (recording, game and screen-share overlays); then
        // the app in front isn't filling the screen, and hiding would only show the grey taskbar.
        // With auto-hide, Windows never raises its taskbar over a real fullscreen game; when it
        // has raised it, nothing fullscreen is in the way and the dock must cover it.
        let tray_up = autohide && t.top < m.bottom - 4;
        if self.full && self.hide && !tray_up && foreground_fills(&m) {
            if IsWindowVisible(self.h) != 0 {
                ShowWindow(self.h, SW_HIDE);
            }
            self.applied_layer = None;
            self.hold(false);
            self.catcher(m, false);
            crate::glass::BEHIND_VISIBLE.store(false, Ordering::Relaxed);
            return;
        }
        // Something minimized the dock ("show desktop", a screen tool): bring it back, quietly.
        if IsIconic(self.h) != 0 {
            ShowWindow(self.h, SW_SHOWNOACTIVATE);
            self.applied_layer = None;
            self.note("GLASS dock was minimized, restored");
        }
        let visible_now = IsWindowVisible(self.h) != 0;
        // Windows raised its own taskbar (Start, Win+B, a notification): cover all of it.
        // Windows raised its own taskbar, or is about to (we just sent Start, Win+B...).
        let real_up = t.top < m.bottom - 4 || covering();
        if autohide {
            // Catch the mouse on the bottom edge, so Windows doesn't raise its grey taskbar
            // there; we show just the dock instead.
            self.catcher(m, true);
            let mut c = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
            let got = GetCursorPos(&mut c) != 0;
            let on_x = got && c.x >= m.left && c.x < m.right;
            let at_edge = on_x && c.y >= m.bottom - 2 && c.y <= m.bottom;
            // Over the dock's pills (or near them), in screen pixels.
            let pills = GLASS_REGION.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let shown = visible_now && self.applied_rgn.as_ref().map_or(true, |r| !r.is_empty());
            let over = shown
                && got
                && if pills.is_empty() {
                    on_x && c.y >= want[1] - 6
                } else {
                    pills.iter().any(|p| {
                        c.x >= want[0] + p[0] - 12
                            && c.x < want[0] + p[2] + 12
                            && c.y >= want[1] + p[1] - 12
                            && c.y <= m.bottom
                    })
                };
            let popup_open = self
                .app
                .get_webview_window("popup")
                .map(|w| w.is_visible().unwrap_or(false))
                .unwrap_or(false);
            // A right-click menu of the bar is open (Windows menus use class #32768).
            let menu = FindWindowW(wide("#32768").as_ptr(), null());
            let menu_open = !menu.is_null() && IsWindowVisible(menu) != 0;
            // A window preview is open above an app (the mouse may be on it, away from the dock).
            let preview_open = crate::glass_preview::is_open();
            // Watch the cursor quickly while auto-hide is on.
            self.hold(true);
            let now = std::time::Instant::now();
            if at_edge || over || popup_open || menu_open || preview_open || real_up {
                self.keep_until = Some(now + std::time::Duration::from_millis(400));
            }
            if self.keep_until.map_or(true, |k| now >= k) {
                // Tucked away: the window stays on screen, already drawn, but with an empty
                // shape (nothing shows, clicks pass through). Showing it again is then just a
                // shape change, which lands before Windows' own taskbar can be seen. Hiding the
                // window instead made the dock a few frames late, so the grey taskbar flashed.
                self.tuck();
                crate::glass::BEHIND_VISIBLE.store(!real_up, Ordering::Relaxed);
            } else {
                crate::glass::BEHIND_VISIBLE.store(false, Ordering::Relaxed);
                // Only the dock: Windows' taskbar is see-through, so the rest of the strip shows
                // what's really behind it (a saved picture there could be out of date).
                self.apply_region(true);
            }
        } else {
            self.hold(false);
            self.catcher(m, false);
            crate::glass::BEHIND_VISIBLE.store(false, Ordering::Relaxed);
            self.apply_region(true);
        }
        crate::win::own_by_taskbar(self.h as isize, true);
        let mut me: RECT = std::mem::zeroed();
        let same = GetWindowRect(self.h, &mut me) != 0
            && [me.left, me.top, me.right, me.bottom] == want;
        if !same || !visible_now || self.applied_layer != Some(false) {
            SetWindowPos(
                self.h,
                HWND_TOPMOST,
                want[0],
                want[1],
                want[2] - want[0],
                want[3] - want[1],
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            self.applied_layer = Some(false);
            self.rect = Some(want);
        }
    }

    /// Auto-hide, dock tucked away: an empty window shape (see `sync_glass`).
    unsafe fn tuck(&mut self) {
        use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
        if self.applied_rgn.as_ref().is_some_and(|r| r.is_empty()) {
            return;
        }
        // Windows owns the region from here on.
        SetWindowRgn(self.h, CreateRectRgn(0, 0, 0, 0), 1);
        self.applied_rgn = Some(Vec::new());
    }

    /// Auto-hide: show only the dock's pills (the rest of the strip is cut away, clicks pass
    /// through to the window below). Otherwise the whole strip, which covers the real taskbar.
    unsafe fn apply_region(&mut self, dock_only: bool) {
        use windows_sys::Win32::Graphics::Gdi::{
            CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_OR,
        };
        let want: Option<Vec<[i32; 4]>> = if dock_only {
            let pills = GLASS_REGION.lock().unwrap_or_else(|e| e.into_inner()).clone();
            (!pills.is_empty()).then_some(pills)
        } else {
            None
        };
        if want == self.applied_rgn {
            return;
        }
        match &want {
            None => {
                SetWindowRgn(self.h, std::ptr::null_mut(), 1);
            }
            Some(pills) => {
                let rgn = CreateRectRgn(0, 0, 0, 0);
                for p in pills {
                    let r = CreateRoundRectRgn(p[0], p[1], p[2] + 1, p[3] + 1, 28, 28);
                    CombineRgn(rgn, rgn, r, RGN_OR);
                    DeleteObject(r);
                }
                // Windows owns the region from here on.
                SetWindowRgn(self.h, rgn, 1);
            }
        }
        self.applied_rgn = want;
    }

    /// A 2-pixel, almost invisible strip on the bottom edge that takes the mouse before the
    /// auto-hidden Windows taskbar can, so Windows doesn't raise it.
    unsafe fn catcher(&mut self, m: RECT, on: bool) {
        if !on {
            if !self.catcher.is_null() && IsWindowVisible(self.catcher) != 0 {
                ShowWindow(self.catcher, SW_HIDE);
            }
            return;
        }
        if self.catcher.is_null() {
            self.catcher = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TOPMOST,
                wide("Static").as_ptr(),
                wide("").as_ptr(),
                WS_POPUP | 0x100, // SS_NOTIFY: take the mouse
                0,
                0,
                1,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            if self.catcher.is_null() {
                return;
            }
            SetLayeredWindowAttributes(self.catcher, 0, 1, LWA_ALPHA);
            // Wake the dock the moment the mouse touches the edge (the timer is slower).
            SetWindowSubclass(self.catcher, Some(catcher_proc), ID, 0);
            crate::win::own_by_taskbar(self.catcher as isize, true);
            self.note("GLASS edge catcher created");
        }
        let want = [m.left, m.bottom - 2, m.right, m.bottom];
        let mut r: RECT = std::mem::zeroed();
        let same = GetWindowRect(self.catcher, &mut r) != 0
            && [r.left, r.top, r.right, r.bottom] == want;
        if !same || IsWindowVisible(self.catcher) == 0 {
            SetWindowPos(
                self.catcher,
                HWND_TOPMOST,
                want[0],
                want[1],
                want[2] - want[0],
                want[3] - want[1],
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    /// Hook the taskbar's movement so the bar slides together with it.
    unsafe fn watch_tray(&mut self, tray: HWND) {
        if !self.tray_hook.is_null() {
            UnhookWinEvent(self.tray_hook);
            self.tray_hook = std::ptr::null_mut();
        }
        TRAY_HWND.store(tray as isize, Ordering::Relaxed);
        if tray.is_null() {
            return;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(tray, &mut pid);
        if pid != 0 {
            self.tray_hook = SetWinEventHook(
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_LOCATIONCHANGE,
                std::ptr::null_mut(),
                Some(on_tray_moved),
                pid,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
        }
    }

    /// Start or stop the fast hold timer (only while the cursor or a popup holds the bar up).
    unsafe fn hold(&mut self, on: bool) {
        if on != self.holding {
            self.holding = on;
            if on {
                SetTimer(self.h, HOLD_ID, 120, None);
            } else {
                KillTimer(self.h, HOLD_ID);
            }
        }
    }

    /// Taskbar auto-hide: the bar keeps its reserved spot `r` (so Start and windows never move),
    /// but slides down and up together with the taskbar. While the cursor is on the bar (or on the
    /// taskbar's spot under it) or a popup is open, it stays up.
    unsafe fn slide_with_taskbar(&mut self, r: [i32; 4], low: bool) {
        let screen_h = GetSystemMetrics(SM_CYSCREEN);
        let mut t: RECT = std::mem::zeroed();
        let tray_ok = GetWindowRect(self.tray, &mut t) != 0;
        let tray_h = if tray_ok {
            (t.bottom - t.top).max(1)
        } else {
            1
        };
        // How far the taskbar has slid down (0 = fully up, tray_h = hidden).
        let offset = if tray_ok {
            (t.top - (screen_h - tray_h)).clamp(0, tray_h)
        } else {
            0
        };
        let height = r[3] - r[1];
        // The bar travels its own height plus the taskbar's, so it leaves the screen together
        // with the taskbar.
        let travel = height + tray_h;
        let mut slide = offset * travel / tray_h;
        let visible_now = IsWindowVisible(self.h) != 0;
        let mut cursor = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
        let over = GetCursorPos(&mut cursor) != 0
            && cursor.x >= r[0]
            && cursor.x < r[2]
            && cursor.y >= r[1]
            && cursor.y <= screen_h;
        let popup_open = self
            .app
            .get_webview_window("popup")
            .map(|w| w.is_visible().unwrap_or(false))
            .unwrap_or(false);
        let keep = visible_now && slide < travel && (over || popup_open);
        if keep {
            slide = 0;
        }
        self.hold(keep && offset > 0);
        if self.arrange || slide >= travel - 1 {
            if visible_now {
                ShowWindow(self.h, SW_HIDE);
            }
            self.applied_layer = None;
            return;
        }
        let want = [r[0], r[1] + slide, r[2], r[3] + slide];
        if !visible_now || self.applied_layer != Some(low) {
            // Appearing: set the layer once. Later moves keep the z-order, so taskbar flyouts
            // (hidden icons, calendar) stay on top of the bar.
            SetWindowPos(
                self.h,
                if low { HWND_BOTTOM } else { HWND_TOPMOST },
                want[0],
                want[1],
                want[2] - want[0],
                want[3] - want[1],
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            self.applied_layer = Some(low);
        } else {
            let mut me: RECT = std::mem::zeroed();
            if GetWindowRect(self.h, &mut me) == 0 || [me.left, me.top, me.right, me.bottom] != want
            {
                SetWindowPos(
                    self.h,
                    std::ptr::null_mut(),
                    want[0],
                    want[1],
                    want[2] - want[0],
                    want[3] - want[1],
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
        }
    }
}

unsafe extern "system" fn proc(
    h: HWND,
    m: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    // Native calls can dispatch messages reentrantly. Never borrow the state across a nested callback.
    let mut handled = false;
    BAR.with(|slot| {
        let Ok(mut s) = slot.try_borrow_mut() else {
            if m == CALLBACK_MSG.load(Ordering::Relaxed) || m == RESTART_MSG.load(Ordering::Relaxed)
            {
                PostMessageW(h, m, w, l);
                handled = true;
            }
            return;
        };
        let Some(b) = s.as_mut() else { return };
        if b.h != h {
            return;
        }
        if m == b.callback {
            handled = true;
            match w as u32 {
                ABN_POSCHANGED => {
                    PostMessageW(h, b.refresh, 0, 0);
                }
                ABN_FULLSCREENAPP => {
                    b.full = l != 0;
                    // Glass bar: a see-through overlay isn't a game (see foreground_fills).
                    let real = b.full
                        && (!b.glass || taskbar_monitor().is_some_and(|m| foreground_fills(&m)));
                    b.note(&if b.full {
                        format!("ABN_FULLSCREENAPP enter game={real} {}", foreground_info())
                    } else {
                        "ABN_FULLSCREENAPP leave".to_string()
                    });
                    // v0.9 Game mode in the Snow bar too: the bar hides, live widgets pause.
                    if b.hide && (real || !b.full) {
                        crate::app::set_game_mode(&b.app, b.full);
                    }
                    if real && b.hide {
                        let a = b.app.clone();
                        let _ = b
                            .app
                            .run_on_main_thread(move || crate::popup::hide_popup(&a));
                    }
                    PostMessageW(h, b.refresh, 0, 0);
                }
                ABN_WINDOWARRANGE => {
                    b.arrange = l != 0;
                    PostMessageW(h, b.refresh, 0, 0);
                }
                _ => {}
            }
        } else if m == b.restart {
            b.registered = false;
            b.rect = None;
            b.applied_layer = None;
            b.full = false;
            PostMessageW(h, b.refresh, 0, 0);
            handled = true;
        } else if m == b.refresh || (m == WM_TIMER && (w == ID || w == HOLD_ID)) {
            b.sync();
            handled = true;
        } else if m == WM_MOUSEACTIVATE {
            handled = true;
        } else if m == WM_NCDESTROY {
            KillTimer(h, ID);
            KillTimer(h, HOLD_ID);
            if !b.tray_hook.is_null() {
                UnhookWinEvent(b.tray_hook);
            }
            b.remove();
            RemoveWindowSubclass(h, Some(proc), ID);
            *s = None;
        } else if m == WM_ACTIVATE && b.registered {
            let mut a = b.data();
            a.lParam = if w & 0xffff != 0 { 1 } else { 0 };
            SHAppBarMessage(ABM_ACTIVATE, &mut a);
        } else if m == WM_WINDOWPOSCHANGED && b.registered {
            let mut a = b.data();
            SHAppBarMessage(ABM_WINDOWPOSCHANGED, &mut a);
        }
    });
    if handled {
        if m == WM_MOUSEACTIVATE {
            MA_NOACTIVATE as LRESULT
        } else {
            0
        }
    } else {
        DefSubclassProc(h, m, w, l)
    }
}
pub fn install(app: &AppHandle) -> Result<(), String> {
    let win = app
        .get_webview_window("appbar")
        .ok_or("missing AppBar window")?;
    let h = win.hwnd().map_err(|e| e.to_string())?.0 as HWND;
    let log = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("appbar.log");
    if let Ok(_guard) = LOG_WRITE.lock() {
        let _ = fs::write(&log, LOG_HEADER);
    }
    *LOG_PATH.lock().unwrap_or_else(|e| e.into_inner()) = Some(log.clone());
    unsafe {
        let callback = RegisterWindowMessageW(wide("SnowWidgets.AppBar.Callback.42").as_ptr());
        let restart = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        let refresh = RegisterWindowMessageW(wide("SnowWidgets.AppBar.Refresh.42").as_ptr());
        if callback == 0
            || restart == 0
            || refresh == 0
            || SetWindowSubclass(h, Some(proc), ID, 0) == 0
        {
            return Err("AppBar subclass registration failed".into());
        }
        CALLBACK_MSG.store(callback, Ordering::Relaxed);
        RESTART_MSG.store(restart, Ordering::Relaxed);
        REFRESH_MSG.store(refresh, Ordering::Relaxed);
        BAR_HWND.store(h as isize, Ordering::Relaxed);
        let ex = GetWindowLongW(h, GWL_EXSTYLE);
        SetWindowLongW(
            h,
            GWL_EXSTYLE,
            ex | WS_EX_NOACTIVATE as i32 | WS_EX_TOOLWINDOW as i32,
        );
        BAR.with(|s| {
            *s.borrow_mut() = Some(Bar {
                h,
                callback,
                restart,
                refresh,
                registered: false,
                enabled: false,
                height: 32,
                hide: true,
                full: false,
                arrange: false,
                rect: None,
                tray: std::ptr::null_mut(),
                applied_layer: None,
                autohide: false,
                tray_hook: std::ptr::null_mut(),
                holding: false,
                glass: false,
                catcher: std::ptr::null_mut(),
                applied_rgn: None,
                keep_until: None,
                log,
                last_trace: String::new(),
                app: app.clone(),
            })
        });
        if SetTimer(h, ID, 1000, None) == 0 {
            RemoveWindowSubclass(h, Some(proc), ID);
            BAR.with(|s| *s.borrow_mut() = None);
            return Err("AppBar timer failed".into());
        }
    }
    Ok(())
}
pub fn configure(enabled: bool, height: i32, hide: bool, glass: bool) {
    BAR.with(|s| {
        if let Some(b) = s.borrow_mut().as_mut() {
            if b.enabled != enabled || b.glass != glass {
                b.note(&format!("MODE applied enabled={enabled} glass={glass}"));
                b.full = false;
                b.arrange = false;
                b.last_trace.clear();
                // Snow bar <-> Glass bar: drop the old registration (the Snow bar reserves a
                // strip above the taskbar; the Glass bar reserves nothing).
                unsafe { b.remove() };
            }
            b.glass = glass;
            b.enabled = enabled;
            b.height = height.clamp(32, 48);
            b.hide = hide;
            unsafe {
                b.sync();
            }
        }
    });
}
pub fn shutdown() {
    configure(false, 32, true, false);
    restore_taskbar();
}

// The Windows shell theme differs from AppsUseLightTheme in Custom mode.
pub(crate) fn registry_dword(path: &str, name: &str) -> Option<u32> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let mut value = 0u32;
    let mut size = 4u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(path).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    };
    if status == 0 && size == 4 {
        Some(value)
    } else {
        None
    }
}
pub fn windows_taskbar_theme() -> serde_json::Value {
    let personalize = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    let light = registry_dword(personalize, "SystemUsesLightTheme").unwrap_or(0) != 0;
    let accent = if !light && registry_dword(personalize, "ColorPrevalence").unwrap_or(0) != 0 {
        // AccentColor is an ABGR DWORD. This is a tint, not Explorer's wallpaper-dependent acrylic material.
        registry_dword(r"Software\Microsoft\Windows\DWM", "AccentColor").map(|v| {
            format!(
                "#{:02x}{:02x}{:02x}",
                v & 255,
                (v >> 8) & 255,
                (v >> 16) & 255
            )
        })
    } else {
        None
    };
    serde_json::json!({"light":light,"accent":accent})
}
pub fn layout_note(app: &AppHandle, message: &str) {
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = append_log(&dir.join("appbar.log"), message);
    }
}

/// Windows "Automatically hide the taskbar" (Settings › Personalization › Taskbar). The Glass
/// bar's auto-hide uses it, so maximized windows get the whole screen. `None` only reads it.
pub fn taskbar_autohide(set: Option<bool>) -> bool {
    unsafe {
        let mut a: APPBARDATA = std::mem::zeroed();
        a.cbSize = size_of::<APPBARDATA>() as u32;
        let tray = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null());
        a.hWnd = tray;
        let state = SHAppBarMessage(ABM_GETSTATE, &mut a) as u32;
        if let Some(on) = set {
            // Keep the other state bits (always-on-top) as they are.
            let next = if on { state | ABS_AUTOHIDE } else { state & !ABS_AUTOHIDE };
            a.lParam = next as isize;
            SHAppBarMessage(ABM_SETSTATE, &mut a);
        }
        SHAppBarMessage(ABM_GETSTATE, &mut a) as u32 & ABS_AUTOHIDE != 0
    }
}

/// Until then (ms since the Unix epoch) the Glass dock covers the whole taskbar strip.
static COVER_UNTIL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn covering() -> bool {
    now_ms() < COVER_UNTIL.load(Ordering::Relaxed)
}

/// Start, Win+B, quick settings and notifications make Windows raise its auto-hidden taskbar.
/// Cover the whole strip first (with the see-through picture), so the grey taskbar rises
/// hidden behind the dock instead of flashing. Returns once the cover had time to show.
pub fn cover_taskbar_soon() {
    if !crate::glass::AUTOHIDE.load(Ordering::Relaxed) {
        return;
    }
    COVER_UNTIL.store(now_ms() + 900, Ordering::Relaxed);
    let bar = BAR_HWND.load(Ordering::Relaxed) as HWND;
    if !bar.is_null() {
        unsafe { PostMessageW(bar, REFRESH_MSG.load(Ordering::Relaxed), 0, 0) };
    }
    // One or two screen frames for the cover to be drawn.
    std::thread::sleep(std::time::Duration::from_millis(60));
}

/// Whether the window in front fills monitor `m` (a real fullscreen game or video), as opposed to
/// the desktop, the taskbar, or a see-through overlay that made Windows say "fullscreen".
unsafe fn foreground_fills(m: &RECT) -> bool {
    let fg = windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
    if fg.is_null() {
        return false;
    }
    let mut class = [0u16; 64];
    let n = windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW(fg, class.as_mut_ptr(), 64);
    let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
    if matches!(
        class.as_str(),
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW" | "Tauri Window"
    ) {
        return false;
    }
    // A window with a title bar is not fullscreen (with auto-hide on, a maximized window
    // covers the whole screen too). Fullscreen browsers and games can still be "maximized".
    let style = GetWindowLongW(fg, GWL_STYLE) as u32;
    if style & WS_CAPTION == WS_CAPTION {
        return false;
    }
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(fg, &mut r) != 0
        && r.left <= m.left
        && r.top <= m.top
        && r.right >= m.right
        && r.bottom >= m.bottom
}

/// The window in front, for the log: class, style and rectangle.
unsafe fn foreground_info() -> String {
    let fg = windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
    if fg.is_null() {
        return "fg=none".into();
    }
    let mut class = [0u16; 64];
    let n = windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW(fg, class.as_mut_ptr(), 64);
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(fg, &mut r);
    format!(
        "fg={} style={:X} zoomed={} rect={},{},{},{}",
        String::from_utf16_lossy(&class[..n.max(0) as usize]),
        GetWindowLongW(fg, GWL_STYLE) as u32,
        IsZoomed(fg) != 0,
        r.left,
        r.top,
        r.right,
        r.bottom
    )
}

/// The rectangle of the monitor the Windows taskbar is on.
unsafe fn taskbar_monitor() -> Option<RECT> {
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    };
    let tray = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null());
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    (GetMonitorInfoW(MonitorFromWindow(tray, MONITOR_DEFAULTTOPRIMARY), &mut mi) != 0)
        .then_some(mi.rcMonitor)
}

/// Glass auto-hide edge catcher: the mouse touched the bottom edge; refresh the dock right away.
unsafe extern "system" fn catcher_proc(
    h: HWND,
    m: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if m == WM_SETCURSOR {
        let bar = BAR_HWND.load(Ordering::Relaxed) as HWND;
        if !bar.is_null() {
            PostMessageW(bar, REFRESH_MSG.load(Ordering::Relaxed), 0, 0);
        }
    }
    DefSubclassProc(h, m, w, l)
}

/// Make the Windows taskbar `tray` fully see-through (`clear`) or solid again. Only the look
/// changes; it keeps working. Returns whether anything changed.
unsafe fn tray_clear(tray: HWND, clear: bool) -> bool {
    const LAYERED: i32 = WS_EX_LAYERED as i32;
    let ex = GetWindowLongW(tray, GWL_EXSTYLE);
    if clear == (ex & LAYERED != 0) {
        return false;
    }
    if clear {
        SetWindowLongW(tray, GWL_EXSTYLE, ex | LAYERED);
        SetLayeredWindowAttributes(tray, 0, 0, LWA_ALPHA);
    } else {
        SetLayeredWindowAttributes(tray, 0, 255, LWA_ALPHA);
        SetWindowLongW(tray, GWL_EXSTYLE, ex & !LAYERED);
    }
    true
}

/// Glass mode makes the Windows taskbar see-through. A clean exit (or a Rust panic) makes it
/// solid again, but a hard crash or "End task" can't: the taskbar would stay invisible until
/// the app ran again. So a tiny copy of the app (`--taskbar-guard <pid>`) waits for this one
/// to end, however it ends, and then shows the taskbar. Started once, the first time Glass
/// mode is on.
fn start_taskbar_guard() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        // Through a launcher that exits at once (see main.rs), so the guard outlives "End task".
        let started =
            crate::spawn_detached(&["--taskbar-guard-launch", &std::process::id().to_string()]);
        log(&format!("GLASS taskbar guard started: {started}"));
    });
}

/// The guard process (see `start_taskbar_guard`): wait for the app `pid` to end, then make
/// every Windows taskbar solid and visible. Does nothing to a taskbar that is already solid.
pub fn taskbar_guard(pid: u32) {
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE};
    unsafe {
        let p = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if p.is_null() {
            return;
        }
        WaitForSingleObject(p, INFINITE);
        windows_sys::Win32::Foundation::CloseHandle(p);
        // Give a clean exit a moment to finish its own restore first.
        std::thread::sleep(std::time::Duration::from_millis(300));
        let mut h = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null());
        if !h.is_null() {
            tray_clear(h, false);
            if IsWindowVisible(h) == 0 {
                ShowWindow(h, SW_SHOWNA);
            }
        }
        let secondary = wide("Shell_SecondaryTrayWnd");
        h = FindWindowExW(std::ptr::null_mut(), std::ptr::null_mut(), secondary.as_ptr(), null());
        while !h.is_null() {
            tray_clear(h, false);
            h = FindWindowExW(std::ptr::null_mut(), h, secondary.as_ptr(), null());
        }
    }
}
