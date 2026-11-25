//! Helpers for the Running Apps, Recorder and Twitch widgets.
//! Everything shells out to PowerShell / FFmpeg, so no extra crates are needed.

use crate::icons;
#[path = "audio_engine.rs"]
mod audio_engine;
use audio_engine::RouteMode;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    io::Write,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};
use tauri::AppHandle;

fn ps(script: &str) -> Option<String> {
    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-STA",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        script,
    ]);
    icons::quiet(&mut cmd);
    let out = cmd.output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

// ───────────────────────── running apps ─────────────────────────

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RunningApp {
    pub name: String,
    pub path: String,
    pub pid: u32,
    pub icon_path: Option<String>,
}

fn icon_cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    static C: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

const RUNNING_PS: &str = r#"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$rows = foreach ($p in Get-Process | Where-Object { $_.MainWindowHandle -ne 0 -and $_.MainWindowTitle }) {
  $path = $null; $desc = $null
  try { $path = $p.Path } catch {}
  if ($path) { try { $desc = (Get-Item -LiteralPath $path).VersionInfo.FileDescription } catch {} }
  [pscustomobject]@{ pid = $p.Id; name = $(if ($desc) { $desc } else { $p.ProcessName }); proc = $p.ProcessName; path = $path }
}
@($rows) | ConvertTo-Json -Compress
"#;

#[derive(serde::Deserialize)]
struct RawApp {
    pid: u32,
    name: String,
    proc: String,
    path: Option<String>,
}

/// Apps that currently have a visible window, one entry per program.
pub fn running_apps(app: &AppHandle) -> Vec<RunningApp> {
    let Some(out) = ps(RUNNING_PS) else {
        return vec![];
    };
    let json = out.trim();
    let start = json.find(['[', '{']).unwrap_or(0);
    let json = &json[start..];
    let raws: Vec<RawApp> = serde_json::from_str::<Vec<RawApp>>(json)
        .or_else(|_| serde_json::from_str::<RawApp>(json).map(|r| vec![r]))
        .unwrap_or_default();

    let me = std::process::id();
    let skip = [
        "ApplicationFrameHost",
        "TextInputHost",
        "SystemSettings",
        "widget-hub",
    ];
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut list: Vec<RunningApp> = Vec::new();
    for r in raws {
        if r.pid == me || skip.iter().any(|s| s.eq_ignore_ascii_case(&r.proc)) {
            continue;
        }
        let key = r.proc.to_lowercase();
        if seen.contains_key(&key) {
            continue;
        }
        seen.insert(key, list.len());
        let path = r.path.unwrap_or_default();
        let icon_path = if path.is_empty() {
            None
        } else {
            let cached = icon_cache().lock().unwrap().get(&path).cloned();
            match cached {
                Some(v) => v,
                None => {
                    let v = icons::inspect(app, &path).icon_path;
                    icon_cache().lock().unwrap().insert(path.clone(), v.clone());
                    v
                }
            }
        };
        list.push(RunningApp {
            name: r.name,
            path,
            pid: r.pid,
            icon_path,
        });
    }
    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    list
}

pub fn focus_app(pid: u32) {
    let script = format!(
        r#"Add-Type -Namespace W -Name N -MemberDefinition '
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr h);
[DllImport("user32.dll")] public static extern bool ShowWindowAsync(System.IntPtr h, int c);
[DllImport("user32.dll")] public static extern bool IsIconic(System.IntPtr h);'
$p = Get-Process -Id {pid} -ErrorAction SilentlyContinue
if ($p -and $p.MainWindowHandle -ne 0) {{
  if ([W.N]::IsIconic($p.MainWindowHandle)) {{ [W.N]::ShowWindowAsync($p.MainWindowHandle, 9) | Out-Null }}
  [W.N]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
}}"#
    );
    std::thread::spawn(move || {
        let _ = ps(&script);
    });
}

