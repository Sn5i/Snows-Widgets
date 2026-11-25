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
        return appbar::windows_taskbar_theme();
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
