//! Bar layout: apply settings, dock widgets into the AppBar, and drive the floating bar.

use crate::app::{emit_changed, EXITING};
use crate::popup::hide_popup;
use crate::state::{save_now, AppState, Settings, Store};
use crate::TrayHandles;
use crate::{appbar, floating, sounds};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager};

pub(crate) fn apply_settings(app: &AppHandle, mut new: Settings) {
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
pub(crate) fn request_dock(app: &AppHandle) {
    let mut s = app.state::<Store>().state.lock().unwrap().settings.clone();
    s.dock = true;
    apply_settings(app, s);
}
// Legacy UI Automation script is no longer started; retained for old source compatibility.
pub(crate) fn dock_all(app: &AppHandle) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || sync_layout(&a));
}
// Floating bar uses a separate HWND, never registered with the Windows shell.
pub(crate) fn sync_layout(app: &AppHandle) {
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
pub(crate) fn sync_floating(app: &AppHandle, state: &AppState) {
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
