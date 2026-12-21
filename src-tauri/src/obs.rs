//! OBS link: talks to OBS's built-in WebSocket server (OBS 28+, protocol v5).
//!
//! One background thread keeps the connection while Settings › Connections › OBS is on. It
//! reconnects when OBS starts, keeps a small status (live / recording / replay / scene) for the
//! OBS widget, and runs requests (start/stop, save replay, switch scene) for actions and buttons.
//! Snow only presses OBS's buttons; it never changes OBS settings.

use crate::actions::ActionInfo;
use crate::state::{ObsSettings, Store};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    net::{TcpStream, ToSocketAddrs},
    sync::{
        mpsc::{self, Receiver, Sender},
        Mutex, OnceLock,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};
use tungstenite::{Message, WebSocket};

#[derive(Serialize, Clone, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ObsStatus {
    pub enabled: bool,
    pub connected: bool,
    /// why it isn't connected (e.g. "OBS is not running", "Wrong password")
    pub error: Option<String>,
    pub streaming: bool,
    /// seconds live (when streaming)
    pub stream_secs: u64,
    pub recording: bool,
    pub record_paused: bool,
    pub record_secs: u64,
    pub replay_active: bool,
    pub scene: String,
    pub scenes: Vec<String>,
    /// OBS's audio mixer: every audio source with its mute state and volume.
    pub audio: Vec<ObsAudio>,
}

#[derive(Serialize, Clone, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ObsAudio {
    pub name: String,
    pub muted: bool,
    /// volume in dB (0 = full, -100 = silent), like OBS's mixer
    pub db: f64,
}

/// Set when OBS adds, removes or renames a source: the mixer list is read again.
static AUDIO_DIRTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct Request {
    kind: String,
    data: Value,
    reply: Sender<Result<Value, String>>,
}

fn status_cell() -> &'static Mutex<ObsStatus> {
    static S: OnceLock<Mutex<ObsStatus>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(ObsStatus::default()))
}
fn queue() -> &'static Mutex<Option<Sender<Request>>> {
    static Q: OnceLock<Mutex<Option<Sender<Request>>>> = OnceLock::new();
    Q.get_or_init(|| Mutex::new(None))
}

pub fn status() -> ObsStatus {
    status_cell().lock().unwrap().clone()
}

/// OBS's login: base64(sha256(base64(sha256(password + salt)) + challenge)).
pub fn auth_string(password: &str, salt: &str, challenge: &str) -> String {
    let secret = B64.encode(Sha256::digest(format!("{password}{salt}")));
    B64.encode(Sha256::digest(format!("{secret}{challenge}")))
}

type Socket = WebSocket<TcpStream>;

/// Connect, log in (if OBS asks for a password) and subscribe to the events we show.
fn connect(cfg: &ObsSettings) -> Result<Socket, String> {
    let addr = ("127.0.0.1", cfg.port)
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .next()
        .ok_or("Bad address")?;
    let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(2))
        .map_err(|_| "OBS is not running (or its WebSocket server is off)".to_string())?;
    tcp.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let (mut ws, _) = tungstenite::client(format!("ws://127.0.0.1:{}", cfg.port), tcp)
        .map_err(|e| format!("OBS WebSocket: {e}"))?;
    let hello = read_json(&mut ws)?;
    let auth = hello["d"]["authentication"].as_object().map(|a| {
        auth_string(
            &cfg.password,
            a.get("salt").and_then(Value::as_str).unwrap_or(""),
            a.get("challenge").and_then(Value::as_str).unwrap_or(""),
        )
    });
    // Events: General (1) + Scenes (4) + Outputs (64).
    let mut identify =
        json!({"op": 1, "d": {"rpcVersion": 1, "eventSubscriptions": 1 | 2 | 4 | 8 | 64}});
    if let Some(a) = auth {
        identify["d"]["authentication"] = json!(a);
    }
    ws.send(Message::text(identify.to_string()))
        .map_err(|e| e.to_string())?;
    let ident = read_json(&mut ws).map_err(|_| "Wrong OBS WebSocket password".to_string())?;
    if ident["op"] != 2 {
        return Err("Wrong OBS WebSocket password".into());
    }
    ws.get_ref()
        .set_read_timeout(Some(Duration::from_millis(150)))
        .ok();
    Ok(ws)
}

