//! Global keyboard shortcuts.
//!
//! * Clipping widgets: save a clip (`clipHotkey`) and turn clipping on/off (`toggleHotkey`).
//! * Folder widgets: toggle the drawer (`hotkey`) and launch every app (`openAllHotkey`).
//! * v0.8 Shortcuts page: app-wide actions in `settings.shortcuts` (see actions.rs).

use crate::actions::{open_all, run_from_hotkey, toggle_clipping, toggle_drawer};
use crate::commands::clipping::{save_clip_with_sound, toggle_device_mute};
use crate::sounds;
use crate::state::{Store, WidgetInstance};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// The trimmed shortcut stored under `key` in a widget's config, if any.
fn shortcut(widget: &WidgetInstance, key: &str) -> Option<String> {
    widget
        .config
        .get(key)
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Register `callback` for `keys`, firing once per key press (not on release).
fn on_press(app: &AppHandle, keys: &str, callback: impl Fn(&AppHandle) + Send + Sync + 'static) {
    let _ = app
        .global_shortcut()
        .on_shortcut(keys, move |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                callback(app);
            }
        });
}

/// (Re)register every shortcut from the current widget configs.
pub(crate) fn register_hotkeys(app: &AppHandle) {
    let _ = app.global_shortcut().unregister_all();
    let (widgets, shortcuts) = {
        let store = app.state::<Store>();
        let s = store.state.lock().unwrap();
        (s.widgets.clone(), s.settings.shortcuts.clone())
    };

    for (action, keys) in shortcuts {
        let keys = keys.trim().to_string();
        if !keys.is_empty() {
            on_press(app, &keys, move |app| run_from_hotkey(app, action.clone()));
        }
    }

    for widget in widgets.iter().filter(|w| w.kind == "recorder") {
        if let Some(keys) = shortcut(widget, "clipHotkey") {
            on_press(app, &keys, |app| {
                let app = app.clone();
                std::thread::spawn(move || {
                    let _ = save_clip_with_sound(&app);
                });
            });
        }
        if let Some(keys) = shortcut(widget, "toggleHotkey") {
            let config = widget.config.clone();
            on_press(app, &keys, move |app| {
                let (app, config) = (app.clone(), config.clone());
                std::thread::spawn(move || {
                    let _ = toggle_clipping(&app, &config);
                });
            });
        }
        // v0.8: one optional shortcut per audio source that mutes / unmutes it in clips.
        if let Some(map) = widget.config.get("muteHotkeys").and_then(|v| v.as_object()) {
            for (device, keys) in map {
                let Some(keys) = keys.as_str().map(str::trim).filter(|k| !k.is_empty()) else {
                    continue;
                };
                let (id, device) = (widget.id.clone(), device.clone());
                on_press(app, keys, move |app| {
                    let (app, id, device) = (app.clone(), id.clone(), device.clone());
                    std::thread::spawn(move || {
                        let r = toggle_device_mute(&app, &id, &device);
                        sounds::play(match r {
                            Ok(true) => "stop",
                            Ok(false) => "start",
                            Err(_) => "error",
                        });
                    });
                });
            }
        }
    }

    for widget in widgets.iter().filter(|w| w.enabled) {
        if let Some(keys) = shortcut(widget, "hotkey") {
            let id = widget.id.clone();
            on_press(app, &keys, move |app| toggle_drawer(app, &id));
        }
        if widget.kind == "folder" {
            if let Some(keys) = shortcut(widget, "openAllHotkey") {
                let config = widget.config.clone();
                on_press(app, &keys, move |app| open_all(app, &config));
            }
        }
    }
}
