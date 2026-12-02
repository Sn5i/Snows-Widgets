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
/// Most Companion panels (one per widget the user added).
const PANELS: usize = crate::state::COMPANION_MAX;
/// Most panels while the Phone Link panel sits beside Start (there's no room for more).
pub const PHONE_LINK_PANELS: usize = 4;
/// Panels shown: the first `limit` of the Companion list.
fn panel_limit(phone_link: bool) -> usize {
    if phone_link {
        PHONE_LINK_PANELS
    } else {
        PANELS
    }
}
/// Gap between the Start menu, the panels and the screen edges.
const GAP: i32 = 8;
/// Maximum panel width (left and right slots) and height (the slot above Start).
const MAX_SIDE_WIDTH: i32 = 360;
const MAX_ABOVE_HEIGHT: i32 = 160;
/// How often the companion re-checks the Start menu while Start is open or opening.
const TICK_MS: u32 = 30;
/// Re-check rate while nothing is happening. The foreground hook still reacts at once when
/// Start opens, so this slow tick only catches the rare change the hook misses.
const IDLE_TICK_MS: u32 = 250;
/// Current timer interval (so the timer is only re-armed when the rate changes).
static TIMER_MS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(TICK_MS);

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
    slot < PANELS && VISIBLE_PANELS.load(Ordering::Relaxed) & (1 << slot) != 0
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

/// The line Companion panels must stay above: the Snow bar's top while it shows, otherwise the
/// Windows taskbar's (Taskbar mode, where the widgets live inside the taskbar). None: no bar.
fn bar_limit(snow_bar_top: Option<i32>, taskbar_top: Option<i32>) -> Option<i32> {
    snow_bar_top.or(taskbar_top)
}

/// Start menu shapes a panel can snap to (Settings › Companion); none = automatic.
pub const SHAPES: [&str; 7] = [
    "long-left",
    "short-left-top",
    "short-left-bottom",
    "long-right",
    "short-right-top",
    "short-right-bottom",
    "above",
];
/// Shape of the n-th automatic panel (the old fixed spots: two left halves, the right side,
/// above Start, then further out).
const AUTO: [&str; PANELS] = [
    "short-left-top",
    "short-left-bottom",
    "long-right",
    "above",
    "short-left-top",
    "short-left-bottom",
    "short-right-top",
    "short-right-bottom",
];

/// Which shape spots are taken: columns left / right of Start (top half, bottom half) and rows
/// above it. A second panel with the same shape goes one column (or row) further out.
#[derive(Default)]
struct Taken {
    left: Vec<[bool; 2]>,
    right: Vec<[bool; 2]>,
    above: usize,
}

impl Taken {
    fn claim(&mut self, shape: &str, menu: Rect, screen: Rect, bar_top: i32) -> Option<Rect> {
        let fits = |r: Rect| r.usable() && r.intersect(screen) == r;
        let top = menu.top.max(screen.top + GAP);
        let bottom = menu.bottom.min(bar_top - GAP);
        let middle = top + (bottom - top - GAP) / 2;
        if shape == "above" {
            let mut low = menu.top - GAP;
            for row in 0..PANELS {
                let h = MAX_ABOVE_HEIGHT.min(low - screen.top - GAP);
                let r = Rect {
                    left: menu.left,
                    top: low - h,
                    right: menu.right,
                    bottom: low,
                };
                if row >= self.above {
                    if !fits(r) {
                        return None;
                    }
                    self.above = row + 1;
                    return Some(r);
                }
                low = r.top - GAP;
            }
            return None;
        }
        let left_side = shape.contains("left");
        let halves: &[usize] = if shape.starts_with("long") {
            &[0, 1]
        } else if shape.ends_with("top") {
            &[0]
        } else {
            &[1]
        };
        let (ytop, ybottom) = match halves {
            [0, 1] => (top, bottom),
            [0] => (top, middle),
            _ => (middle + GAP, bottom),
        };
        let cols = if left_side {
            &mut self.left
        } else {
            &mut self.right
        };
        // Inner edge of the next column out.
        let mut edge = if left_side {
            menu.left - GAP
        } else {
            menu.right + GAP
        };
        for c in 0..PANELS {
            if cols.len() <= c {
                cols.push([false; 2]);
            }
            let r = if left_side {
                let w = MAX_SIDE_WIDTH.min(edge - screen.left - GAP);
                Rect {
                    left: edge - w,
                    top: ytop,
                    right: edge,
                    bottom: ybottom,
                }
            } else {
                let w = MAX_SIDE_WIDTH.min(screen.right - GAP - edge);
                Rect {
                    left: edge,
                    top: ytop,
                    right: edge + w,
                    bottom: ybottom,
                }
            };
            if halves.iter().all(|&h| !cols[c][h]) {
                if !fits(r) {
                    return None;
                }
                for &h in halves {
                    cols[c][h] = true;
                }
                return Some(r);
            }
            edge = if left_side {
                r.left - GAP
            } else {
                r.right + GAP
            };
        }
        None
    }
}

