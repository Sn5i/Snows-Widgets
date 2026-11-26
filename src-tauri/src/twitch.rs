//! Official Twitch API (Helix) for the Twitch widget.
//!
//! Signing in uses Twitch's device-code flow: the app shows a short code, the user approves it
//! on twitch.tv in their browser, and we receive a token. No password ever passes through the
//! app and no client secret is needed. The token is stored encrypted for the current Windows
//! user (DPAPI) in `twitch-token.bin` in the app data folder.
//!
//! When no one is signed in, or no Client ID is configured, the widget keeps using the public
//! decapi.me service (see `http.rs` and `useTwitch.ts`).

use crate::http::agent;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Public Client ID of the "Snow's Widgets" app registered at dev.twitch.tv (Client type:
/// Public). Client IDs are not secret. Empty means "not set up yet": the widget uses decapi.me.
/// `SNOW_TWITCH_CLIENT_ID` at build time overrides it.
const CLIENT_ID: &str = "xa3t875unf46uls7xi8kussp04pok6";
/// Lets us also list followed live channels later; channel info itself needs no scope.
const SCOPES: &str = "user:read:follows";
const CACHE_FOR: Duration = Duration::from_secs(30);

pub fn client_id() -> &'static str {
    option_env!("SNOW_TWITCH_CLIENT_ID").unwrap_or(CLIENT_ID)
}

#[derive(Serialize, Deserialize, Clone)]
struct Token {
    access: String,
    refresh: String,
    /// Unix seconds when the access token stops working.
    expires_at: u64,
    login: String,
}

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// A Client ID is built in, so signing in is possible.
    pub available: bool,
    pub connected: bool,
    pub login: Option<String>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCode {
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
}

#[derive(Serialize, Clone, Default, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ChannelInfo {
    pub found: bool,
    pub live: bool,
    pub viewers: Option<u64>,
    /// RFC 3339 time the stream started.
    pub started_at: Option<String>,
    pub title: Option<String>,
    pub category: Option<String>,
    pub avatar: Option<String>,
    pub followers: Option<u64>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ---------- token storage (DPAPI) ----------

fn token_slot() -> &'static Mutex<Option<Token>> {
    static SLOT: OnceLock<Mutex<Option<Token>>> = OnceLock::new();
    SLOT.get_or_init(|| Mutex::new(None))
}

fn token_file() -> &'static Mutex<Option<PathBuf>> {
    static FILE: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
    FILE.get_or_init(|| Mutex::new(None))
}

/// Remember where the token lives and load it. Called once at startup.
pub fn init(data_dir: &Path) {
    let path = data_dir.join("twitch-token.bin");
    let token = std::fs::read(&path)
        .ok()
        .and_then(|bytes| dpapi::unprotect(&bytes))
        .and_then(|plain| serde_json::from_slice::<Token>(&plain).ok());
    *token_file().lock().unwrap() = Some(path);
    *token_slot().lock().unwrap() = token;
}

