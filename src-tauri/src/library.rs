//! Local clip library (list, open, rename, delete) and configuration backups.
use crate::{
    capture,
    state::{AppState, Store},
};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager};

fn display_path(p: &Path) -> String {
    let raw = p.to_string_lossy();
    if let Some(s) = raw.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{s}");
    }
    raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_owned()
}
#[cfg(windows)]
fn rename_new(src: &Path, dst: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileW(src: *const u16, dst: *const u16) -> i32;
    }
    let a: Vec<u16> = src.as_os_str().encode_wide().chain(Some(0)).collect();
    let b: Vec<u16> = dst.as_os_str().encode_wide().chain(Some(0)).collect();
    if unsafe { MoveFileW(a.as_ptr(), b.as_ptr()) } == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
#[cfg(not(windows))]
fn rename_new(src: &Path, dst: &Path) -> std::io::Result<()> {
    if dst.exists() {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(src, dst)
}
fn clip_path(app: &AppHandle, path: &str) -> Result<PathBuf, String> {
    let p = fs::canonicalize(path).map_err(|e| e.to_string())?;
    if !p.is_file()
        || !p
            .extension()
            .and_then(|x| x.to_str())
            .map(|x| x.eq_ignore_ascii_case("mp4") || x.eq_ignore_ascii_case("mkv"))
            .unwrap_or(false)
    {
        return Err("Select an existing MP4 or MKV clip.".into());
    }
    let state = app.state::<Store>().state.lock().unwrap().clone();
    let mut dirs: Vec<String> = state
        .widgets
        .iter()
        .filter(|w| w.kind == "recorder")
        .map(|w| {
            w.config
                .get("videoDir")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        })
        .collect();
    dirs.push(capture::default_dir("video"));
    if !dirs
        .iter()
        .filter_map(|d| {
            fs::canonicalize(if d.trim().is_empty() {
                capture::default_dir("video")
            } else {
                d.clone()
            })
            .ok()
        })
        .any(|d| p.parent() == Some(d.as_path()))
    {
        return Err("Clip is outside the configured clip folders.".into());
    }
    Ok(p)
}
#[tauri::command]
pub fn clip_access(app: AppHandle, path: String) -> Result<String, String> {
    let p = clip_path(&app, &path)?;
    let display = display_path(&p);
    app.asset_protocol_scope()
        .allow_file(&display)
        .map_err(|e| e.to_string())?;
    Ok(display)
}
#[tauri::command]
pub fn clip_manage(
    app: AppHandle,
    path: String,
    action: String,
    name: Option<String>,
) -> Result<Option<String>, String> {
    if capture::replay_status().saving {
        return Err("Wait for the clip save to finish.".into());
    }
    let p = clip_path(&app, &path)?;
    match action.as_str() {
        "rename" => {
            let name = name.unwrap_or_default();
            let name = name.trim();
            // Keep the clip's own format (.mp4 or .mkv); a typed extension is ignored.
            let ext = p
                .extension()
                .and_then(|x| x.to_str())
                .unwrap_or("mp4")
                .to_ascii_lowercase();
            let lower = name.to_ascii_lowercase();
            let stem = if lower.ends_with(".mp4") || lower.ends_with(".mkv") {
                &name[..name.len() - 4]
            } else {
                name
            };
            if stem.is_empty()
                || stem.len() > 180
                || stem.ends_with('.')
                || stem.ends_with(' ')
                || stem
                    .chars()
                    .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
            {
                return Err("Enter a valid Windows filename without a path.".into());
            }
            let base = stem.split('.').next().unwrap_or("").to_ascii_uppercase();
            if matches!(
                base.as_str(),
                "CON"
                    | "PRN"
                    | "AUX"
                    | "NUL"
                    | "COM1"
                    | "COM2"
                    | "COM3"
                    | "COM4"
                    | "COM5"
                    | "COM6"
                    | "COM7"
                    | "COM8"
                    | "COM9"
                    | "LPT1"
                    | "LPT2"
                    | "LPT3"
                    | "LPT4"
                    | "LPT5"
                    | "LPT6"
                    | "LPT7"
                    | "LPT8"
                    | "LPT9"
            ) {
                return Err("Reserved Windows filename.".into());
            }
            let target = p.with_file_name(format!("{stem}.{ext}"));
            if target == p {
                return Ok(Some(path));
            }
            if target.exists() {
                return Err("A clip already has that name.".into());
            }
            rename_new(&p, &target).map_err(|e| e.to_string())?;
            Ok(Some(display_path(&target)))
        }
        "delete" => {
            fs::remove_file(&p).map_err(|e| e.to_string())?;
            Ok(None)
        }
        _ => Err("Unknown clip action.".into()),
    }
}
/// Save the part between `start` and `end` seconds as "<name> (trim).mp4" (lossless, keyframe
/// start). The original clip is never changed. Returns the new clip's path and the real start.
#[tauri::command]
pub async fn trim_clip(
    app: AppHandle,
    path: String,
    start: f64,
    end: f64,
) -> Result<(String, f64), String> {
    let p = clip_path(&app, &path)?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::trim::trim(&p, start, end).map(|(out, s)| (display_path(&out), s))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn export_config(app: AppHandle, path: String) -> Result<(), String> {
    let target = Path::new(&path);
    if !target
        .extension()
        .and_then(|x| x.to_str())
        .map(|x| x.eq_ignore_ascii_case("json"))
        .unwrap_or(false)
    {
        return Err("Choose a JSON backup file.".into());
    }
    let mut state = app.state::<Store>().state.lock().unwrap().clone();
    // Backups get shared: never put passwords or keys in them (re-enter them after importing).
    state.settings.obs.password.clear();
    state.settings.streamerbot.password.clear();
    state.settings.streamerbot.key.clear();
    let data = serde_json::to_vec_pretty(&state).map_err(|e| e.to_string())?;
    fs::write(target, data).map_err(|e| e.to_string())
}
/// Inspect first, then apply an explicitly confirmed local backup. Reject malformed states.
#[tauri::command]
pub fn import_config(app: AppHandle, path: String) -> Result<(), String> {
    if capture::replay_status().running {
        return Err("Disable clipping before importing a configuration.".into());
    }
    let meta = fs::metadata(&path).map_err(|e| e.to_string())?;
    if meta.len() > 5 * 1024 * 1024 {
        return Err("Backup exceeds 5 MiB.".into());
    }
    let text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let raw: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if !raw.get("settings").map(|x| x.is_object()).unwrap_or(false)
        || !raw.get("widgets").map(|x| x.is_array()).unwrap_or(false)
    {
        return Err("This is not a Snow configuration backup.".into());
    }
    let mut imported: AppState = serde_json::from_value(raw).map_err(|e| e.to_string())?;
    if imported.widgets.len() > 100 {
        return Err("Too many widgets in backup.".into());
    }
    let mut ids = HashSet::new();
    for w in &mut imported.widgets {
        if w.id.is_empty()
            || w.id.len() > 80
            || !w
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            || !ids.insert(w.id.clone())
            || !matches!(
                w.kind.as_str(),
                "folder" | "metrics" | "running" | "recorder" | "twitch"
            )
            || !w.config.is_object()
            || !(1.0..=2000.0).contains(&w.w)
            || !(1.0..=2000.0).contains(&w.h)
        {
            return Err("Invalid widget in backup.".into());
        }
        if w.kind == "folder"
            && !w
                .config
                .get("apps")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter().all(|x| {
                        x.get("name").and_then(|v| v.as_str()).is_some()
                            && x.get("target").and_then(|v| v.as_str()).is_some()
                    })
                })
                .unwrap_or(false)
        {
            return Err("Invalid folder apps in backup.".into());
        }
        if w.kind == "metrics" && !w.config.get("items").map(|x| x.is_array()).unwrap_or(false) {
            return Err("Invalid metrics configuration in backup.".into());
        }
        if w.kind == "twitch" && w.config.get("channel").and_then(|v| v.as_str()).is_none() {
            return Err("Invalid Twitch channel in backup.".into());
        }
        if w.kind == "recorder" {
            w.config["replayEnabled"] = serde_json::Value::Bool(false);
        }
    }
    let store = app.state::<Store>();
    let backup = store.path.with_file_name("config-before-import.json");
    let old = store.state.lock().unwrap().clone();
    fs::write(
        &backup,
        serde_json::to_vec_pretty(&old).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    crate::popup::hide_popup(&app);
    {
        let mut current = store.state.lock().unwrap();
        current.widgets = imported.widgets;
    }
    crate::layout::apply_settings(&app, imported.settings);
    crate::hotkeys::register_hotkeys(&app);
    Ok(())
}
#[tauri::command]
pub fn open_data_folder(app: AppHandle) -> Result<(), String> {
    let p = app.path().app_data_dir().map_err(|e| e.to_string())?;
    open::that(p).map_err(|e| e.to_string())
}
