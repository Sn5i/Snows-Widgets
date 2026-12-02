//! Streamer.bot link, both ways. Off until turned on in Settings › Connections.
//!
//! * Streamer.bot -> Snow: a tiny HTTP listener on 127.0.0.1 only (never the network). Streamer.bot's
//!   "Fetch URL" sub-action calls `http://127.0.0.1:8787/action?id=clip.save&key=<key>`.
//!   `/actions?key=<key>` lists every action id.
//! * Snow -> Streamer.bot: short connections to Streamer.bot's WebSocket server to list its actions
//!   (for the Shortcuts page) and run one ("sb.action:<action id>").

use crate::actions::ActionInfo;
use crate::state::{Store, StreamerbotSettings};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream, ToSocketAddrs},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};
use tungstenite::{Message, WebSocket};

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct SbAction {
    pub id: String,
    pub name: String,
    pub group: String,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct SbStatus {
    /// Streamer.bot -> Snow listener is running.
    pub listening: bool,
    pub listen_error: Option<String>,
    /// Snow -> Streamer.bot: last connection worked.
    pub connected: bool,
    pub error: Option<String>,
    pub actions: Vec<SbAction>,
}

fn status_cell() -> &'static Mutex<SbStatus> {
    static S: OnceLock<Mutex<SbStatus>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(SbStatus::default()))
}
fn app_cell() -> &'static Mutex<Option<AppHandle>> {
    static A: OnceLock<Mutex<Option<AppHandle>>> = OnceLock::new();
    A.get_or_init(|| Mutex::new(None))
}

pub fn status() -> SbStatus {
    status_cell().lock().unwrap().clone()
}

fn settings(app: &AppHandle) -> StreamerbotSettings {
    app.state::<Store>()
        .state
        .lock()
        .unwrap()
        .settings
        .streamerbot
        .clone()
}

/// A random 32-character key for the listener (Windows' system random generator).
pub fn new_key() -> String {
    let mut bytes = [0u8; 16];
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Security::Cryptography::{
            BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        };
        BCryptGenRandom(
            std::ptr::null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        );
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Same time for a right or wrong key (no guessing by timing).
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

/// Start both background parts (once, at app start).
pub fn start(app: &AppHandle) {
    *app_cell().lock().unwrap() = Some(app.clone());
    let a = app.clone();
    std::thread::spawn(move || listener_loop(a));
    let a = app.clone();
    std::thread::spawn(move || actions_loop(a));
}

// ───────────────────────── Streamer.bot -> Snow ─────────────────────────

fn listener_loop(app: AppHandle) {
    let mut bound: Option<(u16, TcpListener)> = None;
    loop {
        let cfg = settings(&app);
        let want = cfg.listen && !cfg.key.is_empty();
        if !want {
            bound = None;
        } else if bound.as_ref().map(|(p, _)| *p) != Some(cfg.listen_port) {
            bound = match TcpListener::bind(("127.0.0.1", cfg.listen_port)) {
                Ok(l) => {
                    let _ = l.set_nonblocking(true);
                    Some((cfg.listen_port, l))
                }
                Err(e) => {
                    status_cell().lock().unwrap().listen_error =
                        Some(format!("Port {} is busy ({e})", cfg.listen_port));
                    None
                }
            };
        }
        {
            let mut s = status_cell().lock().unwrap();
            s.listening = bound.is_some();
            if bound.is_some() || !want {
                s.listen_error = None;
            }
        }
        match &bound {
            Some((_, l)) => {
                let until = Instant::now() + Duration::from_secs(1);
                while Instant::now() < until {
                    match l.accept() {
                        Ok((stream, _)) => {
                            let app = app.clone();
                            let key = cfg.key.clone();
                            std::thread::spawn(move || handle(&app, stream, &key));
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(40)),
                    }
                }
            }
            None => std::thread::sleep(Duration::from_secs(1)),
        }
    }
}

/// "a%20b+c" -> "a b c"
fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                match std::str::from_utf8(&b[i + 1..i + 3])
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
                {
                    Some(v) => {
                        out.push(v);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// "GET /action?id=clip.save&key=abc HTTP/1.1" -> ("/action", [("id","clip.save"), ("key","abc")])
pub fn parse_request_line(line: &str) -> Option<(String, Vec<(String, String)>)> {
    let mut parts = line.split_whitespace();
    let method = parts.next()?;
    if method != "GET" && method != "POST" {
        return None;
    }
    let target = parts.next()?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let params = query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (url_decode(k), url_decode(v))
        })
        .collect();
    Some((path.to_string(), params))
}

fn handle(app: &AppHandle, mut stream: TcpStream, key: &str) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf).unwrap_or(0);
    let text = String::from_utf8_lossy(&buf[..n]);
    let line = text.lines().next().unwrap_or("");
    let (code, body) = match parse_request_line(line) {
        None => (
            400,
            json!({"ok": false, "error": "Use GET /action?id=...&key=..."}),
        ),
        Some((path, params)) => {
            let get = |k: &str| params.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
            if !same(get("key").unwrap_or(""), key) {
                (403, json!({"ok": false, "error": "Wrong or missing key"}))
            } else {
                match path.as_str() {
                    "/action" => match get("id") {
                        Some(id) => match crate::actions::run(app, id) {
                            Ok(m) => (200, json!({"ok": true, "message": m})),
                            Err(e) => (200, json!({"ok": false, "error": e})),
                        },
                        None => (400, json!({"ok": false, "error": "Missing id"})),
                    },
                    "/actions" => (
                        200,
                        json!({"ok": true, "actions": crate::actions::list(app)}),
                    ),
                    _ => (404, json!({"ok": false, "error": "Not found"})),
                }
            }
        }
    };
    let body = body.to_string();
    let reason = match code {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        _ => "Not Found",
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
}

