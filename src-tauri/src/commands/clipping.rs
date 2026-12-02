//! Commands for the clipping engine and the clip library.

use crate::{capture, shell, sounds};
use serde_json::json;
use std::{fs, time::UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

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
pub(crate) async fn capture_caps(app: AppHandle) -> Result<capture::Caps, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || capture::capabilities(&dir))
        .await
        .map_err(|e| e.to_string())?
}

/// Mute or unmute one audio device of a Clipping widget: remembered in its settings and, when
/// clipping is on, applied at once. Used by the mute buttons and the mute hotkeys.
/// Returns the device's new state (true = muted).
pub(crate) fn toggle_device_mute(
    app: &AppHandle,
    widget_id: &str,
    device: &str,
) -> Result<bool, String> {
    let (index, muted) = {
        let store = app.state::<crate::state::Store>();
        let mut s = store.state.lock().unwrap();
        let w = s
            .widgets
            .iter_mut()
            .find(|w| w.id == widget_id)
            .ok_or("widget not found")?;
        let devices: Vec<String> = w
            .config
            .get("audioDevices")
            .and_then(|v| v.as_array())
            .map(|l| {
                l.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let index = devices
            .iter()
            .position(|d| d == device)
            .ok_or("This audio source is not selected")?;
        let mut list: Vec<String> = w
            .config
            .get("mutedDevices")
            .and_then(|v| v.as_array())
            .map(|l| {
                l.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let muted = !list.iter().any(|d| d == device);
        if muted {
            list.push(device.to_string());
        } else {
            list.retain(|d| d != device);
        }
        if let Some(obj) = w.config.as_object_mut() {
            obj.insert("mutedDevices".into(), json!(list));
        }
        (index, muted)
    };
    crate::state::save_now(app);
    crate::app::emit_changed(app);
    if capture::replay_status().running {
        // Clipping started with other devices: the setting is saved and applies next start.
        let _ = capture::set_muted(index, muted);
    }
    Ok(muted)
}

/// Live only (the settings page saves the choice itself): mute device `index` while clipping.
#[tauri::command]
pub(crate) async fn replay_set_muted(index: usize, on: bool) -> Result<Vec<bool>, String> {
    tauri::async_runtime::spawn_blocking(move || capture::set_muted(index, on))
        .await
        .map_err(|e| e.to_string())?
}

/// Set one audio source's volume in clips (0-150 %): saved in the widget's settings and, when
/// clipping is on, applied at once (Companion / popup mixer sliders).
#[tauri::command]
pub(crate) async fn replay_set_volume(
    app: AppHandle,
    widget_id: String,
    device: String,
    percent: u32,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let percent = percent.min(150);
        let index = {
            let store = app.state::<crate::state::Store>();
            let mut s = store.state.lock().unwrap();
            let w = s
                .widgets
                .iter_mut()
                .find(|w| w.id == widget_id)
                .ok_or("widget not found")?;
            let index = w
                .config
                .get("audioDevices")
                .and_then(|v| v.as_array())
                .and_then(|l| l.iter().position(|v| v.as_str() == Some(device.as_str())))
                .ok_or("This audio source is not selected")?;
            if let Some(obj) = w.config.as_object_mut() {
                let gains = obj.entry("audioGains").or_insert_with(|| json!({}));
                if !gains.is_object() {
                    *gains = json!({});
                }
                gains[device.as_str()] = json!(percent);
            }
            index
        };
        crate::state::save_soon(&app);
        crate::app::emit_changed(&app);
        if capture::replay_status().running {
            let _ = capture::set_volume(index, percent);
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn replay_toggle_mute(
    app: AppHandle,
    widget_id: String,
    device: String,
) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || toggle_device_mute(&app, &widget_id, &device))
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
        let _ = app.emit("replay-changed", ());
        r
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn replay_stop(app: AppHandle) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        capture::replay_stop();
        sounds::play("stop");
        let _ = app.emit("replay-changed", ());
    })
    .await;
}

#[tauri::command]
pub(crate) async fn replay_status() -> Result<capture::ReplayStatus, String> {
    tauri::async_runtime::spawn_blocking(capture::replay_status)
        .await
        .map_err(|e| e.to_string())
}

/// Save a clip from any trigger (popup button, shortcut, Stream Deck, tray): play the tone,
/// tell the Clipping tiles, and show the "Clip saved" card or notification the user chose.
pub(crate) fn save_clip_with_sound(app: &AppHandle) -> Result<String, String> {
    let result = capture::save_clip();
    sounds::play(if result.is_ok() { "saved" } else { "error" });
    let _ = app.emit("replay-changed", ());
    if let Ok(path) = &result {
        announce_clip(app, path);
    }
    result
}

/// The "Clip saved" card (Settings › Appearance › "When a clip is saved").
fn announce_clip(app: &AppHandle, path: &str) {
    let how = app.state::<crate::state::Store>().state.lock().unwrap().settings.clip_notify.clone();
    let name = std::path::Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    match how.as_str() {
        "off" => {}
        "windows" => {
            #[cfg(windows)]
            {
                let a = app.clone();
                let _ = app.run_on_main_thread(move || {
                    let _ = crate::widget_extras::show_notice(&a, "clip-saved", "Clip saved", &name, false, Some(open_clips), true);
                });
            }
        }
        _ => crate::popup::show_clip_toast(app, &name, path),
    }
}

/// Clicking the card or notification: open Home on My Clips.
pub(crate) fn open_clips(app: &AppHandle) {
    crate::app::show_hub(app);
    let _ = app.emit_to("hub", "open-clips", ());
}

#[tauri::command]
pub(crate) async fn save_clip(app: AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || save_clip_with_sound(&app))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) fn open_clips_page(app: AppHandle) {
    crate::popup::hide_popup(&app);
    open_clips(&app);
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
            if !(ext.eq_ignore_ascii_case("mp4") || ext.eq_ignore_ascii_case("mkv")) { continue; }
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
