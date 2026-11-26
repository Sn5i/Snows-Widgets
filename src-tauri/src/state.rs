//! Persistent app state, stored as JSON in %APPDATA%\<identifier>\config.json.
//!
//! The Rust side is deliberately widget-agnostic: every widget is a
//! `WidgetInstance` whose `config` is an opaque JSON blob owned by the
//! TypeScript widget module. Adding a widget type never touches this file.

use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: String,
    pub animations: bool,
    pub animation_choice_made: bool,
    pub sounds_enabled: bool,
    pub sound_volume: u8,
    pub sound_events: Vec<String>,
    pub start_minimized: bool,
    pub background_image: Option<String>,
    pub background_dim: u8,
    pub background_blur: u8,
    pub close_behavior: String,
    pub custom_widget_styles: bool,
    pub hide_in_fullscreen: bool,
    pub locked: bool,
    /// "top" (always on top) | "normal" | "bottom" (pinned behind other windows)
    pub layer: String,
    pub open_all_delay_ms: u64,
    /// Dock widgets on the Windows taskbar.
    pub dock: bool,
    pub undocked_mode: String,
    pub floating_monitor: String,
    pub floating_edge: String,
    pub floating_alignment: String,
    pub floating_gap: u32,
    pub appbar_height: u32,
    pub appbar_theme: String,
    pub appbar_alignment: String,
    pub twitch_side: String,
    pub start_companion: bool,
    pub companion_slots: std::collections::BTreeMap<String, String>,
    /// Gap (logical px) between your last taskbar app and the first docked "apps-zone" tile.
    pub dock_offset: i32,
    /// Distance (logical px) from the taskbar's left edge for "left-zone" widgets (Metrics).
    pub dock_left_offset: i32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            animations: true,
            animation_choice_made: false,
            sounds_enabled: true,
            sound_volume: 25,
            sound_events: crate::sounds::default_events(),
            start_minimized: true,
            background_image: None,
            background_dim: 65,
            background_blur: 0,
            close_behavior: "tray".into(),
            custom_widget_styles: false,
            hide_in_fullscreen: true,
            locked: false,
            layer: "top".into(),
            open_all_delay_ms: 200,
            dock: true,
            undocked_mode: "floating".into(),
            floating_monitor: "".into(),
            floating_edge: "top".into(),
            floating_alignment: "center".into(),
            floating_gap: 8,
            appbar_height: 32,
            appbar_theme: "snow".into(),
            appbar_alignment: "center".into(),
            twitch_side: "right".into(),
            start_companion: true,
            companion_slots: [
                ("folder", "upper-left"),
                ("twitch", "lower-left"),
                ("running", "right"),
                ("recorder", "above"),
                ("ram", "hidden"),
            ]
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect(),
            dock_offset: 8,
            dock_left_offset: 6,
        }
    }
}

fn default_enabled() -> bool {
    true
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WidgetInstance {
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    /// Saved screen position in physical pixels.
    #[serde(default)]
    pub x: Option<i32>,
    #[serde(default)]
    pub y: Option<i32>,
    /// Window size in logical pixels (the tile size when docked).
    pub w: f64,
    pub h: f64,
    /// Size to restore when un-docking.
    #[serde(default)]
    pub free_w: Option<f64>,
    #[serde(default)]
    pub free_h: Option<f64>,
    /// Where the widget docks: "apps" (right after the taskbar apps, default) or "left"
    /// (far-left corner of the taskbar).
    #[serde(default)]
    pub dock_zone: Option<String>,
    /// Docked width in logical px (None = square tile). Reported by the widget itself.
    #[serde(default)]
    pub dock_w: Option<f64>,
    #[serde(default)]
    pub config: serde_json::Value,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct AppState {
    pub settings: Settings,
    pub widgets: Vec<WidgetInstance>,
}

/// Widget id and the anchor rectangle (x, y, width, height) the popup opens from.
pub type PopupAnchor = (String, i32, i32, u32, u32);

pub struct Store {
    pub state: Mutex<AppState>,
    pub path: PathBuf,
    /// (widget id, kind) of the content currently shown in the shared popup window.
    pub popup: Mutex<Option<(String, String)>>,
    pub popup_anchor: Mutex<Option<PopupAnchor>>,
    /// When the popup was last shown (used to ignore the blur caused by re-opening it).
    pub popup_shown: Mutex<Option<Instant>>,
    save_gen: AtomicU64,
    write_lock: Mutex<()>,
}

impl Store {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("config.json");
        let state = match fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<AppState>(&text) {
                Ok(mut s) => {
                    migrate(&mut s);
                    s
                }
                Err(_) => {
                    // Corrupt file: keep a backup instead of silently losing it.
                    let _ = fs::copy(&path, dir.join("config.json.bak"));
                    AppState::default()
                }
            },
            Err(_) => AppState::default(),
        };
        Self {
            state: Mutex::new(state),
            path,
            popup: Mutex::new(None),
            popup_anchor: Mutex::new(None),
            popup_shown: Mutex::new(None),
            save_gen: AtomicU64::new(0),
            write_lock: Mutex::new(()),
        }
    }

    pub fn write(&self) {
        let _guard = self.write_lock.lock().unwrap();
        let json = {
            let s = self.state.lock().unwrap();
            serde_json::to_string_pretty(&*s)
        };
        if let Ok(j) = json {
            let tmp = self.path.with_extension("json.tmp");
            if fs::write(&tmp, j).is_ok() {
                let _ = fs::rename(&tmp, &self.path);
            }
        }
    }
}

