//! Global keyboard shortcuts (per-folder hotkeys and the clip hotkey).

use crate::commands::clipping::save_clip_with_sound;
use crate::state::Store;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// Registers each widget's optional `config.hotkey` (e.g. "Ctrl+Alt+1").
/// Pressing it tells that widget's window to toggle its drawer.
pub(crate) fn register_hotkeys(app: &AppHandle) {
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
