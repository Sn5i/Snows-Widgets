//! Bar layout: apply settings, dock widgets into the AppBar, and drive the floating bar.

use crate::app::{emit_changed, EXITING};
use crate::popup::hide_popup;
use crate::state::{save_now, zones_wanted, AppState, BarMode, Settings, Store};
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
    crate::state::normalise_bar_mode(&mut new);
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
    new.floating_length = new.floating_length.min(100);
    new.app_zoom = new.app_zoom.clamp(80, 150);
    if new.language != "ar" {
        new.language = "en".into();
    }
    {
        // Companion list: only existing widgets, no duplicates, at most COMPANION_MAX.
        let ids: Vec<String> = app
            .state::<Store>()
            .state
            .lock()
            .unwrap()
            .widgets
            .iter()
            .map(|w| w.id.clone())
            .collect();
        if let Some(list) = new.companion_widgets.as_mut() {
            let mut seen = std::collections::HashSet::new();
            list.retain(|id| ids.contains(id) && seen.insert(id.clone()));
            list.truncate(crate::state::COMPANION_MAX_WIDGETS);
        }
    }
    if new.remote.enabled && new.remote.key.is_empty() {
        new.remote.key = crate::remote::new_key();
    }
    new.shortcuts
        .retain(|id, keys| !keys.trim().is_empty() && !id.starts_with("sb.action"));
    new.companion_shapes
        .retain(|_, shape| crate::companion::SHAPES.contains(&shape.as_str()));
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
    let switching = old.bar_mode != new.bar_mode;
    save_now(app);
    if let Some(h) = app.try_state::<TrayHandles>() {
        let _ = h.lock.set_checked(new.locked);
    }
    if old.bar_mode != new.bar_mode
        || old.floating_monitor != new.floating_monitor
        || old.floating_edge != new.floating_edge
        || old.floating_alignment != new.floating_alignment
        || old.floating_gap != new.floating_gap
        || old.floating_length != new.floating_length
        || old.appbar_height != new.appbar_height
        || old.appbar_alignment != new.appbar_alignment
        || old.twitch_side != new.twitch_side
    {
        hide_popup(app);
    }
    if switching {
        // A new bar starts with its own fullscreen state; don't carry the old bar's Game mode.
        crate::app::set_game_mode(app, false);
    }
    if old.shortcuts != new.shortcuts {
        crate::hotkeys::register_hotkeys(app);
    }
    dock_all(app);
    emit_changed(app);
}
pub(crate) fn request_dock(app: &AppHandle) {
    let mut s = app.state::<Store>().state.lock().unwrap().settings.clone();
    // "Pin to Taskbar": back to the widgets' home in the taskbar, unless the Snow bar is in use.
    if !s.bar().uses_appbar() {
        s.bar_mode = "taskbar".into();
    }
    apply_settings(app, s);
}
// Legacy UI Automation script is no longer started; retained for old source compatibility.
pub(crate) fn dock_all(app: &AppHandle) {
    let a = app.clone();
    on_main_later(app, move || sync_layout(&a));
}

/// Run `f` on the main thread *after* the current call returns. `run_on_main_thread` runs `f`
/// at once when called from the main thread (e.g. inside a command); building a window there
/// waits on Windows messages, lets a second layout pass start building the same window, and
/// the app freezes (v0.9 bug: switching to Floating / back to the taskbar). Posting from a
/// short-lived thread always queues it behind the current call.
pub(crate) fn on_main_later(app: &AppHandle, f: impl FnOnce() + Send + 'static) {
    let a = app.clone();
    std::thread::spawn(move || {
        let _ = a.run_on_main_thread(f);
    });
}

