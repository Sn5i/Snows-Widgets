//! Clipping: capture options, monitors, clip folders and the native libobs replay engine.

mod native_replay;
pub mod output;

use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

pub use native_replay::{Caps, ReplayStatus};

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
    /// low | medium | high | custom (Snow Engine output settings, v0.8)
    #[serde(default = "default_quality")]
    pub quality: String,
    #[serde(default = "default_custom_mbps")]
    pub custom_mbps: u32,
    /// auto | amd | nvidia | intel | cpu
    #[serde(default = "default_auto")]
    pub encoder: String,
    /// h264 | hevc | av1
    #[serde(default = "default_h264")]
    pub codec: String,
    /// mp4 | mkv
    #[serde(default = "default_mp4")]
    pub container: String,
    /// one flag per audio device: start muted
    #[serde(default)]
    pub muted: Vec<bool>,
    /// rename saved clips after the game in front
    #[serde(default = "default_true")]
    pub name_after_game: bool,
}

fn default_replay_resolution() -> u32 {
    1080
}
fn default_quality() -> String {
    "medium".into()
}
fn default_custom_mbps() -> u32 {
    20
}
fn default_auto() -> String {
    "auto".into()
}
fn default_h264() -> String {
    "h264".into()
}
fn default_mp4() -> String {
    "mp4".into()
}
fn default_true() -> bool {
    true
}

/// Resolutions the Clipping settings offer (0 = the monitor's own size).
pub const RESOLUTIONS: [u32; 4] = [720, 1080, 1440, 0];
/// Frame rates the Clipping settings offer.
pub const FRAME_RATES: [u32; 4] = [15, 30, 60, 120];

/// Keep only a value from `allowed`, else `fallback`.
fn one_of(value: Option<&str>, allowed: &[&str], fallback: &str) -> String {
    value
        .filter(|v| allowed.contains(v))
        .unwrap_or(fallback)
        .to_string()
}

/// Clip lengths offered in the UI (seconds). Anything else falls back to 30.
const CLIP_DURATIONS: [u32; 9] = [30, 60, 120, 180, 240, 300, 420, 480, 540];

impl RecOpts {
    /// Build replay options (and the clip length in seconds) from a Clipping widget's saved
    /// config. Mirrors the frontend's `recOpts(norm(config))`, so a shortcut starts clipping
    /// exactly like the Enable button would.
    pub fn from_widget_config(config: &serde_json::Value) -> (RecOpts, u32) {
        let text = |key: &str| {
            config
                .get(key)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        let number = |key: &str| config.get(key).and_then(|v| v.as_u64());
        let flag = |key: &str| config.get(key).and_then(|v| v.as_bool());

        let audio_devices: Vec<String> = match config.get("audioDevices").and_then(|v| v.as_array())
        {
            Some(list) => list
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect(),
            None => {
                let legacy = text("audioDevice");
                if legacy.is_empty() {
                    Vec::new()
                } else {
                    vec![legacy]
                }
            }
        };
        let gains = config.get("audioGains").and_then(|v| v.as_object());
        let audio_gains = audio_devices
            .iter()
            .map(|device| {
                gains
                    .and_then(|g| g.get(device))
                    .and_then(|v| v.as_f64())
                    .filter(|v| v.is_finite())
                    .map(|v| v.clamp(0.0, 150.0).round() as u32)
                    .unwrap_or(100)
            })
            .collect();
        let monitors = config
            .get("recMonitors")
            .and_then(|v| v.as_array())
            .map(|list| {
                list.iter()
                    .filter_map(|v| v.as_u64().map(|n| n as usize))
                    .collect()
            })
            .unwrap_or_default();
        let seconds = number("replaySeconds")
            .map(|n| n as u32)
            .filter(|n| CLIP_DURATIONS.contains(n))
            .unwrap_or(30);

        let str_of = |key: &str| config.get(key).and_then(|v| v.as_str());
        let muted_list: Vec<&str> = config
            .get("mutedDevices")
            .and_then(|v| v.as_array())
            .map(|l| l.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();
        let muted = audio_devices
            .iter()
            .map(|d| muted_list.contains(&d.as_str()))
            .collect();

        let options = RecOpts {
            resolution: number("resolution")
                .map(|n| n as u32)
                .filter(|n| RESOLUTIONS.contains(n))
                .unwrap_or(1080),
            dir: text("videoDir"),
            fps: number("fps")
                .map(|n| n as u32)
                .filter(|n| FRAME_RATES.contains(n))
                .unwrap_or(30),
            audio_devices,
            // v0.8: both helpers are the same Snow Engine; always use per-source volume.
            experimental_mixer: true,
            audio_gains,
            separate_tracks: flag("separateTracks").unwrap_or(true),
            mixed_track: flag("mixedTrack").unwrap_or(true),
            monitors,
            quality: one_of(
                str_of("quality"),
                &["low", "medium", "high", "custom"],
                "medium",
            ),
            custom_mbps: number("customMbps")
                .map(|n| n.clamp(2, 80) as u32)
                .unwrap_or(20),
            encoder: one_of(
                str_of("encoder"),
                &["auto", "amd", "nvidia", "intel", "cpu"],
                "auto",
            ),
            codec: one_of(str_of("codec"), &["h264", "hevc", "av1"], "h264"),
            container: one_of(str_of("container"), &["mp4", "mkv"], "mp4"),
            muted,
            name_after_game: flag("nameAfterGame").unwrap_or(true),
        };
        (options, seconds)
    }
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

/// All monitors with their device name and bounds in physical pixels (the app is DPI-aware).
#[cfg(windows)]
fn enumerate_monitors() -> Vec<Monitor> {
    use windows_sys::Win32::{
        Foundation::{BOOL, LPARAM, RECT},
        Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW},
    };
    const MONITORINFOF_PRIMARY: u32 = 1;

    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        list: LPARAM,
    ) -> BOOL {
        let list = &mut *(list as *mut Vec<Monitor>);
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, (&mut info as *mut MONITORINFOEXW).cast()) != 0 {
            let len = info
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.szDevice.len());
            let name = String::from_utf16_lossy(&info.szDevice[..len]);
            // "\\.\DISPLAY2" -> 2, the number Windows Settings shows.
            let number = name
                .chars()
                .filter(|c| c.is_ascii_digit())
                .collect::<String>()
                .parse()
                .unwrap_or(0);
            let bounds = info.monitorInfo.rcMonitor;
            list.push(Monitor {
                index: 0,
                number,
                name,
                x: bounds.left,
                y: bounds.top,
                w: bounds.right - bounds.left,
                h: bounds.bottom - bounds.top,
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            });
        }
        1 // keep enumerating
    }

    let mut list: Vec<Monitor> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect),
            &mut list as *mut _ as LPARAM,
        );
    }
    list
}

