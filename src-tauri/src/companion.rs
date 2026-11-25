//! Start Companion: up to four widget panels that appear around the Windows Start menu.
//!
//! The panels are pre-created, independent WebViews. Nothing is injected into the shell and
//! they are not registered as AppBars: a 30 ms timer (plus a foreground-change hook) watches
//! whether Start is open and, if so, places each enabled panel in its slot next to the menu.

use crate::state::Store;
use std::{
    cell::RefCell,
    ptr::null_mut,
    sync::atomic::{AtomicU8, Ordering},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Dwm::DwmGetWindowAttribute,
    System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    },
    UI::WindowsAndMessaging::*,
};

/// Id used for our window subclass and timer ("SNCO").
const COMPANION_ID: usize = 0x534e434f;
/// Slot names as stored in settings, in panel-index order.
const SLOTS: [&str; 4] = ["upper-left", "lower-left", "right", "above"];
/// Gap between the Start menu, the panels and the screen edges.
const GAP: i32 = 8;
/// Maximum panel width (left and right slots) and height (the slot above Start).
const MAX_SIDE_WIDTH: i32 = 360;
const MAX_ABOVE_HEIGHT: i32 = 160;
/// How often the companion re-checks the Start menu.
const TICK_MS: u32 = 30;

/// DWM attributes used here (see DWMWINDOWATTRIBUTE).
const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
const DWMWA_CLOAKED: u32 = 14;
/// Values reported by DWMWA_CLOAKED.
const NOT_CLOAKED: u32 = 0;
const CLOAKED_BY_SHELL: u32 = 2;
/// WinEvent hook: foreground changes, delivered out of context, ignoring our own process.
const EVENT_SYSTEM_FOREGROUND: u32 = 3;
const WINEVENT_SKIPOWNPROCESS: u32 = 2;

/// Bit `i` is set while companion panel `i` is on screen.
static VISIBLE_PANELS: AtomicU8 = AtomicU8::new(0);

/// True while any companion panel is showing.
pub fn active() -> bool {
    VISIBLE_PANELS.load(Ordering::Relaxed) != 0
}

/// True while the panel in `slot` is showing.
pub fn visible(slot: usize) -> bool {
    slot < 4 && VISIBLE_PANELS.load(Ordering::Relaxed) & (1 << slot) != 0
}

#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(
        hwnd: HWND,
        callback: Option<
            unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT,
        >,
        id: usize,
        data: usize,
    ) -> i32;
    fn RemoveWindowSubclass(
        hwnd: HWND,
        callback: Option<
            unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT,
        >,
        id: usize,
    ) -> i32;
    fn DefSubclassProc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
}

