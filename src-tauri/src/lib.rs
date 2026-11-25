#[cfg(windows)]
mod appbar;
#[cfg(windows)]
mod companion;
#[cfg(windows)]
mod floating;
mod icons;
mod library;
mod metrics;
#[cfg(windows)]
mod running_windows;
mod sounds;
mod state;
mod taskbar;
mod tools;
#[cfg(windows)]
mod widget_extras;
#[cfg(windows)]
mod win;

use serde::Deserialize;
use serde_json::json;
use state::{save_now, save_soon, AppState, Settings, Store, WidgetInstance};
use std::{
    fs,
    path::Path,
    process::Command,
    sync::atomic::Ordering,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{
    menu::{CheckMenuItem, CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl,
    WebviewWindowBuilder, WindowEvent, Wry,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

const APP_NAME: &str = "Snow's Widgets";

struct TrayHandles {
    lock: CheckMenuItem<Wry>,
    startup: CheckMenuItem<Wry>,
}

// ───────────────────────── helpers ─────────────────────────

fn emit_changed(app: &AppHandle) {
    let _ = app.emit("state-changed", ());
}

fn show_hub(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("hub") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

// Both the hub's Close action and Tray > Quit share the same cleanup path.
static EXITING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn quit_app(app: &AppHandle) {
    if EXITING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        save_now(&app);
        tools::shutdown_recorders();
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            #[cfg(windows)]
            {
                widget_extras::shutdown();
                companion::shutdown();
                appbar::shutdown();
            }
            a.exit(0);
        });
    });
}