pub fn close_app(pid: u32) {
    let script =
        format!("Get-Process -Id {pid} -ErrorAction SilentlyContinue | ForEach-Object {{ $_.CloseMainWindow() | Out-Null }}");
    std::thread::spawn(move || {
        let _ = ps(&script);
    });
}

// ───────────────────────── http (Twitch stats) ─────────────────────────

fn http_cache() -> &'static Mutex<HashMap<String, (Instant, String)>> {
    static C: OnceLock<Mutex<HashMap<String, (Instant, String)>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

/// GET a small text resource (only decapi.me is allowed), cached for 30 s.
pub fn http_get(url: &str) -> Result<String, String> {
    if !url.starts_with("https://decapi.me/") || url.contains('\'') {
        return Err("url not allowed".into());
    }
    if let Some((t, v)) = http_cache().lock().unwrap().get(url) {
        if t.elapsed() < Duration::from_secs(30) {
            return Ok(v.clone());
        }
    }
    let script = format!(
        "[Console]::OutputEncoding=[Text.Encoding]::UTF8; try {{ (Invoke-WebRequest -UseBasicParsing -TimeoutSec 8 -Uri '{url}').Content }} catch {{ 'ERR' }}"
    );
    let out = ps(&script).ok_or("powershell failed")?;
    let text = out.trim().to_string();
    if text.is_empty() || text == "ERR" {
        return Err("request failed".into());
    }
    http_cache()
        .lock()
        .unwrap()
        .insert(url.to_string(), (Instant::now(), text.clone()));
    Ok(text)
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
    let out = ps(MONITORS_PS).unwrap_or_default();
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

/// Bounding rectangle (x, y, w, h) of the chosen monitors. `empty_means_all`: an empty
/// selection means every monitor (screenshots) instead of the primary one (recording).
fn union_rect(sel: &[usize], empty_means_all: bool) -> Option<(i32, i32, i32, i32)> {
    let all = list_monitors();
    let mut chosen: Vec<&Monitor> = all.iter().filter(|m| sel.contains(&m.index)).collect();
    if chosen.is_empty() {
        if empty_means_all {
            chosen = all.iter().collect();
        } else if let Some(p) = all.iter().find(|m| m.primary).or(all.first()) {
            chosen = vec![p];
        }
    }
    if chosen.is_empty() {
        return None;
    }
    let x0 = chosen.iter().map(|m| m.x).min()?;
    let y0 = chosen.iter().map(|m| m.y).min()?;
    let x1 = chosen.iter().map(|m| m.x + m.w).max()?;
    let y1 = chosen.iter().map(|m| m.y + m.h).max()?;
    Some((x0, y0, x1 - x0, y1 - y0))
}

// ───────────────────────── screenshot ─────────────────────────

fn home_dir(sub: &str) -> PathBuf {
    let base = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join(sub).join("Snow's Widgets")
}

fn stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

fn out_dir(custom: &str, sub: &str) -> PathBuf {
    let dir = if custom.trim().is_empty() {
        home_dir(sub)
    } else {
        PathBuf::from(custom.trim())
    };
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Short system sound as feedback (screenshots / clips may happen while a game is full screen).
pub fn beep(ok: bool) {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" {
            fn MessageBeep(kind: u32) -> i32;
        }
        unsafe {
            MessageBeep(if ok { 0x40 } else { 0x10 });
        }
    }
    #[cfg(not(windows))]
    let _ = ok;
}

