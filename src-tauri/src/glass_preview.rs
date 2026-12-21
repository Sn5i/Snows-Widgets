//! v1.0 Glass bar: live window previews when the mouse rests on an open app, like the Windows
//! taskbar. Windows itself draws the live pictures (DWM thumbnails) into this small window; the
//! window's title sits above each one. Click a preview to bring that window forward.

use std::cell::RefCell;
use std::time::{Duration, Instant};
use tauri::AppHandle;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TIMER: usize = 0x5157;

#[link(name = "user32")]
extern "system" {
    fn GetDpiForWindow(h: HWND) -> u32;
}

struct Thumb {
    src: HWND,
    id: isize,
    rect: RECT,
    title: Vec<u16>,
}

struct Preview {
    h: HWND,
    thumbs: Vec<Thumb>,
    /// The app button, in screen pixels.
    anchor: RECT,
    away_since: Option<Instant>,
    font: HFONT,
    hot: Option<usize>,
    /// The mouse is on the hot preview's close button.
    hot_close: bool,
    /// The app button, in pixels inside the bar (to lay the previews out again).
    button: [i32; 4],
}

thread_local! { static P: RefCell<Option<Preview>> = const { RefCell::new(None) }; }

/// The preview window, once made (for the dock: stay up while it shows).
static PREVIEW_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Whether the previews are showing.
pub fn is_open() -> bool {
    let h = PREVIEW_HWND.load(std::sync::atomic::Ordering::Relaxed);
    h != 0 && unsafe { IsWindowVisible(h as HWND) != 0 }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Show previews of `hwnds` above the app button at `button` (physical pixels inside the bar).
pub fn show(app: &AppHandle, hwnds: Vec<String>, button: [i32; 4]) {
    let srcs: Vec<isize> = hwnds.iter().filter_map(|s| s.parse::<usize>().ok()).map(|v| v as isize).collect();
    let _ = app.run_on_main_thread(move || unsafe { show_now(srcs, button) });
}

pub fn hide(app: &AppHandle) {
    let _ = app.run_on_main_thread(|| unsafe { hide_now() });
}

unsafe fn class() -> Vec<u16> {
    static DONE: std::sync::Once = std::sync::Once::new();
    let name = wide("SnowGlassPreview");
    DONE.call_once(|| {
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: std::ptr::null_mut(),
            hIcon: std::ptr::null_mut(),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: CreateSolidBrush(0x002c_2620), // BGR: a deep blue-grey
            lpszMenuName: std::ptr::null(),
            lpszClassName: name.as_ptr(),
        };
        RegisterClassW(&wc);
    });
    name
}