/// The one shared, reusable popup window (hover drawer + right-click menu).
fn create_popup(app: &AppHandle) -> tauri::Result<()> {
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

fn hide_popup(app: &AppHandle) {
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

fn apply_settings(app: &AppHandle, mut new: Settings) {
    new.appbar_height = match new.appbar_height {
        40 => 40,
        48 => 48,
        _ => 32,
    };
    if new.appbar_theme != "windows" {
        new.appbar_theme = "snow".into();
    }
    if new.twitch_side != "left" {
        new.twitch_side = "right".into();
    }
    if !matches!(new.appbar_alignment.as_str(), "left" | "center" | "right") {
        new.appbar_alignment = "center".into();
    }
    if new.undocked_mode != "hidden" {
        new.undocked_mode = "floating".into();
    }
    if !matches!(
        new.floating_edge.as_str(),
        "top" | "bottom" | "left" | "right"
    ) {
        new.floating_edge = "top".into();
    }
    if !matches!(new.floating_alignment.as_str(), "left" | "center" | "right") {
        new.floating_alignment = "center".into();
    }
    new.floating_gap = new.floating_gap.min(40);
    let defaults = Settings::default().companion_slots;
    let mut used = std::collections::HashSet::new();
    let mut slots = std::collections::BTreeMap::new();
    for (kind, default) in defaults {
        let slot = new.companion_slots.get(&kind).cloned().unwrap_or(default);
        let slot = if matches!(
            slot.as_str(),
            "upper-left" | "lower-left" | "right" | "above"
        ) && used.insert(slot.clone())
        {
            slot
        } else {
            "hidden".into()
        };
        slots.insert(kind, slot);
    }
    new.companion_slots = slots;
    let old = {
        let store = app.state::<Store>();
        let mut s = store.state.lock().unwrap();
        let old = s.settings.clone();
        s.settings = new.clone();
        old
    };
    save_now(app);
    if let Some(h) = app.try_state::<TrayHandles>() {
        let _ = h.lock.set_checked(new.locked);
    }
    if old.dock != new.dock
        || old.undocked_mode != new.undocked_mode
        || old.floating_monitor != new.floating_monitor
        || old.floating_edge != new.floating_edge
        || old.floating_alignment != new.floating_alignment
        || old.floating_gap != new.floating_gap
        || old.appbar_height != new.appbar_height
        || old.appbar_alignment != new.appbar_alignment
        || old.twitch_side != new.twitch_side
    {
        hide_popup(app);
    }
    dock_all(app);
    emit_changed(app);
}
fn request_dock(app: &AppHandle) {
    let mut s = app.state::<Store>().state.lock().unwrap().settings.clone();
    s.dock = true;
    apply_settings(app, s);
}
// Legacy UI Automation script is no longer started; retained for old source compatibility.
pub(crate) fn on_taskbar_info(_app: &AppHandle, _info: taskbar::TaskbarInfo) {}
fn dock_all(app: &AppHandle) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || sync_layout(&a));
}
// Floating bar uses a separate HWND, never registered with the Windows shell.
fn sync_layout(app: &AppHandle) {
    let mut state = app.state::<Store>().state.lock().unwrap().clone();
    if EXITING.load(Ordering::SeqCst) {
        return;
    }
    sounds::configure(&state.settings);
    state.widgets.retain(|w| w.enabled);
    #[cfg(windows)]
    appbar::configure(
        state.settings.dock && !state.widgets.is_empty(),
        state.settings.appbar_height as i32,
        state.settings.hide_in_fullscreen,
    );
    for (label, w) in app.webview_windows() {
        if label.starts_with("widget-") {
            let _ = w.hide();
            let _ = w.destroy();
        }
    }
    // Explicitly hide the disabled HWND, not just its React contents.
    if !state.settings.dock || state.widgets.is_empty() {
        if let Some(w) = app.get_webview_window("appbar") {
            #[cfg(windows)]
            if let Ok(h) = w.hwnd() {
                floating::hide(h.0 as windows_sys::Win32::Foundation::HWND);
            }
            let _ = w.hide();
        }
    }
    sync_floating(app, &state);
}
fn sync_floating(app: &AppHandle, state: &AppState) {
    let mut enabled_state = state.clone();
    enabled_state.widgets.retain(|w| w.enabled);
    let state = &enabled_state;
    let Some(w) = app.get_webview_window("floating") else {
        return;
    };
    let settings = &state.settings;
    if settings.dock || settings.undocked_mode == "hidden" || state.widgets.is_empty() {
        #[cfg(windows)]
        if let Ok(hwnd) = w.hwnd() {
            floating::hide(hwnd.0 as windows_sys::Win32::Foundation::HWND);
        }
        let _ = w.hide();
        let _ = app.emit_to("floating", "floating-visible", false);
        return;
    }
    let monitors = app.available_monitors().unwrap_or_default();
    let monitor = monitors
        .iter()
        .find(|m| {
            m.name()
                .map(|n| n == &settings.floating_monitor)
                .unwrap_or(false)
        })
        .cloned()
        .or_else(|| app.primary_monitor().ok().flatten())
        .or_else(|| monitors.into_iter().next());
    let Some(m) = monitor else {
        let _ = w.hide();
        let _ = app.emit_to("floating", "floating-visible", false);
        return;
    };
    let scale = m.scale_factor();
    let area = m.work_area();
    let pos = &area.position;
    let size = &area.size;
    let gap = (settings.floating_gap.min(40) as f64 * scale).round() as i32;
    let h = settings.appbar_height.clamp(32, 48) as f64;
    let count = state.widgets.iter().filter(|v| v.enabled).count();
    let width = 68.0
        + 2.0 * (settings.dock_left_offset.clamp(0, 400) as f64)
        + state
            .widgets
            .iter()
            .filter(|v| v.enabled)
            .map(|v| {
                if v.kind == "metrics" || v.kind == "ram" {
                    v.dock_w.unwrap_or(h).clamp(h, 640.0)
                } else {
                    h
                }
            })
            .sum::<f64>()
        + count.saturating_sub(1) as f64 * settings.dock_offset.clamp(0, 40) as f64;
    let vertical = matches!(settings.floating_edge.as_str(), "left" | "right");
    let (logical_w, logical_h) = if vertical {
        let cell = h.max(40.0);
        let tiles = state
            .widgets
            .iter()
            .filter(|v| v.enabled)
            .map(|v| {
                if v.kind == "metrics" {
                    v.config
                        .get("items")
                        .and_then(|x| x.as_array())
                        .map(|a| a.len().max(1))
                        .unwrap_or(1) as f64
                        * cell
                } else {
                    cell
                }
            })
            .sum::<f64>();
        (
            cell + 12.0,
            2.0 * cell
                + tiles
                + 2.0 * settings.dock_left_offset.clamp(0, 16) as f64
                + count.saturating_sub(1) as f64 * settings.dock_offset.clamp(0, 12) as f64,
        )
    } else {
        (width, h)
    };
    let pw = ((logical_w * scale).ceil() as i32).min((size.width as i32 - 2 * gap).max(1));
    let ph = ((logical_h * scale).ceil() as i32).min((size.height as i32 - 2 * gap).max(1));
    let aligned = |available: i32, length: i32| match settings.floating_alignment.as_str() {
        "left" => gap.min((available - length).max(0)),
        "right" => (available - length - gap).max(0),
        _ => (available - length).max(0) / 2,
    };
    let x = pos.x
        + if vertical {
            if settings.floating_edge == "right" {
                (size.width as i32 - pw - gap).max(0)
            } else {
                gap.min((size.width as i32 - pw).max(0))
            }
        } else {
            aligned(size.width as i32, pw)
        };
    let y = pos.y
        + if vertical {
            aligned(size.height as i32, ph)
        } else if settings.floating_edge == "bottom" {
            (size.height as i32 - ph - gap).max(0)
        } else {
            gap.min((size.height as i32 - ph).max(0))
        };
    #[cfg(windows)]
    {
        let screen = [
            m.position().x,
            m.position().y,
            m.size().width as i32,
            m.size().height as i32,
        ];
        if let Ok(hwnd) = w.hwnd() {
            let h = hwnd.0 as windows_sys::Win32::Foundation::HWND;
            if settings.hide_in_fullscreen && floating::fullscreen(screen) {
                if floating::hide(h) {
                    hide_popup(app);
                    let _ = app.emit_to("floating", "floating-visible", false);
                    appbar::layout_note(app, "FLOAT hidden by fullscreen");
                }
                return;
            }
            if floating::place(h, [x, y, pw, ph], &settings.layer) {
                let _ = app.emit_to("floating", "floating-visible", true);
                appbar::layout_note(
                    app,
                    &format!(
                        "FLOAT display={:?} rect={x},{y},{pw},{ph} layer={}",
                        m.name(),
                        settings.layer
                    ),
                );
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = w.set_size(PhysicalSize::new(pw as u32, ph as u32));
        let _ = w.set_position(PhysicalPosition::new(x, y));
        let _ = w.show();
        let _ = app.emit_to("floating", "floating-visible", true);
    }
}

#[tauri::command]
fn floating_visible(app: AppHandle) -> bool {
    app.get_webview_window("floating")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}
#[tauri::command]
fn floating_monitors(app: AppHandle) -> Vec<serde_json::Value> {
    app.available_monitors().unwrap_or_default().iter().map(|m|json!({"name":m.name().cloned().unwrap_or_default(),"width":m.size().width,"height":m.size().height})).collect()
}
#[tauri::command]
fn set_appbar_enabled(app: AppHandle, enabled: bool) {
    let mut settings = app.state::<Store>().state.lock().unwrap().settings.clone();
    settings.dock = enabled;
    #[cfg(windows)]
    appbar::layout_note(&app, &format!("MODE requested dock={enabled}"));
    apply_settings(&app, settings);
}
#[tauri::command]
fn windows_taskbar_theme() -> serde_json::Value {
    #[cfg(windows)]
    {
        return appbar::windows_taskbar_theme();
    }
    #[cfg(not(windows))]
    {
        json!({"light":false,"accent":null})
    }
}
#[tauri::command]
fn reorder_widget(app: AppHandle, id: String, direction: i32) {
    {
        let store = app.state::<Store>();
        let mut state = store.state.lock().unwrap();
        if state.settings.locked {
            return;
        }
        if let Some(i) = state.widgets.iter().position(|w| w.id == id) {
            let j = i as i32 + direction.signum();
            if j >= 0 && (j as usize) < state.widgets.len() {
                state.widgets.swap(i, j as usize);
            }
        }
    }
    hide_popup(&app);
    dock_all(&app);
    save_now(&app);
    emit_changed(&app);
}

// ───────────────────────── hotkeys ─────────────────────────

/// Registers each widget's optional `config.hotkey` (e.g. "Ctrl+Alt+1").
/// Pressing it tells that widget's window to toggle its drawer.
fn register_hotkeys(app: &AppHandle) {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let widgets = app.state::<Store>().state.lock().unwrap().widgets.clone();
    for w in widgets.iter().filter(|w| w.kind == "recorder") {
        let hk = w
            .config
            .get("clipHotkey")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if !hk.is_empty() {
            let _ = gs.on_shortcut(hk.as_str(), move |_app, _shortcut, event| {
                if event.state() == ShortcutState::Pressed {
                    std::thread::spawn(|| {
                        let _ = save_clip_with_sound();
                    });
                }
            });
        }
    }
    for w in widgets.into_iter().filter(|w| w.enabled) {
        let Some(hk) = w
            .config
            .get("hotkey")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
        else {
            continue;
        };
        if hk.is_empty() {
            continue;
        }
        let id = w.id.clone();
        let _ = gs.on_shortcut(hk.as_str(), move |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                let dock = app.state::<Store>().state.lock().unwrap().settings.dock;
                if dock {
                    let _ = app.emit_to("appbar", "hotkey", id.clone());
                } else {
                    let _ = app.emit_to("floating", "hotkey", id.clone());
                }
            }
        });
    }
}