/// Screenshot of the chosen monitors (empty = all) -> PNG file + clipboard.
pub fn screenshot(
    data_dir: &std::path::Path,
    custom_dir: &str,
    monitors: &[usize],
    delay_ms: u64,
) -> Result<String, String> {
    if delay_ms > 0 {
        std::thread::sleep(Duration::from_millis(delay_ms));
    }
    let dir = out_dir(custom_dir, "Pictures");
    let file = dir.join(format!("Screenshot {}.png", stamp()));
    let esc = file.to_string_lossy().replace('\'', "''");
    let (x, y, w, h) = union_rect(monitors, true).unwrap_or((0, 0, 0, 0));
    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
try {{
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace D -Name P -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();'
[D.P]::SetProcessDPIAware() | Out-Null
$x = [int]({x}); $y = [int]({y}); $w = [int]({w}); $h = [int]({h})
if ($w -le 0 -or $h -le 0) {{ $b = [System.Windows.Forms.SystemInformation]::VirtualScreen; $x=$b.Left; $y=$b.Top; $w=$b.Width; $h=$b.Height }}
$bmp = New-Object System.Drawing.Bitmap($w, $h)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($x, $y, 0, 0, (New-Object System.Drawing.Size($w, $h)))
$bmp.Save('{esc}', [System.Drawing.Imaging.ImageFormat]::Png)
try {{ [System.Windows.Forms.Clipboard]::SetImage($bmp) }} catch {{}}
$g.Dispose(); $bmp.Dispose()
'OK'
}} catch {{ 'ERR: ' + $_.Exception.Message }}"#
    );
    let out = ps(&script).unwrap_or_default();
    if file.exists() {
        beep(true);
        Ok(file.to_string_lossy().to_string())
    } else {
        let msg = format!("screenshot failed: {}", out.trim());
        let _ = std::fs::write(data_dir.join("screenshot.log"), &msg);
        beep(false);
        Err(msg)
    }
}

pub fn snip() {
    let mut cmd = Command::new("cmd");
    cmd.args(["/C", "start", "", "ms-screenclip:"]);
    icons::quiet(&mut cmd);
    let _ = cmd.spawn();
}

pub fn open_folder(path: &str) {
    let mut cmd = Command::new("explorer.exe");
    cmd.arg(path);
    let _ = cmd.spawn();
}

pub fn default_dir(kind: &str) -> String {
    let sub = if kind == "video" {
        "Videos"
    } else {
        "Pictures"
    };
    home_dir(sub).to_string_lossy().to_string()
}

// ───────────────────────── ffmpeg ─────────────────────────

/// Our own copy of ffmpeg (downloaded from the editor) wins over PATH; an explicit path wins over both.
pub fn resolve_ffmpeg(data_dir: &std::path::Path, custom: &str) -> String {
    let c = custom.trim();
    if !c.is_empty() {
        return c.to_string();
    }
    let own = data_dir.join("ffmpeg").join("ffmpeg.exe");
    if own.exists() {
        return own.to_string_lossy().to_string();
    }
    "ffmpeg".to_string()
}

/// First line of `ffmpeg -version`, or an error if it can't be started.
pub fn ffmpeg_check(exe: &str) -> Result<String, String> {
    let mut cmd = Command::new(exe);
    cmd.arg("-version");
    icons::quiet(&mut cmd);
    let out = cmd.output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .next()
        .map(|s| s.to_string())
        .ok_or_else(|| "no output".to_string())
}

/// Download a stable Windows build of FFmpeg into the app data folder.
pub fn install_ffmpeg(data_dir: &std::path::Path) -> Result<String, String> {
    let dir = data_dir.join("ffmpeg");
    let d = dir.to_string_lossy().replace('\'', "''");
    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
try {{
  $dir = '{d}'
  New-Item -ItemType Directory -Force $dir | Out-Null
  $zip = Join-Path $dir 'ffmpeg.zip'
  $tmp = Join-Path $dir 'x'
  [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
  $ProgressPreference = 'SilentlyContinue'
  Invoke-WebRequest -UseBasicParsing -Uri 'https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip' -OutFile $zip
  if (Test-Path $tmp) {{ Remove-Item -Recurse -Force $tmp }}
  Expand-Archive -Force -Path $zip -DestinationPath $tmp
  $exe = Get-ChildItem -Recurse -Filter ffmpeg.exe $tmp | Select-Object -First 1
  Copy-Item $exe.FullName (Join-Path $dir 'ffmpeg.exe') -Force
  Remove-Item -Recurse -Force $tmp, $zip
  Join-Path $dir 'ffmpeg.exe'
}} catch {{ 'ERR: ' + $_.Exception.Message }}"#
    );
    let out = ps(&script).ok_or("powershell failed")?;
    let last = out.lines().last().unwrap_or("").trim().to_string();
    if last.starts_with("ERR") || last.is_empty() {
        Err(if last.is_empty() {
            "download failed".into()
        } else {
            last
        })
    } else {
        Ok(last)
    }
}

