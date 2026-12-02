//! Auto-updates from GitHub Releases (Tauri updater).
//!
//! Each release publishes `latest.json` plus the signed installer. The app checks it at start and
//! from Settings > About; installing downloads the new setup, runs it quietly and restarts.
//! Signatures are checked against the public key in `tauri.conf.json`, so only builds signed
//! with our private updater key are accepted.

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub version: String,
    pub notes: Option<String>,
}

#[tauri::command]
pub(crate) async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?;
    Ok(update.map(|u| UpdateInfo {
        version: u.version,
        notes: u.body,
    }))
}

/// Download, install and restart. Progress is sent as "update-progress" (0-100).
#[tauri::command]
pub(crate) async fn install_update(app: AppHandle) -> Result<(), String> {
    let Some(update) = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?
    else {
        return Err("Already up to date.".into());
    };
    let mut received = 0usize;
    let progress = app.clone();
    update
        .download_and_install(
            move |chunk, total| {
                received += chunk;
                if let Some(total) = total {
                    let _ = progress.emit(
                        "update-progress",
                        (received as u64 * 100 / total.max(1)) as u32,
                    );
                }
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;
    app.restart();
}

/// Quiet check 20 s after start, then every 6 hours: tells the Home page, the tray and (at most
/// once a day per version) Windows when a new version exists.
#[cfg_attr(debug_assertions, allow(dead_code))]
pub fn check_in_background(app: AppHandle) {
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(20));
        loop {
            if let Ok(Some(info)) = tauri::async_runtime::block_on(check_update(app.clone())) {
                crate::update_reminder::on_update_found(&app, &info.version);
                let _ = app.emit("update-available", info);
            }
            std::thread::sleep(std::time::Duration::from_secs(6 * 60 * 60));
        }
    });
}