/// Where every panel goes: panels with a chosen shape first, then the automatic ones around
/// them, then panels dragged somewhere (`custom`, by widget type, thousandths of the screen).
fn arrange(
    keys: &[String],
    shapes: &std::collections::BTreeMap<String, String>,
    custom: &std::collections::BTreeMap<String, [i32; 2]>,
    menu: Rect,
    screen: Rect,
    bar_top: i32,
) -> [Option<Rect>; PANELS] {
    let mut out = [None; PANELS];
    let mut taken = Taken::default();
    let shape_of = |k: &String| {
        shapes
            .get(k)
            .map(|s| s.as_str())
            .filter(|s| SHAPES.contains(s))
    };
    for (i, k) in keys.iter().enumerate().take(PANELS) {
        if let Some(shape) = shape_of(k) {
            out[i] = taken.claim(shape, menu, screen, bar_top);
        }
    }
    let mut auto = 0;
    for (i, k) in keys.iter().enumerate().take(PANELS) {
        if shape_of(k).is_none() && !custom.contains_key(k) {
            // Its usual spot, or the next one that still has room.
            out[i] = (0..PANELS)
                .find_map(|n| taken.claim(AUTO[(auto + n) % PANELS], menu, screen, bar_top));
            auto += 1;
        }
    }
    let top = menu.top.max(screen.top + GAP);
    let half = ((menu.bottom.min(bar_top - GAP) - top - GAP) / 2).max(200);
    for (i, k) in keys.iter().enumerate().take(PANELS) {
        if shape_of(k).is_none() {
            if let Some(pos) = custom.get(k) {
                out[i] = Some(place_free(*pos, (MAX_SIDE_WIDTH, half), screen, bar_top));
            }
        }
    }
    out
}

/// A panel the user dragged: its top-left corner at `pos` (thousandths of the screen), kept on
/// screen and above the taskbar.
fn place_free(pos: [i32; 2], (w, h): (i32, i32), screen: Rect, bar_top: i32) -> Rect {
    let [x, y] = pos;
    let bottom_limit = bar_top.min(screen.bottom) - GAP;
    let left = (screen.left + (x as i64 * screen.width() as i64 / 1000) as i32).clamp(
        screen.left + GAP,
        (screen.right - GAP - w).max(screen.left + GAP),
    );
    let top = (screen.top + (y as i64 * screen.height() as i64 / 1000) as i32)
        .clamp(screen.top + GAP, (bottom_limit - h).max(screen.top + GAP));
    Rect {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}

/// The last real Start menu rectangle (saved to companion-menu.json so the settings sketch
/// matches this PC even before Start is opened again).
/// The whole Start area and its pieces (the menu, the phone panel...).
type MenuShape = (Rect, Vec<Rect>);

fn menu_cell() -> &'static std::sync::Mutex<Option<MenuShape>> {
    static M: std::sync::OnceLock<std::sync::Mutex<Option<MenuShape>>> = std::sync::OnceLock::new();
    M.get_or_init(|| std::sync::Mutex::new(None))
}