fn quoted(line: &str) -> Option<String> {
    let a = line.find('"')?;
    let rest = &line[a + 1..];
    let b = rest.find('"')?;
    Some(rest[..b].to_string())
}

/// Audio sources: microphones / virtual inputs (DirectShow, plain names) and playback devices
/// that can be captured through loopback (names prefixed with "out:").
pub fn list_audio(exe: &str) -> Result<Vec<String>, String> {
    let mut names: Vec<String> = Vec::new();
    let mut cmd = Command::new(exe);
    cmd.args([
        "-hide_banner",
        "-list_devices",
        "true",
        "-f",
        "dshow",
        "-i",
        "dummy",
    ]);
    icons::quiet(&mut cmd);
    let mut in_audio_section = false;
    if let Ok(out) = cmd.output() {
        let text = String::from_utf8_lossy(&out.stderr).to_string();
        for line in text.lines() {
            if line.contains("Alternative name") {
                continue;
            }
            if line.contains("DirectShow audio devices") {
                in_audio_section = true;
                continue;
            }
            if line.contains("DirectShow video devices") {
                in_audio_section = false;
                continue;
            }
            let is_audio = line.contains("(audio)") || (in_audio_section && line.contains('"'));
            if is_audio {
                if let Some(n) = quoted(line) {
                    if !names.contains(&n) {
                        names.push(n);
                    }
                }
            }
        }
    }
    for o in loopback::output_names() {
        let n = format!("out:{o}");
        if !names.contains(&n) {
            names.push(n);
        }
    }
    Ok(names)
}

// ───────────────────────── loopback capture (what you hear) ─────────────────────────

#[cfg(windows)]
mod loopback {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::{
        collections::VecDeque,
        io::Write,
        net::TcpListener,
        sync::{
            atomic::{AtomicBool, Ordering},
            mpsc, Arc, Mutex,
        },
        time::{Duration, Instant},
    };

    pub fn output_names() -> Vec<String> {
        let host = cpal::default_host();
        match host.output_devices() {
            Ok(it) => it.filter_map(|d| d.name().ok()).collect(),
            Err(_) => vec![],
        }
    }

    pub struct Tap {
        pub port: u16,
        pub rate: u32,
        pub channels: u16,
        pub stop: Arc<AtomicBool>,
    }

    /// Capture a playback device ("loopback") and serve it to ffmpeg as raw f32 PCM over a local
    /// TCP socket. Silence is filled in, so the timeline stays steady even when nothing plays.
    pub fn start_tap(device_name: &str) -> Result<Tap, String> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = stop.clone();
        let name = device_name.to_string();
        let (tx, rx) = mpsc::channel::<Result<(u32, u16), String>>();

