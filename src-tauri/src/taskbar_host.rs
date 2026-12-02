//! v0.9 taskbar bar: two zone windows ("tb-left", "tb-right") placed in the Windows taskbar's
//! free space. Ported from the Testing Taskbar spike (Plans/2026-12-02-v0.9-design.md, "Rules
//! carried over from the spike"):
//! - zones are owned by Shell_TrayWnd (GWLP_HWNDPARENT) and TOPMOST when shown; never unlinked;
//! - a hidden AppBar window gets Windows' fullscreen notice; a 200 ms check backs it up, and a
//!   shell window in front (Start, Search, flyouts) always shows the zones;
//! - "TaskbarCreated" (Explorer restart): register again, drop the old gaps, hide while there is
//!   no taskbar; a refused re-link re-shows the zone from scratch;
//! - the placer follows the taskbar with Windows events (SetWinEventHook) plus a 250 ms tick.

use crate::app::EXITING;
use crate::state::Store;
use crate::taskbar_fit::{self, Fit, FitItem, Side, LOGO};
use crate::taskbar_scan::{self, Layout};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use windows::core::{w, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ABM_NEW, ABM_REMOVE, ABN_FULLSCREENAPP, APPBARDATA,
};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const ZONES: [&str; 2] = ["left", "right"];
const LABELS: [&str; 2] = ["tb-left", "tb-right"];
/// The "+N" chip's id in the widths list.
pub const MORE: &str = "__more";
/// CSS px between chips and at each end of a zone.
const PAD_CSS: f64 = 4.0;
/// CSS width used for a widget the zone hasn't reported yet.
const DEFAULT_CSS: f64 = 40.0;
const WM_APPBAR: u32 = WM_APP + 0x31;

/// Taskbar mode is on and there is at least one widget.
static ON: AtomicBool = AtomicBool::new(false);
static APP: OnceLock<AppHandle> = OnceLock::new();
static ZONE_HWND: [AtomicIsize; 2] = [AtomicIsize::new(0), AtomicIsize::new(0)];
static LAYOUT: Mutex<Option<Layout>> = Mutex::new(None);
/// Windows itself says a fullscreen app is open (the AppBar notice).
static NOTICE_FULL: AtomicBool = AtomicBool::new(false);
/// The zones are hidden for a fullscreen app right now (Game mode).
pub static FULLSCREEN: AtomicBool = AtomicBool::new(false);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static LISTENER: AtomicIsize = AtomicIsize::new(0);
static TRAY: AtomicIsize = AtomicIsize::new(0);
static EXPLORER_HOOK: AtomicIsize = AtomicIsize::new(0);
static WAKE: Mutex<bool> = Mutex::new(false);
static WAKE_CV: Condvar = Condvar::new();
/// Physical width each zone needs (0 = nothing to show).
/// v0.9: the last fit folded widgets into "+N", or a side with widgets has no gap.
static CROWDED_NOW: AtomicBool = AtomicBool::new(false);
static USED: [AtomicI32; 2] = [AtomicI32::new(0), AtomicI32::new(0)];
static LIGHT: AtomicBool = AtomicBool::new(false);
static TRANSPARENT: AtomicBool = AtomicBool::new(true);

struct Sizing {
    /// CSS width of every chip (widget ids, LOGO, MORE), reported by the zones.
    widths: Vec<(String, f64)>,
    dpr: f64,
}
static SIZING: Mutex<Sizing> = Mutex::new(Sizing {
    widths: Vec::new(),
    dpr: 1.0,
});
static FIT: Mutex<Option<Fit>> = Mutex::new(None);

fn note(app: &AppHandle, s: &str) {
    crate::appbar::layout_note(app, &format!("TB {s}"));
}

/// Wake the placer now (a Windows event, a new fit, a mode change).
fn wake() {
    *WAKE.lock().unwrap() = true;
    WAKE_CV.notify_one();
}

fn wait(timeout: Duration) {
    let g = WAKE.lock().unwrap();
    let (mut g, _) = WAKE_CV
        .wait_timeout_while(g, timeout, |woken| !*woken)
        .unwrap();
    *g = false;
}

fn hwnd(v: isize) -> HWND {
    HWND(v as *mut _)
}

fn tray_hwnd() -> Option<HWND> {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None).ok() }
}

