//! Global keyboard shortcuts.
//!
//! * Clipping widgets: save a clip (`clipHotkey`) and turn clipping on/off (`toggleHotkey`).
//! * Folder widgets: toggle the drawer (`hotkey`) and launch every app (`openAllHotkey`).

use crate::capture::{self, RecOpts};
use crate::commands::clipping::save_clip_with_sound;
use crate::commands::launch::{launch_many, LaunchItem};
use crate::sounds;
use crate::state::{Store, WidgetInstance};
use tauri::{AppHandle, Emitter, Manager};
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

/// Turn clipping on with this widget's settings, or off if it is already running.
fn toggle_clipping(app: &AppHandle, config: serde_json::Value) {
    let Ok(data_dir) = app.path().app_data_dir() else {
        sounds::play("error");
        return;
    };
    std::thread::spawn(move || {
        if capture::replay_status().running {
            capture::replay_stop();
            sounds::play("stop");
        } else {
            let (options, seconds) = RecOpts::from_widget_config(&config);
            let started = capture::replay_start(&data_dir, options, seconds);
            sounds::play(if started.is_ok() { "start" } else { "error" });
        }
    });
}

/// Launch every app in a folder, honouring "Show Open All" and the stagger delay.
fn open_all(app: &AppHandle, config: &serde_json::Value) {
    if config.get("showOpenAll").and_then(|v| v.as_bool()) == Some(false) {
        return;
    }
    let items: Vec<LaunchItem> = config
        .get("apps")
        .and_then(|v| v.as_array())
        .map(|apps| {
            apps.iter()
                .filter_map(|app| {
                    Some(LaunchItem {
                        target: app.get("target")?.as_str()?.to_string(),
                        admin: app.get("admin").and_then(|v| v.as_bool()).unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let delay_ms = app
        .state::<Store>()
        .state
        .lock()
        .unwrap()
        .settings
        .open_all_delay_ms;
    launch_many(items, delay_ms);
}

/// (Re)register every shortcut from the current widget configs.
pub(crate) fn register_hotkeys(app: &AppHandle) {
    let _ = app.global_shortcut().unregister_all();
    let widgets = app.state::<Store>().state.lock().unwrap().widgets.clone();

    for widget in widgets.iter().filter(|w| w.kind == "recorder") {
        if let Some(keys) = shortcut(widget, "clipHotkey") {
            on_press(app, &keys, |_| {
                std::thread::spawn(|| {
                    let _ = save_clip_with_sound();
                });
            });
        }
        if let Some(keys) = shortcut(widget, "toggleHotkey") {
            let config = widget.config.clone();
            on_press(app, &keys, move |app| toggle_clipping(app, config.clone()));
        }
    }

    for widget in widgets.iter().filter(|w| w.enabled) {
        if let Some(keys) = shortcut(widget, "hotkey") {
            let id = widget.id.clone();
            on_press(app, &keys, move |app| {
                let docked = app.state::<Store>().state.lock().unwrap().settings.dock;
                let target = if docked { "appbar" } else { "floating" };
                let _ = app.emit_to(target, "hotkey", id.clone());
            });
        }
        if widget.kind == "folder" {
            if let Some(keys) = shortcut(widget, "openAllHotkey") {
                let config = widget.config.clone();
                on_press(app, &keys, move |app| open_all(app, &config));
            }
        }
    }
}