fn rect_json(r: Rect) -> String {
    format!("[{},{},{},{}]", r.left, r.top, r.right, r.bottom)
}

/// companion-menu.json: `{"menu":[l,t,r,b],"parts":[[...],...]}` (older builds: just `[l,t,r,b]`).
fn parse_menu(text: &str) -> Option<MenuShape> {
    let to_rect = |a: [i32; 4]| Rect {
        left: a[0],
        top: a[1],
        right: a[2],
        bottom: a[3],
    };
    if let Ok(a) = serde_json::from_str::<[i32; 4]>(text) {
        let r = to_rect(a);
        return Some((r, vec![r]));
    }
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let menu = to_rect(serde_json::from_value(v["menu"].clone()).ok()?);
    let parts = serde_json::from_value::<Vec<[i32; 4]>>(v["parts"].clone())
        .map(|p| p.into_iter().map(to_rect).collect())
        .unwrap_or_else(|_| vec![menu]);
    Some((menu, parts))
}

fn menu_file(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("companion-menu.json"))
}

fn remember_menu(app: &AppHandle, rect: Rect, parts: &[Rect]) {
    let mut cell = menu_cell().lock().unwrap();
    if cell.as_ref().map(|(r, p)| (*r, p.as_slice())) == Some((rect, parts)) {
        return;
    }
    *cell = Some((rect, parts.to_vec()));
    if let Some(f) = menu_file(app) {
        let list: Vec<String> = parts.iter().map(|r| rect_json(*r)).collect();
        let _ = std::fs::write(
            f,
            format!(
                "{{\"menu\":{},\"parts\":[{}]}}",
                rect_json(rect),
                list.join(",")
            ),
        );
    }
}

/// Screen, taskbar and Start menu of the main display, plus each panel's default spot, for the
/// Settings › Companion sketch. Uses the real Start menu once it has been opened.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub screen: [i32; 2],
    pub bar_top: i32,
    pub menu: [i32; 4],
    /// true when `menu` was measured (Start was opened), false when estimated
    pub measured: bool,
    /// The pieces of Start when measured: the menu and, beside it, the phone panel (Phone Link).
    pub parts: Vec<[i32; 4]>,
    /// Where each Companion panel goes right now (shapes, automatic spots, dragged spots).
    pub panels: Vec<Option<[i32; 4]>>,
    /// Drop zones: every Start shape when nothing else is there.
    pub zones: Vec<(String, [i32; 4])>,
}