fn save(token: Option<Token>) {
    if let Some(path) = token_file().lock().unwrap().clone() {
        match &token {
            Some(t) => {
                if let Some(sealed) = serde_json::to_vec(t).ok().and_then(|j| dpapi::protect(&j)) {
                    let _ = std::fs::write(&path, sealed);
                }
            }
            None => {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    *token_slot().lock().unwrap() = token;
    cache().lock().unwrap().clear();
}

pub fn account() -> Account {
    let token = token_slot().lock().unwrap().clone();
    Account {
        available: !client_id().is_empty(),
        connected: token.is_some(),
        login: token.map(|t| t.login),
    }
}

// ---------- sign in ----------

fn post_form(url: &str, form: &[(&str, &str)]) -> Result<Value, String> {
    match agent().post(url).send_form(form) {
        Ok(r) => r.into_json::<Value>().map_err(|e| e.to_string()),
        Err(ureq::Error::Status(_, r)) => Err(r
            .into_json::<Value>()
            .map(|v| v["message"].as_str().unwrap_or("error").to_string())
            .unwrap_or_else(|e| e.to_string())),
        Err(e) => Err(e.to_string()),
    }
}

/// Device code, poll interval (s), when it was issued, lifetime (s).
type PendingCode = (String, u64, Instant, u64);

/// The device code being waited on, if a sign-in is in progress.
fn pending() -> &'static Mutex<Option<PendingCode>> {
    static P: OnceLock<Mutex<Option<PendingCode>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(None))
}

/// Step 1: ask Twitch for a code the user approves at twitch.tv/activate.
pub fn start_sign_in() -> Result<DeviceCode, String> {
    if client_id().is_empty() {
        return Err("Twitch sign-in is not set up in this build.".into());
    }
    let v = post_form(
        "https://id.twitch.tv/oauth2/device",
        &[("client_id", client_id()), ("scopes", SCOPES)],
    )?;
    let device_code = v["device_code"]
        .as_str()
        .ok_or("Twitch did not send a code")?
        .to_string();
    let interval = v["interval"].as_u64().unwrap_or(5);
    let expires_in = v["expires_in"].as_u64().unwrap_or(1800);
    *pending().lock().unwrap() = Some((device_code, interval, Instant::now(), expires_in));
    Ok(DeviceCode {
        user_code: v["user_code"].as_str().unwrap_or_default().to_string(),
        verification_uri: v["verification_uri"]
            .as_str()
            .unwrap_or("https://www.twitch.tv/activate")
            .to_string(),
        expires_in,
    })
}

/// Step 2: wait until the user approves (or the code expires). Blocks; run off the UI thread.
pub fn finish_sign_in() -> Result<Account, String> {
    loop {
        let Some((code, interval, started, expires_in)) = pending().lock().unwrap().clone() else {
            return Err("Sign-in was cancelled.".into());
        };
        if started.elapsed() > Duration::from_secs(expires_in) {
            *pending().lock().unwrap() = None;
            return Err("The code expired. Try again.".into());
        }
        std::thread::sleep(Duration::from_secs(interval));
        match post_form(
            "https://id.twitch.tv/oauth2/token",
            &[
                ("client_id", client_id()),
                ("scopes", SCOPES),
                ("device_code", &code),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ],
        ) {
            Ok(v) => {
                *pending().lock().unwrap() = None;
                let access = v["access_token"]
                    .as_str()
                    .ok_or("Twitch sent no token")?
                    .to_string();
                let login = validate(&access)?;
                save(Some(Token {
                    access,
                    refresh: v["refresh_token"].as_str().unwrap_or_default().to_string(),
                    expires_at: now() + v["expires_in"].as_u64().unwrap_or(3600),
                    login,
                }));
                return Ok(account());
            }
            Err(e) if e.contains("authorization_pending") || e.contains("slow_down") => continue,
            Err(e) => {
                *pending().lock().unwrap() = None;
                return Err(format!("Twitch sign-in failed: {e}"));
            }
        }
    }
}

pub fn cancel_sign_in() {
    *pending().lock().unwrap() = None;
}

/// Returns the login name the token belongs to.
fn validate(access: &str) -> Result<String, String> {
    let v: Value = agent()
        .get("https://id.twitch.tv/oauth2/validate")
        .set("Authorization", &format!("OAuth {access}"))
        .call()
        .map_err(|e| e.to_string())?
        .into_json()
        .map_err(|e| e.to_string())?;
    Ok(v["login"].as_str().unwrap_or_default().to_string())
}

pub fn sign_out() {
    if let Some(t) = token_slot().lock().unwrap().clone() {
        let _ = post_form(
            "https://id.twitch.tv/oauth2/revoke",
            &[("client_id", client_id()), ("token", &t.access)],
        );
    }
    save(None);
}

/// A working access token, refreshed when it is about to expire.
fn access_token() -> Option<String> {
    let token = token_slot().lock().unwrap().clone()?;
    if token.expires_at > now() + 60 {
        return Some(token.access);
    }
    match post_form(
        "https://id.twitch.tv/oauth2/token",
        &[
            ("client_id", client_id()),
            ("grant_type", "refresh_token"),
            ("refresh_token", &token.refresh),
        ],
    ) {
        Ok(v) => {
            let access = v["access_token"].as_str()?.to_string();
            save(Some(Token {
                access: access.clone(),
                refresh: v["refresh_token"]
                    .as_str()
                    .unwrap_or(&token.refresh)
                    .to_string(),
                expires_at: now() + v["expires_in"].as_u64().unwrap_or(3600),
                login: token.login,
            }));
            Some(access)
        }
        Err(e) if e.contains("Invalid refresh token") => {
            // Revoked or older than 30 days: sign out so the widget falls back cleanly.
            save(None);
            None
        }
        Err(_) => None,
    }
}

// ---------- Helix ----------

fn helix(path: &str, access: &str) -> Result<Value, String> {
    match agent()
        .get(&format!("https://api.twitch.tv/helix/{path}"))
        .set("Client-Id", client_id())
        .set("Authorization", &format!("Bearer {access}"))
        .call()
    {
        Ok(r) => r.into_json().map_err(|e| e.to_string()),
        Err(ureq::Error::Status(401, _)) => {
            // Token was revoked on twitch.tv.
            save(None);
            Err("not-connected".into())
        }
        Err(e) => Err(e.to_string()),
    }
}

fn cache() -> &'static Mutex<HashMap<String, (Instant, ChannelInfo)>> {
    static C: OnceLock<Mutex<HashMap<String, (Instant, ChannelInfo)>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(HashMap::new()))
}