/// Show (taskbar mode with widgets) or hide the taskbar zones. Called from `sync_layout`.
pub fn configure(app: &AppHandle, on: bool) {
    let was = ON.swap(on, Ordering::SeqCst);
    if was != on {
        note(
            app,
            if on {
                "taskbar mode on"
            } else {
                "taskbar mode off"
            },
        );
    }
    if on && ZONE_HWND[0].load(Ordering::SeqCst) == 0 {
        let a = app.clone();
        crate::layout::on_main_later(app, move || create_zones(&a));
    }
    refit(app);
    wake();
}

static ZONES_BUILDING: AtomicBool = AtomicBool::new(false);

fn create_zones(app: &AppHandle) {
    let Some(_building) = crate::layout::Building::start(&ZONES_BUILDING) else {
        return; // already being built further up this call stack
    };
    for (k, zone) in ZONES.iter().enumerate() {
        if app.get_webview_window(LABELS[k]).is_some() {
            continue;
        }
        let built = WebviewWindowBuilder::new(
            app,
            LABELS[k],
            WebviewUrl::App(format!("index.html?view=taskbar&zone={zone}").into()),
        )
        .title(format!("Snow taskbar zone {zone}"))
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .inner_size(200.0, 48.0)
        .build();
        match built {
            Ok(w) => {
                if let Ok(h) = w.hwnd() {
                    let h = HWND(h.0);
                    unsafe {
                        let ex = GetWindowLongW(h, GWL_EXSTYLE);
                        SetWindowLongW(
                            h,
                            GWL_EXSTYLE,
                            ex | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as i32,
                        );
                    }
                    ZONE_HWND[k].store(h.0 as isize, Ordering::SeqCst);
                }
            }
            Err(e) => note(app, &format!("zone {zone} create failed: {e}")),
        }
    }
    wake();
}

/// Recompute which widget goes in which zone and how wide each zone is.
pub fn refit(app: &AppHandle) {
    let items: Vec<(String, Side)> = {
        let s = app.state::<Store>().state.lock().unwrap().clone();
        s.widgets
            .iter()
            .filter(|w| w.enabled)
            .map(|w| {
                let side = if w.dock_zone.as_deref() == Some("left") {
                    Side::Left
                } else {
                    Side::Right
                };
                (w.id.clone(), side)
            })
            .collect()
    };
    let (px, pad) = {
        let s = SIZING.lock().unwrap();
        let dpr = s.dpr;
        let widths: Vec<(String, i32)> = s
            .widths
            .iter()
            .map(|(id, css)| (id.clone(), (css * dpr).ceil() as i32))
            .collect();
        (widths, (PAD_CSS * dpr).ceil() as i32)
    };
    let dpr = SIZING.lock().unwrap().dpr;
    let width = |id: &str| {
        px.iter()
            .find(|(i, _)| i == id)
            .map(|(_, w)| *w)
            .unwrap_or((DEFAULT_CSS * dpr).ceil() as i32)
    };
    let gaps = LAYOUT
        .lock()
        .unwrap()
        .as_ref()
        .map(|l| (l.left.map(|g| g[1] - g[0]), l.right.map(|g| g[1] - g[0])))
        .unwrap_or((None, None));
    let fit = if ON.load(Ordering::SeqCst) {
        let fit_items: Vec<FitItem> = items
            .iter()
            .map(|(id, side)| FitItem {
                id: id.clone(),
                side: *side,
                w: width(id),
            })
            .collect();
        // Edge padding counts against the gap too.
        let inner = |g: Option<i32>| g.map(|g| g - pad);
        taskbar_fit::fit(
            &fit_items,
            inner(gaps.0),
            inner(gaps.1),
            width(LOGO),
            width(MORE),
            pad,
        )
    } else {
        Fit::default()
    };
    let used = |shown: &[String], more: &[String]| -> i32 {
        if shown.is_empty() && more.is_empty() {
            return 0;
        }
        let mut u = pad + shown.iter().map(|id| width(id) + pad).sum::<i32>();
        if !more.is_empty() {
            u += width(MORE) + pad;
        }
        u
    };
    // A zone with no gap shows nothing, even if fit folded items into its "+N".
    let left_used = if gaps.0.is_some() {
        used(&fit.left, &fit.more_left)
    } else {
        0
    };
    let right_used = if gaps.1.is_some() {
        used(&fit.right, &fit.more_right)
    } else {
        0
    };
    // Crowded = something is folded under "+N". A side with no gap isn't crowded by itself:
    // fit() already moved its widgets to the other side.
    let crowded =
        ON.load(Ordering::SeqCst) && (!fit.more_left.is_empty() || !fit.more_right.is_empty());
    CROWDED_NOW.store(crowded, Ordering::SeqCst);
    USED[0].store(left_used, Ordering::SeqCst);
    USED[1].store(right_used, Ordering::SeqCst);
    let changed = {
        let mut cur = FIT.lock().unwrap();
        let changed = cur.as_ref() != Some(&fit);
        *cur = Some(fit.clone());
        changed
    };
    if changed {
        let _ = app.emit("taskbar-fit", ("left", &fit.left, &fit.more_left));
        let _ = app.emit("taskbar-fit", ("right", &fit.right, &fit.more_right));
        note(
            app,
            &format!(
                "fit left={:?}+{} right={:?}+{} gaps={gaps:?} used=[{left_used},{right_used}]",
                fit.left,
                fit.more_left.len(),
                fit.right,
                fit.more_right.len()
            ),
        );
    }
    wake();
}