pub fn preview(app: &AppHandle) -> Preview {
    unsafe {
        let screen = Rect {
            left: 0,
            top: 0,
            right: GetSystemMetrics(SM_CXSCREEN),
            bottom: GetSystemMetrics(SM_CYSCREEN),
        };
        let mut work: RECT = std::mem::zeroed();
        let bar_top =
            if SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0) != 0
                && work.bottom < screen.bottom
            {
                work.bottom
            } else {
                screen.bottom - 48
            };
        let mut saved = menu_cell().lock().unwrap().clone();
        if saved.is_none() {
            saved = menu_file(app)
                .and_then(|f| std::fs::read_to_string(f).ok())
                .and_then(|t| parse_menu(&t))
                .filter(|(r, _)| {
                    r.width() > 0 && r.right <= screen.right && r.bottom <= screen.bottom
                });
        }
        let measured = saved.is_some();
        let parts: Vec<[i32; 4]> = saved
            .as_ref()
            .map(|(_, p)| {
                p.iter()
                    .map(|r| [r.left, r.top, r.right, r.bottom])
                    .collect()
            })
            .unwrap_or_default();
        let saved = saved.map(|(r, _)| r);
        // Windows 11's centered Start menu (measured: about 858 x 882 logical px, 8 px above the taskbar).
        let menu = saved.unwrap_or_else(|| {
            use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, LOGPIXELSX};
            let dc = GetDC(null_mut());
            let dpi = if dc.is_null() {
                96
            } else {
                GetDeviceCaps(dc, LOGPIXELSX as i32)
            };
            if !dc.is_null() {
                ReleaseDC(null_mut(), dc);
            }
            let scale = dpi.max(96) as f64 / 96.0;
            let (w, h) = ((858.0 * scale) as i32, (882.0 * scale) as i32);
            let bottom = bar_top - (8.0 * scale) as i32;
            Rect {
                left: (screen.right - w) / 2,
                top: bottom - h,
                right: (screen.right + w) / 2,
                bottom,
            }
        });
        // Phone Link on: the menu moves left and the phone panel sits beside it.
        let phone_on = app
            .state::<Store>()
            .state
            .lock()
            .unwrap()
            .settings
            .companion_phone_link;
        let (menu, parts) = if phone_on {
            let (area, pieces) = with_phone(menu);
            (
                area,
                pieces
                    .iter()
                    .map(|r| [r.left, r.top, r.right, r.bottom])
                    .collect(),
            )
        } else {
            (menu, parts)
        };
        Preview {
            screen: [screen.right, screen.bottom],
            bar_top,
            menu: [menu.left, menu.top, menu.right, menu.bottom],
            measured,
            parts,
            panels: {
                let (keys, shapes, custom) = {
                    let store = app.state::<Store>();
                    let state = store.state.lock().unwrap();
                    let ids = state.settings.companion_widgets.clone().unwrap_or_default();
                    let keys: Vec<String> = crate::state::companion_panels(&ids, &state.widgets)
                        .into_iter()
                        .take(panel_limit(state.settings.companion_phone_link))
                        .map(|(k, _)| k)
                        .collect();
                    (
                        keys,
                        state.settings.companion_shapes.clone(),
                        state.settings.companion_positions.clone(),
                    )
                };
                arrange(&keys, &shapes, &custom, menu, screen, bar_top)
                    .iter()
                    .map(|r| r.map(|r| [r.left, r.top, r.right, r.bottom]))
                    .collect()
            },
            zones: SHAPES
                .iter()
                .filter_map(|s| {
                    Taken::default()
                        .claim(s, menu, screen, bar_top)
                        .map(|r| (s.to_string(), [r.left, r.top, r.right, r.bottom]))
                })
                .collect(),
        }
    }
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

/// Which shell program owns each process id (looked up once per process).
fn pid_kind(pid: u32, hwnd: HWND) -> ShellWindow {
    thread_local! {
        static KINDS: RefCell<std::collections::HashMap<u32, ShellWindow>> = RefCell::new(Default::default());
    }
    KINDS.with(|k| {
        *k.borrow_mut()
            .entry(pid)
            .or_insert_with(|| unsafe { shell_window_kind(hwnd) })
    })
}