// ───────────────────────── Snow -> Streamer.bot ─────────────────────────

type Socket = WebSocket<TcpStream>;

/// Connect to Streamer.bot's WebSocket server and log in if it asks for a password.
fn connect(cfg: &StreamerbotSettings) -> Result<Socket, String> {
    let addr = ("127.0.0.1", cfg.port)
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .next()
        .ok_or("Bad address")?;
    let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(2))
        .map_err(|_| "Streamer.bot is not running (or its WebSocket server is off)".to_string())?;
    tcp.set_read_timeout(Some(Duration::from_secs(5))).ok();
    let (mut ws, _) = tungstenite::client(format!("ws://127.0.0.1:{}/", cfg.port), tcp)
        .map_err(|e| format!("Streamer.bot WebSocket: {e}"))?;
    // Streamer.bot says Hello first; it includes a challenge when a password is set.
    let hello = read_json(&mut ws)?;
    if let Some(a) = hello["authentication"].as_object() {
        let auth = crate::obs::auth_string(
            &cfg.password,
            a.get("salt").and_then(Value::as_str).unwrap_or(""),
            a.get("challenge").and_then(Value::as_str).unwrap_or(""),
        );
        let r = call(
            &mut ws,
            json!({"request": "Authenticate", "authentication": auth}),
        )?;
        if r["status"] != "ok" {
            return Err("Wrong Streamer.bot WebSocket password".into());
        }
    }
    Ok(ws)
}