#[cfg(not(windows))]
fn enumerate_monitors() -> Vec<Monitor> {
    Vec::new()
}

type MonitorCache = Option<(Instant, Vec<Monitor>)>;

fn monitor_cache() -> &'static Mutex<MonitorCache> {
    static C: OnceLock<Mutex<MonitorCache>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(None))
}

/// Monitors in Windows' own order (DISPLAY1, DISPLAY2, ...), numbered from 0. Cached for 15 s.
pub fn list_monitors() -> Vec<Monitor> {
    if let Some((t, v)) = monitor_cache().lock().unwrap().as_ref() {
        if t.elapsed() < Duration::from_secs(15) && !v.is_empty() {
            return v.clone();
        }
    }
    let mut list = enumerate_monitors();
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

/// Encoders, codecs and GPU this PC can record with (scanned once, then cached).
pub fn capabilities(data: &std::path::Path) -> Result<Caps, String> {
    native_replay::capabilities(data)
}

/// Set audio device `index`'s clip volume (0-150 %) while clipping.
pub fn set_volume(index: usize, percent: u32) -> Result<(), String> {
    native_replay::set_volume(index, percent)
}

/// Mute or unmute audio device `index` while clipping. Returns every device's mute flag.
pub fn set_muted(index: usize, on: bool) -> Result<Vec<bool>, String> {
    native_replay::set_muted(index, on)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn empty_config_uses_frontend_defaults() {
        let (options, seconds) = RecOpts::from_widget_config(&json!({}));
        assert_eq!(seconds, 30);
        assert_eq!(options.resolution, 1080);
        assert_eq!(options.fps, 30);
        assert!(options.separate_tracks);
        assert!(options.mixed_track);
        assert!(options.audio_devices.is_empty());
    }

    #[test]
    fn invalid_values_fall_back_like_norm() {
        let (options, seconds) = RecOpts::from_widget_config(&json!({
            "replaySeconds": 45, "resolution": 900, "fps": 144,
            "quality": "ultra", "encoder": "matrox", "codec": "vp9", "container": "avi"
        }));
        assert_eq!(seconds, 30);
        assert_eq!(options.resolution, 1080);
        assert_eq!(options.fps, 30);
        assert_eq!(
            (
                options.quality.as_str(),
                options.encoder.as_str(),
                options.codec.as_str(),
                options.container.as_str()
            ),
            ("medium", "auto", "h264", "mp4")
        );
        assert!(options.name_after_game);
    }

    #[test]
    fn new_output_settings_are_read() {
        let (options, _) = RecOpts::from_widget_config(&json!({
            "resolution": 720, "fps": 15, "quality": "custom", "customMbps": 12,
            "encoder": "nvidia", "codec": "av1", "container": "mkv", "nameAfterGame": false,
            "audioDevices": ["in:{a}\tMic", "out:{b}\tMusic"], "mutedDevices": ["out:{b}\tMusic"]
        }));
        assert_eq!((options.resolution, options.fps), (720, 15));
        assert_eq!(
            (options.quality.as_str(), options.custom_mbps),
            ("custom", 12)
        );
        assert_eq!(
            (
                options.encoder.as_str(),
                options.codec.as_str(),
                options.container.as_str()
            ),
            ("nvidia", "av1", "mkv")
        );
        assert_eq!(options.muted, vec![false, true]);
        assert!(!options.name_after_game);
        let (native, _) = RecOpts::from_widget_config(&json!({"resolution": 0, "fps": 120}));
        assert_eq!((native.resolution, native.fps), (0, 120));
    }

    #[test]
    fn devices_gains_and_quality_are_kept() {
        let (options, seconds) = RecOpts::from_widget_config(&json!({
            "replaySeconds": 60, "resolution": 1440, "fps": 60, "videoDir": "D:\\Clips",
            "audioDevices": ["Mic", "out:Headphones", "Other"],
            "audioGains": {"Mic": 180, "out:Headphones": 42.6},
            "separateTracks": false, "mixedTrack": false, "recMonitors": [1]
        }));
        assert_eq!(seconds, 60);
        assert_eq!((options.resolution, options.fps), (1440, 60));
        assert_eq!(options.dir, "D:\\Clips");
        assert_eq!(options.audio_gains, vec![150, 43, 100]);
        assert!(!options.separate_tracks && !options.mixed_track);
        assert_eq!(options.monitors, vec![1]);
    }

    #[test]
    fn legacy_single_audio_device_is_migrated() {
        let (options, _) = RecOpts::from_widget_config(&json!({"audioDevice": "Wave Mic"}));
        assert_eq!(options.audio_devices, vec!["Wave Mic".to_string()]);
    }
}

#[cfg(all(test, windows))]
mod monitor_tests {
    #[test]
    fn finds_the_primary_monitor() {
        let list = super::enumerate_monitors();
        assert!(list
            .iter()
            .any(|m| m.primary && m.w > 0 && m.h > 0 && m.number > 0));
    }
}

/// Records the real screen for a few seconds and saves a clip through the same code the app uses.
/// Needs a runtime folder: `SNOW_OBS_RUNTIME=<runtime dir> cargo test --lib -- --ignored real_clip_saves`
#[cfg(all(test, windows))]
mod real_clip_tests {
    #[test]
    #[ignore]
    fn real_clip_saves() {
        let out = std::env::temp_dir().join("snow-real-clip-test");
        let _ = std::fs::create_dir_all(&out);
        let (opts, seconds) = super::RecOpts::from_widget_config(&serde_json::json!({
            "replaySeconds": 30, "fps": 30, "resolution": 1080, "videoDir": out.to_string_lossy()
        }));
        super::replay_start(&out, opts, seconds).expect("start");
        std::thread::sleep(std::time::Duration::from_secs(10));
        let status = super::replay_status();
        println!(
            "running={} elapsed={} encoder={:?}",
            status.running, status.elapsed, status.encoder
        );
        let saved = super::save_clip();
        super::replay_stop();
        let path = saved.expect("save");
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        println!("saved {path} ({size} bytes)");
        assert!(size > 100_000);
        // Keep the clip when asked, so its picture can be checked (e.g. for black frames).
        if std::env::var_os("SNOW_KEEP_TEST_CLIP").is_none() {
            let _ = std::fs::remove_file(&path);
        }
    }

    /// v0.8 output settings end to end: Performance-style size/FPS, a chosen codec, MKV, and a
    /// live mute. `SNOW_TEST_CODEC=av1|hevc|h264` (default av1).
    #[test]
    #[ignore]
    fn real_clip_custom_output() {
        let out = std::env::temp_dir().join("snow-real-clip-test");
        let _ = std::fs::create_dir_all(&out);
        let codec = std::env::var("SNOW_TEST_CODEC").unwrap_or_else(|_| "av1".into());
        let device = std::env::var("SNOW_TEST_DEVICE").ok();
        let (opts, seconds) = super::RecOpts::from_widget_config(&serde_json::json!({
            "replaySeconds": 30, "fps": 15, "resolution": 720, "quality": "low",
            "codec": codec, "container": "mkv", "videoDir": out.to_string_lossy(),
            "audioDevices": device.iter().collect::<Vec<_>>()
        }));
        super::replay_start(&out, opts, seconds).expect("start");
        std::thread::sleep(std::time::Duration::from_secs(5));
        if device.is_some() {
            assert_eq!(super::set_muted(0, true).expect("mute"), vec![true]);
            super::set_volume(0, 40).expect("volume");
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
        let status = super::replay_status();
        println!(
            "resolution={} fps={} encoder={:?} reason={:?} muted={:?}",
            status.resolution, status.fps, status.encoder, status.encoder_reason, status.muted
        );
        let saved = super::save_clip();
        super::replay_stop();
        let path = saved.expect("save");
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        println!("saved {path} ({size} bytes)");
        assert!(path.ends_with(".mkv"));
        if device.is_some() {
            let events =
                std::fs::read_to_string(out.join("native-replay-events.log")).unwrap_or_default();
            assert!(
                events.contains("[SNOW_MUTED] 0 1"),
                "engine did not confirm mute"
            );
            assert!(
                events.contains("[SNOW_VOLUME] 0 40"),
                "engine did not confirm volume"
            );
        }
        assert!(size > 50_000);
    }
}