/// A zone's chip failed to draw: write it to the log so a blank taskbar can be explained.
#[tauri::command]
pub(crate) fn taskbar_log(app: AppHandle, msg: String) {
    let msg: String = msg.chars().take(400).collect();
    note(&app, &format!("UI {msg}"));
}

/// The zones report every chip's CSS width (widgets, logo, "+N") and the display scale.
#[tauri::command]
pub(crate) fn taskbar_set_widths(app: AppHandle, items: Vec<(String, f64)>, dpr: f64) {
    let dpr = if dpr.is_finite() && dpr > 0.25 {
        dpr
    } else {
        1.0
    };
    let items: Vec<(String, f64)> = items
        .into_iter()
        .filter(|(_, w)| w.is_finite() && *w > 0.0)
        .map(|(id, w)| (id, w.min(800.0)))
        .collect();
    {
        let mut s = SIZING.lock().unwrap();
        if s.widths == items && (s.dpr - dpr).abs() < 0.001 {
            return;
        }
        s.widths = items;
        s.dpr = dpr;
    }
    refit(&app);
}

/// The ids a zone shows, and the ids folded into its "+N" chip.
#[tauri::command]
pub(crate) fn taskbar_fit(zone: String) -> (Vec<String>, Vec<String>) {
    let fit = FIT.lock().unwrap().clone().unwrap_or_default();
    if zone == "left" {
        (fit.left, fit.more_left)
    } else {
        (fit.right, fit.more_right)
    }
}

/// The taskbar's own look: light mode, transparency effects.
#[tauri::command]
pub(crate) fn taskbar_look() -> serde_json::Value {
    serde_json::json!({ "light": LIGHT.load(Ordering::Relaxed), "transparent": TRANSPARENT.load(Ordering::Relaxed) })
}

fn reg_dword(name: windows::core::PCWSTR) -> Option<u32> {
    let mut v: u32 = 0;
    let mut size = 4u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            name,
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as *mut _),
            Some(&mut size),
        )
        .is_ok()
        .then_some(v)
    }
}

fn read_look(app: &AppHandle) {
    let light = reg_dword(w!("SystemUsesLightTheme")).unwrap_or(0) != 0;
    let transparent = reg_dword(w!("EnableTransparency")).unwrap_or(1) != 0;
    let a = LIGHT.swap(light, Ordering::Relaxed) != light;
    let b = TRANSPARENT.swap(transparent, Ordering::Relaxed) != transparent;
    if a || b {
        let _ = app.emit("taskbar-look", taskbar_look());
    }
}

/// Exe name of a window's process.
unsafe fn process_name(h: HWND) -> String {
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, Some(&mut pid));
    let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
        return String::new();
    };
    let mut buf = [0u16; 260];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
        .is_ok();
    let _ = CloseHandle(p);
    if !ok {
        return String::new();
    }
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    path.rsplit('\\').next().unwrap_or("").to_string()
}

