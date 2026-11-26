//! Native libobs helper supervision. One child, one command stream, no FFmpeg fallback.
use super::{list_monitors, out_dir, RecOpts};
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
        e.encoder_reason = Some(x.to_string());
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
    if ![30, 60, 120, 180, 240, 300, 420, 480, 540].contains(&seconds) || ![30, 60].contains(&o.fps)
    {
        return Err("Invalid FPS or replay duration".into());
    }
    let mode = match o.resolution {
        1080 => "--serve",
        1440 => "--serve-1440p",
        _ => return Err("Choose 1080p or 1440p".into()),
    };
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
    // Never upscale: on a monitor smaller than 1440p, a 1440p clip only costs GPU time and
    // file size for the same picture, so record at 1080p instead.
    let (mode, resolution) = if o.resolution == 1440 && m.h < 1440 {
        ("--serve", 1080)
    } else {
        (mode, o.resolution)
    };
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
    cmd.arg(mode)
        .arg(o.fps.to_string())
        .arg(seconds.to_string())
        .arg(if o.mixed_track { "1" } else { "0" })
        .arg(if o.separate_tracks { "1" } else { "0" })
        .arg(&m.name)
        .arg(m.w.to_string())
        .arg(m.h.to_string())
        .args(tokens)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log));
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let stdout = child.stdout.take().ok_or("Missing helper stdout")?;
    let events = Arc::new(Mutex::new(Events::default()));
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
        resolution,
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
}
pub fn status() -> ReplayStatus {
    let mut s = state().lock().unwrap();
    reap(&mut s);
    let (running, seconds, fps, resolution, e) = if let Some(r) = &s.session {
        (
            true,
            r.seconds,
            r.fps,
            r.resolution,
            r.events.lock().unwrap().clone(),
        )
    } else {
        (false, 0, 30, 1080, Events::default())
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
    }
}
pub fn save() -> Result<String, String> {
    let events = {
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
        r.events.clone()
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
            return result;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