        std::thread::spawn(move || {
            let host = cpal::default_host();
            let dev = host
                .output_devices()
                .ok()
                .and_then(|mut it| it.find(|d| d.name().map(|n| n == name).unwrap_or(false)));
            let Some(dev) = dev else {
                let _ = tx.send(Err(format!("playback device not found: {name}")));
                return;
            };
            let cfg = match dev.default_output_config() {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(Err(e.to_string()));
                    return;
                }
            };
            let rate = cfg.sample_rate().0;
            let ch = cfg.channels();
            let fmt = cfg.sample_format();
            let conf: cpal::StreamConfig = cfg.into();

            let q: Arc<Mutex<VecDeque<f32>>> = Arc::new(Mutex::new(VecDeque::new()));
            let cap = rate as usize * ch as usize;
            let push = {
                let q = q.clone();
                move |it: &mut dyn Iterator<Item = f32>| {
                    let mut g = q.lock().unwrap();
                    g.extend(it);
                    while g.len() > cap {
                        g.pop_front();
                    }
                }
            };
            let err_fn = |_e| {};
            let stream = match fmt {
                cpal::SampleFormat::F32 => {
                    let p = push.clone();
                    dev.build_input_stream(
                        &conf,
                        move |d: &[f32], _: &cpal::InputCallbackInfo| p(&mut d.iter().copied()),
                        err_fn,
                        None,
                    )
                }
                cpal::SampleFormat::I16 => {
                    let p = push.clone();
                    dev.build_input_stream(
                        &conf,
                        move |d: &[i16], _: &cpal::InputCallbackInfo| {
                            p(&mut d.iter().map(|s| *s as f32 / 32768.0))
                        },
                        err_fn,
                        None,
                    )
                }
                cpal::SampleFormat::U16 => {
                    let p = push.clone();
                    dev.build_input_stream(
                        &conf,
                        move |d: &[u16], _: &cpal::InputCallbackInfo| {
                            p(&mut d.iter().map(|s| (*s as f32 - 32768.0) / 32768.0))
                        },
                        err_fn,
                        None,
                    )
                }
                other => {
                    let _ = tx.send(Err(format!("unsupported sample format {other:?}")));
                    return;
                }
            };
            let stream = match stream {
                Ok(s) => s,
                Err(e) => {
                    let _ = tx.send(Err(e.to_string()));
                    return;
                }
            };
            if let Err(e) = stream.play() {
                let _ = tx.send(Err(e.to_string()));
                return;
            }
            let _ = tx.send(Ok((rate, ch)));

            // wait for ffmpeg to connect
            let t_wait = Instant::now();
            let mut conn = loop {
                if stop_t.load(Ordering::Relaxed) || t_wait.elapsed() > Duration::from_secs(30) {
                    return;
                }
                match listener.accept() {
                    Ok((c, _)) => break c,
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            };
            let _ = conn.set_nodelay(true);
            q.lock().unwrap().clear();

            let t0 = Instant::now();
            let mut written_frames: u64 = 0;
            while !stop_t.load(Ordering::Relaxed) {
                let due = (t0.elapsed().as_secs_f64() * rate as f64) as u64;
                // Never attempt to catch up an unbounded backlog in one allocation.
                // Drop stale audio after stalls; the queue itself is already capped.
                const MAX_CHUNK_MS: usize = 50;
                let max_frames = ((rate as usize) * MAX_CHUNK_MS / 1000).max(1);
                let lag = due.saturating_sub(written_frames);
                if lag > rate as u64 / 2 {
                    written_frames = due.saturating_sub(max_frames as u64);
                }
                let want = due.saturating_sub(written_frames).min(max_frames as u64) as usize;
                if want >= (rate / 100) as usize {
                    let mut buf: Vec<u8> = Vec::with_capacity(want * ch as usize * 4);
                    {
                        let mut g = q.lock().unwrap();
                        for _ in 0..want * ch as usize {
                            let v = g.pop_front().unwrap_or(0.0);
                            buf.extend_from_slice(&v.to_le_bytes());
                        }
                    }
                    if conn.write_all(&buf).is_err() {
                        break;
                    }
                    written_frames += want as u64;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            drop(stream);
        });

        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok((rate, channels))) => Ok(Tap {
                port,
                rate,
                channels,
                stop,
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("audio device did not respond".into()),
        }
    }
}

#[cfg(not(windows))]
mod loopback {
    use std::sync::{atomic::AtomicBool, Arc};
    pub fn output_names() -> Vec<String> {
        vec![]
    }
    pub struct Tap {
        pub port: u16,
        pub rate: u32,
        pub channels: u16,
        pub stop: Arc<AtomicBool>,
    }
    pub fn start_tap(_n: &str) -> Result<Tap, String> {
        Err("loopback capture needs Windows".into())
    }
}

// ───────────────────────── recorder + replay buffer ─────────────────────────

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct RecOpts {
    #[serde(default = "default_replay_resolution")]
    pub resolution: u32,
    pub ffmpeg: String,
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
    /// "cpu" | "amf" | "nvenc" | "qsv"
    pub encoder: String,
    /// "gdigrab" (works everywhere) | "ddagrab" (fast GPU capture, one monitor)
    pub capture: String,
}

fn default_replay_resolution() -> u32 {
    1080
}

enum AudioIn {
    Dshow(String),
    Tcp { port: u16, rate: u32, ch: u16 },
}

enum Out {
    File(String),
    Segments(PathBuf),
}

const SEG_SECS: u32 = 5;

struct Rec {
    child: Child,
    path: String,
    started: Instant,
    taps: Vec<Arc<AtomicBool>>,
}

fn rec() -> &'static Mutex<Option<Rec>> {
    static R: OnceLock<Mutex<Option<Rec>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(None))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecStatus {
    pub elapsed_secs: u64,
    pub path: String,
}

