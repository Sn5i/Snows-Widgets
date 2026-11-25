//! Commands for the clipping engine and the clip library.

use crate::{capture, shell, sounds};
use serde_json::json;
use std::{fs, time::UNIX_EPOCH};
use tauri::{AppHandle, Manager};

#[tauri::command]
pub(crate) fn open_folder(path: String) {
    shell::open_folder(&path);
}

#[tauri::command]
pub(crate) fn default_dir(kind: String) -> String {
    capture::default_dir(&kind)
}

#[tauri::command]
pub(crate) async fn list_monitors() -> Vec<capture::Monitor> {
    tauri::async_runtime::spawn_blocking(capture::list_monitors)
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub(crate) async fn list_audio(app: AppHandle) -> Result<Vec<String>, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || capture::audio_devices(&dir))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn replay_start(
    app: AppHandle,
    opts: capture::RecOpts,
    seconds: u32,
) -> Result<(), String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let r = capture::replay_start(&dir, opts, seconds);
        sounds::play(if r.is_ok() { "start" } else { "error" });
        r
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn replay_stop() {
    let _ = tauri::async_runtime::spawn_blocking(|| {
        capture::replay_stop();
        sounds::play("stop");
    })
    .await;
}

#[tauri::command]
pub(crate) async fn replay_status() -> Result<capture::ReplayStatus, String> {
    tauri::async_runtime::spawn_blocking(capture::replay_status)
        .await
        .map_err(|e| e.to_string())
}

pub(crate) fn save_clip_with_sound() -> Result<String, String> {
    let result = capture::save_clip();
    sounds::play(if result.is_ok() { "saved" } else { "error" });
    result
}

#[tauri::command]
pub(crate) async fn save_clip() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(save_clip_with_sound)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn list_clips(dir: String) -> Result<Vec<serde_json::Value>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = if dir.trim().is_empty() { capture::default_dir("video") } else { dir.trim().to_string() };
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