// The WinEvent callback is delivered on the installing thread (WINEVENT_OUTOFCONTEXT).
#[link(name = "user32")]
extern "system" {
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

/// A screen rectangle in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Rect {
    fn width(self) -> i32 {
        self.right - self.left
    }
    fn height(self) -> i32 {
        self.bottom - self.top
    }
    /// Big enough to hold a useful widget panel.
    fn usable(self) -> bool {
        self.width() >= 150 && self.height() >= 85
    }
    fn intersect(self, other: Rect) -> Rect {
        Rect {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }
}

impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

/// Where each slot's panel goes around the Start `menu`: upper-left, lower-left, right, above.
/// A slot is `None` when it would be too small, overlap the menu, or leave the screen.
fn layout(menu: Rect, screen: Rect, bar_top: i32) -> [Option<Rect>; 4] {
    let top = menu.top.max(screen.top + GAP);
    let bottom = menu.bottom.min(bar_top - GAP);
    let middle = top + (bottom - top - GAP) / 2;
    let left_width = MAX_SIDE_WIDTH.min(menu.left - screen.left - 2 * GAP);
    let right_width = MAX_SIDE_WIDTH.min(screen.right - menu.right - 2 * GAP);
    let above_height = MAX_ABOVE_HEIGHT.min(menu.top - screen.top - 2 * GAP);
    let slots = [
        // upper-left
        Rect {
            left: menu.left - GAP - left_width,
            top,
            right: menu.left - GAP,
            bottom: middle,
        },
        // lower-left
        Rect {
            left: menu.left - GAP - left_width,
            top: middle + GAP,
            right: menu.left - GAP,
            bottom,
        },
        // right
        Rect {
            left: menu.right + GAP,
            top,
            right: menu.right + GAP + right_width,
            bottom,
        },
        // above Start
        Rect {
            left: menu.left,
            top: menu.top - GAP - above_height,
            right: menu.right,
            bottom: menu.top - GAP,
        },
    ];
    slots.map(|slot| {
        let overlap = slot.intersect(menu);
        let overlaps_menu = overlap.width().min(overlap.height()) > 0;
        if slot.usable() && !overlaps_menu && slot.intersect(screen) == slot {
            Some(slot)
        } else {
            None
        }
    })
}

/// Which shell process owns a window.
#[derive(PartialEq, Eq, Copy, Clone)]
enum ShellWindow {
    Other,
    Start,
    Search,
}

/// Identify the Start / Search shell hosts by their executable name (titles are localized).
unsafe fn shell_window_kind(hwnd: HWND) -> ShellWindow {
    if hwnd.is_null() {
        return ShellWindow::Other;
    }
    let mut process_id = 0;
    GetWindowThreadProcessId(hwnd, &mut process_id);
    if process_id == 0 {
        return ShellWindow::Other;
    }
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id);
    if process.is_null() {
        return ShellWindow::Other;
    }
    let mut path_buf = [0u16; 1024];
    let mut path_len = path_buf.len() as u32;
    let ok = QueryFullProcessImageNameW(process, 0, path_buf.as_mut_ptr(), &mut path_len);
    CloseHandle(process);
    if ok == 0 {
        return ShellWindow::Other;
    }
    let path = String::from_utf16_lossy(&path_buf[..path_len as usize]).to_ascii_lowercase();
    match path.rsplit('\\').next().unwrap_or("") {
        "startmenuexperiencehost.exe" => ShellWindow::Start,
        "searchhost.exe" | "searchapp.exe" => ShellWindow::Search,
        _ => ShellWindow::Other,
    }
}

/// The window's visible frame (DWM bounds, without the invisible resize border).
unsafe fn window_rect(hwnd: HWND) -> Option<Rect> {
    let mut rect: RECT = std::mem::zeroed();
    if DwmGetWindowAttribute(
        hwnd,
        DWMWA_EXTENDED_FRAME_BOUNDS,
        (&mut rect as *mut RECT).cast(),
        std::mem::size_of::<RECT>() as u32,
    ) != 0
        && GetWindowRect(hwnd, &mut rect) == 0
    {
        return None;
    }
    Some(rect.into())
}

/// DWM cloak state (0 = visible, 2 = cloaked by the shell), if it can be read.
unsafe fn cloak_state(hwnd: HWND) -> Option<u32> {
    let mut cloaked = 0u32;
    if DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4) == 0 {
        Some(cloaked)
    } else {
        None
    }
}

/// The on-screen rectangle of a window that could be the Start menu (visible, menu-sized).
unsafe fn menu_candidate(hwnd: HWND, screen: Rect) -> Option<Rect> {
    if hwnd.is_null() || IsIconic(hwnd) != 0 || IsWindowVisible(hwnd) == 0 {
        return None;
    }
    let rect = window_rect(hwnd)?.intersect(screen);
    if rect.width() < 180 || rect.height() < 180 || rect.width() >= screen.width() - 4 {
        return None;
    }
    Some(rect)
}

/// When the foreground SearchHost is cloaked, the menu itself may be owned by Start.
/// Check the window actually under the menu's centre, not the foreground class or title.
unsafe fn start_menu_under(rect: Rect) -> bool {
    let centre = POINT {
        x: rect.left + rect.width() / 2,
        y: rect.top + rect.height() / 2,
    };
    let hit = GetAncestor(WindowFromPoint(centre), GA_ROOT);
    shell_window_kind(hit) == ShellWindow::Start
}