// ───────────────────────── state commands ─────────────────────────

#[tauri::command]
fn set_widget_enabled(app: AppHandle, id: String, enabled: bool) -> Result<(), String> {
    {
        let store = app.state::<Store>();
        let mut s = store.state.lock().unwrap();
        let w = s
            .widgets
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or("Widget not found")?;
        w.enabled = enabled;
    }
    hide_popup(&app);
    register_hotkeys(&app);
    dock_all(&app);
    save_now(&app);
    emit_changed(&app);
    Ok(())
}
#[tauri::command]
fn get_state(store: State<Store>) -> AppState {
    store.state.lock().unwrap().clone()
}

#[tauri::command]
fn metrics_history() -> Vec<metrics::Snapshot> {
    metrics::history()
}

#[tauri::command]
fn get_metrics() -> Option<metrics::Snapshot> {
    metrics::last()
}

#[tauri::command]
async fn create_widget(app: AppHandle, widget: WidgetInstance) -> Result<(), String> {
    let (layer, dock, idx) = {
        let store = app.state::<Store>();
        let mut s = store.state.lock().unwrap();
        s.widgets.push(widget.clone());
        (
            s.settings.layer.clone(),
            s.settings.dock,
            s.widgets.len() - 1,
        )
    };
    let _ = (layer, dock, idx);
    dock_all(&app);
    register_hotkeys(&app);
    save_now(&app);
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
fn update_widget(
    app: AppHandle,
    store: State<Store>,
    id: String,
    name: Option<String>,
    config: Option<serde_json::Value>,
) -> Result<(), String> {
    {
        let mut s = store.state.lock().unwrap();
        let w = s
            .widgets
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or("widget not found")?;
        if let Some(n) = name {
            w.name = n;
        }
        if let Some(c) = config {
            w.config = c;
        }
    }
    register_hotkeys(&app);
    save_now(&app);
    emit_changed(&app);
    Ok(())
}

/// A widget reports how wide it wants to be on the taskbar (logical px).
#[tauri::command]
fn set_dock_width(app: AppHandle, id: String, width: f64) {
    if !width.is_finite() || !(1.0..=640.0).contains(&width) {
        return;
    }
    let (changed, dock) = {
        let store = app.state::<Store>();
        let mut s = store.state.lock().unwrap();
        let dock = s.settings.dock;
        let mut changed = false;
        if let Some(w) = s.widgets.iter_mut().find(|w| w.id == id) {
            if w.dock_w.map(|d| (d - width).abs() > 0.5).unwrap_or(true) {
                w.dock_w = Some(width);
                changed = true;
            }
        }
        (changed, dock)
    };
    if changed {
        save_now(&app);
        if !dock {
            dock_all(&app);
        }
        emit_changed(&app);
    }
}

#[tauri::command]
async fn delete_widget(app: AppHandle, id: String) -> Result<(), String> {
    let label = format!("widget-{id}");
    let dock = {
        let store = app.state::<Store>();
        let mut s = store.state.lock().unwrap();
        s.widgets.retain(|w| w.id != id);
        s.settings.dock
    };
    let popup_for_this = app
        .state::<Store>()
        .popup
        .lock()
        .unwrap()
        .as_ref()
        .map(|(pid, _)| pid == &id)
        .unwrap_or(false);
    if popup_for_this {
        hide_popup(&app);
    }
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.destroy();
    }
    let _ = dock;
    dock_all(&app);
    register_hotkeys(&app);
    save_now(&app);
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
fn set_settings(app: AppHandle, settings: Settings) {
    apply_settings(&app, settings);
}

#[tauri::command]
fn get_autostart(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let m = app.autolaunch();
    let r = if enabled { m.enable() } else { m.disable() };
    r.map_err(|e| e.to_string())?;
    let now = m.is_enabled().unwrap_or(enabled);
    if let Some(h) = app.try_state::<TrayHandles>() {
        let _ = h.startup.set_checked(now);
    }
    emit_changed(&app);
    Ok(now)
}

// ───────────────────────── popup window ─────────────────────────

/// Show the shared popup (drawer, menu, metric details...) next to a widget's tile.
/// The widget's own window never resizes: the popup is positioned while hidden,
/// then shown, which is what makes opening feel smooth.
#[tauri::command]
async fn open_popup(
    app: AppHandle,
    id: String,
    kind: String,
    width: f64,
    height: f64,
    rename: Option<bool>,
    anchor: Option<[f64; 4]>,
    activate: Option<bool>,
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
    if !settings.dock && settings.undocked_mode == "hidden" {
        return Ok(());
    }
    let dock = settings.dock;
    let label = if dock { "appbar" } else { "floating" };
    let tile = app.get_webview_window(label).ok_or("no tile window")?;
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
        json!({ "id": id, "kind": kind, "up": up, "rename": rename.unwrap_or(false) }),
    );
    // Give the (hidden) webview a moment to render the new content before showing it.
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
fn close_popup(app: AppHandle) {
    hide_popup(&app);
}

/// Ask the popup to play its closing animation and then call `close_popup`.
#[tauri::command]
fn popup_request_close(app: AppHandle) {
    let _ = app.emit_to("popup", "popup-request-close", ());
}

/// Close a hover popup only if the cursor is outside both the tile and the popup.
#[tauri::command]
fn popup_close_if_away(app: AppHandle) {
    let Some(popup) = app.get_webview_window("popup") else {
        return;
    };
    let state = app.state::<Store>().popup.lock().unwrap().clone();
    let Some((id, kind)) = state else {
        return;
    };
    if kind == "menu" {
        return; // menus close on outside click / Esc, not on hover-out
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

// ───────────────────────── misc window commands ─────────────────────────

#[tauri::command]
fn dock_now(app: AppHandle) {
    dock_all(&app);
}

#[tauri::command]
fn edit_widget(app: AppHandle, id: String, intent: Option<String>) {
    show_hub(&app);
    let _ = app.emit_to("hub", "edit-widget", json!({ "id": id, "intent": intent }));
}

#[tauri::command]
fn show_hub_window(app: AppHandle) {
    show_hub(&app);
}

// ───────────────────────── launching ─────────────────────────

#[derive(Deserialize)]
struct LaunchItem {
    target: String,
    #[serde(default)]
    admin: bool,
}

fn launch_one(target: &str, admin: bool) {
    let t = target.trim();
    let is_plain_path = !t.contains("://") && !t.to_lowercase().starts_with("shell:");
    if admin && is_plain_path {
        // Triggers the normal Windows UAC prompt.
        let esc = t.replace('\'', "''");
        let mut cmd = Command::new("powershell");
        cmd.arg("-NoProfile")
            .arg("-NonInteractive")
            .arg("-WindowStyle")
            .arg("Hidden")
            .arg("-Command")
            .arg(format!("Start-Process -FilePath '{esc}' -Verb RunAs"));
        icons::quiet(&mut cmd);
        let _ = cmd.spawn();
    } else {
        let _ = open::that_detached(t);
    }
}

#[tauri::command]
fn launch(target: String, admin: Option<bool>) {
    launch_one(&target, admin.unwrap_or(false));
}

/// Launch several targets sequentially with `delay_ms` between each (staggered "Open All").
#[tauri::command]
fn launch_many(items: Vec<LaunchItem>, delay_ms: u64) {
    std::thread::spawn(move || {
        for (i, it) in items.iter().enumerate() {
            if i > 0 && delay_ms > 0 {
                std::thread::sleep(Duration::from_millis(delay_ms));
            }
            launch_one(&it.target, it.admin);
        }
    });
}

#[cfg(windows)]
#[tauri::command]
async fn running_windows_list(app: AppHandle) -> Result<Vec<running_windows::AppWindow>, String> {
    tauri::async_runtime::spawn_blocking(move || running_windows::list(&app))
        .await
        .map_err(|e| e.to_string())
}
#[cfg(windows)]
#[tauri::command]
async fn running_window_action(hwnd: String, pid: u32, action: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || running_windows::act(&hwnd, pid, &action))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn running_apps(app: AppHandle) -> Result<Vec<tools::RunningApp>, String> {
    tauri::async_runtime::spawn_blocking(move || tools::running_apps(&app))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn focus_app(pid: u32) {
    tools::focus_app(pid);
}

#[tauri::command]
fn close_app(pid: u32) {
    tools::close_app(pid);
}

#[tauri::command]
async fn http_get(url: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || tools::http_get(&url))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn take_screenshot(
    app: AppHandle,
    dir: String,
    monitors: Vec<usize>,
    delay_ms: Option<u64>,
) -> Result<String, String> {
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        tools::screenshot(&data, &dir, &monitors, delay_ms.unwrap_or(0))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn snip_region() {
    tools::snip();
}

#[tauri::command]
fn open_folder(path: String) {
    tools::open_folder(&path);
}

#[tauri::command]
fn default_dir(kind: String) -> String {
    tools::default_dir(&kind)
}

#[tauri::command]
async fn list_monitors() -> Vec<tools::Monitor> {
    tauri::async_runtime::spawn_blocking(tools::list_monitors)
        .await
        .unwrap_or_default()
}

#[tauri::command]
async fn ffmpeg_check(app: AppHandle, path: String) -> Result<String, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        tools::ffmpeg_check(&tools::resolve_ffmpeg(&dir, &path))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn install_ffmpeg(app: AppHandle) -> Result<String, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || tools::install_ffmpeg(&dir))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_audio(app: AppHandle, path: String) -> Result<Vec<String>, String> {
    let _ = path;
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || tools::native_audio_scan(&dir))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn record_start(app: AppHandle, opts: tools::RecOpts) -> Result<String, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || tools::record_start(&dir, opts))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn record_stop() -> Option<String> {
    tauri::async_runtime::spawn_blocking(tools::record_stop)
        .await
        .ok()
        .flatten()
}

#[tauri::command]
async fn replay_start(app: AppHandle, opts: tools::RecOpts, seconds: u32) -> Result<(), String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let r = tools::replay_start(&dir, opts, seconds);
        sounds::play(if r.is_ok() { "start" } else { "error" });
        r
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn replay_stop() {
    let _ = tauri::async_runtime::spawn_blocking(|| {
        tools::replay_stop();
        sounds::play("stop");
    })
    .await;
}

#[tauri::command]
async fn replay_status() -> Result<tools::ReplayStatus, String> {
    tauri::async_runtime::spawn_blocking(tools::replay_status)
        .await
        .map_err(|e| e.to_string())
}

fn save_clip_with_sound() -> Result<String, String> {
    let result = tools::save_clip();
    sounds::play(if result.is_ok() { "saved" } else { "error" });
    result
}

#[tauri::command]
async fn save_clip() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(save_clip_with_sound)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn list_clips(dir: String) -> Result<Vec<serde_json::Value>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = if dir.trim().is_empty() { tools::default_dir("video") } else { dir.trim().to_string() };
        let mut clips = Vec::new();
        let entries = match fs::read_dir(&dir) {
            Ok(v) => v,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(clips),
            Err(e) => return Err(e.to_string()),
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("");
            if !ext.eq_ignore_ascii_case("mp4") { continue; }
            let Ok(meta) = entry.metadata() else { continue; };
            if !meta.is_file() { continue; }
            let modified = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
            clips.push(json!({"name":entry.file_name().to_string_lossy(),"path":path.to_string_lossy(),"bytes":meta.len(),"modified":modified}));
        }
        clips.sort_by_key(|c| std::cmp::Reverse(c["modified"].as_u64().unwrap_or(0)));
        clips.truncate(200);
        Ok(clips)
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn record_status() -> Option<tools::RecStatus> {
    tools::record_status()
}

#[tauri::command]
async fn inspect_path(app: AppHandle, path: String) -> Result<icons::Inspected, String> {
    tauri::async_runtime::spawn_blocking(move || icons::inspect(&app, &path))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn scan_apps(app: AppHandle) -> Result<Vec<icons::ScannedApp>, String> {
    tauri::async_runtime::spawn_blocking(move || icons::scan(&app))
        .await
        .map_err(|e| e.to_string())
}

/// Copy a user-chosen image into the app data folder so it keeps working if the original moves.
#[tauri::command]
fn import_image(app: AppHandle, src: String) -> Result<String, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("images");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ext = Path::new(&src)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_lowercase();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dest = dir.join(format!("{stamp}.{ext}"));
    fs::copy(&src, &dest).map_err(|e| e.to_string())?;
    Ok(dest.to_string_lossy().to_string())
}

// ───────────────────────── app entry ─────────────────────────

// Native operations are serialized on the UI thread. The async command awaits the actual
// result without blocking the Windows message pump.
#[cfg(windows)]
#[tauri::command]
async fn window_preview(
    window: tauri::WebviewWindow,
    request: Option<widget_extras::PreviewRequest>,
    sequence: u64,
) -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let app = window.app_handle().clone();
    app.run_on_main_thread(move || {
        let _ = tx.send(widget_extras::preview(&window, request, sequence));
    })
    .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        rx.recv_timeout(Duration::from_secs(3))
            .map_err(|e| e.to_string())?
    })
    .await
    .map_err(|e| e.to_string())?
}
#[cfg(windows)]
#[tauri::command]
async fn notify_twitch_live(
    app: AppHandle,
    channel: String,
    viewers: Option<u64>,
    test: bool,
) -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let a = app.clone();
    app.run_on_main_thread(move || {
        let r = widget_extras::notify(&a, &channel, viewers, test).map(|shown| {
            if shown {
                sounds::play("live");
            }
        });
        let _ = tx.send(r);
    })
    .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        rx.recv_timeout(Duration::from_secs(3))
            .map_err(|e| e.to_string())?
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn companion_visible(slot: usize) -> bool {
    #[cfg(windows)]
    {
        companion::visible(slot)
    }
    #[cfg(not(windows))]
    {
        let _ = slot;
        false
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_hub(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .on_window_event(|window, event| {
            let label = window.label().to_string();
            match event {
                // Closing the hub follows the persisted app-wide preference.
                WindowEvent::CloseRequested { api, .. } if label == "hub" => {
                    api.prevent_close();
                    let app = window.app_handle();
                    let exit = app
                        .state::<Store>()
                        .state
                        .lock()
                        .unwrap()
                        .settings
                        .close_behavior
                        == "exit";
                    if exit {
                        quit_app(app);
                    } else {
                        let _ = window.hide();
                    }
                }
                // Clicking anywhere else closes the popup.
                WindowEvent::Focused(false) if label == "popup" => {
                    let app = window.app_handle();
                    let recent = app
                        .state::<Store>()
                        .popup_shown
                        .lock()
                        .unwrap()
                        .map(|t| t.elapsed() < Duration::from_millis(350))
                        .unwrap_or(false);
                    if !recent {
                        hide_popup(app);
                    }
                }
                WindowEvent::Moved(pos) if label.starts_with("widget-") => {
                    let app = window.app_handle();
                    let store = app.state::<Store>();
                    let id = &label[7..];
                    {
                        let mut s = store.state.lock().unwrap();
                        if !s.settings.dock {
                            if let Some(w) = s.widgets.iter_mut().find(|w| w.id == id) {
                                w.x = Some(pos.x);
                                w.y = Some(pos.y);
                            }
                        }
                    }
                    save_soon(app);
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            floating_monitors,
            floating_visible,
            library::clip_access,
            library::clip_manage,
            library::export_config,
            library::import_config,
            library::open_data_folder,
            companion_visible,
            window_preview,
            notify_twitch_live,
            reorder_widget,
            set_widget_enabled,
            sounds::play_ui_sound,
            get_metrics,
            metrics_history,
            create_widget,
            update_widget,
            set_dock_width,
            delete_widget,
            set_settings,
            set_appbar_enabled,
            windows_taskbar_theme,
            get_autostart,
            set_autostart,
            open_popup,
            close_popup,
            popup_request_close,
            popup_close_if_away,
            dock_now,
            edit_widget,
            show_hub_window,
            launch,
            launch_many,
            inspect_path,
            scan_apps,
            import_image,
            running_apps,
            running_windows_list,
            running_window_action,
            focus_app,
            close_app,
            http_get,
            take_screenshot,
            snip_region,
            open_folder,
            default_dir,
            list_monitors,
            ffmpeg_check,
            install_ffmpeg,
            list_audio,
            record_start,
            record_stop,
            record_status,
            replay_start,
            replay_stop,
            replay_status,
            list_clips,
            save_clip,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let dir = handle.path().app_data_dir()?;
            fs::create_dir_all(dir.join("icons")).ok();
            fs::create_dir_all(dir.join("images")).ok();
            icons::install_scripts(&dir);
            app.manage(Store::load(&dir));

            let (locked, widgets) = {
                let store = handle.state::<Store>();
                let s = store.state.lock().unwrap();
                (s.settings.locked, s.widgets.clone())
            };
            let autostart_on = handle.autolaunch().is_enabled().unwrap_or(false);

            // ── System tray ──
            let lock_item = CheckMenuItemBuilder::with_id("lock", "Lock widget positions")
                .checked(locked)
                .build(app)?;
            let startup_item =
                CheckMenuItemBuilder::with_id("startup", "Launch at Windows startup")
                    .checked(autostart_on)
                    .build(app)?;
            let menu = MenuBuilder::new(app)
                .item(&MenuItemBuilder::with_id("hub", "Open Snow’s Widgets").build(app)?)
                .item(&MenuItemBuilder::with_id("settings", "Settings").build(app)?)
                .item(&MenuItemBuilder::with_id("add", "Add New Widget…").build(app)?)
                .item(&MenuItemBuilder::with_id("clip-save", "Save clip").build(app)?)
                .item(&MenuItemBuilder::with_id("clip-stop", "Disable clipping").build(app)?)
                .item(&MenuItemBuilder::with_id("redock", "Restore taskbar widgets").build(app)?)
                .separator()
                .item(&lock_item)
                .item(&startup_item)
                .separator()
                .item(&MenuItemBuilder::with_id("quit", "Exit Snow’s Widgets").build(app)?)
                .build()?;
            app.manage(TrayHandles {
                lock: lock_item,
                startup: startup_item,
            });

            let _tray = TrayIconBuilder::new()
                .icon(tauri::image::Image::new(
                    include_bytes!("../icons/tray.rgba"),
                    32,
                    32,
                ))
                .tooltip(APP_NAME)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "hub" => show_hub(app),
                    "settings" => {
                        show_hub(app);
                        let _ = app.emit_to("hub", "open-settings", ());
                    }
                    "add" => {
                        show_hub(app);
                        let _ = app.emit_to("hub", "open-add", ());
                    }
                    "redock" => request_dock(app),
                    "clip-save" => {
                        std::thread::spawn(|| {
                            if let Err(e) = save_clip_with_sound() {
                                eprintln!("[tray] {e}");
                            }
                        });
                    }
                    "clip-stop" => {
                        std::thread::spawn(|| {
                            tools::replay_stop();
                            sounds::play("stop");
                        });
                    }
                    "lock" => {
                        let checked = app
                            .state::<TrayHandles>()
                            .lock
                            .is_checked()
                            .unwrap_or(false);
                        let mut s = app.state::<Store>().state.lock().unwrap().settings.clone();
                        s.locked = checked;
                        apply_settings(app, s);
                    }
                    "startup" => {
                        let checked = app
                            .state::<TrayHandles>()
                            .startup
                            .is_checked()
                            .unwrap_or(false);
                        let m = app.autolaunch();
                        let _ = if checked { m.enable() } else { m.disable() };
                        emit_changed(app);
                    }
                    "quit" => quit_app(app),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_hub(tray.app_handle());
                    }
                })
                .build(app)?;

            // Shared AppBar HWND is the only registered shell window.
            create_popup(&handle)?;
            WebviewWindowBuilder::new(
                &handle,
                "appbar",
                WebviewUrl::App("index.html?view=appbar".into()),
            )
            .title("Snow AppBar")
            .decorations(false)
            .transparent(false)
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .focused(false)
            .visible(false)
            .inner_size(800.0, 32.0)
            .build()?;
            WebviewWindowBuilder::new(
                &handle,
                "floating",
                WebviewUrl::App("index.html?view=appbar&floating=1".into()),
            )
            .title("Snow Floating Widgets")
            .decorations(false)
            .transparent(false)
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .focused(false)
            .visible(false)
            .inner_size(800.0, 32.0)
            .build()?;
            #[cfg(windows)]
            if let Some(w) = handle.get_webview_window("floating") {
                if let Ok(h) = w.hwnd() {
                    floating::install(h.0 as windows_sys::Win32::Foundation::HWND);
                }
            }
            #[cfg(windows)]
            appbar::install(&handle).map_err(std::io::Error::other)?;
            #[cfg(windows)]
            if let Err(e) = companion::install(&handle) {
                appbar::layout_note(&handle, &format!("COMPANION install failed: {e}"));
            }
            sync_layout(&handle);
            let monitor_app = handle.clone();
            std::thread::spawn(move || {
                let pending = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                while !EXITING.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(400));
                    let enabled = {
                        let store = monitor_app.state::<Store>();
                        let s = store.state.lock().unwrap();
                        !s.settings.dock
                            && s.settings.undocked_mode == "floating"
                            && s.widgets.iter().any(|w| w.enabled)
                    };
                    if enabled && !pending.swap(true, Ordering::AcqRel) {
                        let a = monitor_app.clone();
                        let flag = pending.clone();
                        if monitor_app
                            .run_on_main_thread(move || {
                                if !EXITING.load(Ordering::SeqCst) {
                                    let s = a.state::<Store>().state.lock().unwrap().clone();
                                    sync_floating(&a, &s);
                                }
                                flag.store(false, Ordering::Release);
                            })
                            .is_err()
                        {
                            pending.store(false, Ordering::Release);
                        }
                    }
                }
            });
            register_hotkeys(&handle);
            metrics::start(handle.clone());
            let show_on_start = {
                let store = handle.state::<Store>();
                let state = store.state.lock().unwrap();
                !state.settings.start_minimized || !state.settings.animation_choice_made
            };
            if widgets.is_empty() || show_on_start {
                show_hub(&handle);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Snow's Widgets")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                #[cfg(windows)]
                {
                    widget_extras::shutdown();
                    companion::shutdown();
                    appbar::shutdown();
                }
                tools::shutdown_recorders();
            }
        });
}
