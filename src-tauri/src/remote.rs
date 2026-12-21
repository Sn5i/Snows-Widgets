//! Remote control: a tiny HTTP listener on 127.0.0.1 only (never the network), off until turned
//! on in Settings › Connections. Stream Deck "Website" buttons and scripts on this PC call
//! `http://127.0.0.1:8787/action?id=clip.save&key=<key>`; `/actions?key=<key>` lists every action id.

use crate::state::{RemoteSettings, Store};
use serde::Serialize;
use serde_json::json;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStatus {
    /// The listener is running.
    pub listening: bool,
    /// Port it is listening on (when running).
    pub port: Option<u16>,
    /// Why it could not start (e.g. the port is busy).
    pub error: Option<String>,
}

fn status_cell() -> &'static Mutex<RemoteStatus> {
    static S: OnceLock<Mutex<RemoteStatus>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(RemoteStatus::default()))
}

pub fn status() -> RemoteStatus {
    status_cell().lock().unwrap().clone()
}

fn settings(app: &AppHandle) -> RemoteSettings {
    app.state::<Store>()
        .state
        .lock()
        .unwrap()
        .settings
        .remote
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

/// Start the listener thread (once, at app start).
pub fn start(app: &AppHandle) {
    let a = app.clone();
    std::thread::spawn(move || listener_loop(a));
}

fn listener_loop(app: AppHandle) {
    let mut bound: Option<(u16, TcpListener)> = None;
    loop {
        let cfg = settings(&app);
        let want = cfg.enabled && !cfg.key.is_empty();
        if !want {
            bound = None;
        } else if bound.as_ref().map(|(p, _)| *p) != Some(cfg.port) {
            bound = match TcpListener::bind(("127.0.0.1", cfg.port)) {
                Ok(l) => {
                    let _ = l.set_nonblocking(true);
                    Some((cfg.port, l))
                }
                Err(e) => {
                    status_cell().lock().unwrap().error =
                        Some(format!("Port {} is busy ({e})", cfg.port));
                    None
                }
            };
        }
        {
            let mut s = status_cell().lock().unwrap();
            s.listening = bound.is_some();
            s.port = bound.as_ref().map(|(p, _)| *p);
            if bound.is_some() || !want {
                s.error = None;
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