struct Companion {
    app: AppHandle,
    /// The AppBar window; it also owns our timer.
    bar: HWND,
    /// One pre-created WebView per slot.
    panels: [HWND; 4],
    foreground_hook: *mut core::ffi::c_void,
    last_foreground: HWND,
    foreground_kind: ShellWindow,
    /// Last Start-menu rectangle we accepted.
    last_menu: Option<Rect>,
    /// When we last saw evidence that Start is opening.
    start_seen_at: Option<Instant>,
    /// When the current shell transition began (we keep the old layout briefly).
    transition_started: Option<Instant>,
    last_rects: [Option<Rect>; 4],
    last_visible_mask: u8,
}

thread_local! {
    static COMPANION: RefCell<Option<Companion>> = const { RefCell::new(None) };
}

fn panel_label(slot: usize) -> String {
    format!("companion-{slot}")
}

impl Companion {
    fn note(&self, message: &str) {
        crate::appbar::layout_note(&self.app, &format!("COMPANION {message}"));
    }

    /// Show, move or hide each panel to match `rects`, and tell the panels when they change.
    unsafe fn display(&mut self, rects: [Option<Rect>; 4]) {
        let mut visible_mask = 0u8;
        for (slot, rect) in rects.into_iter().enumerate() {
            let panel = self.panels[slot];
            if panel.is_null() {
                continue;
            }
            let was_visible = self.last_visible_mask & (1 << slot) != 0;
            if let Some(rect) = rect {
                let unchanged = was_visible && self.last_rects[slot] == Some(rect);
                // Only move the window when something changed (short-circuit skips SetWindowPos).
                if unchanged
                    || SetWindowPos(
                        panel,
                        HWND_TOPMOST,
                        rect.left,
                        rect.top,
                        rect.width(),
                        rect.height(),
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    ) != 0
                {
                    visible_mask |= 1 << slot;
                } else {
                    ShowWindow(panel, SW_HIDE);
                    self.note("position failed");
                }
            } else if was_visible {
                crate::widget_extras::hide_for_owner(panel);
                ShowWindow(panel, SW_HIDE);
            }
        }

        let previous_mask = self.last_visible_mask;
        let changed = previous_mask != visible_mask || self.last_rects != rects;
        self.last_visible_mask = visible_mask;
        self.last_rects = rects;
        VISIBLE_PANELS.store(visible_mask, Ordering::Relaxed);

        // Opening the companion closes any normal widget popup.
        if previous_mask == 0 && visible_mask != 0 {
            crate::popup::hide_popup(&self.app);
        }
        for slot in 0..4 {
            if (previous_mask ^ visible_mask) & (1 << slot) != 0 {
                let _ = self.app.emit_to(
                    panel_label(slot),
                    "companion-visible",
                    visible_mask & (1 << slot) != 0,
                );
            }
        }
        if changed {
            self.note(&format!("mask={visible_mask:04b} rects={rects:?}"));
            for slot in 0..4 {
                if visible_mask & (1 << slot) != 0 {
                    self.note(&format!(
                        "slot={slot} {}",
                        crate::win::trace_window(self.panels[slot] as isize)
                    ));
                }
            }
        }
    }

    unsafe fn hide(&mut self) {
        self.last_menu = None;
        self.start_seen_at = None;
        self.transition_started = None;
        self.display([None; 4]);
    }

    /// Which slots have at least one enabled widget assigned (bit per slot).
    fn wanted_slots(&self) -> u8 {
        let store = self.app.state::<Store>();
        let state = store.state.lock().unwrap();
        if !state.settings.dock || !state.settings.start_companion {
            return 0;
        }
        let mut mask = 0u8;
        for widget in &state.widgets {
            let hidden = widget
                .config
                .get("companionHidden")
                .and_then(|v| v.as_bool())
                == Some(true);
            if !widget.enabled || hidden {
                continue;
            }
            if let Some(slot_name) = state.settings.companion_slots.get(&widget.kind) {
                if let Some(slot) = SLOTS.iter().position(|name| *name == slot_name.as_str()) {
                    mask |= 1 << slot;
                }
            }
        }
        mask
    }