unsafe fn show_now(srcs: Vec<isize>, button: [i32; 4]) {
    let bar = crate::appbar::bar_hwnd() as HWND;
    let mut br: RECT = std::mem::zeroed();
    if bar.is_null() || GetWindowRect(bar, &mut br) == 0 {
        return;
    }
    let srcs: Vec<HWND> = srcs.into_iter().map(|s| s as HWND).filter(|&s| IsWindow(s) != 0).collect();
    if srcs.is_empty() {
        hide_now();
        return;
    }
    let anchor = RECT {
        left: br.left + button[0],
        top: br.top + button[1],
        right: br.left + button[2],
        bottom: br.top + button[3],
    };
    P.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let cls = class();
            let h = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                cls.as_ptr(),
                wide("").as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            );
            if h.is_null() {
                return;
            }
            PREVIEW_HWND.store(h as isize, std::sync::atomic::Ordering::Relaxed);
            // Rounded corners and a soft light edge, like the rest of the glass.
            let round: u32 = 2; // DWMWCP_ROUND
            DwmSetWindowAttribute(h, 33, (&round as *const u32).cast(), 4);
            let border: u32 = 0x0055_5555;
            DwmSetWindowAttribute(h, 34, (&border as *const u32).cast(), 4);
            *slot = Some(Preview {
                h,
                thumbs: Vec::new(),
                anchor,
                away_since: None,
                font: std::ptr::null_mut(),
                hot: None,
                hot_close: false,
                button,
            });
        }
        let Some(p) = slot.as_mut() else { return };
        for t in p.thumbs.drain(..) {
            DwmUnregisterThumbnail(t.id);
        }
        p.anchor = anchor;
        p.button = button;
        p.away_since = None;
        p.hot = None;
        p.hot_close = false;
        let dpi = GetDpiForWindow(bar).max(96) as i32;
        let s = |v: i32| v * dpi / 96;
        if !p.font.is_null() {
            DeleteObject(p.font);
        }
        p.font = CreateFontW(-s(12), 0, 0, 0, 500, 0, 0, 0, 0, 0, 0, 5, 0, wide("Segoe UI").as_ptr());
        let (pad, head, max_w, max_h) = (s(10), s(26), s(230), s(138));
        let mut x = pad;
        let mut tallest = s(60);
        for src in srcs.iter().take(6) {
            let mut id = 0isize;
            if DwmRegisterThumbnail(p.h, *src, &mut id) != 0 {
                continue;
            }
            let mut size: SIZE = std::mem::zeroed();
            DwmQueryThumbnailSourceSize(id, &mut size);
            let (sw, sh) = (size.cx.max(1), size.cy.max(1));
            let k = (max_w as f64 / sw as f64).min(max_h as f64 / sh as f64);
            let (w, h) = ((sw as f64 * k) as i32, (sh as f64 * k) as i32);
            let w = w.max(s(120));
            tallest = tallest.max(h);
            let mut title = [0u16; 256];
            let n = GetWindowTextW(*src, title.as_mut_ptr(), 256).max(0) as usize;
            p.thumbs.push(Thumb {
                src: *src,
                id,
                rect: RECT { left: x, top: pad + head, right: x + w, bottom: pad + head + h },
                title: title[..n].to_vec(),
            });
            x += w + pad;
        }
        if p.thumbs.is_empty() {
            ShowWindow(p.h, SW_HIDE);
            return;
        }
        let (ww, wh) = (x, pad + head + tallest + pad);
        // Line the pictures up at the bottom and tell Windows where to draw them.
        for t in &mut p.thumbs {
            let h = t.rect.bottom - t.rect.top;
            t.rect.top = pad + head + (tallest - h);
            t.rect.bottom = t.rect.top + h;
            let props = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY,
                rcDestination: t.rect,
                rcSource: std::mem::zeroed(),
                opacity: 255,
                fVisible: 1,
                fSourceClientAreaOnly: 0,
            };
            DwmUpdateThumbnailProperties(t.id, &props);
        }
        // Above the button, centred, kept on the bar's screen.
        let mx = (anchor.left + anchor.right) / 2;
        let left = (mx - ww / 2).clamp(br.left + s(4), (br.right - ww - s(4)).max(br.left));
        let top = anchor.top - s(8) - wh;
        crate::win::own_by_taskbar(p.h as isize, true);
        SetWindowPos(p.h, HWND_TOPMOST, left, top, ww, wh, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        InvalidateRect(p.h, std::ptr::null(), 1);
        SetTimer(p.h, TIMER, 80, None);
    });
}

unsafe fn hide_now() {
    P.with(|slot| {
        if let Ok(mut slot) = slot.try_borrow_mut() {
            if let Some(p) = slot.as_mut() {
                for t in p.thumbs.drain(..) {
                    DwmUnregisterThumbnail(t.id);
                }
                KillTimer(p.h, TIMER);
                ShowWindow(p.h, SW_HIDE);
            }
        }
    });
}

/// The close button (X) in the corner of a preview, next to its title (window pixels).
fn close_rect(t: &Thumb, dpi: i32) -> RECT {
    let s = |v: i32| v * dpi / 96;
    RECT { left: t.rect.right - s(24), top: t.rect.top - s(26), right: t.rect.right, bottom: t.rect.top - s(2) }
}

