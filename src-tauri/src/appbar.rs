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
    SHAppBarMessage, ABE_BOTTOM, ABM_ACTIVATE, ABM_GETSTATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE,
    ABM_SETPOS, ABM_WINDOWPOSCHANGED, ABN_FULLSCREENAPP, ABN_POSCHANGED, ABN_WINDOWARRANGE,
    ABS_AUTOHIDE, APPBARDATA,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
const ID: usize = 0x534e4f57;
/// Fast timer used only while the taskbar auto-hides and the cursor (or a popup) holds the bar up.
const HOLD_ID: usize = 0x534e4f58;
/// Taskbar auto-hide: the bar, the taskbar it slides with, and our refresh message (for the hook).
static BAR_HWND: AtomicIsize = AtomicIsize::new(0);
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static REFRESH_MSG: AtomicU32 = AtomicU32::new(0);
static CALLBACK_MSG: AtomicU32 = AtomicU32::new(0);
static RESTART_MSG: AtomicU32 = AtomicU32::new(0);
const LOG_LIMIT: u64 = 1024 * 1024;
const LOG_HEADER: &[u8] = b"Snow's Widgets AppBar log\n";
const LOG_RESTART: &[u8] = b"Snow's Widgets AppBar log (session log size limit reached)\n";
static LOG_WRITE: Mutex<()> = Mutex::new(());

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
        let tray_h = if tray_ok { (t.bottom - t.top).max(1) } else { 1 };
        // How far the taskbar has slid down (0 = fully up, tray_h = hidden).
        let offset = if tray_ok { (t.top - (screen_h - tray_h)).clamp(0, tray_h) } else { 0 };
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
            if GetWindowRect(self.h, &mut me) == 0 || [me.left, me.top, me.right, me.bottom] != want {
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
                    b.note(if b.full {
                        "ABN_FULLSCREENAPP enter"
                    } else {
                        "ABN_FULLSCREENAPP leave"
                    });
                    if b.full && b.hide {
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
pub fn configure(enabled: bool, height: i32, hide: bool) {
    BAR.with(|s| {
        if let Some(b) = s.borrow_mut().as_mut() {
            if b.enabled != enabled {
                b.note(&format!("MODE applied enabled={enabled}"));
                b.full = false;
                b.arrange = false;
                b.last_trace.clear();
            }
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
    configure(false, 32, true);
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