    /// One timer tick: find the Start menu (if open) and lay the panels out around it.
    unsafe fn tick(&mut self) {
        if crate::app::EXITING.load(Ordering::SeqCst) {
            self.hide();
            return;
        }
        let wanted = self.wanted_slots();
        if wanted == 0 || IsWindowVisible(self.bar) == 0 {
            self.hide();
            return;
        }

        let foreground = GetForegroundWindow();
        if foreground != self.last_foreground {
            self.last_foreground = foreground;
            self.foreground_kind = shell_window_kind(foreground);
            self.note(&format!(
                "foreground={:x} shell={}",
                foreground as usize,
                match self.foreground_kind {
                    ShellWindow::Start => "start",
                    ShellWindow::Search => "search",
                    ShellWindow::Other => "other",
                }
            ));
        }
        if self.foreground_kind == ShellWindow::Other {
            self.hide();
            return;
        }

        // The AppBar lives on the primary display, so use its native coordinates.
        let screen = Rect {
            left: 0,
            top: 0,
            right: GetSystemMetrics(SM_CXSCREEN),
            bottom: GetSystemMetrics(SM_CYSCREEN),
        };
        let mut bar_rect: RECT = std::mem::zeroed();
        if GetWindowRect(self.bar, &mut bar_rect) == 0 {
            self.hide();
            return;
        }

        let candidate = menu_candidate(foreground, screen);
        let cloaked = cloak_state(foreground);
        let search_proxy =
            self.foreground_kind == ShellWindow::Search && cloaked == Some(CLOAKED_BY_SHELL);

        // Testing showed a cloaked SearchHost foreground "proxy" on ordinary Start opens,
        // followed by the real, visible frame. Don't show until the real frame is visible.
        // A visible SearchHost without that evidence is plain Search, not Start.
        if self.foreground_kind == ShellWindow::Start || search_proxy {
            if self.start_seen_at.is_none() {
                self.note("Start shell transition evidence");
            }
            self.start_seen_at = Some(Instant::now());
        }
        let start_recently_seen = self
            .start_seen_at
            .map(|t| t.elapsed() < Duration::from_millis(750))
            .unwrap_or(false);

        let accepted = match (self.foreground_kind, candidate) {
            (ShellWindow::Start, Some(rect)) if cloaked == Some(NOT_CLOAKED) => Some(rect),
            (ShellWindow::Search, Some(rect)) if cloaked == Some(NOT_CLOAKED) => {
                if self.last_menu.is_some() || start_recently_seen || start_menu_under(rect) {
                    Some(rect)
                } else {
                    None
                }
            }
            _ => None,
        };

        let menu = if let Some(rect) = accepted {
            self.transition_started = None;
            self.last_menu = Some(rect);
            rect
        } else if self.last_menu.is_some()
            && (self.foreground_kind == ShellWindow::Start || search_proxy)
        {
            // During a shell transition Start briefly reports a workspace-sized window with no
            // usable layout. Keep the last valid geometry for a moment instead of flickering.
            if self.transition_started.is_none() {
                self.note("holding last valid layout during shell transition");
            }
            let since = self.transition_started.get_or_insert_with(Instant::now);
            if since.elapsed() > Duration::from_millis(350) {
                self.hide();
                return;
            }
            self.last_menu.unwrap()
        } else {
            self.last_menu = None;
            self.transition_started = None;
            self.display([None; 4]);
            return;
        };

        let mut rects = layout(menu, screen, bar_rect.top);
        for (slot, rect) in rects.iter_mut().enumerate() {
            if wanted & (1 << slot) == 0 {
                *rect = None;
            }
        }
        self.display(rects);
    }
}