/// A Windows shell window (desktop, taskbar, Start, Search, Task view, flyouts) is in front:
/// the taskbar is showing, so the zones must show too.
unsafe fn is_shell_window(fg: HWND) -> bool {
    if fg.0.is_null() {
        return false;
    }
    let mut class = [0u16; 64];
    let n = GetClassNameW(fg, &mut class).max(0) as usize;
    taskbar_scan::is_shell_class(&String::from_utf16_lossy(&class[..n]))
        || taskbar_scan::is_shell_exe(&process_name(fg))
}

/// The active window covers the taskbar's whole monitor (game / video fullscreen). A normal
/// maximized window spills past the edges but keeps its title bar, so it doesn't count.
unsafe fn fullscreen_app(tray: HWND) -> bool {
    let fg = GetForegroundWindow();
    if fg.0.is_null() || is_shell_window(fg) {
        return false;
    }
    let mut r = RECT::default();
    if GetWindowRect(fg, &mut r).is_err() {
        return false;
    }
    let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
    if mon != MonitorFromWindow(tray, MONITOR_DEFAULTTONEAREST) {
        return false;
    }
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !GetMonitorInfoW(mon, &mut mi).as_bool() {
        return false;
    }
    let m = mi.rcMonitor;
    let exact = r.left == m.left && r.top == m.top && r.right == m.right && r.bottom == m.bottom;
    let covers = r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
    let caption = (GetWindowLongW(fg, GWL_STYLE) as u32 & WS_CAPTION.0) == WS_CAPTION.0;
    exact || (covers && !caption)
}

// ---- Fullscreen notice + Windows events (one hidden window with a message loop) ----

unsafe fn register_appbar(h: HWND) -> bool {
    let mut abd = APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: h,
        uCallbackMessage: WM_APPBAR,
        ..Default::default()
    };
    SHAppBarMessage(ABM_REMOVE, &mut abd);
    SHAppBarMessage(ABM_NEW, &mut abd) != 0
}

unsafe extern "system" fn on_win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    h: HWND,
    id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND
        || (id_object == OBJID_WINDOW.0 && h.0 as isize == TRAY.load(Ordering::Relaxed))
    {
        wake();
    }
}

/// Follow the taskbar window's moves and show/hide (auto-hide slide, Explorer restart).
unsafe fn hook_explorer() {
    let old = EXPLORER_HOOK.swap(0, Ordering::SeqCst);
    if old != 0 {
        let _ = UnhookWinEvent(HWINEVENTHOOK(old as *mut _));
    }
    let Some(tray) = tray_hwnd() else { return };
    TRAY.store(tray.0 as isize, Ordering::Relaxed);
    let mut pid = 0u32;
    GetWindowThreadProcessId(tray, Some(&mut pid));
    let hook = SetWinEventHook(
        EVENT_OBJECT_SHOW,
        EVENT_OBJECT_LOCATIONCHANGE,
        None,
        Some(on_win_event),
        pid,
        0,
        WINEVENT_OUTOFCONTEXT,
    );
    EXPLORER_HOOK.store(hook.0 as isize, Ordering::SeqCst);
}

unsafe extern "system" fn listener_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let created = TASKBAR_CREATED.load(Ordering::Relaxed);
    if created != 0 && msg == created {
        // The old taskbar forgot us when Explorer restarted; its last notice may have been "opened".
        NOTICE_FULL.store(false, Ordering::Relaxed);
        let ok = register_appbar(h);
        hook_explorer();
        if let Some(app) = APP.get() {
            note(
                app,
                &format!("Explorer restarted: fullscreen listener registered again: {ok}"),
            );
        }
        wake();
        return LRESULT(0);
    }
    if msg == WM_APPBAR && wp.0 as u32 == ABN_FULLSCREENAPP {
        NOTICE_FULL.store(lp.0 != 0, Ordering::Relaxed);
        wake();
        return LRESULT(0);
    }
    if msg == WM_CLOSE {
        let mut abd = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: h,
            ..Default::default()
        };
        SHAppBarMessage(ABM_REMOVE, &mut abd);
        let _ = DestroyWindow(h);
        PostQuitMessage(0);
        return LRESULT(0);
    }
    DefWindowProcW(h, msg, wp, lp)
}

