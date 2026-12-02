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
    /// What to show when a clip is saved: "card" (Snow card above the bar),
    /// "windows" (Windows notification) or "off".
    pub clip_notify: String,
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
    /// Floating Bar length along its edge: 0 = fitted to the tiles, 100 = the whole edge.
    pub floating_length: u32,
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
    /// "Later" on the update reminder: that version stays quiet until this time.
    pub update_snooze: Option<crate::update_reminder::UpdateSnooze>,
    /// App version whose "What's new" the user has seen ("" = none yet, e.g. coming from 0.7).
    pub last_seen_version: String,
    /// v0.8 Shortcuts page: app-wide action id -> keys, e.g. "ram.optimize" -> "Ctrl+Alt+R".
    /// Widget shortcuts (save clip, folder drawer...) stay in each widget's config.
    pub shortcuts: std::collections::BTreeMap<String, String>,
    /// v0.8: OBS link (OBS's built-in WebSocket server).
    pub obs: ObsSettings,
    /// v0.8: Streamer.bot link, both ways.
    pub streamerbot: StreamerbotSettings,
    /// v0.8: Home page zoom in percent (Ctrl + / Ctrl - / Ctrl 0), 80..=150.
    pub app_zoom: u32,
    /// v0.8: Companion panels moved by the user: widget id -> [x, y] of the panel's top-left
    /// corner in thousandths of the screen (so it fits any screen size). Missing = next to Start.
    pub companion_positions: std::collections::BTreeMap<String, [i32; 2]>,
    /// v0.8: widgets shown around Start, in order, one panel each (max COMPANION_MAX).
    /// None = not set yet: filled from the old per-type spots (`companion_slots`).
    pub companion_widgets: Option<Vec<String>>,
    /// v0.8: Start shape per Companion panel (widget type -> "long-left", "above"...).
    /// Missing = automatic spot (or the dragged spot in `companion_positions`).
    pub companion_shapes: std::collections::BTreeMap<String, String>,
    /// v0.8: Windows shows the Phone Link panel beside Start (Settings › Personalization ›
    /// Start › Show mobile device). Windows doesn't report it, so the user says so.
    pub companion_phone_link: bool,
    /// v0.8: app language, "en" or "ar" (texts come from the Translations word list).
    pub language: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ObsSettings {
    pub enabled: bool,
    pub port: u16,
    pub password: String,
}
impl Default for ObsSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 4455,
            password: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct StreamerbotSettings {
    /// Streamer.bot -> Snow: listen on 127.0.0.1:listen_port for actions with `key`.
    pub listen: bool,
    pub listen_port: u16,
    pub key: String,
    /// Snow -> Streamer.bot: connect to its WebSocket server.
    pub connect: bool,
    pub port: u16,
    pub password: String,
}
impl Default for StreamerbotSettings {
    fn default() -> Self {
        Self {
            listen: false,
            listen_port: 8787,
            key: String::new(),
            connect: false,
            port: 8080,
            password: String::new(),
        }
    }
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
            clip_notify: "card".into(),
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
            floating_length: 0,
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
                ("obs", "hidden"),
                ("chat", "hidden"),
            ]
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect(),
            dock_offset: 8,
            dock_left_offset: 6,
            update_snooze: None,
            last_seen_version: String::new(),
            shortcuts: Default::default(),
            obs: ObsSettings::default(),
            streamerbot: StreamerbotSettings::default(),
            app_zoom: 100,
            companion_positions: Default::default(),
            companion_widgets: None,
            companion_shapes: Default::default(),
            companion_phone_link: false,
            language: "en".into(),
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
    // v0.8: Companion = a list of widgets. Start from the old "one spot per widget type" setup.
    if state.settings.companion_widgets.is_none() {
        state.settings.companion_widgets = Some(companion_from_slots(
            &state.settings.companion_slots,
            &state.widgets,
        ));
    }
}

/// Most panels the Start Companion shows (widgets of the same type share one tabbed panel).
pub const COMPANION_MAX: usize = 8;
/// Most widgets in the Companion list.
pub const COMPANION_MAX_WIDGETS: usize = 32;

/// The Companion's panels: widgets grouped by type, in the order their type first appears in the
/// list (all App Folders in one tabbed panel, all Twitch channels in another...). At most
/// COMPANION_MAX panels. Each panel: (widget type, widget ids).
pub fn companion_panels(ids: &[String], widgets: &[WidgetInstance]) -> Vec<(String, Vec<String>)> {
    let mut panels: Vec<(String, Vec<String>)> = Vec::new();
    for id in ids {
        let Some(w) = widgets.iter().find(|w| &w.id == id) else {
            continue;
        };
        if let Some((_, list)) = panels.iter_mut().find(|(kind, _)| *kind == w.kind) {
            list.push(id.clone());
        } else if panels.len() < COMPANION_MAX {
            panels.push((w.kind.clone(), vec![id.clone()]));
        }
    }
    panels
}

/// The old setup (a spot per widget type, some types hidden) as a widget list: the types in spot
/// order (upper-left, lower-left, right, above), every enabled widget of that type that wasn't
/// hidden from the Companion.
#[cfg(test)]
mod companion_tests {
    use super::*;

    fn w(id: &str, kind: &str) -> WidgetInstance {
        serde_json::from_value(
            serde_json::json!({"id": id, "type": kind, "name": id, "w": 1, "h": 1}),
        )
        .unwrap()
    }

    #[test]
    fn same_type_shares_a_panel() {
        let widgets = vec![
            w("f1", "folder"),
            w("t1", "twitch"),
            w("f2", "folder"),
            w("o", "obs"),
        ];
        let ids: Vec<String> = ["f1", "t1", "f2", "o", "gone"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let panels = companion_panels(&ids, &widgets);
        assert_eq!(panels.len(), 3);
        assert_eq!(panels[0], ("folder".into(), vec!["f1".into(), "f2".into()]));
        assert_eq!(panels[1].0, "twitch");
        assert_eq!(panels[2].0, "obs");
    }
}

pub fn companion_from_slots(
    slots: &std::collections::BTreeMap<String, String>,
    widgets: &[WidgetInstance],
) -> Vec<String> {
    let mut out = Vec::new();
    for spot in ["upper-left", "lower-left", "right", "above"] {
        let Some(kind) = slots
            .iter()
            .find(|(_, s)| s.as_str() == spot)
            .map(|(k, _)| k)
        else {
            continue;
        };
        for w in widgets.iter().filter(|w| &w.kind == kind && w.enabled) {
            let hidden = w.config.get("companionHidden").and_then(|v| v.as_bool()) == Some(true);
            if !hidden && out.len() < COMPANION_MAX {
                out.push(w.id.clone());
            }
        }
    }
    out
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
