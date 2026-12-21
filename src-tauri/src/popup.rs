//! The single shared popup window (hover drawers, right-click menus, metric details).

use crate::state::Store;
use crate::{appbar, companion, sounds, widget_extras, win};
use serde_json::json;
use std::time::{Duration, Instant};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
};

/// The one shared, reusable popup window (hover drawer + right-click menu).
pub(crate) fn create_popup(app: &AppHandle) -> tauri::Result<()> {
    WebviewWindowBuilder::new(
        app,
        "popup",
        WebviewUrl::App("index.html?view=popup".into()),
    )
    .title("popup")
    .inner_size(268.0, 300.0)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .resizable(false)
    .skip_taskbar(true)
    .always_on_top(true)
    .focused(false)
    .visible(false)
    .build()?;
    Ok(())
}

/// Snow's Chat has unsent text: don't close the popup when the mouse moves away.
static HOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn held() -> bool {
    HOLD.load(std::sync::atomic::Ordering::Relaxed)
}

#[tauri::command]
pub(crate) fn popup_hold(hold: bool) {
    HOLD.store(hold, std::sync::atomic::Ordering::Relaxed);
}

/// Should "mouse away" close this popup? Menus and the clip card close their own way; a held
/// popup (chat with unsent text) stays. Esc, focus loss and fullscreen still close it.
pub(crate) fn should_close_away(kind: &str, hold: bool, cursor_out: bool) -> bool {
    cursor_out && !hold && !matches!(kind, "menu" | "toast" | "crowded" | "")
}

pub(crate) fn hide_popup(app: &AppHandle) {
    HOLD.store(false, std::sync::atomic::Ordering::Relaxed);
    if let Some(p) = app.get_webview_window("popup") {
        #[cfg(windows)]
        {
            let p2 = p.clone();
            let _ = app.run_on_main_thread(move || {
                if let Ok(h) = p2.hwnd() {
                    widget_extras::hide_for_owner(h.0 as windows_sys::Win32::Foundation::HWND);
                }
            });
        }
        let _ = p.hide();
    }
    *app.state::<Store>().popup.lock().unwrap() = None;
    *app.state::<Store>().popup_anchor.lock().unwrap() = None;
    let _ = app.emit("popup-state", Option::<String>::None);
    let _ = app.emit_to("popup", "popup-closed", ());
}

/// The window the widgets are drawn in for this bar mode (None = hidden).
/// In taskbar mode `zone` picks the side ("left" / "right"; default right).
pub(crate) fn bar_label(settings: &crate::state::Settings, zone: Option<&str>) -> Option<String> {
    use crate::state::BarMode;
    match settings.bar() {
        BarMode::Taskbar => Some(
            if zone == Some("left") {
                "tb-left"
            } else {
                "tb-right"
            }
            .into(),
        ),
        BarMode::Snowbar | BarMode::Glass => Some("appbar".into()),
        BarMode::Floating => Some("floating".into()),
        BarMode::Hidden => None,
    }
}