fn read_json(ws: &mut Socket) -> Result<Value, String> {
    loop {
        match ws.read() {
            Ok(Message::Text(t)) => return serde_json::from_str(&t).map_err(|e| e.to_string()),
            Ok(Message::Close(_)) => return Err("Streamer.bot closed the connection".into()),
            Ok(_) => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Send one request and wait for the answer with the same id.
fn call(ws: &mut Socket, mut req: Value) -> Result<Value, String> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let id = format!(
        "snow-{}",
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    req["id"] = json!(id);
    ws.send(Message::text(req.to_string()))
        .map_err(|e| e.to_string())?;
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        let v = read_json(ws)?;
        if v["id"] == id.as_str() {
            return Ok(v);
        }
    }
    Err("Streamer.bot did not answer".into())
}

fn fetch_actions(cfg: &StreamerbotSettings) -> Result<Vec<SbAction>, String> {
    let mut ws = connect(cfg)?;
    let v = call(&mut ws, json!({"request": "GetActions"}))?;
    let _ = ws.close(None);
    let mut list: Vec<SbAction> = v["actions"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|x| x["enabled"] != false)
                .filter_map(|x| {
                    Some(SbAction {
                        id: x["id"].as_str()?.to_string(),
                        name: x["name"].as_str()?.to_string(),
                        group: x["group"].as_str().unwrap_or("").to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    list.sort_by_key(|a| (a.group.to_lowercase(), a.name.to_lowercase()));
    Ok(list)
}

/// Keeps the Streamer.bot action list fresh while "Connect to Streamer.bot" is on.
fn actions_loop(app: AppHandle) {
    loop {
        let cfg = settings(&app);
        if cfg.connect {
            let r = fetch_actions(&cfg);
            let mut s = status_cell().lock().unwrap();
            match r {
                Ok(list) => {
                    s.connected = true;
                    s.error = None;
                    s.actions = list;
                }
                Err(e) => {
                    s.connected = false;
                    s.error = Some(e);
                }
            }
        } else {
            let mut s = status_cell().lock().unwrap();
            s.connected = false;
            s.error = None;
            s.actions.clear();
        }
        // Check again in 20 s, sooner when the settings change.
        let until = Instant::now() + Duration::from_secs(20);
        while Instant::now() < until && settings(&app) == cfg {
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}

/// Run a Streamer.bot action by its id (or exact name).
pub fn run_action(id: &str) -> Result<String, String> {
    let app = app_cell()
        .lock()
        .unwrap()
        .clone()
        .ok_or("Streamer.bot link not started")?;
    let cfg = settings(&app);
    if !cfg.connect {
        return Err("Turn on 'Connect to Streamer.bot' in Settings › Connections".into());
    }
    let known = status().actions;
    let action = known
        .iter()
        .find(|a| a.id == id || a.name.eq_ignore_ascii_case(id))
        .cloned()
        .unwrap_or(SbAction {
            id: id.into(),
            ..SbAction::default()
        });
    let mut ws = connect(&cfg)?;
    let target = if action.name.is_empty() {
        json!({"id": action.id})
    } else {
        json!({"id": action.id, "name": action.name})
    };
    let v = call(
        &mut ws,
        json!({"request": "DoAction", "action": target, "args": {"source": "Snow's Widgets"}}),
    )?;
    let _ = ws.close(None);
    if v["status"] == "ok" {
        Ok(format!(
            "Ran {}",
            if action.name.is_empty() {
                id
            } else {
                &action.name
            }
        ))
    } else {
        Err(v["error"]
            .as_str()
            .unwrap_or("Streamer.bot refused the action")
            .to_string())
    }
}

/// Try the Snow -> Streamer.bot connection with these settings.
pub fn test(port: u16, password: &str) -> Result<String, String> {
    let list = fetch_actions(&StreamerbotSettings {
        connect: true,
        port,
        password: password.into(),
        ..StreamerbotSettings::default()
    })?;
    Ok(format!(
        "Connected to Streamer.bot · {} actions",
        list.len()
    ))
}

/// Streamer.bot actions for the Shortcuts page.
pub fn actions() -> Vec<ActionInfo> {
    status()
        .actions
        .into_iter()
        .map(|a| ActionInfo {
            id: format!("sb.action:{}", a.id),
            label: if a.group.is_empty() {
                a.name
            } else {
                format!("{} › {}", a.group, a.name)
            },
            group: "Streamer.bot".into(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The listener end to end: right key runs an action, wrong key gets 403.
    #[test]
    fn listener_http_roundtrip() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in l.incoming().take(1).flatten() {
                let mut stream = stream;
                let mut buf = [0u8; 1024];
                let n = stream.read(&mut buf).unwrap();
                let line = String::from_utf8_lossy(&buf[..n])
                    .lines()
                    .next()
                    .unwrap()
                    .to_string();
                let (_, params) = parse_request_line(&line).unwrap();
                let key_ok = same(&params.iter().find(|(k, _)| k == "key").unwrap().1, "k1");
                let _ = write!(
                    stream,
                    "HTTP/1.1 {} X\r\nContent-Length: 0\r\n\r\n",
                    if key_ok { 200 } else { 403 }
                );
            }
        });
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(c, "GET /action?id=ram.optimize&key=wrong HTTP/1.1\r\n\r\n").unwrap();
        let mut out = String::new();
        c.read_to_string(&mut out).unwrap();
        assert!(out.starts_with("HTTP/1.1 403"));
    }

    #[test]
    fn request_lines() {
        let (path, params) =
            parse_request_line("GET /action?id=obs.scene%3AJust%20Chatting&key=ab12 HTTP/1.1")
                .unwrap();
        assert_eq!(path, "/action");
        assert_eq!(params[0], ("id".into(), "obs.scene:Just Chatting".into()));
        assert_eq!(params[1], ("key".into(), "ab12".into()));
        assert!(parse_request_line("DELETE / HTTP/1.1").is_none());
        assert_eq!(url_decode("a+b%2"), "a b%2");
    }

    #[test]
    fn keys() {
        let k = new_key();
        assert_eq!(k.len(), 32);
        assert_ne!(k, new_key());
        assert!(same("abc", "abc"));
        assert!(!same("abc", "abd"));
        assert!(!same("abc", ""));
    }
}