pub fn save_now(app: &AppHandle) {
    app.state::<Store>().write();
}

/// Debounced save (used for window-move events that fire constantly).
pub fn save_soon(app: &AppHandle) {
    let generation = app.state::<Store>().save_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(400));
        let store = app.state::<Store>();
        if store.save_gen.load(Ordering::SeqCst) == generation {
            store.write();
        }
    });
}

/// Small upgrades applied to configs saved by older versions.
fn migrate(state: &mut AppState) {
    for widget in &mut state.widgets {
        // v0.7: "RAM Tune Up" became the RAM Optimizer. Keep custom names untouched.
        if widget.kind == "ram" && widget.name == "RAM Tune Up" {
            widget.name = "RAM Optimizer".into();
        }
    }
}

/// Data folder name used up to 0.6.1, when the app id was `com.localhub.widgets`.
const OLD_DATA_DIR: &str = "com.localhub.widgets";

/// First start after the 0.7 rename: copy settings, icons and images from the old data folder
/// and point saved file paths at the new folder. The old folder is left untouched.
pub fn migrate_old_data_dir(new_dir: &Path) {
    let Some(old_dir) = new_dir.parent().map(|p| p.join(OLD_DATA_DIR)) else {
        return;
    };
    if new_dir.join("config.json").exists() || !old_dir.join("config.json").exists() {
        return;
    }
    let _ = fs::create_dir_all(new_dir);
    for folder in ["icons", "images"] {
        copy_dir(&old_dir.join(folder), &new_dir.join(folder));
    }
    if let Ok(text) = fs::read_to_string(old_dir.join("config.json")) {
        // Paths are stored JSON-escaped (backslashes doubled).
        let escape = |p: &Path| p.to_string_lossy().replace('\\', "\\\\");
        let text = text.replace(&escape(&old_dir), &escape(new_dir));
        let _ = fs::write(new_dir.join("config.json"), text);
    }
}

fn copy_dir(from: &Path, to: &Path) {
    let Ok(entries) = fs::read_dir(from) else {
        return;
    };
    let _ = fs::create_dir_all(to);
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            copy_dir(&path, &to.join(entry.file_name()));
        } else {
            let _ = fs::copy(&path, to.join(entry.file_name()));
        }
    }
}

#[cfg(test)]
mod migration_tests {
    #[test]
    fn copies_old_folder_and_rewrites_paths() {
        let root = std::env::temp_dir().join(format!("snow-migrate-{}", std::process::id()));
        let old = root.join(super::OLD_DATA_DIR);
        let new = root.join("com.sn5i.snowswidgets");
        std::fs::create_dir_all(old.join("images")).unwrap();
        std::fs::write(old.join("images").join("bg.jpg"), b"x").unwrap();
        let old_path = old
            .join("images")
            .join("bg.jpg")
            .to_string_lossy()
            .replace('\\', "\\\\");
        std::fs::write(
            old.join("config.json"),
            format!("{{\"bg\":\"{old_path}\"}}"),
        )
        .unwrap();

        super::migrate_old_data_dir(&new);

        assert!(new.join("images").join("bg.jpg").exists());
        let config: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(new.join("config.json")).unwrap())
                .unwrap();
        assert_eq!(
            config["bg"].as_str().unwrap(),
            new.join("images").join("bg.jpg").to_string_lossy()
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