/// Show the shared popup (drawer, menu, metric details...) next to a widget's tile.
/// The widget's own window never resizes: the popup is positioned while hidden,
/// then shown, which is what makes opening feel smooth.
#[tauri::command]
#[allow(clippy::too_many_arguments)] // mirrors the frontend call; each argument is optional data
pub(crate) async fn open_popup(
    app: AppHandle,
    id: String,
    kind: String,
    width: f64,
    height: f64,
    rename: Option<bool>,
    anchor: Option<[f64; 4]>,
    activate: Option<bool>,
    zone: Option<String>,
) -> Result<(), String> {
    #[cfg(windows)]
    if companion::active() {
        return Ok(());
    }
    let settings = {
        let store = app.state::<Store>();
        let s = store.state.lock().unwrap();
        if !s.widgets.iter().any(|w| w.id == id && w.enabled) {
            return Ok(());
        }
        s.settings.clone()
    };
    // New content: an old popup's unsent-text hold must not keep this one open.
    HOLD.store(false, std::sync::atomic::Ordering::Relaxed);
    let Some(label) = bar_label(&settings, zone.as_deref()) else {
        return Ok(());
    };
    let dock = settings.dock;
    let taskbar = settings.bar() == crate::state::BarMode::Taskbar;
    let tile = app.get_webview_window(&label).ok_or("no tile window")?;
    if !tile.is_visible().unwrap_or(false) {
        return Ok(());
    }
    let popup = app.get_webview_window("popup").ok_or("no popup window")?;

    let scale = tile.scale_factor().map_err(|e| e.to_string())?;
    let mut tp = tile.outer_position().map_err(|e| e.to_string())?;
    let mut ts = tile.outer_size().map_err(|e| e.to_string())?;
    {
        if let Some([x, y, w, h]) =
            anchor.filter(|a| a.iter().all(|v| v.is_finite()) && a[2] > 0.0 && a[3] > 0.0)
        {
            tp.x += (x * scale).round() as i32;
            tp.y += (y * scale).round() as i32;
            ts.width = (w * scale).round().max(1.0) as u32;
            ts.height = (h * scale).round().max(1.0) as u32;
        } else {
            let store = app.state::<Store>();
            let prior = store.popup_anchor.lock().unwrap().clone();
            if let Some((old_id, x, y, w, h)) = prior {
                if old_id == id {
                    tp = PhysicalPosition::new(x, y);
                    ts = PhysicalSize::new(w, h);
                }
            }
        }
    }
    let mon = tile
        .current_monitor()
        .map_err(|e| e.to_string())?
        .ok_or("no monitor")?;
    let mp = *mon.position();
    let ms = *mon.size();

    let pw = ((width * scale).round() as i32).clamp(1, ms.width.max(1) as i32);
    let ph = ((height * scale).round() as i32).clamp(1, ms.height.max(1) as i32);
    let gap = (6.0 * scale).round() as i32;

    // Prefer opening above the tile (taskbar is at the bottom); otherwise below.
    let up = tp.y - gap - ph >= mp.y;
    let mut y = if up {
        tp.y - gap - ph
    } else {
        tp.y + ts.height as i32 + gap
    }
    .clamp(mp.y, mp.y + ms.height as i32 - ph);
    let mut x = tp.x;
    if x + pw > mp.x + ms.width as i32 {
        x = tp.x + ts.width as i32 - pw;
    }
    x = x.max(mp.x);
    if !dock && matches!(settings.floating_edge.as_str(), "left" | "right") {
        x = if settings.floating_edge == "left" {
            tp.x + ts.width as i32 + gap
        } else {
            tp.x - pw - gap
        };
        y = tp.y;
    }
    x = x.clamp(mp.x, mp.x + ms.width as i32 - pw);
    y = y.clamp(mp.y, mp.y + ms.height as i32 - ph);

    // v1.0 Glass bar: the popup is frosted glass too. Copy what's behind its spot first (with
    // the popup out of the way), blurred, for its background.
    #[cfg(windows)]
    let glass = if settings.bar() == crate::state::BarMode::Glass {
        if popup.is_visible().unwrap_or(false) {
            let _ = popup.hide();
            std::thread::sleep(Duration::from_millis(35));
        }
        crate::glass::popup_backdrop(&app, [x, y, x + pw, y + ph])
    } else {
        None
    };
    #[cfg(not(windows))]
    let glass: Option<String> = None;
    let _ = popup.set_size(PhysicalSize::new(pw as u32, ph as u32));
    let _ = popup.set_position(PhysicalPosition::new(x, y));

    {
        let store = app.state::<Store>();
        *store.popup.lock().unwrap() = Some((id.clone(), kind.clone()));
        *store.popup_anchor.lock().unwrap() = Some((id.clone(), tp.x, tp.y, ts.width, ts.height));
        *store.popup_shown.lock().unwrap() = Some(Instant::now());
    }

    let _ = app.emit_to(
        "popup",
        "popup-content",
        json!({ "id": id, "kind": kind, "up": up, "rename": rename.unwrap_or(false), "glass": glass }),
    );
    // Back to normal memory first (hidden popups are set to low), then give the webview a
    // moment to render the new content before showing it.
    crate::webview_memory::wake(&popup);
    std::thread::sleep(Duration::from_millis(40));

    #[cfg(windows)]
    if companion::active() {
        hide_popup(&app);
        return Ok(());
    }
    let _ = popup.show();
    #[cfg(windows)]
    {
        let p = popup.clone();
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            if companion::active() {
                hide_popup(&a);
                return;
            }
            if let Ok(h) = p.hwnd() {
                win::own_by_taskbar(h.0 as isize, taskbar);
                win::raise_topmost(h.0 as isize);
                if dock {
                    appbar::layout_note(
                        &a,
                        &format!(
                            "POPUP raise {} popup=[{}]",
                            win::trace_shell(),
                            win::trace_window(h.0 as isize)
                        ),
                    );
                }
            }
        });
    }
    #[cfg(windows)]
    if companion::active() {
        hide_popup(&app);
        return Ok(());
    }
    if activate.unwrap_or(true) {
        let _ = popup.set_focus();
    }
    *app.state::<Store>().popup_shown.lock().unwrap() = Some(Instant::now());
    let _ = app.emit_to("popup", "popup-shown", ());
    sounds::play("popup");
    let _ = app.emit("popup-state", Some(id));
    Ok(())
}

#[tauri::command]
pub(crate) fn close_popup(app: AppHandle) {
    hide_popup(&app);
}

/// Ask the popup to play its closing animation and then call `close_popup`.
#[tauri::command]
pub(crate) fn popup_request_close(app: AppHandle) {
    let _ = app.emit_to("popup", "popup-request-close", ());
}

