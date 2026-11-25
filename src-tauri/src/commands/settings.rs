//! Commands for app settings, autostart, display info and the background photo.

use crate::app::emit_changed;
use crate::appbar;
use crate::layout::apply_settings;
use crate::state::Settings;
use crate::TrayHandles;
use serde_json::json;
use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

#[tauri::command]
pub(crate) fn floating_visible(app: AppHandle) -> bool {
    app.get_webview_window("floating")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}
#[tauri::command]
pub(crate) fn floating_monitors(app: AppHandle) -> Vec<serde_json::Value> {
    app.available_monitors().unwrap_or_default().iter().map(|m|json!({"name":m.name().cloned().unwrap_or_default(),"width":m.size().width,"height":m.size().height})).collect()
}
#[tauri::command]
pub(crate) fn windows_taskbar_theme() -> serde_json::Value {
    #[cfg(windows)]
    {
        appbar::windows_taskbar_theme()
    }
    #[cfg(not(windows))]
    {
        json!({"light":false,"accent":null})
    }
}

#[tauri::command]
pub(crate) fn set_settings(app: AppHandle, settings: Settings) {
    apply_settings(&app, settings);
}

/// The user's "start with Windows" choice, kept in the data folder because installing an
/// update can remove the Windows Run entry.
fn autostart_choice_file(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("start-with-windows"))
}

pub(crate) fn remember_autostart(app: &AppHandle, enabled: bool) {
    if let Some(path) = autostart_choice_file(app) {
        let _ = fs::write(path, if enabled { "1" } else { "0" });
    }
}

/// At start: make the Run entry match the saved choice and point at this exe.
/// Returns whether the app starts with Windows.
pub(crate) fn restore_autostart(app: &AppHandle) -> bool {
    let launcher = app.autolaunch();
    let registered = launcher.is_enabled().unwrap_or(false);
    let wanted = match autostart_choice_file(app).and_then(|p| fs::read_to_string(p).ok()) {
        Some(choice) => choice.trim() == "1",
        None => {
            remember_autostart(app, registered);
            registered
        }
    };
    if wanted {
        let _ = launcher.enable(); // also refreshes the exe path
    } else if registered {
        let _ = launcher.disable();
    }
    wanted
}

#[tauri::command]
pub(crate) fn get_autostart(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
pub(crate) fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let m = app.autolaunch();
    let r = if enabled { m.enable() } else { m.disable() };
    r.map_err(|e| e.to_string())?;
    let now = m.is_enabled().unwrap_or(enabled);
    remember_autostart(&app, now);
    if let Some(h) = app.try_state::<TrayHandles>() {
        let _ = h.startup.set_checked(now);
    }
    emit_changed(&app);
    Ok(now)
}

/// Copy a user-chosen image into the app data folder so it keeps working if the original moves.
#[tauri::command]
pub(crate) fn import_image(app: AppHandle, src: String) -> Result<String, String> {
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

/// Windows light/dark mode, accent color and transparency, for the "Match Windows" themes.
#[tauri::command]
pub(crate) fn windows_appearance() -> crate::appearance::WindowsAppearance {
    crate::appearance::windows_appearance()
}

/// Colors taken from the background photo, for the "Match background" theme.
#[tauri::command]
pub(crate) async fn background_palette(path: String) -> Result<crate::appearance::Palette, String> {
    tauri::async_runtime::spawn_blocking(move || crate::appearance::background_palette(&path))
        .await
        .map_err(|e| e.to_string())?
}

/// Give the calling window the Windows 11 Mica material ("mica"), or remove it ("none").
#[tauri::command]
pub(crate) fn set_window_material(
    window: tauri::WebviewWindow,
    material: String,
) -> Result<(), String> {
    use tauri::window::{Effect, EffectsBuilder};
    let effects = match material.as_str() {
        "mica" => Some(EffectsBuilder::new().effect(Effect::Mica).build()),
        _ => None,
    };
    window.set_effects(effects).map_err(|e| e.to_string())
}