fn start_listener(app: AppHandle) {
    std::thread::spawn(move || unsafe {
        let class = w!("SnowWidgetsTaskbarListener");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(listener_proc),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let Ok(h) = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        ) else {
            note(&app, "fullscreen listener: could not create its window");
            return;
        };
        LISTENER.store(h.0 as isize, Ordering::SeqCst);
        TASKBAR_CREATED.store(
            RegisterWindowMessageW(w!("TaskbarCreated")),
            Ordering::Relaxed,
        );
        let ok = register_appbar(h);
        let _ = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_win_event),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        hook_explorer();
        note(&app, &format!("fullscreen listener registered: {ok}"));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

/// The one-time "Your taskbar is full" card, opened from whichever zone is showing.
fn offer_snow_bar(app: &AppHandle) -> bool {
    let (id, zone) = {
        let store = app.state::<Store>();
        let s = store.state.lock().unwrap();
        let Some(id) = s.widgets.iter().find(|w| w.enabled).map(|w| w.id.clone()) else {
            return false;
        };
        // Open it from a zone that is on screen; the "+N" side first.
        let shown = |k: usize| USED[k].load(Ordering::SeqCst) > 0;
        let more_left = FIT
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|f| !f.more_left.is_empty());
        let zone = match (shown(0), shown(1)) {
            (true, true) => {
                if more_left {
                    "left"
                } else {
                    "right"
                }
            }
            (true, false) => "left",
            (false, true) => "right",
            (false, false) => return false, // nothing on screen to anchor to
        };
        (id, zone)
    };
    note(
        app,
        &format!("crowded for 10 min: offering the Snow bar from the {zone} zone"),
    );
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let _ = crate::popup::open_popup(
            app,
            id,
            "crowded".into(),
            360.0,
            170.0,
            None,
            None,
            Some(false),
            Some(zone.into()),
        )
        .await;
    });
    true
}

// ---- Scanner: UI Automation once a second ----

fn start_scanner(app: AppHandle) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let scanner = match taskbar_scan::Scanner::new() {
            Ok(s) => s,
            Err(e) => {
                note(&app, &format!("UI Automation failed: {e}"));
                return;
            }
        };
        let mut miss = [0u8; 2];
        let mut last_tray: isize = 0;
        let mut last_gaps = None;
        let mut tick = 0u32;
        let mut crowded = taskbar_fit::Crowded::default();
        while !EXITING.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(1000));
            tick = tick.wrapping_add(1);
            if tick.is_multiple_of(2) {
                read_look(&app);
            }
            // Fullscreen / Game mode time doesn't count: the zones are hidden then anyway.
            let now = CROWDED_NOW.load(Ordering::SeqCst)
                && !FULLSCREEN.load(Ordering::SeqCst)
                && !crate::app::GAME_MODE.load(Ordering::SeqCst);
            let never = app
                .state::<Store>()
                .state
                .lock()
                .unwrap()
                .settings
                .crowded_never_ask;
            if crowded.tick(now, 1, never) && !offer_snow_bar(&app) {
                crowded.not_shown();
            }
            if !ON.load(Ordering::SeqCst) {
                continue;
            }
            let Some(tray) = tray_hwnd() else { continue };
            // A new taskbar: the old gaps mean nothing now. Forget them, so the zones wait
            // (hidden) for the first real scan instead of floating over an empty desktop.
            if tray.0 as isize != last_tray {
                if last_tray != 0 {
                    note(&app, "new taskbar: zones wait for its first scan");
                }
                last_tray = tray.0 as isize;
                *LAYOUT.lock().unwrap() = None;
                miss = [0; 2];
            }
            match scanner.scan(tray) {
                Ok(layout) => {
                    let mut slot = LAYOUT.lock().unwrap();
                    if let Some(merged) = taskbar_scan::merge(slot.as_ref(), layout, &mut miss) {
                        let gaps = (merged.left, merged.right);
                        if last_gaps != Some(gaps) {
                            last_gaps = Some(gaps);
                            note(&app, taskbar_scan::describe(&merged).trim_end());
                        }
                        *slot = Some(merged);
                        drop(slot);
                        wake();
                    }
                }
                Err(e) => note(&app, &format!("scan failed: {e}")),
            }
        }
    });
}

// ---- Placer: puts each zone in its gap, follows the taskbar, hides for fullscreen ----