/// Every visible Start window: the menu and the phone panel next to it (Phone Link). With the
/// phone panel on, Start moves left while the search window that often has focus stays in the
/// middle, so measuring only the focused window put panels on top of the phone panel.
/// Walks with FindWindowEx: EnumWindows leaves out Start's modern (CoreWindow) windows.
/// Also returns a line per Start / Search window seen, for the log.
unsafe fn start_windows(screen: Rect) -> (Vec<Rect>, Vec<String>) {
    let mut parts = Vec::new();
    let mut seen = Vec::new();
    let mut hwnd: HWND = null_mut();
    for _ in 0..4096 {
        hwnd = FindWindowExW(null_mut(), hwnd, std::ptr::null(), std::ptr::null());
        if hwnd.is_null() {
            break;
        }
        if IsWindowVisible(hwnd) == 0 {
            continue;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let kind = pid_kind(pid, hwnd);
        if kind == ShellWindow::Other {
            continue;
        }
        let Some(rect) = window_rect(hwnd) else {
            continue;
        };
        let cloak = cloak_state(hwnd);
        seen.push(format!(
            "{}:{},{},{},{}{}",
            if kind == ShellWindow::Start {
                "start"
            } else {
                "search"
            },
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            if cloak == Some(NOT_CLOAKED) {
                ""
            } else {
                " cloaked"
            }
        ));
        if kind == ShellWindow::Start && cloak == Some(NOT_CLOAKED) {
            if let Some(r) = menu_candidate(hwnd, screen) {
                parts.push(r);
            }
        }
    }
    parts.sort_by_key(|r| (r.left, r.top));
    parts.dedup();
    (parts, seen)
}

/// Start with the Phone Link panel on its right. Windows reports only the centred menu box, but
/// draws the menu shifted left and the phone panel beside it, the pair centred where the menu
/// was. Sizes measured on PC 2 (1920x1080): menu 858 px wide, phone panel 278 px, gap 6 px.
fn with_phone(menu: Rect) -> (Rect, Vec<Rect>) {
    // Windows' 858 px box has an invisible border: the visible menu is about 840 px, and the
    // pair (menu + gap + phone) is about 1124 px. Scale by the measured width for other DPIs.
    let w = menu.width();
    let extra = w * 266 / 858;
    let visible = w * 840 / 858;
    let gap = (w * 6 / 858).max(4);
    let area = Rect {
        left: menu.left - extra / 2,
        top: menu.top,
        right: menu.right + (extra - extra / 2),
        bottom: menu.bottom,
    };
    let start = Rect {
        left: area.left,
        top: menu.top,
        right: area.left + visible,
        bottom: menu.bottom,
    };
    let panel = Rect {
        left: start.right + gap,
        top: menu.top,
        right: area.right,
        bottom: menu.bottom,
    };
    (area, vec![start, panel])
}

fn union(a: Rect, b: Rect) -> Rect {
    Rect {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    }
}

/// The Start area: the window we accepted plus the Start windows that touch or overlap it.
fn whole_start(accepted: Rect, starts: &[Rect]) -> (Rect, Vec<Rect>) {
    const TOUCH: i32 = 48;
    let mut area = accepted;
    let mut parts: Vec<Rect> = Vec::new();
    // Grow until nothing more joins (the phone panel touches the menu, not the search box).
    loop {
        let before = parts.len();
        for r in starts {
            let near = r.left <= area.right + TOUCH
                && r.right >= area.left - TOUCH
                && r.top <= area.bottom + TOUCH
                && r.bottom >= area.top - TOUCH;
            if near && !parts.contains(r) {
                parts.push(*r);
                area = union(area, *r);
            }
        }
        if parts.len() == before {
            break;
        }
    }
    if parts.is_empty() {
        parts.push(accepted);
    }
    parts.sort_by_key(|r| (r.left, r.top));
    (area, parts)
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
    /// One WebView per panel, created when a widget is added (null = not created yet).
    panels: [HWND; PANELS],
    foreground_hook: *mut core::ffi::c_void,
    last_foreground: HWND,
    foreground_kind: ShellWindow,
    /// Last Start-menu rectangle we accepted.
    last_menu: Option<Rect>,
    /// When we last saw evidence that Start is opening.
    start_seen_at: Option<Instant>,
    /// When the current shell transition began (we keep the old layout briefly).
    transition_started: Option<Instant>,
    /// When the foreground window last changed (keeps the fast tick for a moment).
    foreground_changed_at: Option<Instant>,
    last_rects: [Option<Rect>; PANELS],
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
    unsafe fn display(&mut self, rects: [Option<Rect>; PANELS]) {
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
        for slot in 0..PANELS {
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
            for slot in 0..PANELS {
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
        self.display([None; PANELS]);
    }

    /// Settings › Companion placement, by widget type: chosen Start shapes and dragged spots
    /// ([x, y] in thousandths of the screen).
    fn placement(
        &self,
    ) -> (
        std::collections::BTreeMap<String, String>,
        std::collections::BTreeMap<String, [i32; 2]>,
        bool,
    ) {
        let store = self.app.state::<Store>();
        let state = store.state.lock().unwrap();
        (
            state.settings.companion_shapes.clone(),
            state.settings.companion_positions.clone(),
            state.settings.companion_phone_link,
        )
    }

    /// The Companion's panels (panel `i` shows the widgets of type `keys[i]`, as tabs) and which
    /// panels to show (bit per panel: at least one of its widgets is on).
    fn entries(&self) -> (Vec<String>, u8) {
        let store = self.app.state::<Store>();
        let state = store.state.lock().unwrap();
        let ids = state.settings.companion_widgets.clone().unwrap_or_else(|| {
            crate::state::companion_from_slots(&state.settings.companion_slots, &state.widgets)
        });
        let mut panels = crate::state::companion_panels(&ids, &state.widgets);
        panels.truncate(panel_limit(state.settings.companion_phone_link));
        let keys: Vec<String> = panels.iter().map(|(kind, _)| kind.clone()).collect();
        if !state.settings.dock || !state.settings.start_companion {
            return (keys, 0);
        }
        let mut mask = 0u8;
        for (i, (_, members)) in panels.iter().take(PANELS).enumerate() {
            if members
                .iter()
                .any(|id| state.widgets.iter().any(|w| &w.id == id && w.enabled))
            {
                mask |= 1 << i;
            }
        }
        (keys, mask)
    }

    /// Create the WebViews for panels that don't exist yet (a widget was added).
    unsafe fn ensure_panels(&mut self, count: usize) {
        for slot in 0..count.min(PANELS) {
            if self.panels[slot].is_null() {
                match create_panel(&self.app, slot) {
                    Ok(hwnd) => self.panels[slot] = hwnd,
                    Err(e) => self.note(&format!("panel {slot} failed: {e}")),
                }
            }
        }
    }

    /// One timer tick: find the Start menu (if open) and lay the panels out around it.
    unsafe fn tick(&mut self) {
        if crate::app::EXITING.load(Ordering::SeqCst) {
            self.hide();
            return;
        }
        let (ids, wanted) = self.entries();
        // The Snow bar while it shows; in Taskbar mode (v0.9) it is hidden and the widgets live in
        // the Windows taskbar, so panels stay above that instead. `entries` already returns 0 when
        // no bar is in use (Floating / hidden).
        let snow_bar_top = (IsWindowVisible(self.bar) != 0)
            .then(|| window_rect(self.bar).map(|r| r.top))
            .flatten();
        let class: Vec<u16> = "Shell_TrayWnd ".encode_utf16().collect();
        let taskbar = FindWindowW(class.as_ptr(), std::ptr::null());
        let taskbar_top = (!taskbar.is_null() && IsWindowVisible(taskbar) != 0)
            .then(|| window_rect(taskbar).map(|r| r.top))
            .flatten();
        let Some(bar_top) = bar_limit(snow_bar_top, taskbar_top) else {
            self.hide();
            return;
        };
        if wanted == 0 {
            self.hide();
            return;
        }

        let foreground = GetForegroundWindow();
        if foreground != self.last_foreground {
            self.last_foreground = foreground;
            self.foreground_changed_at = Some(Instant::now());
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
            let (starts, seen) = start_windows(screen);
            let (rect, parts) = whole_start(rect, &starts);
            if self.last_menu != Some(rect) {
                self.note(&format!(
                    "start area={rect:?} parts={parts:?} windows=[{}]",
                    seen.join(" ")
                ));
            }
            self.last_menu = Some(rect);
            remember_menu(&self.app, rect, &parts);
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
            self.display([None; PANELS]);
            return;
        };

        self.ensure_panels(ids.len());
        let (shapes, custom, phone) = self.placement();
        let menu = if phone { with_phone(menu).0 } else { menu };
        let mut rects = arrange(&ids, &shapes, &custom, menu, screen, bar_top);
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
                    companion.pace_timer();
                }
            }
        }
    });
}

