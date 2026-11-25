//! Clipping: capture options, monitors, clip folders and the native libobs replay engine.

mod native_replay;

use crate::shell::powershell;
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

pub use native_replay::ReplayStatus;

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RecOpts {
    #[serde(default = "default_replay_resolution")]
    pub resolution: u32,
    pub dir: String,
    pub fps: u32,
    /// microphones / virtual inputs by name, playback devices as "out:Name"
    pub audio_devices: Vec<String>,
    #[serde(default)]
    pub experimental_mixer: bool,
    #[serde(default)]
    pub audio_gains: Vec<u32>,
    pub separate_tracks: bool,
    /// Opt-in additional mixed track when separate tracks are enabled.
    #[serde(default)]
    pub mixed_track: bool,
    pub monitors: Vec<usize>,
}

fn default_replay_resolution() -> u32 {
    1080
}

// ───────────────────────── clip folders ─────────────────────────

fn home_dir(sub: &str) -> PathBuf {
    let base = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join(sub).join("Snow's Widgets")
}

pub(crate) fn out_dir(custom: &str, sub: &str) -> PathBuf {
    let dir = if custom.trim().is_empty() {
        home_dir(sub)
    } else {
        PathBuf::from(custom.trim())
    };
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn default_dir(kind: &str) -> String {
    let sub = if kind == "video" {
        "Videos"
    } else {
        "Pictures"
    };
    home_dir(sub).to_string_lossy().to_string()
}

// ───────────────────────── monitors ─────────────────────────

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    pub index: usize,
    /// the number Windows Settings shows for this screen (from \\.\DISPLAYn)
    #[serde(default)]
    pub number: u32,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub primary: bool,
}

const MONITORS_PS: &str = r#"
Add-Type -AssemblyName System.Windows.Forms
Add-Type -Namespace D -Name P -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();'
[D.P]::SetProcessDPIAware() | Out-Null
$i = 0
$r = foreach ($s in [System.Windows.Forms.Screen]::AllScreens) {
  [pscustomobject]@{ index = $i; number = [int](('0' + ($s.DeviceName -replace '\D','')) -as [int]); name = $s.DeviceName; x = $s.Bounds.X; y = $s.Bounds.Y; w = $s.Bounds.Width; h = $s.Bounds.Height; primary = $s.Primary }
  $i++
}
@($r) | ConvertTo-Json -Compress
"#;

fn monitor_cache() -> &'static Mutex<Option<(Instant, Vec<Monitor>)>> {
    static C: OnceLock<Mutex<Option<(Instant, Vec<Monitor>)>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(None))
}

/// Monitors in Windows' own order (DISPLAY1, DISPLAY2, ...), numbered from 0. Cached for 15 s.
pub fn list_monitors() -> Vec<Monitor> {
    if let Some((t, v)) = monitor_cache().lock().unwrap().as_ref() {
        if t.elapsed() < Duration::from_secs(15) && !v.is_empty() {
            return v.clone();
        }
    }
    let out = powershell(MONITORS_PS).unwrap_or_default();
    let json = out.trim();
    let start = json.find(['[', '{']).unwrap_or(0);
    let json = &json[start..];
    let mut list: Vec<Monitor> = serde_json::from_str::<Vec<Monitor>>(json)
        .or_else(|_| serde_json::from_str::<Monitor>(json).map(|m| vec![m]))
        .unwrap_or_default();
    list.sort_by_key(|m| (m.number, m.x, m.y));
    for (i, m) in list.iter_mut().enumerate() {
        m.index = i;
    }
    *monitor_cache().lock().unwrap() = Some((Instant::now(), list.clone()));
    list
}

// ───────────────────────── replay buffer ─────────────────────────

pub fn replay_start(data: &std::path::Path, opts: RecOpts, seconds: u32) -> Result<(), String> {
    native_replay::start(data, opts, seconds)
}

pub fn replay_stop() {
    native_replay::stop()
}

pub fn replay_status() -> ReplayStatus {
    native_replay::status()
}

pub fn save_clip() -> Result<String, String> {
    native_replay::save()
}

/// Audio devices the native engine can capture (inputs and "out:" playback devices).
pub fn audio_devices(data: &std::path::Path) -> Result<Vec<String>, String> {
    native_replay::scan(data)
}