fn stop_taps(taps: &[Arc<AtomicBool>]) {
    for t in taps {
        t.store(true, Ordering::Relaxed);
    }
}

fn build_args(o: &RecOpts, audio: &[AudioIn], use_dd: bool, out: &Out) -> Vec<String> {
    let fps = o.fps.clamp(5, 120);
    let mut a: Vec<String> = vec!["-y".into(), "-hide_banner".into()];
    let rect = union_rect(&o.monitors, false);

    if use_dd {
        let mons = list_monitors();
        let idx = mons
            .iter()
            .find(|m| o.monitors.first() == Some(&m.index))
            .or_else(|| mons.iter().find(|m| m.primary))
            .map(|m| m.index)
            .unwrap_or(0);
        a.extend(["-f".into(), "lavfi".into()]);
        a.extend([
            "-i".into(),
            format!("ddagrab=output_idx={idx}:framerate={fps}:draw_mouse=1,hwdownload,format=bgra"),
        ]);
    } else {
        a.extend(["-f".into(), "gdigrab".into()]);
        a.extend(["-use_wallclock_as_timestamps".into(), "1".into()]);
        a.extend([
            "-framerate".into(),
            fps.to_string(),
            "-draw_mouse".into(),
            "1".into(),
        ]);
        if let Some((x, y, w, h)) = rect {
            a.extend([
                "-offset_x".into(),
                x.to_string(),
                "-offset_y".into(),
                y.to_string(),
                "-video_size".into(),
                format!("{w}x{h}"),
            ]);
        }
        a.extend(["-i".into(), "desktop".into()]);
    }

    for src in audio {
        match src {
            AudioIn::Dshow(d) => {
                // Wave Link MicrophoneFX can deliver audio in uneven bursts. Give
                // this specific DirectShow input more buffering; leave other
                // microphone inputs and the TCP loopback path unchanged.
                // This is a controlled test, not a proven stutter fix.
                let buffer_ms = if d.to_ascii_lowercase().contains("microphonefx") {
                    "200"
                } else {
                    "50"
                };
                a.extend([
                    "-f".into(),
                    "dshow".into(),
                    "-audio_buffer_size".into(),
                    buffer_ms.into(),
                    "-i".into(),
                    format!("audio={d}"),
                ]);
            }
            AudioIn::Tcp { port, rate, ch } => a.extend([
                "-f".into(),
                "f32le".into(),
                "-ar".into(),
                rate.to_string(),
                "-ac".into(),
                ch.to_string(),
                "-use_wallclock_as_timestamps".into(),
                "1".into(),
                "-i".into(),
                format!("tcp://127.0.0.1:{port}"),
            ]),
        }
    }

    let n = audio.len();
    a.extend(["-map".into(), "0:v".into()]);
    let labels: Vec<String> = audio
        .iter()
        .map(|source| match source {
            AudioIn::Dshow(name) => name.clone(),
            AudioIn::Tcp { port, .. } => format!("Playback stream {port}"),
        })
        .collect();
    let mode = if o.separate_tracks {
        if o.mixed_track {
            RouteMode::MixedAndSeparate
        } else {
            RouteMode::Separate
        }
    } else {
        RouteMode::Mixed
    };
    a.extend(audio_engine::build_routing(n, mode, &labels).arguments);

    match o.encoder.as_str() {
        "amf" => a.extend(
            [
                "-c:v", "h264_amf", "-quality", "balanced", "-b:v", "16M", "-pix_fmt", "nv12",
            ]
            .map(String::from),
        ),
        "nvenc" => a.extend(
            [
                "-c:v",
                "h264_nvenc",
                "-preset",
                "p4",
                "-rc",
                "vbr",
                "-cq",
                "23",
                "-b:v",
                "0",
                "-pix_fmt",
                "yuv420p",
            ]
            .map(String::from),
        ),
        "qsv" => a.extend(
            [
                "-c:v",
                "h264_qsv",
                "-global_quality",
                "23",
                "-pix_fmt",
                "nv12",
            ]
            .map(String::from),
        ),
        _ => a.extend(
            [
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-crf",
                "23",
                "-pix_fmt",
                "yuv420p",
            ]
            .map(String::from),
        ),
    }
    if !use_dd {
        a.extend(["-vf".into(), "pad=ceil(iw/2)*2:ceil(ih/2)*2".into()]);
    }
    if n > 0 {
        a.extend(["-c:a", "aac", "-b:a", "192k", "-ar", "48000"].map(String::from));
    }
    match out {
        Out::File(f) => {
            a.extend(["-movflags".into(), "+faststart".into()]);
            a.push(f.clone());
        }
        Out::Segments(dir) => {
            a.extend([
                "-force_key_frames".into(),
                format!("expr:gte(t,n_forced*{SEG_SECS})"),
                "-f".into(),
                "segment".into(),
                "-segment_time".into(),
                SEG_SECS.to_string(),
                "-segment_format".into(),
                "mpegts".into(),
                "-reset_timestamps".into(),
                "1".into(),
                dir.join("seg%06d.ts").to_string_lossy().to_string(),
            ]);
        }
    }
    a
}