impl Companion {
    /// Tick fast (30 ms) only while Start is open, opening or just changed; otherwise 250 ms.
    unsafe fn pace_timer(&mut self) {
        let busy = self.last_menu.is_some()
            || self.last_visible_mask != 0
            || self.transition_started.is_some()
            || self
                .foreground_changed_at
                .map(|t| t.elapsed() < Duration::from_millis(1500))
                .unwrap_or(false)
            || self
                .start_seen_at
                .map(|t| t.elapsed() < Duration::from_millis(1500))
                .unwrap_or(false);
        let want = if busy { TICK_MS } else { IDLE_TICK_MS };
        if TIMER_MS.swap(want, Ordering::Relaxed) != want {
            SetTimer(self.bar, COMPANION_ID, want, Some(on_timer));
        }
    }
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

/// Create one hidden panel WebView (it never takes focus from Start).
fn create_panel(app: &AppHandle, slot: usize) -> Result<HWND, String> {
    {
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
        Ok(hwnd)
    }
}

/// Start watching for the Start menu. Panels are created for the widgets in the Companion.
pub fn install(app: &AppHandle) -> Result<(), String> {
    let bar = app
        .get_webview_window("appbar")
        .ok_or("no appbar")?
        .hwnd()
        .map_err(|e| e.to_string())?
        .0 as HWND;
    let count = {
        let store = app.state::<Store>();
        let state = store.state.lock().unwrap();
        state
            .settings
            .companion_widgets
            .as_ref()
            .map(|l| crate::state::companion_panels(l, &state.widgets).len())
            .unwrap_or(4)
    };
    let mut panels = [null_mut(); PANELS];
    for (slot, panel) in panels.iter_mut().enumerate().take(count.min(PANELS)) {
        *panel = create_panel(app, slot)?;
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
                foreground_changed_at: None,
                last_rects: [None; PANELS],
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

    fn keys(k: &[&str]) -> Vec<String> {
        k.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn panels_stay_above_the_windows_taskbar_in_taskbar_mode() {
        // v0.9 Taskbar mode: the Snow bar is hidden, the Companion must still run.
        assert_eq!(bar_limit(None, Some(1392)), Some(1392));
        // Snow bar mode: the Snow bar sits above the taskbar and is the limit.
        assert_eq!(bar_limit(Some(1352), Some(1392)), Some(1352));
        assert_eq!(bar_limit(None, None), None);
    }
    const SCREEN: Rect = Rect {
        left: 0,
        top: 0,
        right: 2560,
        bottom: 1440,
    };
    /// Start menu measured on a 2560x1440 display (lab session).
    const MENU: Rect = Rect {
        left: 851,
        top: 462,
        right: 1709,
        bottom: 1352,
    };

    #[test]
    fn custom_positions_stay_on_screen() {
        let mut custom = std::collections::BTreeMap::new();
        custom.insert("folder".to_string(), [500, 250]);
        custom.insert("obs".to_string(), [990, 990]); // too far: clamped inside
        let rects = arrange(
            &keys(&["folder", "twitch", "obs"]),
            &Default::default(),
            &custom,
            MENU,
            SCREEN,
            1352,
        );
        let r0 = rects[0].unwrap();
        assert_eq!((r0.left, r0.top, r0.width()), (1280, 360, MAX_SIDE_WIDTH));
        let r2 = rects[2].unwrap();
        assert!(r2.right <= 2560 - GAP && r2.bottom <= 1352 - GAP);
        // twitch was not moved: it gets the first automatic spot (upper-left)
        assert_eq!(rects[1].unwrap().right, MENU.left - GAP);
    }

    #[test]
    fn shapes_and_stacking() {
        let mut shapes = std::collections::BTreeMap::new();
        shapes.insert("obs".to_string(), "long-left".to_string());
        shapes.insert("chat".to_string(), "long-left".to_string());
        shapes.insert("ram".to_string(), "short-right-bottom".to_string());
        let rects = arrange(
            &keys(&["obs", "chat", "ram", "folder"]),
            &shapes,
            &Default::default(),
            MENU,
            SCREEN,
            1352,
        );
        let (obs, chat, ram, folder) = (
            rects[0].unwrap(),
            rects[1].unwrap(),
            rects[2].unwrap(),
            rects[3].unwrap(),
        );
        // long-left: full height next to Start; the second long-left goes one column further out
        assert_eq!((obs.right, obs.top, obs.bottom), (843, 462, 1344));
        assert_eq!(chat.right, obs.left - GAP);
        // short-right-bottom: lower half on the right
        assert_eq!((ram.left, ram.top, ram.bottom), (1717, 907, 1344));
        // the automatic panel takes the first free spot (left top is taken, so further out)
        assert!(folder.right <= chat.left - GAP || folder.left >= ram.left);
    }

    /// Phone Link: the search window (accepted) stays centred, Start and the phone panel moved
    /// left. The Start area must cover both, and the right column starts after the phone panel.
    #[test]
    fn phone_panel_joins_the_start_area() {
        let search = Rect {
            left: 531,
            top: 102,
            right: 1389,
            bottom: 992,
        };
        let menu = Rect {
            left: 398,
            top: 112,
            right: 1230,
            bottom: 976,
        };
        let phone = Rect {
            left: 1236,
            top: 112,
            right: 1512,
            bottom: 976,
        };
        let far = Rect {
            left: 10,
            top: 10,
            right: 300,
            bottom: 300,
        }; // unrelated, not joined
        let (area, parts) = whole_start(search, &[phone, menu, far]);
        assert_eq!(
            area,
            Rect {
                left: 398,
                top: 102,
                right: 1512,
                bottom: 992
            }
        );
        assert_eq!(parts, vec![menu, phone]);
        let screen = Rect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let rects = arrange(
            &keys(&["a", "b", "c"]),
            &Default::default(),
            &Default::default(),
            area,
            screen,
            1032,
        );
        // nothing overlaps the phone panel
        for r in rects.iter().flatten() {
            assert!(r.right <= area.left || r.left >= area.right || r.bottom <= area.top);
        }
    }

    /// PC 2 with the phone panel: Windows reported 531..1389, the screen showed the menu at
    /// about 402..1242 and the phone panel at about 1248..1526.
    #[test]
    fn phone_link_shape() {
        let (area, parts) = with_phone(Rect {
            left: 531,
            top: 102,
            right: 1389,
            bottom: 992,
        });
        assert!(
            (area.left - 402).abs() <= 6 && (area.right - 1526).abs() <= 6,
            "{area:?}"
        );
        assert!((parts[0].width() - 840).abs() <= 2);
        assert!((parts[1].left - 1248).abs() <= 6 && parts[1].right == area.right);
    }

    #[test]
    fn old_and_new_menu_files() {
        let (m, p) = parse_menu("[851,462,1709,1352]").unwrap();
        assert_eq!((m.left, p.len()), (851, 1));
        let (m, p) = parse_menu(
            r#"{"menu":[398,102,1512,992],"parts":[[398,112,1230,976],[1236,112,1512,976]]}"#,
        )
        .unwrap();
        assert_eq!((m.right, p.len(), p[1].left), (1512, 2, 1236));
    }

    /// The automatic spots are the same as before shapes existed.
    #[test]
    fn lab_geometry() {
        let rects = arrange(
            &keys(&["a", "b", "c", "d"]),
            &Default::default(),
            &Default::default(),
            MENU,
            SCREEN,
            1352,
        );
        assert_eq!(
            rects[..4],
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
