//! Native libobs helper supervision. One child, one command stream, no FFmpeg fallback.
use super::{list_monitors, out_dir, output as out, RecOpts};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Meter {
    pub name: String,
    pub db: f32,
}
#[derive(Clone, Default)]
struct Events {
    ready: bool,
    error: Option<String>,
    saved: Option<Result<String, String>>,
    elapsed: u64,
    frames: u64,
    lagged: u64,
    skipped: u64,
    cpu: f64,
    ram: f64,
    disconnected: bool,
    saving: bool,
    meters: BTreeMap<usize, Meter>,
    /// Which H.264 encoder the helper picked, and why (e.g. "AMD AMF on the display GPU").
    encoder: Option<String>,
    encoder_reason: Option<String>,
}
struct Session {
    child: Child,
    events: Arc<Mutex<Events>>,
    seconds: u32,
    fps: u32,
    resolution: u32,
    /// one flag per audio device, in the order sent to the engine
    muted: Vec<bool>,
    name_after_game: bool,
}

/// What this PC's Snow Engine can record with, from the last device scan.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Caps {
    /// PCI vendor of the GPU libobs renders on (AMD 4098, NVIDIA 4318, Intel 32902)
    pub vendor: u32,
    pub encoders: Vec<String>,
    /// amd | nvidia | intel | cpu
    pub brands: Vec<String>,
    /// h264 | hevc | av1
    pub codecs: Vec<String>,
}
fn caps_cache() -> &'static Mutex<Option<Caps>> {
    static C: OnceLock<Mutex<Option<Caps>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(None))
}
#[derive(Default)]
struct State {
    session: Option<Session>,
    error: Option<String>,
}
fn state() -> &'static Mutex<State> {
    static S: OnceLock<Mutex<State>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(State::default()))
}
fn runtime() -> Result<(PathBuf, PathBuf), String> {
    // Installed RC runtime takes priority; never depend on the developer's Desktop.
    let exe_dir = std::env::current_exe().map_err(|e| e.to_string())?;
    let installed = exe_dir
        .parent()
        .ok_or("Invalid application path")?
        .join("runtime");
    let runtime = std::env::var_os("SNOW_OBS_RUNTIME")
        .map(PathBuf::from)
        .unwrap_or_else(|| installed.clone());
    let root = std::env::var_os("SNOW_OBS_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| runtime.join("obs"));
    let exe = runtime.join("snow-obs-widget.exe");
    if !exe.is_file() || !root.join("bin/64bit/obs.dll").is_file() {
        return Err(format!(
            "Capture runtime missing at {}. Reinstall Snow's Widgets.",
            runtime.display()
        ));
    }
    Ok((exe, root))
}
fn command(out: &Path, mixer: bool) -> Result<Command, String> {
    let (base, root) = runtime()?;
    let exe = if mixer {
        base.with_file_name("snow-obs-mixer.exe")
    } else {
        base
    };
    if !exe.is_file() {
        return Err(
            "Audio mixer helper missing. Reinstall Snow or use the compatibility helper.".into(),
        );
    }
    let mut c = Command::new(&exe);
    c.current_dir(exe.parent().ok_or("Invalid runtime path")?)
        .arg(&root)
        .arg(out);
    // OBS AMF probe and ffmpeg mux are child executables; both require the
    // app-local OBS DLLs. Never alter the system PATH or OBS installation.
    let obs_bin = root.join("bin").join("64bit");
    let mut paths = vec![obs_bin];
    if let Some(existing) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&existing));
    }
    let joined =
        std::env::join_paths(paths).map_err(|e| format!("Invalid OBS DLL search path: {e}"))?;
    c.env("PATH", joined);
    crate::icons::quiet(&mut c);
    Ok(c)
}
fn reap(s: &mut State) {
    let exited = s.session.as_mut().and_then(|r| match r.child.try_wait() {
        Ok(Some(code)) => Some(code.to_string()),
        Err(e) => Some(e.to_string()),
        _ => None,
    });
    if let Some(code) = exited {
        if let Some(mut r) = s.session.take() {
            let _ = r.child.kill();
            let _ = r.child.wait();
            s.error = Some(r.events.lock().unwrap().error.clone().unwrap_or_else(|| {
                format!("Native engine exited ({code}). See native-replay.log.")
            }));
        }
    }
}
pub fn scan(data: &Path) -> Result<Vec<String>, String> {
    let mut s = state().lock().unwrap();
    reap(&mut s);
    if s.session.is_some() {
        return Err("Stop clipping before scanning devices".into());
    }
    run_scan(data)
}
/// Encoders and GPU of this PC. Scans once (a few seconds), then answers from memory.
pub fn capabilities(data: &Path) -> Result<Caps, String> {
    if let Some(c) = caps_cache().lock().unwrap().clone() {
        return Ok(c);
    }
    scan(data)?;
    caps_cache()
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "Encoder scan failed".into())
}
/// Runs the engine's device scan (the caller holds the state lock and clipping is off) and
/// remembers the encoders it lists.
fn run_scan(data: &Path) -> Result<Vec<String>, String> {
    let output = command(data, false)?
        .arg("--scan")
        .output()
        .map_err(|e| e.to_string())?;
    let txt = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        return Err(format!(
            "Audio scan failed: {}\n{}",
            String::from_utf8_lossy(&output.stderr),
            txt
        ));
    }
    let encoders: Vec<String> = txt
        .lines()
        .filter_map(|l| l.strip_prefix("[ENCODER] ").map(|x| x.trim().to_string()))
        .collect();
    let vendor = txt
        .lines()
        .find_map(|l| l.strip_prefix("[GPU_VENDOR] ")?.trim().parse().ok())
        .unwrap_or(0);
    let (brands, codecs) = out::available(&encoders);
    *caps_cache().lock().unwrap() = Some(Caps {
        vendor,
        brands: brands.iter().map(|b| b.to_string()).collect(),
        codecs: codecs.iter().map(|c| c.to_string()).collect(),
        encoders,
    });
    Ok(txt
        .lines()
        .filter_map(|l| l.strip_prefix("[SNOW_DEVICE] ").map(str::to_string))
        .collect())
}
fn parse_line(e: &mut Events, l: &str) {
    if let Some(x) = l.strip_prefix("[VIDEO_ENCODER] ") {
        e.encoder = Some(x.to_string());
    }
    if let Some(x) = l.strip_prefix("[VIDEO_ENCODER_REASON] ") {
        // keep the app's own reason (e.g. "AMD · AV1") when the app chose the encoder
        if x != "chosen in Snow's Widgets" || e.encoder_reason.is_none() {
            e.encoder_reason = Some(x.to_string());
        }
    }
    if let Some(x) = l.strip_prefix("[VIDEO_ENCODER_FALLBACK] ") {
        e.encoder_reason = Some(format!("Automatic H.264 ({x})"));
    }
    if l == "[SNOW_READY]" {
        e.ready = true;
    }
    if let Some(x) = l.strip_prefix("[ERROR] ") {
        e.error = Some(x.to_string());
    }
    if let Some(x) = l.strip_prefix("[SNOW_SAVED] ") {
        e.saved = Some(Ok(x.to_string()));
    }
    if let Some(x) = l.strip_prefix("[SNOW_SAVE_ERROR] ") {
        e.saved = Some(Err(x.to_string()));
    }
    if let Some(x) = l.strip_prefix("[SNOW_STATS] ") {
        let a: Vec<&str> = x.split_whitespace().collect();
        if a.len() == 6 {
            e.elapsed = a[0].parse().unwrap_or(0);
            e.frames = a[1].parse().unwrap_or(0);
            e.lagged = a[2].parse().unwrap_or(0);
            e.skipped = a[3].parse().unwrap_or(0);
            e.cpu = a[4].parse().unwrap_or(0.0);
            e.ram = a[5].parse().unwrap_or(0.0);
        }
    }
    if let Some(x) = l.strip_prefix("[SNOW_METER] ") {
        let a: Vec<&str> = x.splitn(3, '\t').collect();
        if a.len() == 3 {
            if let (Ok(i), Ok(db)) = (a[0].parse::<usize>(), a[1].parse::<f32>()) {
                if db.is_finite() {
                    e.meters.insert(
                        i,
                        Meter {
                            name: a[2].to_string(),
                            db: db.clamp(-96.0, 0.0),
                        },
                    );
                }
            }
        }
    }
}
fn stop_session(mut r: Session) {
    if let Some(mut stdin) = r.child.stdin.take() {
        let _ = stdin.write_all(b"stop\n");
    }
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until {
        if matches!(r.child.try_wait(), Ok(Some(_))) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = r.child.kill();
    let _ = r.child.wait();
}
pub fn stop() {
    let mut s = state().lock().unwrap();
    if let Some(r) = s.session.take() {
        stop_session(r);
    }
    s.error = None;
}
pub fn start(data: &Path, o: RecOpts, seconds: u32) -> Result<(), String> {
    let mut s = state().lock().unwrap();
    reap(&mut s);
    if s.session.is_some() {
        return Err("Clipping already active".into());
    }
    s.error = None;
    if ![30, 60, 120, 180, 240, 300, 420, 480, 540].contains(&seconds)
        || !super::FRAME_RATES.contains(&o.fps)
    {
        return Err("Invalid FPS or replay duration".into());
    }
    if !super::RESOLUTIONS.contains(&o.resolution) {
        return Err("Choose 720p, 1080p, 1440p or Native".into());
    }
    let count = o.audio_devices.len();
    if count > 6 || (o.separate_tracks && o.mixed_track && count > 5) {
        return Err("Maximum six devices/tracks, or five separate devices plus mix".into());
    }
    let mut tokens = Vec::new();
    for d in &o.audio_devices {
        let token = d
            .split_once('\t')
            .ok_or("Old audio settings: rescan and reselect devices")?
            .0;
        if !(token.starts_with("in:{") || token.starts_with("out:{")) {
            return Err("Invalid audio endpoint; rescan devices".into());
        }
        if tokens.contains(&token) {
            return Err("Duplicate audio endpoint".into());
        }
        tokens.push(token);
    }
    let mons = list_monitors();
    if o.monitors.len() > 1 {
        return Err("Select one monitor".into());
    }
    let m = if let Some(i) = o.monitors.first() {
        mons.iter().find(|m| m.index == *i)
    } else {
        mons.iter().find(|m| m.primary)
    }
    .ok_or("Selected monitor not available")?;
    // Never upscale: a size taller than the monitor only costs GPU time and file size for the
    // same picture, so record at the largest size that fits.
    let (w, h) = out::output_size(o.resolution, m.w.max(0) as u32, m.h.max(0) as u32);
    let kbps = out::bitrate_kbps(&o.quality, w, h, o.fps, o.custom_mbps);
    let mut options = vec![
        format!("opt:size={w}x{h}"),
        format!("opt:kbps={kbps}"),
        format!(
            "opt:ext={}",
            if o.container == "mkv" { "mkv" } else { "mp4" }
        ),
    ];
    // Auto + H.264 lets the engine choose exactly like 0.7; anything else is chosen here.
    let mut chosen_reason = None;
    if o.encoder != "auto" || o.codec != "h264" {
        let cached = caps_cache().lock().unwrap().clone();
        let caps = match cached {
            Some(c) => c,
            None => {
                run_scan(data)?;
                caps_cache().lock().unwrap().clone().unwrap_or_default()
            }
        };
        if let Some(pick) = out::pick_encoder(&o.encoder, &o.codec, caps.vendor, &caps.encoders) {
            options.push(format!("opt:encoder={}", pick.id));
            chosen_reason = Some(pick.reason);
        }
    }
    if o.muted.iter().any(|m| *m) {
        let flags: Vec<&str> = o.muted.iter().map(|m| if *m { "1" } else { "0" }).collect();
        options.push(format!("opt:muted={}", flags.join(",")));
    }
    let mut muted = o.muted.clone();
    muted.resize(count, false);
    let out = out_dir(&o.dir, "Videos");
    std::fs::create_dir_all(data).map_err(|e| e.to_string())?;
    let log = std::fs::File::create(data.join("native-replay.log")).map_err(|e| e.to_string())?;
    let protocol =
        std::fs::File::create(data.join("native-replay-events.log")).map_err(|e| e.to_string())?;
    let mut cmd = command(&out, o.experimental_mixer)?;
    if o.experimental_mixer {
        if o.audio_gains.len() != count || o.audio_gains.iter().any(|v| *v > 150) {
            return Err("Invalid audio mixer gains".into());
        }
        cmd.env(
            "SNOW_AUDIO_GAINS",
            o.audio_gains
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(","),
        );
    }
    cmd.arg("--serve")
        .arg(o.fps.to_string())
        .arg(seconds.to_string())
        .arg(if o.mixed_track { "1" } else { "0" })
        .arg(if o.separate_tracks { "1" } else { "0" })
        .arg(&m.name)
        .arg(m.w.to_string())
        .arg(m.h.to_string())
        .args(tokens)
        .args(&options)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log));
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().ok_or("Missing helper stdout")?;
    let events = Arc::new(Mutex::new(Events {
        encoder_reason: chosen_reason,
        ..Events::default()
    }));
    let ev = events.clone();
    std::thread::spawn(move || {
        let mut log = protocol;
        let mut last_log = Instant::now();
        for line in BufReader::new(stdout).split(b'\n') {
            let Ok(line) = line else { break };
            let l = String::from_utf8_lossy(&line);
            let l = l.trim_end_matches('\r');
            if l.starts_with("[SNOW_STATS]") {
                if last_log.elapsed() >= Duration::from_secs(5) {
                    let _ = writeln!(log, "{l}");
                    last_log = Instant::now();
                }
            } else if !l.starts_with("[SNOW_METER]") {
                let _ = writeln!(log, "{l}");
            }
            parse_line(&mut ev.lock().unwrap(), l);
        }
        ev.lock().unwrap().disconnected = true;
    });
    let mut r = Session {
        child,
        events,
        seconds,
        fps: o.fps,
        resolution: h,
        muted,
        name_after_game: o.name_after_game,
    };
    let until = Instant::now() + Duration::from_secs(25);
    loop {
        let (ready, err) = {
            let e = r.events.lock().unwrap();
            (e.ready, e.error.clone())
        };
        if ready {
            s.session = Some(r);
            return Ok(());
        }
        if err.is_some() || matches!(r.child.try_wait(), Ok(Some(_))) || Instant::now() >= until {
            let msg = err
                .unwrap_or_else(|| "Native replay could not start. See native-replay.log.".into());
            stop_session(r);
            s.error = Some(msg.clone());
            return Err(msg);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayStatus {
    pub running: bool,
    pub error: Option<String>,
    pub seconds: u32,
    pub fps: u32,
    pub resolution: u32,
    pub elapsed: u64,
    pub frames: u64,
    pub lagged: u64,
    pub skipped: u64,
    pub cpu: f64,
    pub ram: f64,
    pub saving: bool,
    pub meters: Vec<Meter>,
    /// libobs encoder id in use while clipping, and a short reason for the choice.
    pub encoder: Option<String>,
    pub encoder_reason: Option<String>,
    /// one flag per audio device (same order as the clipping settings)
    pub muted: Vec<bool>,
}
pub fn status() -> ReplayStatus {
    let mut s = state().lock().unwrap();
    reap(&mut s);
    let (running, seconds, fps, resolution, muted, e) = if let Some(r) = &s.session {
        (
            true,
            r.seconds,
            r.fps,
            r.resolution,
            r.muted.clone(),
            r.events.lock().unwrap().clone(),
        )
    } else {
        (false, 0, 30, 1080, Vec::new(), Events::default())
    };
    ReplayStatus {
        running,
        error: s.error.clone().or(e.error),
        seconds,
        fps,
        resolution,
        elapsed: e.elapsed,
        frames: e.frames,
        lagged: e.lagged,
        skipped: e.skipped,
        cpu: e.cpu,
        ram: e.ram,
        saving: e.saving,
        meters: e.meters.into_values().collect(),
        encoder: e.encoder,
        encoder_reason: e.encoder_reason,
        muted,
    }
}
/// Change one audio device's volume in clips (0-150 %) while clipping, at once.
pub fn set_volume(index: usize, percent: u32) -> Result<(), String> {
    let mut s = state().lock().unwrap();
    reap(&mut s);
    let r = s.session.as_mut().ok_or("Clipping is off")?;
    if index >= r.muted.len() {
        return Err("No such audio device".into());
    }
    let input = r.child.stdin.as_mut().ok_or("Helper disconnected")?;
    input
        .write_all(
            format!(
                "volume {index} {}
",
                percent.min(150)
            )
            .as_bytes(),
        )
        .and_then(|_| input.flush())
        .map_err(|e| e.to_string())
}
/// Mute or unmute one audio device while clipping, at once (no restart).
pub fn set_muted(index: usize, on: bool) -> Result<Vec<bool>, String> {
    let mut s = state().lock().unwrap();
    reap(&mut s);
    let r = s.session.as_mut().ok_or("Clipping is off")?;
    if index >= r.muted.len() {
        return Err("No such audio device".into());
    }
    let input = r.child.stdin.as_mut().ok_or("Helper disconnected")?;
    input
        .write_all(format!("mute {index} {}\n", u8::from(on)).as_bytes())
        .and_then(|_| input.flush())
        .map_err(|e| e.to_string())?;
    r.muted[index] = on;
    Ok(r.muted.clone())
}
pub fn save() -> Result<String, String> {
    let (events, game) = {
        let mut s = state().lock().unwrap();
        reap(&mut s);
        let r = s.session.as_mut().ok_or("Clipping is off")?;
        let mut e = r.events.lock().unwrap();
        if e.elapsed < 3 {
            return Err("Replay buffer is filling; try again in a few seconds".into());
        }
        if e.saving {
            return Err("A replay is already being saved".into());
        }
        e.saved = None;
        let input = r.child.stdin.as_mut().ok_or("Helper disconnected")?;
        input
            .write_all(b"save\n")
            .and_then(|_| input.flush())
            .map_err(|e| e.to_string())?;
        e.saving = true;
        // Read the window in front now, the moment the player asked for the clip.
        let game = if r.name_after_game {
            foreground_game()
        } else {
            None
        };
        (r.events.clone(), game)
    };
    let until = Instant::now() + Duration::from_secs(65);
    loop {
        let result = {
            let mut e = events.lock().unwrap();
            let result = e.saved.take().or_else(|| {
                if e.disconnected {
                    Some(Err("Engine stopped before saving".into()))
                } else if Instant::now() >= until {
                    Some(Err("Save timed out; restart clipping".into()))
                } else {
                    None
                }
            });
            if result.is_some() {
                e.saving = false;
            }
            result
        };
        if let Some(result) = result {
            return match (result, game) {
                (Ok(path), Some(game)) => Ok(rename_after_game(&path, &game)),
                (r, _) => r,
            };
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// "C:/Clips/Snow-2026-11-28-21-49-07.mp4" -> "C:/Clips/VALORANT 2026-11-28 21-49-07.mp4".
/// Keeps the original name when the rename is not possible.
fn rename_after_game(path: &str, game: &str) -> String {
    let p = Path::new(path);
    let (Some(dir), Some(name)) = (p.parent(), p.file_name().and_then(|n| n.to_str())) else {
        return path.to_string();
    };
    let Some(new_name) = out::renamed_clip(name, game) else {
        return path.to_string();
    };
    let mut target = dir.join(&new_name);
    if target.exists() {
        let (stem, ext) = new_name.rsplit_once('.').unwrap_or((&new_name, "mp4"));
        target = dir.join(format!("{stem} (2).{ext}"));
    }
    match std::fs::rename(p, &target) {
        Ok(()) => target.to_string_lossy().replace('\\', "/"),
        Err(_) => path.to_string(),
    }
}

/// The game (or app) in front, from its window title and program name.
#[cfg(windows)]
fn foreground_game() -> Option<String> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
        UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId},
    };
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut title = [0u16; 256];
        let n = GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32).max(0) as usize;
        let title = String::from_utf16_lossy(&title[..n]);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let mut exe = String::new();
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if !process.is_null() {
            let mut buf = [0u16; 520];
            let mut len = buf.len() as u32;
            if QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len)
                != 0
            {
                let full = String::from_utf16_lossy(&buf[..len as usize]);
                exe = Path::new(&full)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
            }
            CloseHandle(process);
        }
        out::game_name(&title, &exe)
    }
}
#[cfg(not(windows))]
fn foreground_game() -> Option<String> {
    None
}