fn spawn_ffmpeg(exe: &str, args: &[String], log: &std::path::Path) -> Result<Child, String> {
    let mut logf = std::fs::File::create(log).map_err(|e| e.to_string())?;
    let _ = writeln!(logf, "ARGS: {} {}", exe, args.join(" "));
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .env("__COMPAT_LAYER", "HighDpiAware")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::from(logf));
    icons::quiet(&mut cmd);
    cmd.spawn().map_err(|e| {
        format!("could not start ffmpeg ({e}). Use “Download FFmpeg” in the recorder settings.")
    })
}

fn log_tail(log: &std::path::Path) -> String {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let n = lines.len();
    lines[n.saturating_sub(3)..].join(" | ")
}

/// Start the playback-device taps and ffmpeg once; error if ffmpeg dies right away.
fn try_launch(
    exe: &str,
    o: &RecOpts,
    use_dd: bool,
    out: &Out,
    log: &std::path::Path,
) -> Result<(Child, Vec<Arc<AtomicBool>>), String> {
    let mut audio: Vec<AudioIn> = Vec::new();
    let mut taps: Vec<Arc<AtomicBool>> = Vec::new();
    for d in &o.audio_devices {
        if let Some(name) = d.strip_prefix("out:") {
            match loopback::start_tap(name) {
                Ok(t) => {
                    audio.push(AudioIn::Tcp {
                        port: t.port,
                        rate: t.rate,
                        ch: t.channels,
                    });
                    taps.push(t.stop);
                }
                Err(e) => {
                    stop_taps(&taps);
                    return Err(format!("{name}: {e}"));
                }
            }
        } else {
            audio.push(AudioIn::Dshow(d.clone()));
        }
    }
    let args = build_args(o, &audio, use_dd, out);
    let mut child = match spawn_ffmpeg(exe, &args, log) {
        Ok(c) => c,
        Err(e) => {
            stop_taps(&taps);
            return Err(e);
        }
    };
    std::thread::sleep(Duration::from_millis(1800));
    if let Ok(Some(_)) = child.try_wait() {
        stop_taps(&taps);
        return Err(format!("ffmpeg stopped right away: {}", log_tail(log)));
    }
    Ok((child, taps))
}