fn in_rect(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
        WM_TIMER if w == TIMER => {
            let mut hide = false;
            P.with(|slot| {
                let Ok(mut slot) = slot.try_borrow_mut() else { return };
                let Some(p) = slot.as_mut() else { return };
                let mut c = POINT { x: 0, y: 0 };
                GetCursorPos(&mut c);
                let mut me: RECT = std::mem::zeroed();
                GetWindowRect(h, &mut me);
                let inside = |r: &RECT| c.x >= r.left && c.x < r.right && c.y >= r.top && c.y < r.bottom;
                // The button, the preview, and the small gap between them.
                let gap = RECT {
                    left: p.anchor.left,
                    top: me.bottom,
                    right: p.anchor.right,
                    bottom: p.anchor.top,
                };
                if inside(&me) || inside(&p.anchor) || inside(&gap) {
                    p.away_since = None;
                } else {
                    let since = *p.away_since.get_or_insert_with(Instant::now);
                    hide = since.elapsed() > Duration::from_millis(220);
                }
                // Highlight the preview under the mouse.
                let local = POINT { x: c.x - me.left, y: c.y - me.top };
                let hot = p.thumbs.iter().position(|t| {
                    local.x >= t.rect.left - 6 && local.x < t.rect.right + 6 && local.y >= 0 && local.y < t.rect.bottom + 6
                });
                let dpi = GetDpiForWindow(h).max(96) as i32;
                let hot_close = hot.is_some_and(|i| in_rect(&close_rect(&p.thumbs[i], dpi), local.x, local.y));
                if hot != p.hot || hot_close != p.hot_close {
                    p.hot = hot;
                    p.hot_close = hot_close;
                    InvalidateRect(h, std::ptr::null(), 1);
                }
            });
            if hide {
                hide_now();
            }
            return 0;
        }
        WM_LBUTTONUP | WM_MBUTTONUP => {
            let x = (l & 0xffff) as i16 as i32;
            let y = ((l >> 16) & 0xffff) as i16 as i32;
            let mut target: HWND = std::ptr::null_mut();
            let mut close: Option<(Vec<isize>, [i32; 4])> = None;
            P.with(|slot| {
                if let Ok(slot) = slot.try_borrow() {
                    if let Some(p) = slot.as_ref() {
                        if let Some(t) = p.thumbs.iter().find(|t| x >= t.rect.left - 6 && x < t.rect.right + 6) {
                            target = t.src;
                            let dpi = GetDpiForWindow(h).max(96) as i32;
                            if m == WM_LBUTTONUP && in_rect(&close_rect(t, dpi), x, y) {
                                let rest = p.thumbs.iter().filter(|o| o.src != t.src).map(|o| o.src as isize).collect();
                                close = Some((rest, p.button));
                            }
                        }
                    }
                }
            });
            if let Some((rest, button)) = close {
                // The X: close that window; the other previews stay.
                PostMessageW(target, WM_CLOSE, 0, 0);
                if rest.is_empty() {
                    hide_now();
                } else {
                    show_now(rest, button);
                }
                return 0;
            }
            if !target.is_null() {
                if m == WM_MBUTTONUP {
                    // Middle click closes that window, like the Windows taskbar.
                    PostMessageW(target, WM_CLOSE, 0, 0);
                } else {
                    if IsIconic(target) != 0 {
                        ShowWindow(target, SW_RESTORE);
                    }
                    SetForegroundWindow(target);
                }
            }
            hide_now();
            return 0;
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            P.with(|slot| {
                let Ok(slot) = slot.try_borrow() else { return };
                let Some(p) = slot.as_ref() else { return };
                let old = SelectObject(dc, p.font);
                SetBkMode(dc, TRANSPARENT as _);
                SetTextColor(dc, 0x00f0_f0f0);
                let dpi = GetDpiForWindow(h).max(96) as i32;
                for (i, t) in p.thumbs.iter().enumerate() {
                    if p.hot == Some(i) {
                        let hl = CreateSolidBrush(0x0046_3e38);
                        let r = RECT {
                            left: t.rect.left - 6 * dpi / 96,
                            top: 4 * dpi / 96,
                            right: t.rect.right + 6 * dpi / 96,
                            bottom: t.rect.bottom + 6 * dpi / 96,
                        };
                        FillRect(dc, &r, hl);
                        DeleteObject(hl);
                    }
                    let hot = p.hot == Some(i);
                    if hot {
                        // The close button: an X, on red while the mouse is on it.
                        let c = close_rect(t, dpi);
                        if p.hot_close {
                            let red = CreateSolidBrush(0x0023_11c4); // BGR: Windows' close red
                            let rgn = CreateRoundRectRgn(c.left, c.top, c.right + 1, c.bottom + 1, 8 * dpi / 96, 8 * dpi / 96);
                            FillRgn(dc, rgn, red);
                            DeleteObject(rgn);
                            DeleteObject(red);
                        }
                        let pen = CreatePen(PS_SOLID, (dpi / 96).max(1) + 0, 0x00f0_f0f0);
                        let old_pen = SelectObject(dc, pen);
                        let (cx, cy, k) = ((c.left + c.right) / 2, (c.top + c.bottom) / 2, 5 * dpi / 96);
                        MoveToEx(dc, cx - k, cy - k, std::ptr::null_mut());
                        LineTo(dc, cx + k + 1, cy + k + 1);
                        MoveToEx(dc, cx + k, cy - k, std::ptr::null_mut());
                        LineTo(dc, cx - k - 1, cy + k + 1);
                        SelectObject(dc, old_pen);
                        DeleteObject(pen);
                    }
                    let mut r = RECT {
                        left: t.rect.left,
                        top: t.rect.top - 24 * dpi / 96,
                        // Leave room for the X.
                        right: if hot { t.rect.right - 28 * dpi / 96 } else { t.rect.right },
                        bottom: t.rect.top - 4 * dpi / 96,
                    };
                    let mut text = t.title.clone();
                    DrawTextW(
                        dc,
                        text.as_mut_ptr(),
                        text.len() as i32,
                        &mut r,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
                    );
                }
                SelectObject(dc, old);
            });
            EndPaint(h, &ps);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}