/// Guards window creation against a second build starting while the first is still running.
pub(crate) struct Building(&'static std::sync::atomic::AtomicBool);
impl Building {
    pub(crate) fn start(flag: &'static std::sync::atomic::AtomicBool) -> Option<Self> {
        (!flag.swap(true, Ordering::SeqCst)).then_some(Self(flag))
    }
}
impl Drop for Building {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}
static FLOATING_BUILDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
// Floating bar uses a separate HWND, never registered with the Windows shell.
pub(crate) fn sync_layout(app: &AppHandle) {
    let mut state = app.state::<Store>().state.lock().unwrap().clone();
    if EXITING.load(Ordering::SeqCst) {
        return;
    }
    sounds::configure(&state.settings);
    state.widgets.retain(|w| w.enabled);
    let glass = state.settings.bar() == BarMode::Glass;
    // The Glass bar replaces the taskbar, so it shows even with no widgets (Start, apps, clock).
    let snowbar =
        glass || (state.settings.bar() == BarMode::Snowbar && !state.widgets.is_empty());
    #[cfg(windows)]
    appbar::configure(
        snowbar,
        state.settings.appbar_height as i32,
        state.settings.hide_in_fullscreen,
        glass,
    );
    #[cfg(windows)]
    crate::taskbar_host::configure(app, zones_wanted(&state.settings, state.widgets.len()));
    for (label, w) in app.webview_windows() {
        if label.starts_with("widget-") {
            let _ = w.hide();
            let _ = w.destroy();
        }
    }
    // Explicitly hide the disabled HWND, not just its React contents.
    if !snowbar {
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
/// The Floating Bar's length along its edge: `fit` (just the tiles) at 0 %, `max` (the whole
/// usable edge) at 100 %, never longer than `max`.
pub(crate) fn stretched_length(fit: i32, max: i32, percent: u32) -> i32 {
    let p = percent.min(100) as i64;
    let fit = fit.min(max) as i64;
    (fit + (max as i64 - fit) * p / 100) as i32
}

/// Create the Floating Bar window the first time it is needed (always on the main thread).
pub(crate) fn create_floating(app: &AppHandle) {
    if app.get_webview_window("floating").is_some() {
        return;
    }
    let Some(_building) = Building::start(&FLOATING_BUILDING) else {
        return; // already being built further up this call stack
    };
    let built = tauri::WebviewWindowBuilder::new(
        app,
        "floating",
        tauri::WebviewUrl::App("index.html?view=appbar&floating=1".into()),
    )
    .title("Snow Floating Widgets")
    .decorations(false)
    .transparent(false)
    .shadow(true) // soft system shadow under the Floating Bar
    .resizable(false)
    .skip_taskbar(true)
    .focused(false)
    .visible(false)
    .inner_size(800.0, 32.0)
    .build();
    match built {
        #[cfg(windows)]
        Ok(w) => {
            if let Ok(h) = w.hwnd() {
                floating::install(h.0 as windows_sys::Win32::Foundation::HWND);
            }
        }
        #[cfg(not(windows))]
        Ok(_) => {}
        Err(e) => appbar::layout_note(app, &format!("FLOAT create failed: {e}")),
    }
}

pub(crate) fn sync_floating(app: &AppHandle, state: &AppState) {
    let mut enabled_state = state.clone();
    enabled_state.widgets.retain(|w| w.enabled);
    let state = &enabled_state;
    let settings = &state.settings;
    let wanted = settings.bar() == BarMode::Floating && !state.widgets.is_empty();
    let Some(w) = app.get_webview_window("floating") else {
        if wanted {
            // Build it on the main thread (never inside a command), then lay it out.
            let a = app.clone();
            on_main_later(app, move || {
                create_floating(&a);
                let s = a.state::<Store>().state.lock().unwrap().clone();
                if a.get_webview_window("floating").is_some() {
                    sync_floating(&a, &s);
                }
            });
        }
        return;
    };
    if !wanted {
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
    let max_w = (size.width as i32 - 2 * gap).max(1);
    let max_h = (size.height as i32 - 2 * gap).max(1);
    let mut pw = ((logical_w * scale).ceil() as i32).min(max_w);
    let mut ph = ((logical_h * scale).ceil() as i32).min(max_h);
    if vertical {
        ph = stretched_length(ph, max_h, settings.floating_length);
    } else {
        pw = stretched_length(pw, max_w, settings.floating_length);
    }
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

#[cfg(test)]
mod length_tests {
    use super::stretched_length;

    #[test]
    fn stretched_length_zero_is_fit() {
        assert_eq!(stretched_length(300, 1900, 0), 300);
    }

    #[test]
    fn stretched_length_full_is_max() {
        assert_eq!(stretched_length(300, 1900, 100), 1900);
    }

    #[test]
    fn stretched_length_half() {
        assert_eq!(stretched_length(300, 1900, 50), 1100);
    }

    #[test]
    fn stretched_length_never_exceeds_max() {
        assert_eq!(stretched_length(2500, 1900, 100), 1900);
        assert_eq!(stretched_length(300, 1900, 250), 1900);
        assert_eq!(stretched_length(2500, 1900, 0), 1900);
    }

    #[test]
    fn settings_without_floating_length_load_as_zero() {
        let old: crate::state::Settings =
            serde_json::from_str(r#"{"dock":false,"floatingEdge":"left","floatingGap":8}"#)
                .unwrap();
        assert_eq!(old.floating_length, 0);
    }
}