/// Panels must never take focus away from Start.
unsafe extern "system" fn panel_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE as LRESULT;
    }
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(panel_proc), COMPANION_ID);
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

fn tick() {
    COMPANION.with(|cell| {
        if let Ok(mut companion) = cell.try_borrow_mut() {
            if let Some(companion) = companion.as_mut() {
                unsafe {
                    companion.tick();
                }
            }
        }
    });
}

unsafe extern "system" fn on_timer(_: HWND, _: u32, _: usize, _: u32) {
    tick();
}

unsafe extern "system" fn on_foreground_change(
    _: *mut core::ffi::c_void,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    tick();
}

/// Create the four hidden panels and start watching for the Start menu.
pub fn install(app: &AppHandle) -> Result<(), String> {
    let bar = app
        .get_webview_window("appbar")
        .ok_or("no appbar")?
        .hwnd()
        .map_err(|e| e.to_string())?
        .0 as HWND;

    let mut panels = [null_mut(); 4];
    for (slot, panel) in panels.iter_mut().enumerate() {
        let window = WebviewWindowBuilder::new(
            app,
            panel_label(slot),
            WebviewUrl::App(format!("index.html?view=companion&slot={slot}").into()),
        )
        .title("Snow Start Companion")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false)
        .visible(false)
        .inner_size(360.0, 300.0)
        .build()
        .map_err(|e| e.to_string())?;
        let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as HWND;
        *panel = hwnd;
        unsafe {
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
            SetWindowLongW(
                hwnd,
                GWL_EXSTYLE,
                ex_style | WS_EX_NOACTIVATE as i32 | WS_EX_TOOLWINDOW as i32,
            );
            if SetWindowSubclass(hwnd, Some(panel_proc), COMPANION_ID, 0) == 0 {
                return Err("companion subclass failed".into());
            }
        }
    }

    unsafe {
        let foreground_hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(on_foreground_change),
            0,
            0,
            WINEVENT_SKIPOWNPROCESS,
        );
        COMPANION.with(|cell| {
            *cell.borrow_mut() = Some(Companion {
                app: app.clone(),
                bar,
                panels,
                foreground_hook,
                last_foreground: null_mut(),
                foreground_kind: ShellWindow::Other,
                last_menu: None,
                start_seen_at: None,
                transition_started: None,
                last_rects: [None; 4],
                last_visible_mask: 0,
            })
        });
        if SetTimer(bar, COMPANION_ID, TICK_MS, Some(on_timer)) == 0 {
            shutdown();
            return Err("companion timer failed".into());
        }
    }
    crate::appbar::layout_note(app, "COMPANION installed independent panels");
    Ok(())
}

/// Stop the timer and hook and hide every panel.
pub fn shutdown() {
    COMPANION.with(|cell| {
        if let Ok(mut slot) = cell.try_borrow_mut() {
            if let Some(mut companion) = slot.take() {
                unsafe {
                    KillTimer(companion.bar, COMPANION_ID);
                    if !companion.foreground_hook.is_null() {
                        UnhookWinEvent(companion.foreground_hook);
                    }
                    companion.hide();
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Geometry measured on a 2560x1440 display with Start open (lab session).
    #[test]
    fn lab_geometry() {
        let screen = Rect {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1440,
        };
        let menu = Rect {
            left: 851,
            top: 462,
            right: 1709,
            bottom: 1352,
        };
        let slots = layout(menu, screen, 1352);
        assert_eq!(
            slots,
            [
                Some(Rect {
                    left: 483,
                    top: 462,
                    right: 843,
                    bottom: 899
                }),
                Some(Rect {
                    left: 483,
                    top: 907,
                    right: 843,
                    bottom: 1344
                }),
                Some(Rect {
                    left: 1717,
                    top: 462,
                    right: 2077,
                    bottom: 1344
                }),
                Some(Rect {
                    left: 851,
                    top: 294,
                    right: 1709,
                    bottom: 454
                }),
            ]
        );
    }
}