fn read_json(ws: &mut Socket) -> Result<Value, String> {
    loop {
        match ws.read() {
            Ok(Message::Text(t)) => return serde_json::from_str(&t).map_err(|e| e.to_string()),
            Ok(Message::Close(_)) => return Err("OBS closed the connection".into()),
            Ok(_) => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// One request/response while connected (events that arrive meanwhile are applied too).
fn call(ws: &mut Socket, id: &mut u64, kind: &str, data: Value) -> Result<Value, String> {
    *id += 1;
    let rid = id.to_string();
    let msg = json!({"op": 6, "d": {"requestType": kind, "requestId": rid, "requestData": data}});
    ws.send(Message::text(msg.to_string()))
        .map_err(|e| e.to_string())?;
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        match ws.read() {
            Ok(Message::Text(t)) => {
                let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
                if v["op"] == 7 && v["d"]["requestId"] == rid.as_str() {
                    let st = &v["d"]["requestStatus"];
                    return if st["result"] == true {
                        Ok(v["d"]["responseData"].clone())
                    } else {
                        Err(st["comment"]
                            .as_str()
                            .unwrap_or("OBS refused the request")
                            .to_string())
                    };
                }
                if v["op"] == 5 {
                    apply_event(&v["d"]);
                }
            }
            Ok(Message::Close(_)) => return Err("OBS closed the connection".into()),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("OBS did not answer".into())
}

fn apply_event(d: &Value) {
    let data = &d["eventData"];
    let mut s = status_cell().lock().unwrap();
    match d["eventType"].as_str().unwrap_or("") {
        "StreamStateChanged" => {
            s.streaming = data["outputActive"] == true;
            if !s.streaming {
                s.stream_secs = 0;
            }
        }
        "RecordStateChanged" => {
            s.recording = data["outputActive"] == true;
            s.record_paused = data["outputState"] == "OBS_WEBSOCKET_OUTPUT_PAUSED";
            if !s.recording {
                s.record_secs = 0;
            }
        }
        "ReplayBufferStateChanged" => s.replay_active = data["outputActive"] == true,
        "CurrentProgramSceneChanged" => {
            s.scene = data["sceneName"].as_str().unwrap_or("").to_string();
        }
        "SceneListChanged" => {
            s.scenes = scene_names(&data["scenes"]);
            AUDIO_DIRTY.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        // OBS finished loading (or switched) a scene collection: its sources are there now.
        "CurrentSceneCollectionChanged"
        | "SceneCreated"
        | "SceneItemCreated"
        | "SceneItemRemoved" => {
            AUDIO_DIRTY.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        "InputMuteStateChanged" => {
            let name = data["inputName"].as_str().unwrap_or("");
            if let Some(a) = s.audio.iter_mut().find(|a| a.name == name) {
                a.muted = data["inputMuted"] == true;
            }
        }
        "InputVolumeChanged" => {
            let name = data["inputName"].as_str().unwrap_or("");
            if let Some(a) = s.audio.iter_mut().find(|a| a.name == name) {
                a.db = db_value(&data["inputVolumeDb"]);
            }
        }
        "InputCreated" | "InputRemoved" | "InputNameChanged" => {
            AUDIO_DIRTY.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        _ => {}
    }
}

/// OBS lists scenes bottom-first; show them top-first like OBS's Scenes panel.
fn scene_names(list: &Value) -> Vec<String> {
    let mut v: Vec<(i64, String)> = list
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| {
                    Some((
                        s["sceneIndex"].as_i64().unwrap_or(0),
                        s["sceneName"].as_str()?.to_string(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|(i, _)| -i);
    v.into_iter().map(|(_, n)| n).collect()
}

/// OBS sends -inf for a silent source; keep it a number.
fn db_value(v: &Value) -> f64 {
    v.as_f64()
        .filter(|d| d.is_finite())
        .unwrap_or(-100.0)
        .clamp(-100.0, 26.0)
}

/// Read OBS's audio mixer: every source that has audio (mute + volume work on it).
fn fetch_audio(ws: &mut Socket, id: &mut u64) -> Result<(), String> {
    let list = call(ws, id, "GetInputList", json!({}))?;
    let mut audio = Vec::new();
    for input in list["inputs"].as_array().into_iter().flatten().take(32) {
        let Some(name) = input["inputName"].as_str() else {
            continue;
        };
        // Sources without audio answer GetInputMute with an error: skip them.
        let Ok(m) = call(ws, id, "GetInputMute", json!({"inputName": name})) else {
            continue;
        };
        let vol = call(ws, id, "GetInputVolume", json!({"inputName": name})).unwrap_or(Value::Null);
        audio.push(ObsAudio {
            name: name.to_string(),
            muted: m["inputMuted"] == true,
            db: db_value(&vol["inputVolumeDb"]),
        });
    }
    status_cell().lock().unwrap().audio = audio;
    Ok(())
}

/// Ask OBS for everything the widget shows.
fn refresh(ws: &mut Socket, id: &mut u64) -> Result<(), String> {
    let stream = call(ws, id, "GetStreamStatus", json!({}))?;
    let record = call(ws, id, "GetRecordStatus", json!({}))?;
    let replay = call(ws, id, "GetReplayBufferStatus", json!({})).unwrap_or(Value::Null);
    let scenes = call(ws, id, "GetSceneList", json!({}))?;
    let mut s = status_cell().lock().unwrap();
    s.streaming = stream["outputActive"] == true;
    s.stream_secs = stream["outputDuration"].as_u64().unwrap_or(0) / 1000;
    s.recording = record["outputActive"] == true;
    s.record_paused = record["outputPaused"] == true;
    s.record_secs = record["outputDuration"].as_u64().unwrap_or(0) / 1000;
    s.replay_active = replay["outputActive"] == true;
    s.scene = scenes["currentProgramSceneName"]
        .as_str()
        .unwrap_or("")
        .to_string();
    s.scenes = scene_names(&scenes["scenes"]);
    Ok(())
}

fn settings(app: &AppHandle) -> ObsSettings {
    app.state::<Store>()
        .state
        .lock()
        .unwrap()
        .settings
        .obs
        .clone()
}

/// Start the background connection thread (once, at app start). Idle while OBS is off in Settings.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    let (tx, rx) = mpsc::channel::<Request>();
    *queue().lock().unwrap() = Some(tx);
    std::thread::spawn(move || worker(app, rx));
}

fn worker(app: AppHandle, rx: Receiver<Request>) {
    loop {
        let cfg = settings(&app);
        {
            let mut s = status_cell().lock().unwrap();
            s.enabled = cfg.enabled;
            if !cfg.enabled {
                *s = ObsStatus::default();
            }
        }
        if !cfg.enabled {
            // Answer queued requests so callers don't wait, then sleep.
            while let Ok(r) = rx.try_recv() {
                let _ = r
                    .reply
                    .send(Err("Turn on OBS in Settings › Connections".into()));
            }
            std::thread::sleep(Duration::from_secs(1));
            continue;
        }
        match connect(&cfg) {
            Ok(mut ws) => {
                let mut id = 0u64;
                {
                    let mut s = status_cell().lock().unwrap();
                    s.connected = true;
                    s.error = None;
                }
                let _ = refresh(&mut ws, &mut id);
                let _ = fetch_audio(&mut ws, &mut id);
                let mut last_refresh = Instant::now();
                let mut last_audio = Instant::now();
                let reason = loop {
                    if settings(&app) != cfg {
                        break None; // settings changed: reconnect with the new ones
                    }
                    while let Ok(r) = rx.try_recv() {
                        let res = call(&mut ws, &mut id, &r.kind, r.data);
                        let _ = r.reply.send(res);
                    }
                    match ws.read() {
                        Ok(Message::Text(t)) => {
                            if let Ok(v) = serde_json::from_str::<Value>(&t) {
                                if v["op"] == 5 {
                                    apply_event(&v["d"]);
                                }
                            }
                        }
                        Ok(Message::Close(_)) => break Some("OBS closed".to_string()),
                        Ok(_) => {}
                        Err(tungstenite::Error::Io(e))
                            if matches!(
                                e.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                            ) => {}
                        Err(e) => break Some(e.to_string()),
                    }
                    // Read the mixer again when OBS says sources changed, every 5 s while it's still
                    // empty (OBS was loading when we connected), and every 60 s just in case.
                    let empty = status_cell().lock().unwrap().audio.is_empty();
                    let every = if empty { 5 } else { 60 };
                    if AUDIO_DIRTY.swap(false, std::sync::atomic::Ordering::Relaxed)
                        || last_audio.elapsed() > Duration::from_secs(every)
                    {
                        let _ = fetch_audio(&mut ws, &mut id);
                        last_audio = Instant::now();
                    }
                    // Timers (live / recording time) while something is running.
                    let busy = {
                        let s = status_cell().lock().unwrap();
                        s.streaming || s.recording
                    };
                    if busy && last_refresh.elapsed() > Duration::from_secs(2) {
                        if let Err(e) = refresh(&mut ws, &mut id) {
                            break Some(e);
                        }
                        last_refresh = Instant::now();
                    }
                };
                let _ = ws.close(None);
                let mut s = status_cell().lock().unwrap();
                *s = ObsStatus {
                    enabled: true,
                    error: reason.map(|_| "OBS is not running".to_string()),
                    ..ObsStatus::default()
                };
            }
            Err(e) => {
                {
                    let mut s = status_cell().lock().unwrap();
                    s.connected = false;
                    s.error = Some(e);
                }
                // Wait before retrying, but keep answering requests.
                let until = Instant::now() + Duration::from_secs(4);
                while Instant::now() < until {
                    if let Ok(r) = rx.recv_timeout(Duration::from_millis(250)) {
                        let _ = r.reply.send(Err("OBS is not connected".into()));
                    }
                    if settings(&app) != cfg {
                        break;
                    }
                }
            }
        }
    }
}

/// Send one request to OBS through the background connection.
fn request(kind: &str, data: Value) -> Result<Value, String> {
    let tx = queue()
        .lock()
        .unwrap()
        .clone()
        .ok_or("OBS link not started")?;
    let (reply, rx) = mpsc::channel();
    tx.send(Request {
        kind: kind.into(),
        data,
        reply,
    })
    .map_err(|_| "OBS link stopped".to_string())?;
    rx.recv_timeout(Duration::from_secs(8))
        .map_err(|_| "OBS did not answer".to_string())?
}

/// Try a connection with these settings (Settings › Test connection). Doesn't touch the link.
pub fn test(port: u16, password: &str) -> Result<String, String> {
    let mut ws = connect(&ObsSettings {
        enabled: true,
        port,
        password: password.into(),
    })?;
    let mut id = 0;
    let v = call(&mut ws, &mut id, "GetVersion", json!({}))?;
    let _ = ws.close(None);
    Ok(format!(
        "Connected to OBS {}",
        v["obsVersion"].as_str().unwrap_or("")
    ))
}

/// OBS actions for the Shortcuts page (scenes only while connected).
pub fn actions() -> Vec<ActionInfo> {
    let s = status();
    if !s.enabled {
        return Vec::new();
    }
    let a = |id: String, label: String| ActionInfo {
        id,
        label,
        group: "OBS".into(),
    };
    let mut v = vec![
        a("obs.stream".into(), "Start / stop streaming".into()),
        a("obs.record".into(), "Start / stop recording".into()),
        a("obs.pause".into(), "Pause / resume recording".into()),
        a("obs.replay".into(), "Save OBS replay".into()),
        a("obs.replaytoggle".into(), "Start / stop replay buffer".into()),
    ];
    for input in &s.audio {
        v.push(a(
            format!("obs.mute:{}", input.name),
            format!("Mute / unmute OBS source: {}", input.name),
        ));
    }
    for scene in s.scenes {
        v.push(a(
            format!("obs.scene:{scene}"),
            format!("Switch to scene: {scene}"),
        ));
    }
    v
}

/// Run an OBS action ("obs.stream", "obs.scene" + name...).
pub fn run(name: &str, arg: Option<&str>) -> Result<String, String> {
    match name {
        "obs.stream" => request("ToggleStream", json!({})).map(|v| {
            if v["outputActive"] == true {
                "Live"
            } else {
                "Stream stopped"
            }
            .into()
        }),
        "obs.record" => request("ToggleRecord", json!({})).map(|v| {
            if v["outputActive"] == true {
                "Recording"
            } else {
                "Recording stopped"
            }
            .into()
        }),
        "obs.pause" => {
            if !status().recording {
                return Err("Not recording".into());
            }
            let was_paused = status().record_paused;
            request("ToggleRecordPause", json!({})).map(|_| {
                if was_paused {
                    "Recording resumed"
                } else {
                    "Recording paused"
                }
                .into()
            })
        }
        "obs.replay" => {
            if !status().replay_active {
                return Err("Start the Replay Buffer in OBS first".into());
            }
            request("SaveReplayBuffer", json!({})).map(|_| "OBS replay saved".into())
        }
        "obs.mute" => {
            let name = arg.ok_or("Which OBS audio source?")?;
            request("ToggleInputMute", json!({"inputName": name})).map(|v| {
                if v["inputMuted"] == true {
                    format!("{name} muted")
                } else {
                    format!("{name} unmuted")
                }
            })
        }
        "obs.replaytoggle" => request("ToggleReplayBuffer", json!({})).map(|v| {
            if v["outputActive"] == true {
                "Replay buffer on"
            } else {
                "Replay buffer off"
            }
            .into()
        }),
        "obs.scene" => {
            let scene = arg.ok_or("Which scene?")?;
            request("SetCurrentProgramScene", json!({"sceneName": scene}))
                .map(|_| format!("Scene: {scene}"))
        }
        _ => Err(format!("Unknown OBS action: {name}")),
    }
}

/// OBS mixer slider: set a source's volume in dB (-100 = silent, 0 = full).
pub fn set_volume(name: &str, db: f64) -> Result<(), String> {
    let db = if db.is_finite() {
        db.clamp(-100.0, 26.0)
    } else {
        -100.0
    };
    request(
        "SetInputVolume",
        json!({"inputName": name, "inputVolumeDb": db}),
    )
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_matches_obs_websocket_docs() {
        // Same steps as obs-websocket's protocol docs: secret = b64(sha256(pw+salt)),
        // auth = b64(sha256(secret+challenge)).
        let secret = B64.encode(Sha256::digest("supersecretpasswordsalt"));
        let expected = B64.encode(Sha256::digest(format!("{secret}challenge")));
        assert_eq!(
            auth_string("supersecretpassword", "salt", "challenge"),
            expected
        );
    }

    /// Read-only check against a running OBS: `cargo test --lib -- --ignored real_obs --nocapture`
    #[test]
    #[ignore]
    fn real_obs() {
        let port = std::env::var("OBS_PORT")
            .ok()
            .and_then(|p| p.parse().ok())
            .unwrap_or(4455);
        let pw = std::env::var("OBS_PASSWORD").unwrap_or_default();
        println!("{}", test(port, &pw).expect("connect"));
        let mut ws = connect(&ObsSettings {
            enabled: true,
            port,
            password: pw,
        })
        .unwrap();
        let mut id = 0;
        refresh(&mut ws, &mut id).expect("refresh");
        fetch_audio(&mut ws, &mut id).expect("audio");
        println!("{:?}", status());
    }

    /// OBS just started: is the source list empty at first? `cargo test --lib -- --ignored real_obs_startup`
    #[test]
    #[ignore]
    fn real_obs_startup() {
        let pw = std::env::var("OBS_PASSWORD").unwrap_or_default();
        let cfg = ObsSettings {
            enabled: true,
            port: 4455,
            password: pw,
        };
        let until = Instant::now() + Duration::from_secs(60);
        let mut ws = loop {
            if let Ok(ws) = connect(&cfg) {
                break ws;
            }
            assert!(Instant::now() < until, "OBS never accepted");
            std::thread::sleep(Duration::from_millis(100));
        };
        let mut id = 0;
        fetch_audio(&mut ws, &mut id).unwrap();
        println!(
            "right after connecting: {} audio sources",
            status().audio.len()
        );
        std::thread::sleep(Duration::from_secs(10));
        fetch_audio(&mut ws, &mut id).unwrap();
        println!("10 s later: {} audio sources", status().audio.len());
    }

    #[test]
    fn scenes_top_first() {
        let list = json!([
            {"sceneIndex": 0, "sceneName": "BRB"},
            {"sceneIndex": 2, "sceneName": "Starting"},
            {"sceneIndex": 1, "sceneName": "Gameplay"}
        ]);
        assert_eq!(scene_names(&list), vec!["Starting", "Gameplay", "BRB"]);
    }
}