/// Fast capture first (if asked for), compatible capture as the fallback.
fn launch(
    exe: &str,
    o: &RecOpts,
    out: &Out,
    log: &std::path::Path,
) -> Result<(Child, Vec<Arc<AtomicBool>>), String> {
    // Do not silently fall back to CPU-intensive GDI capture when GPU capture fails.
    // Let the user explicitly select compatible capture in the recorder settings.
    if o.capture == "ddagrab" {
        if o.monitors.len() > 1 {
            return Err("Fast GPU capture supports one monitor. Select one monitor or switch to Compatible capture.".into());
        }
        return try_launch(exe, o, true, out, log);
    }
    try_launch(exe, o, false, out, log)
}

pub fn record_start(data_dir: &std::path::Path, o: RecOpts) -> Result<String, String> {
    if native_replay::status().running {
        return Err(
            "Stop the replay buffer before starting a recording, to avoid running two encoders."
                .into(),
        );
    }
    if rec().lock().unwrap().is_some() {
        return Err("already recording".into());
    }
    let dir = out_dir(&o.dir, "Videos");
    let file = dir.join(format!("Recording {}.mp4", stamp()));
    let file_s = file.to_string_lossy().to_string();
    let exe = resolve_ffmpeg(data_dir, &o.ffmpeg);
    let log = data_dir.join("recorder.log");
    let (child, taps) = launch(&exe, &o, &Out::File(file_s.clone()), &log)?;
    *rec().lock().unwrap() = Some(Rec {
        child,
        path: file_s.clone(),
        started: Instant::now(),
        taps,
    });
    Ok(file_s)
}

fn finish(mut child: Child, taps: &[Arc<AtomicBool>]) {
    if let Some(stdin) = child.stdin.as_mut() {
        let _ = stdin.write_all(b"q\n");
        let _ = stdin.flush();
    }
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            _ if t0.elapsed() > Duration::from_secs(3) => {
                let _ = child.kill();
                let _ = child.wait(); // Reap the Windows process after forced termination.
                break;
            }
            _ => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    stop_taps(taps);
}

/// Shut down both owned capture processes before the application exits.
/// Does not touch unrelated FFmpeg processes owned by other applications.
pub fn shutdown_recorders() {
    replay_stop();
    let _ = record_stop();
}

pub fn record_stop() -> Option<String> {
    let r = rec().lock().unwrap().take()?;
    finish(r.child, &r.taps);
    Some(r.path)
}

pub fn record_status() -> Option<RecStatus> {
    let mut slot = rec().lock().unwrap();
    let r = slot.as_mut()?;
    if let Ok(Some(_)) = r.child.try_wait() {
        stop_taps(&r.taps);
        *slot = None;
        return None;
    }
    Some(RecStatus {
        elapsed_secs: r.started.elapsed().as_secs(),
        path: r.path.clone(),
    })
}

// Native replay implementation, preserving existing Tauri commands and shortcut callbacks.
#[path = "native_replay.rs"]
mod native_replay;
pub use native_replay::ReplayStatus;
pub fn replay_start(data: &std::path::Path, opts: RecOpts, seconds: u32) -> Result<(), String> {
    if rec().lock().unwrap().is_some() {
        return Err("Stop legacy recording first".into());
    }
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
pub fn native_audio_scan(data: &std::path::Path) -> Result<Vec<String>, String> {
    native_replay::scan(data)
}