/// Close a hover popup only if the cursor is outside both the tile and the popup.
#[tauri::command]
pub(crate) fn popup_close_if_away(app: AppHandle) {
    let Some(popup) = app.get_webview_window("popup") else {
        return;
    };
    let state = app.state::<Store>().popup.lock().unwrap().clone();
    let Some((id, kind)) = state else {
        return;
    };
    if kind == "menu" || held() {
        return; // menus close on outside click / Esc; unsent text holds the popup open
    }
    if app.state::<Store>().state.lock().unwrap().settings.bar() == crate::state::BarMode::Taskbar {
        return; // v0.9: in the taskbar, the taskbar host's placer closes popups instead
    }
    let Some((anchor_id, x, y, w, h)) = app.state::<Store>().popup_anchor.lock().unwrap().clone()
    else {
        return;
    };
    if anchor_id != id {
        return;
    }
    let tp = PhysicalPosition::new(x, y);
    let ts = PhysicalSize::new(w, h);
    let (Ok(cur), Ok(pp), Ok(ps)) = (
        popup.cursor_position(),
        popup.outer_position(),
        popup.outer_size(),
    ) else {
        return;
    };
    let m = 4;
    let left = tp.x.min(pp.x) - m;
    let right = (tp.x + ts.width as i32).max(pp.x + ps.width as i32) + m;
    let top = tp.y.min(pp.y) - m;
    let bottom = (tp.y + ts.height as i32).max(pp.y + ps.height as i32) + m;
    let (cx, cy) = (cur.x as i32, cur.y as i32);
    if cx < left || cx > right || cy < top || cy > bottom {
        let _ = app.emit_to("popup", "popup-request-close", ());
    }
}

/// Id the popup uses while it shows the "Clip saved" card (not a widget).
pub(crate) const TOAST_ID: &str = "__clip-saved";

/// Show the "Clip saved" card above the right end of the bar for about 3 seconds, in the shared
/// popup window (no extra WebView). Skipped while another popup or the Start Companion is open,
/// or when the bar is hidden.
pub(crate) fn show_clip_toast(app: &AppHandle, name: &str, path: &str) {
    #[cfg(windows)]
    if companion::active() {
        return;
    }
    let settings = {
        let store = app.state::<Store>();
        if store.popup.lock().unwrap().is_some() {
            return;
        }
        let s = store.state.lock().unwrap();
        s.settings.clone()
    };
    // Above the right end of the bar; in taskbar mode the right zone, else the left one.
    let bar = [Some("right"), Some("left")]
        .into_iter()
        .filter_map(|zone| bar_label(&settings, zone))
        .filter_map(|label| app.get_webview_window(&label))
        .find(|w| w.is_visible().unwrap_or(false));
    let taskbar = settings.bar() == crate::state::BarMode::Taskbar;
    let (Some(bar), Some(popup)) = (bar, app.get_webview_window("popup")) else {
        return;
    };
    let (Ok(scale), Ok(bp), Ok(bs), Ok(Some(mon))) = (
        bar.scale_factor(),
        bar.outer_position(),
        bar.outer_size(),
        bar.current_monitor(),
    ) else {
        return;
    };
    let (mp, ms) = (*mon.position(), *mon.size());
    let pw = (320.0 * scale).round() as i32;
    let ph = (84.0 * scale).round() as i32;
    let gap = (10.0 * scale).round() as i32;
    let up = bp.y - gap - ph >= mp.y;
    let y = if up {
        bp.y - gap - ph
    } else {
        bp.y + bs.height as i32 + gap
    }
    .clamp(mp.y, mp.y + ms.height as i32 - ph);
    let x = (bp.x + bs.width as i32 - pw - gap).clamp(mp.x, mp.x + ms.width as i32 - pw);
    let _ = popup.set_size(PhysicalSize::new(pw as u32, ph as u32));
    let _ = popup.set_position(PhysicalPosition::new(x, y));
    {
        let store = app.state::<Store>();
        *store.popup.lock().unwrap() = Some((TOAST_ID.into(), "toast".into()));
        *store.popup_anchor.lock().unwrap() = None;
        *store.popup_shown.lock().unwrap() = Some(Instant::now());
    }
    let _ = app.emit_to(
        "popup",
        "popup-content",
        json!({ "id": TOAST_ID, "kind": "toast", "up": up, "rename": false, "title": name, "path": path }),
    );
    crate::webview_memory::wake(&popup);
    std::thread::sleep(Duration::from_millis(40));
    let _ = popup.show();
    #[cfg(windows)]
    {
        let p = popup.clone();
        let _ = app.run_on_main_thread(move || {
            if let Ok(h) = p.hwnd() {
                win::own_by_taskbar(h.0 as isize, taskbar);
                win::raise_topmost(h.0 as isize);
            }
        });
    }
    let _ = app.emit_to("popup", "popup-shown", ());
    // Close it after a moment, unless something else took the popup meanwhile.
    let a = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(3200));
        let still = a
            .state::<Store>()
            .popup
            .lock()
            .unwrap()
            .as_ref()
            .map(|(id, _)| id == TOAST_ID)
            .unwrap_or(false);
        if still {
            let _ = a.emit_to("popup", "popup-request-close", ());
        }
    });
}

#[cfg(test)]
mod hold_tests {
    use super::should_close_away;

    #[test]
    fn hold_blocks_only_mouse_away() {
        assert!(!should_close_away("chat", true, true));
        assert!(should_close_away("chat", false, true));
        assert!(!should_close_away("menu", false, true));
        assert!(!should_close_away("metrics", false, false));
    }
}