fn start_placer(app: AppHandle) {
    std::thread::spawn(move || unsafe {
        let mut shown = [false; 2];
        let mut last = [[0i32; 4]; 2];
        let mut full = false;
        let mut polled_full = false;
        let mut last_notice = false;
        let mut last_fg = HWND::default();
        let mut last_poll = Instant::now() - Duration::from_secs(1);
        let mut shell_front = false;
        let mut placer_tray: isize = 0;
        let mut last_gap: [Option<i32>; 2] = [None, None];
        let mut refused_since: [Option<Instant>; 2] = [None, None];
        let mut away_since: Option<Instant> = None;
        loop {
            wait(Duration::from_millis(250));
            let zones = [
                hwnd(ZONE_HWND[0].load(Ordering::SeqCst)),
                hwnd(ZONE_HWND[1].load(Ordering::SeqCst)),
            ];
            let hide_all = |shown: &mut [bool; 2]| {
                for k in 0..2 {
                    if shown[k] {
                        let _ = ShowWindow(zones[k], SW_HIDE);
                        shown[k] = false;
                    }
                }
            };
            if EXITING.load(Ordering::SeqCst) {
                hide_all(&mut shown);
                break;
            }
            if zones[0].0.is_null() && zones[1].0.is_null() {
                continue;
            }
            if !ON.load(Ordering::SeqCst) {
                hide_all(&mut shown);
                set_fullscreen(&app, false, &mut full);
                continue;
            }
            // No taskbar (Explorer restarting): hide until a new one is there.
            let Some(tray) = tray_hwnd() else {
                hide_all(&mut shown);
                continue;
            };
            if tray.0 as isize != placer_tray {
                if placer_tray != 0 {
                    *LAYOUT.lock().unwrap() = None;
                    crate::popup::hide_popup(&app);
                    refit(&app);
                }
                placer_tray = tray.0 as isize;
                TRAY.store(placer_tray, Ordering::Relaxed);
            }
            let mut tb = RECT::default();
            if GetWindowRect(tray, &mut tb).is_err() {
                continue;
            }
            // Gap widths changed: re-fit (which widgets fit, how wide each zone is).
            let gaps = LAYOUT.lock().unwrap().as_ref().map(|l| [l.left, l.right]);
            let widths = [0, 1].map(|k| gaps.and_then(|g| g[k]).map(|g| g[1] - g[0]));
            if widths != last_gap {
                last_gap = widths;
                refit(&app);
            }
            // No zones while the taskbar window itself isn't drawn (Explorer starting up).
            let gaps = gaps.filter(|_| IsWindowVisible(tray).as_bool());

            let notice = NOTICE_FULL.load(Ordering::Relaxed);
            let fg = GetForegroundWindow();
            if last_poll.elapsed() >= Duration::from_millis(200)
                || notice != last_notice
                || fg != last_fg
            {
                polled_full = fullscreen_app(tray);
                shell_front = is_shell_window(fg);
                last_notice = notice;
                last_fg = fg;
                last_poll = Instant::now();
            }
            let hide_in_fullscreen = app
                .state::<Store>()
                .state
                .lock()
                .unwrap()
                .settings
                .hide_in_fullscreen;
            let now_full = hide_in_fullscreen && (notice || polled_full) && !shell_front;
            if now_full != full {
                note(&app, &format!("zones {} (notice={notice}, own check={polled_full}, shell in front={shell_front})", if now_full { "hidden for fullscreen" } else { "back" }));
                set_fullscreen(&app, now_full, &mut full);
                if full {
                    crate::popup::hide_popup(&app);
                }
            }

            popup_mouse_away(&app, &tb, &mut away_since);

            for k in 0..2 {
                let h = zones[k];
                if h.0.is_null() {
                    continue;
                }
                let used = USED[k].load(Ordering::SeqCst);
                let gap = gaps.and_then(|g| g[k]).filter(|_| !full && used > 0);
                let Some([x0, x1]) = gap else {
                    if shown[k] {
                        let _ = ShowWindow(h, SW_HIDE);
                        shown[k] = false;
                    }
                    continue;
                };
                let w = used.min(x1 - x0);
                // Left zone at its gap's left end, right zone at its right end (next to the tray).
                let x = if k == 0 { x0 } else { x1 - w };
                let want = [x, tb.top, w, tb.bottom - tb.top];
                if !shown[k] || want != last[k] {
                    let _ = SetWindowPos(
                        h,
                        None,
                        want[0],
                        want[1],
                        want[2],
                        want[3],
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                    last[k] = want;
                }
                if !shown[k] {
                    if GetWindowLongPtrW(h, GWLP_HWNDPARENT) != tray.0 as isize {
                        SetWindowLongPtrW(h, GWLP_HWNDPARENT, tray.0 as isize);
                    }
                    let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                    // A normal window can never sit above the topmost taskbar: join its layer.
                    let _ = SetWindowPos(
                        h,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                    shown[k] = true;
                    note(&app, &format!("{} zone shown at {want:?}", ZONES[k]));
                }
                // The taskbar owns the zone, which keeps it above the taskbar. Re-check each pass
                // so a new taskbar (Explorer restarted) gets picked up.
                if GetWindowLongPtrW(h, GWLP_HWNDPARENT) != tray.0 as isize {
                    SetWindowLongPtrW(h, GWLP_HWNDPARENT, tray.0 as isize);
                    if GetWindowLongPtrW(h, GWLP_HWNDPARENT) != tray.0 as isize {
                        // Seen once after an Explorer restart: Windows kept refusing the re-link
                        // and the zone sat invisible behind the taskbar. Show it again from scratch.
                        let since = *refused_since[k].get_or_insert_with(Instant::now);
                        if since.elapsed() >= Duration::from_millis(500) {
                            let _ = ShowWindow(h, SW_HIDE);
                            shown[k] = false;
                            refused_since[k] = None;
                            note(
                                &app,
                                &format!(
                                    "{} re-link refused: showing the zone again from scratch",
                                    ZONES[k]
                                ),
                            );
                        }
                    } else {
                        refused_since[k] = None;
                    }
                } else {
                    refused_since[k] = None;
                }
            }
        }
    });
}

fn set_fullscreen(app: &AppHandle, on: bool, full: &mut bool) {
    if *full == on {
        return;
    }
    *full = on;
    FULLSCREEN.store(on, Ordering::SeqCst);
    crate::app::set_game_mode(app, on);
}

/// Popups opened from the taskbar close once the mouse has been away from popup + taskbar for
/// 400 ms (so an auto-hide taskbar can slide away), unless Snow's Chat holds it open.
unsafe fn popup_mouse_away(app: &AppHandle, tb: &RECT, away_since: &mut Option<Instant>) {
    let Some(p) = app
        .get_webview_window("popup")
        .filter(|p| p.is_visible().unwrap_or(false))
    else {
        *away_since = None;
        return;
    };
    let kind = app
        .state::<Store>()
        .popup
        .lock()
        .unwrap()
        .as_ref()
        .map(|(_, k)| k.clone());
    let Ok(ph) = p.hwnd() else { return };
    let mut pr = RECT::default();
    let mut pt = POINT::default();
    if GetWindowRect(HWND(ph.0), &mut pr).is_err() || GetCursorPos(&mut pt).is_err() {
        *away_since = None;
        return;
    }
    let inside = |r: &RECT| pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom;
    let mut bridge = pr;
    bridge.bottom = bridge.bottom.max(tb.top);
    let out = !(inside(&bridge) || inside(tb));
    let close =
        crate::popup::should_close_away(kind.as_deref().unwrap_or(""), crate::popup::held(), out);
    if !close {
        *away_since = None;
    } else if away_since.get_or_insert_with(Instant::now).elapsed() >= Duration::from_millis(400) {
        *away_since = None;
        let _ = app.emit_to("popup", "popup-request-close", ());
    }
}

/// Start the listener, scanner and placer threads (once, at app start; they idle until
/// taskbar mode is on).
pub fn install(app: &AppHandle) {
    if APP.set(app.clone()).is_err() {
        return;
    }
    start_listener(app.clone());
    start_scanner(app.clone());
    start_placer(app.clone());
}

/// App exit: hide the zones and drop the fullscreen listener.
pub fn shutdown() {
    ON.store(false, Ordering::SeqCst);
    unsafe {
        for z in &ZONE_HWND {
            let h = z.load(Ordering::SeqCst);
            if h != 0 {
                let _ = ShowWindow(hwnd(h), SW_HIDE);
            }
        }
        let l = LISTENER.swap(0, Ordering::SeqCst);
        if l != 0 {
            let _ = PostMessageW(Some(hwnd(l)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    wake();
}
