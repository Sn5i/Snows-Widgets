//! Start companion: independent, pre-created WebViews; no AppBar registration or shell injection.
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
const ID: usize = 0x534e434f;
const SLOTS: [&str; 4] = ["upper-left", "lower-left", "right", "above"];
static VISIBLE: AtomicU8 = AtomicU8::new(0);
pub fn active() -> bool {
    VISIBLE.load(Ordering::Relaxed) != 0
}
pub fn visible(slot: usize) -> bool {
    slot < 4 && VISIBLE.load(Ordering::Relaxed) & (1 << slot) != 0
}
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
// WinEvent callback is delivered on the installing thread (OUTOFCONTEXT).
#[link(name = "user32")]
extern "system" {
    fn SetWinEventHook(
        min: u32,
        max: u32,
        module: *mut core::ffi::c_void,
        cb: Option<
            unsafe extern "system" fn(*mut core::ffi::c_void, u32, HWND, i32, i32, u32, u32),
        >,
        pid: u32,
        tid: u32,
        flags: u32,
    ) -> *mut core::ffi::c_void;
    fn UnhookWinEvent(h: *mut core::ffi::c_void) -> i32;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct R {
    l: i32,
    t: i32,
    r: i32,
    b: i32,
}
impl R {
    fn w(self) -> i32 {
        self.r - self.l
    }
    fn h(self) -> i32 {
        self.b - self.t
    }
    fn usable(self) -> bool {
        self.w() >= 150 && self.h() >= 85
    }
    fn intersect(self, o: R) -> R {
        R {
            l: self.l.max(o.l),
            t: self.t.max(o.t),
            r: self.r.min(o.r),
            b: self.b.min(o.b),
        }
    }
}
impl From<RECT> for R {
    fn from(v: RECT) -> Self {
        Self {
            l: v.left,
            t: v.top,
            r: v.right,
            b: v.bottom,
        }
    }
}
fn layout(menu: R, screen: R, bar_top: i32) -> [Option<R>; 4] {
    let g = 8;
    let top = menu.t.max(screen.t + g);
    let bottom = menu.b.min(bar_top - g);
    let mid = top + (bottom - top - g) / 2;
    let lw = 360.min(menu.l - screen.l - 2 * g);
    let rw = 360.min(screen.r - menu.r - 2 * g);
    let ah = 160.min(menu.t - screen.t - 2 * g);
    let rects = [
        R {
            l: menu.l - g - lw,
            t: top,
            r: menu.l - g,
            b: mid,
        },
        R {
            l: menu.l - g - lw,
            t: mid + g,
            r: menu.l - g,
            b: bottom,
        },
        R {
            l: menu.r + g,
            t: top,
            r: menu.r + g + rw,
            b: bottom,
        },
        R {
            l: menu.l,
            t: menu.t - g - ah,
            r: menu.r,
            b: menu.t - g,
        },
    ];
    rects.map(|r| {
        let i = r.intersect(menu);
        if r.usable() && i.w().min(i.h()) <= 0 && r.intersect(screen) == r {
            Some(r)
        } else {
            None
        }
    })
}
#[derive(PartialEq, Eq, Copy, Clone)]
enum Shell {
    Other,
    Start,
    Search,
}
unsafe fn shell(h: HWND) -> Shell {
    if h.is_null() {
        return Shell::Other;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    if pid == 0 {
        return Shell::Other;
    }
    let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if p.is_null() {
        return Shell::Other;
    }
    let mut buf = [0u16; 1024];
    let mut n = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut n);
    CloseHandle(p);
    if ok == 0 {
        return Shell::Other;
    }
    let path = String::from_utf16_lossy(&buf[..n as usize]).to_ascii_lowercase();
    match path.rsplit('\\').next().unwrap_or("") {
        "startmenuexperiencehost.exe" => Shell::Start,
        "searchhost.exe" | "searchapp.exe" => Shell::Search,
        _ => Shell::Other,
    }
}
unsafe fn rect(h: HWND) -> Option<R> {
    let mut r: RECT = std::mem::zeroed();
    if DwmGetWindowAttribute(
        h,
        9,
        (&mut r as *mut RECT).cast(),
        std::mem::size_of::<RECT>() as u32,
    ) != 0
        && GetWindowRect(h, &mut r) == 0
    {
        return None;
    }
    Some(r.into())
}
unsafe fn cloak(h: HWND) -> Option<u32> {
    let mut c = 0u32;
    if DwmGetWindowAttribute(h, 14, (&mut c as *mut u32).cast(), 4) == 0 {
        Some(c)
    } else {
        None
    }
}
unsafe fn candidate(h: HWND, screen: R) -> Option<R> {
    if h.is_null() || IsIconic(h) != 0 || IsWindowVisible(h) == 0 {
        return None;
    }
    let r = rect(h)?.intersect(screen);
    if r.w() < 180 || r.h() < 180 || r.w() >= screen.w() - 4 {
        return None;
    }
    Some(r)
}
// When the foreground SearchHost is cloaked, the menu itself may be owned by Start.
// Check the actual hit window, not merely the foreground class or localized title.
unsafe fn start_hit(r: R) -> bool {
    let hit = GetAncestor(
        WindowFromPoint(POINT {
            x: r.l + r.w() / 2,
            y: r.t + r.h() / 2,
        }),
        GA_ROOT,
    );
    shell(hit) == Shell::Start
}
struct Companion {
    app: AppHandle,
    bar: HWND,
    panels: [HWND; 4],
    hook: *mut core::ffi::c_void,
    last_fg: HWND,
    identity: Shell,
    last_menu: Option<R>,
    start_hint: Option<Instant>,
    transition: Option<Instant>,
    last_rects: [Option<R>; 4],
    last_mask: u8,
}
thread_local! {static C:RefCell<Option<Companion>>=const{RefCell::new(None)};}
fn label(i: usize) -> String {
    format!("companion-{i}")
}
impl Companion {
    fn note(&self, s: &str) {
        crate::appbar::layout_note(&self.app, &format!("COMPANION {s}"));
    }
    unsafe fn display(&mut self, rects: [Option<R>; 4]) {
        let mut mask = 0u8;
        for (i, r) in rects.into_iter().enumerate() {
            let h = self.panels[i];
            if h.is_null() {
                continue;
            }
            let was = self.last_mask & (1 << i) != 0;
            if let Some(r) = r {
                if !was || self.last_rects[i] != Some(r) {
                    if SetWindowPos(
                        h,
                        HWND_TOPMOST,
                        r.l,
                        r.t,
                        r.w(),
                        r.h(),
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    ) != 0
                    {
                        mask |= 1 << i;
                    } else {
                        ShowWindow(h, SW_HIDE);
                        self.note("position failed");
                    }
                } else {
                    mask |= 1 << i;
                }
            } else if was {
                crate::widget_extras::hide_for_owner(h);
                ShowWindow(h, SW_HIDE);
            }
        }
        let old = self.last_mask;
        let changed = old != mask || self.last_rects != rects;
        self.last_mask = mask;
        self.last_rects = rects;
        VISIBLE.store(mask, Ordering::Relaxed);
        if old == 0 && mask != 0 {
            crate::hide_popup(&self.app);
        }
        for i in 0..4 {
            if (old ^ mask) & (1 << i) != 0 {
                let _ = self
                    .app
                    .emit_to(label(i), "companion-visible", mask & (1 << i) != 0);
            }
        }
        if changed {
            self.note(&format!("mask={mask:04b} rects={rects:?}"));
            for i in 0..4 {
                if mask & (1 << i) != 0 {
                    self.note(&format!(
                        "slot={i} {}",
                        crate::win::trace_window(self.panels[i] as isize)
                    ));
                }
            }
        }
    }
    unsafe fn hide(&mut self) {
        self.last_menu = None;
        self.start_hint = None;
        self.transition = None;
        self.display([None; 4]);
    }
    unsafe fn tick(&mut self) {
        if crate::EXITING.load(std::sync::atomic::Ordering::SeqCst) {
            self.hide();
            return;
        }
        let mask = {
            let store = self.app.state::<Store>();
            let s = store.state.lock().unwrap();
            if !s.settings.dock || !s.settings.start_companion {
                0
            } else {
                let mut mask = 0u8;
                for w in &s.widgets {
                    if !w.enabled
                        || w.config.get("companionHidden").and_then(|v| v.as_bool()) == Some(true)
                    {
                        continue;
                    }
                    if let Some(slot) = s.settings.companion_slots.get(&w.kind) {
                        if let Some(i) = SLOTS.iter().position(|x| *x == slot.as_str()) {
                            mask |= 1 << i;
                        }
                    }
                }
                mask
            }
        };
        if mask == 0 || IsWindowVisible(self.bar) == 0 {
            self.hide();
            return;
        }
        let fg = GetForegroundWindow();
        if fg != self.last_fg {
            self.last_fg = fg;
            self.identity = shell(fg);
            self.note(&format!(
                "foreground={:x} shell={}",
                fg as usize,
                match self.identity {
                    Shell::Start => "start",
                    Shell::Search => "search",
                    Shell::Other => "other",
                }
            ));
        }
        if self.identity == Shell::Other {
            self.hide();
            return;
        }
        // The validated AppBar is on the primary display. Match its native coordinates.
        let screen = R {
            l: 0,
            t: 0,
            r: GetSystemMetrics(SM_CXSCREEN),
            b: GetSystemMetrics(SM_CYSCREEN),
        };
        let mut bar: RECT = std::mem::zeroed();
        if GetWindowRect(self.bar, &mut bar) == 0 {
            self.hide();
            return;
        }
        let geom = candidate(fg, screen);
        let cloaked = cloak(fg);
        // Lab 3 saw a cloaked SearchHost foreground proxy on ordinary Start opens,
        // followed by its visible frame. Do not show until the real frame is visible.
        // A direct, already-visible SearchHost without this evidence is not Start.
        if self.identity == Shell::Start || (self.identity == Shell::Search && cloaked == Some(2)) {
            if self.start_hint.is_none() {
                self.note("Start shell transition evidence");
            }
            self.start_hint = Some(Instant::now());
        }
        let hinted = self
            .start_hint
            .map(|t| t.elapsed() < Duration::from_millis(750))
            .unwrap_or(false);
        let accepted = match (self.identity, geom) {
            (Shell::Start, Some(r)) if cloaked == Some(0) => Some(r),
            (Shell::Search, Some(r)) if cloaked == Some(0) => {
                if self.last_menu.is_some() || hinted || start_hit(r) {
                    Some(r)
                } else {
                    None
                }
            }
            _ => None,
        };
        let menu = if let Some(r) = accepted {
            self.transition = None;
            self.last_menu = Some(r);
            r
        } else if self.last_menu.is_some()
            && (self.identity == Shell::Start
                || (self.identity == Shell::Search && cloaked == Some(2)))
        {
            // Lab showed transient workspace-sized StartHost (no usable layout). Keep the last valid geometry briefly only in this shell transition.
            if self.transition.is_none() {
                self.note("holding last valid layout during shell transition");
            }
            let since = self.transition.get_or_insert_with(Instant::now);
            if since.elapsed() > Duration::from_millis(350) {
                self.hide();
                return;
            }
            self.last_menu.unwrap()
        } else {
            self.last_menu = None;
            self.transition = None;
            self.display([None; 4]);
            return;
        };
        let mut rs = layout(menu, screen, bar.top);
        for i in 0..4 {
            if mask & (1 << i) == 0 {
                rs[i] = None;
            }
        }
        self.display(rs);
    }
}
unsafe extern "system" fn panel_proc(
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
        RemoveWindowSubclass(h, Some(panel_proc), ID);
    }
    DefSubclassProc(h, m, w, l)
}
fn tick() {
    C.with(|c| {
        if let Ok(mut c) = c.try_borrow_mut() {
            if let Some(c) = c.as_mut() {
                unsafe {
                    c.tick();
                }
            }
        }
    });
}
unsafe extern "system" fn timer(_: HWND, _: u32, _: usize, _: u32) {
    tick();
}
unsafe extern "system" fn event(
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
pub fn install(app: &AppHandle) -> Result<(), String> {
    let bar = app
        .get_webview_window("appbar")
        .ok_or("no appbar")?
        .hwnd()
        .map_err(|e| e.to_string())?
        .0 as HWND;
    let mut panels = [null_mut(); 4];
    for i in 0..4 {
        let w = WebviewWindowBuilder::new(
            app,
            label(i),
            WebviewUrl::App(format!("index.html?view=companion&slot={i}").into()),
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
        let h = w.hwnd().map_err(|e| e.to_string())?.0 as HWND;
        panels[i] = h;
        unsafe {
            let ex = GetWindowLongW(h, GWL_EXSTYLE);
            SetWindowLongW(
                h,
                GWL_EXSTYLE,
                ex | WS_EX_NOACTIVATE as i32 | WS_EX_TOOLWINDOW as i32,
            );
            if SetWindowSubclass(h, Some(panel_proc), ID, 0) == 0 {
                return Err("companion subclass failed".into());
            }
        }
    }
    unsafe {
        let hook = SetWinEventHook(3, 3, null_mut(), Some(event), 0, 0, 2);
        C.with(|c| {
            *c.borrow_mut() = Some(Companion {
                app: app.clone(),
                bar,
                panels,
                hook,
                last_fg: null_mut(),
                identity: Shell::Other,
                last_menu: None,
                start_hint: None,
                transition: None,
                last_rects: [None; 4],
                last_mask: 0,
            })
        });
        if SetTimer(bar, ID, 30, Some(timer)) == 0 {
            shutdown();
            return Err("companion timer failed".into());
        }
    }
    crate::appbar::layout_note(app, "COMPANION installed independent panels");
    Ok(())
}
pub fn shutdown() {
    C.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut() {
            if let Some(mut c) = s.take() {
                unsafe {
                    KillTimer(c.bar, ID);
                    if !c.hook.is_null() {
                        UnhookWinEvent(c.hook);
                    }
                    c.hide();
                }
            }
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lab_geometry() {
        let s = R {
            l: 0,
            t: 0,
            r: 2560,
            b: 1440,
        };
        let m = R {
            l: 851,
            t: 462,
            r: 1709,
            b: 1352,
        };
        let r = layout(m, s, 1352);
        assert_eq!(
            r,
            [
                Some(R {
                    l: 483,
                    t: 462,
                    r: 843,
                    b: 899
                }),
                Some(R {
                    l: 483,
                    t: 907,
                    r: 843,
                    b: 1344
                }),
                Some(R {
                    l: 1717,
                    t: 462,
                    r: 2077,
                    b: 1344
                }),
                Some(R {
                    l: 851,
                    t: 294,
                    r: 1709,
                    b: 454
                })
            ]
        );
    }
}