fn valid_login(login: &str) -> bool {
    (1..=25).contains(&login.len())
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Live status, title, category, avatar and (optionally) follower count of one channel.
/// Errors with "not-connected" when nobody is signed in, so the caller can fall back.
pub fn channel(login: &str, followers: bool) -> Result<ChannelInfo, String> {
    let login = login.trim().to_ascii_lowercase();
    if !valid_login(&login) {
        return Err("invalid channel".into());
    }
    let key = format!("{login}|{followers}");
    if let Some((at, info)) = cache().lock().unwrap().get(&key) {
        if at.elapsed() < CACHE_FOR {
            return Ok(info.clone());
        }
    }
    let access = access_token().ok_or("not-connected")?;
    let users = helix(&format!("users?login={login}"), &access)?;
    let Some(user) = users["data"].get(0) else {
        return Ok(ChannelInfo::default());
    };
    let mut info = ChannelInfo {
        found: true,
        avatar: user["profile_image_url"].as_str().map(str::to_string),
        ..Default::default()
    };
    let streams = helix(&format!("streams?user_login={login}"), &access)?;
    if let Some(stream) = streams["data"].get(0) {
        info.live = stream["type"].as_str() == Some("live");
        info.viewers = stream["viewer_count"].as_u64();
        info.started_at = stream["started_at"].as_str().map(str::to_string);
        info.title = stream["title"].as_str().map(str::to_string);
        info.category = stream["game_name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string);
    }
    if followers {
        if let Some(id) = user["id"].as_str() {
            info.followers = helix(
                &format!("channels/followers?broadcaster_id={id}&first=1"),
                &access,
            )
            .ok()
            .and_then(|v| v["total"].as_u64());
        }
    }
    cache()
        .lock()
        .unwrap()
        .insert(key, (Instant::now(), info.clone()));
    Ok(info)
}

// ---------- DPAPI ----------

#[cfg(windows)]
mod dpapi {
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB},
    };

    fn run(input: &[u8], seal: bool) -> Option<Vec<u8>> {
        let blob_in = CRYPT_INTEGER_BLOB {
            cbData: input.len() as u32,
            pbData: input.as_ptr() as *mut u8,
        };
        let mut blob_out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        let ok = unsafe {
            if seal {
                CryptProtectData(
                    &blob_in,
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                    &mut blob_out,
                )
            } else {
                CryptUnprotectData(
                    &blob_in,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                    &mut blob_out,
                )
            }
        };
        if ok == 0 || blob_out.pbData.is_null() {
            return None;
        }
        let out = unsafe {
            std::slice::from_raw_parts(blob_out.pbData, blob_out.cbData as usize).to_vec()
        };
        unsafe { LocalFree(blob_out.pbData.cast()) };
        Some(out)
    }

    pub fn protect(plain: &[u8]) -> Option<Vec<u8>> {
        run(plain, true)
    }
    pub fn unprotect(sealed: &[u8]) -> Option<Vec<u8>> {
        run(sealed, false)
    }
}

#[cfg(not(windows))]
mod dpapi {
    pub fn protect(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
    pub fn unprotect(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn dpapi_round_trip() {
        let sealed = super::dpapi::protect(b"token").unwrap();
        assert_ne!(sealed, b"token");
        assert_eq!(super::dpapi::unprotect(&sealed).unwrap(), b"token");
    }

    /// Needs the internet: `cargo test --lib -- --ignored twitch_gives_a_code`
    #[test]
    #[ignore]
    fn twitch_gives_a_code() {
        let code = super::start_sign_in().unwrap();
        assert!(!code.user_code.is_empty());
        println!("code {} at {}", code.user_code, code.verification_uri);
        super::cancel_sign_in();
    }

    #[test]
    fn channel_without_sign_in_asks_for_fallback() {
        assert_eq!(super::channel("snow", false).unwrap_err(), "not-connected");
        assert!(super::channel("bad name!", false).is_err());
    }
}
