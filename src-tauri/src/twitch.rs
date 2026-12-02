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
/// Followed live channels (chat picker) and Snow's Chat (read + type). Channel info needs no scope.
/// v0.8 chat commands (/slow, /announce, /mod, /vip, /shoutout, /raid) and your own emotes
/// (subscriptions) need the rest. Older sign-ins keep working; missing ones show "sign in again".
const SCOPES: &str = "user:read:follows chat:read chat:edit moderator:manage:banned_users moderator:manage:chat_messages moderator:read:chatters moderator:manage:chat_settings moderator:manage:announcements moderator:manage:shoutouts channel:manage:moderators channel:manage:vips channel:manage:raids user:read:emotes";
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

/// Only one refresh at a time. Twitch accepts each refresh token once: two parts of the app
/// refreshing together (widget + chat after a restart) made the second fail and sign you out.
fn refresh_lock() -> &'static Mutex<()> {
    static M: OnceLock<Mutex<()>> = OnceLock::new();
    M.get_or_init(|| Mutex::new(()))
}

/// The access token stopped working early (Twitch said 401): refresh it on the next call
/// instead of signing out.
fn expire_now() {
    let mut slot = token_slot().lock().unwrap();
    if let Some(t) = slot.as_mut() {
        t.expires_at = 0;
    }
}

/// A working access token, refreshed when it is about to expire.
fn access_token() -> Option<String> {
    let token = token_slot().lock().unwrap().clone()?;
    if token.expires_at > now() + 60 {
        return Some(token.access);
    }
    let _one_at_a_time = refresh_lock().lock().unwrap();
    // Someone else may have refreshed it while we waited.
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
    let get = |access: &str| {
        agent()
            .get(&format!("https://api.twitch.tv/helix/{path}"))
            .set("Client-Id", client_id())
            .set("Authorization", &format!("Bearer {access}"))
            .call()
            .map_err(Box::new) // ureq's error is large; keep the Result small
    };
    let unauthorized = |e: &ureq::Error| matches!(e, ureq::Error::Status(401, _));
    let res = match get(access) {
        // Expired early: refresh once and try again. Only a refused refresh signs you out.
        Err(e) if unauthorized(&e) => {
            expire_now();
            match access_token() {
                Some(fresh) if fresh != access => get(&fresh),
                _ => return Err("not-connected".into()),
            }
        }
        other => other,
    };
    match res {
        Ok(r) => r.into_json().map_err(|e| e.to_string()),
        Err(e) if unauthorized(&e) => Err("not-connected".into()),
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

// ---------- Snow's Chat ----------

/// Login + token for Twitch chat. `can_type` is false for sign-ins from before v0.8 (no chat
/// permission yet): the user signs in again once to type.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ChatAuth {
    pub login: String,
    pub token: String,
    pub can_type: bool,
    /// The sign-in has the moderation permissions (mod tools show only where you are a mod).
    pub can_mod: bool,
    /// The sign-in has the v0.8 permissions (chat commands, your own emotes).
    pub full: bool,
}

fn validate_full(access: &str) -> Result<Value, String> {
    agent()
        .get("https://id.twitch.tv/oauth2/validate")
        .set("Authorization", &format!("OAuth {access}"))
        .call()
        .map_err(|e| e.to_string())?
        .into_json()
        .map_err(|e| e.to_string())
}

pub fn chat_auth() -> Result<ChatAuth, String> {
    let access = access_token().ok_or("not-connected")?;
    let v = validate_full(&access)?;
    let scopes: Vec<&str> = v["scopes"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    Ok(ChatAuth {
        login: v["login"].as_str().unwrap_or_default().to_string(),
        token: access,
        can_type: scopes.contains(&"chat:edit"),
        can_mod: scopes.contains(&"moderator:manage:banned_users"),
        full: SCOPES.split(' ').all(|s| scopes.contains(&s)),
    })
}

/// Badge images: "set/version" -> 1x image URL (global badges + this channel's sub/bit badges).
pub fn chat_badges(room_id: &str) -> Result<HashMap<String, String>, String> {
    if !room_id.chars().all(|c| c.is_ascii_digit()) || room_id.is_empty() {
        return Err("bad channel id".into());
    }
    let access = access_token().ok_or("not-connected")?;
    let mut out = HashMap::new();
    for path in [
        "chat/badges/global".to_string(),
        format!("chat/badges?broadcaster_id={room_id}"),
    ] {
        let v = helix(&path, &access)?;
        for set in v["data"].as_array().into_iter().flatten() {
            let id = set["set_id"].as_str().unwrap_or("");
            for ver in set["versions"].as_array().into_iter().flatten() {
                if let (Some(vid), Some(url)) = (ver["id"].as_str(), ver["image_url_1x"].as_str()) {
                    out.insert(format!("{id}/{vid}"), url.to_string());
                }
            }
        }
    }
    Ok(out)
}

/// Logins of followed channels that are live now (for the chat channel picker).
pub fn followed_live() -> Result<Vec<String>, String> {
    let access = access_token().ok_or("not-connected")?;
    let v = validate_full(&access)?;
    let user_id = v["user_id"].as_str().ok_or("no user id")?;
    let r = helix(
        &format!("streams/followed?user_id={user_id}&first=50"),
        &access,
    )?;
    Ok(r["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["user_login"].as_str().map(String::from))
        .collect())
}

/// A Helix call that changes something (POST / DELETE), as the signed-in user.
fn helix_send(
    method: &str,
    path: &str,
    access: &str,
    body: Option<Value>,
) -> Result<Value, String> {
    let url = format!("https://api.twitch.tv/helix/{path}");
    let req = agent()
        .request(method, &url)
        .set("Client-Id", client_id())
        .set("Authorization", &format!("Bearer {access}"));
    let res = match body {
        Some(b) => req.send_json(b),
        None => req.call(),
    };
    match res {
        Ok(r) => Ok(r.into_json::<Value>().unwrap_or(Value::Null)),
        Err(ureq::Error::Status(code, r)) => {
            if code == 401 {
                expire_now();
            }
            let msg = r
                .into_json::<Value>()
                .ok()
                .and_then(|v| v["message"].as_str().map(String::from))
                .unwrap_or_else(|| format!("Twitch said {code}"));
            Err(match code {
                401 => "Sign in to Twitch again (Settings › Twitch)".into(),
                403 => format!("Not allowed: {msg}"),
                _ => msg,
            })
        }
        Err(e) => Err(e.to_string()),
    }
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.len() <= 20 && s.chars().all(|c| c.is_ascii_digit())
}

/// The signed-in user's id + token (moderation calls act as this user).
fn me() -> Result<(String, String), String> {
    let access = access_token().ok_or("not-connected")?;
    let v = validate_full(&access)?;
    let id = v["user_id"].as_str().ok_or("no user id")?.to_string();
    Ok((id, access))
}

/// Mod tools in Snow's Chat: "delete" (a message), "timeout" (seconds), "ban", "unban".
/// Twitch checks that you are a mod of `room_id`.
pub fn mod_action(
    action: &str,
    room_id: &str,
    user_id: Option<&str>,
    message_id: Option<&str>,
    seconds: Option<u32>,
) -> Result<(), String> {
    if !digits(room_id) {
        return Err("bad channel id".into());
    }
    let (mod_id, access) = me()?;
    let base = format!("broadcaster_id={room_id}&moderator_id={mod_id}");
    let user = || {
        user_id
            .filter(|u| digits(u))
            .ok_or_else(|| "bad user id".to_string())
    };
    match action {
        "delete" => {
            let msg = message_id
                .filter(|m| {
                    m.len() <= 64 && m.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                })
                .ok_or("bad message id")?;
            helix_send(
                "DELETE",
                &format!("moderation/chat?{base}&message_id={msg}"),
                &access,
                None,
            )?;
        }
        "timeout" | "ban" => {
            let mut data = serde_json::json!({"user_id": user()?});
            if action == "timeout" {
                data["duration"] = serde_json::json!(seconds.unwrap_or(600).clamp(1, 1_209_600));
            }
            helix_send(
                "POST",
                &format!("moderation/bans?{base}"),
                &access,
                Some(serde_json::json!({"data": data})),
            )?;
        }
        "unban" => {
            helix_send(
                "DELETE",
                &format!("moderation/bans?{base}&user_id={}", user()?),
                &access,
                None,
            )?;
        }
        _ => return Err("unknown mod action".into()),
    }
    Ok(())
}

/// Viewer count + (for the streamer and mods) the list of people in chat.
#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Viewers {
    pub live: bool,
    pub viewers: Option<u64>,
    /// None when you're not allowed to see the chatter list (not a mod / not signed in)
    pub chatters: Option<Vec<String>>,
    pub chatter_total: Option<u64>,
}

pub fn viewers(login: &str, room_id: &str) -> Result<Viewers, String> {
    if !valid_login(login) {
        return Err("bad channel".into());
    }
    let mut out = Viewers::default();
    match access_token() {
        Some(access) => {
            let v = helix(&format!("streams?user_login={login}"), &access)?;
            if let Some(s) = v["data"].as_array().and_then(|a| a.first()) {
                out.live = true;
                out.viewers = s["viewer_count"].as_u64();
            }
            if digits(room_id) {
                if let Ok((mod_id, _)) = me() {
                    if let Ok(c) = helix(
                        &format!("chat/chatters?broadcaster_id={room_id}&moderator_id={mod_id}&first=1000"),
                        &access,
                    ) {
                        out.chatter_total = c["total"].as_u64();
                        out.chatters = Some(
                            c["data"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|u| u["user_login"].as_str().map(String::from))
                                .collect(),
                        );
                    }
                }
            }
        }
        None => {
            // Signed out: the public viewer count only.
            let text =
                crate::http::http_get(&format!("https://decapi.me/twitch/viewercount/{login}"))?;
            out.viewers = text.trim().parse().ok();
            out.live = out.viewers.is_some();
        }
    }
    Ok(out)
}

// ---------- chat commands ----------

/// "10", "90s", "10m", "2h", "1d", "1w" -> seconds.
fn duration_secs(s: &str) -> Option<u64> {
    let s = s.trim().to_ascii_lowercase();
    let (num, unit) = match s.char_indices().find(|(_, c)| !c.is_ascii_digit()) {
        Some((i, _)) => s.split_at(i),
        None => (s.as_str(), "s"),
    };
    let n: u64 = num.parse().ok()?;
    let mult = match unit {
        "s" | "sec" | "secs" => 1,
        "m" | "min" | "mins" => 60,
        "h" | "hr" | "hour" | "hours" => 3600,
        "d" | "day" | "days" => 86_400,
        "w" | "week" | "weeks" => 604_800,
        _ => return None,
    };
    n.checked_mul(mult)
}

/// User id of a login ("@name" works too).
fn user_id_of(name: &str, access: &str) -> Result<(String, String), String> {
    let login = name.trim_start_matches('@').to_ascii_lowercase();
    if !valid_login(&login) {
        return Err(format!("\"{name}\" is not a Twitch name"));
    }
    let v = helix(&format!("users?login={login}"), access)?;
    let u = v["data"]
        .as_array()
        .and_then(|a| a.first())
        .ok_or_else(|| format!("No Twitch user called {login}"))?;
    Ok((
        u["id"].as_str().unwrap_or_default().to_string(),
        u["display_name"].as_str().unwrap_or(&login).to_string(),
    ))
}

/// Snow's Chat slash commands. Twitch no longer runs them from chat text, so they go through
/// its API as the signed-in user (Twitch checks you're a mod / the streamer). Returns the line
/// shown in chat. /me and /help are handled in the chat window.
pub fn chat_command(room_id: &str, text: &str) -> Result<String, String> {
    if !digits(room_id) {
        return Err("Wait until the chat has joined".into());
    }
    let mut words = text.trim().trim_start_matches('/').split_whitespace();
    let cmd = words.next().unwrap_or_default().to_ascii_lowercase();
    let args: Vec<&str> = words.collect();
    let rest = |from: usize| args.get(from..).map(|a| a.join(" ")).unwrap_or_default();
    let (me_id, access) = me()?;
    let base = format!("broadcaster_id={room_id}&moderator_id={me_id}");
    let target = || -> Result<(String, String), String> {
        let name = args.first().ok_or(format!("Usage: /{cmd} <name>"))?;
        user_id_of(name, &access)
    };
    let settings = |body: Value, done: &str| -> Result<String, String> {
        helix_send(
            "PATCH",
            &format!("chat/settings?{base}"),
            &access,
            Some(body),
        )?;
        Ok(done.to_string())
    };
    match cmd.as_str() {
        "ban" => {
            let (id, name) = target()?;
            let mut data = serde_json::json!({ "user_id": id });
            if !rest(1).is_empty() {
                data["reason"] = Value::String(rest(1));
            }
            helix_send(
                "POST",
                &format!("moderation/bans?{base}"),
                &access,
                Some(serde_json::json!({ "data": data })),
            )?;
            Ok(format!("{name} was banned"))
        }
        "timeout" => {
            let (id, name) = target()?;
            let secs = match args.get(1) {
                Some(d) => {
                    duration_secs(d).ok_or(format!("\"{d}\" is not a time (try 600, 10m, 1h)"))?
                }
                None => 600,
            }
            .clamp(1, 1_209_600);
            let mut data = serde_json::json!({ "user_id": id, "duration": secs });
            if !rest(2).is_empty() {
                data["reason"] = Value::String(rest(2));
            }
            helix_send(
                "POST",
                &format!("moderation/bans?{base}"),
                &access,
                Some(serde_json::json!({ "data": data })),
            )?;
            Ok(format!("{name} was timed out for {secs} s"))
        }
        "unban" | "untimeout" => {
            let (id, name) = target()?;
            helix_send(
                "DELETE",
                &format!("moderation/bans?{base}&user_id={id}"),
                &access,
                None,
            )?;
            Ok(format!("{name} can chat again"))
        }
        "clear" => {
            helix_send("DELETE", &format!("moderation/chat?{base}"), &access, None)?;
            Ok("Chat was cleared".into())
        }
        "delete" => {
            let id = args
                .first()
                .filter(|m| {
                    m.len() <= 64 && m.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                })
                .ok_or("Usage: /delete <message id> (or hover a message and click Del)")?;
            helix_send(
                "DELETE",
                &format!("moderation/chat?{base}&message_id={id}"),
                &access,
                None,
            )?;
            Ok("Message deleted".into())
        }
        "slow" => {
            let secs = args
                .first()
                .and_then(|d| duration_secs(d))
                .unwrap_or(30)
                .clamp(3, 120);
            settings(
                serde_json::json!({ "slow_mode": true, "slow_mode_wait_time": secs }),
                &format!("Slow mode on ({secs} s)"),
            )
        }
        "slowoff" => settings(serde_json::json!({ "slow_mode": false }), "Slow mode off"),
        "followers" => {
            // "/followers 10" = 10 minutes (like Twitch); "/followers 1h" works too.
            let mins = match args.first() {
                Some(d) if d.chars().all(|c| c.is_ascii_digit()) => d.parse().unwrap_or(0),
                Some(d) => {
                    duration_secs(d).ok_or(format!("\"{d}\" is not a time (try 10, 30m, 1d)"))? / 60
                }
                None => 0,
            };
            let mins = mins.min(129_600);
            settings(
                serde_json::json!({ "follower_mode": true, "follower_mode_duration": mins }),
                &if mins == 0 {
                    "Followers-only on".to_string()
                } else {
                    format!("Followers-only on ({mins} min)")
                },
            )
        }
        "followersoff" => settings(
            serde_json::json!({ "follower_mode": false }),
            "Followers-only off",
        ),
        "subscribers" | "subs" => settings(
            serde_json::json!({ "subscriber_mode": true }),
            "Sub-only on",
        ),
        "subscribersoff" | "subsoff" => settings(
            serde_json::json!({ "subscriber_mode": false }),
            "Sub-only off",
        ),
        "emoteonly" => settings(serde_json::json!({ "emote_mode": true }), "Emote-only on"),
        "emoteonlyoff" => settings(serde_json::json!({ "emote_mode": false }), "Emote-only off"),
        "uniquechat" | "r9kbeta" => settings(
            serde_json::json!({ "unique_chat_mode": true }),
            "Unique chat on",
        ),
        "uniquechatoff" | "r9kbetaoff" => settings(
            serde_json::json!({ "unique_chat_mode": false }),
            "Unique chat off",
        ),
        "announce" | "announceblue" | "announcegreen" | "announceorange" | "announcepurple" => {
            let msg = rest(0);
            if msg.is_empty() {
                return Err(format!("Usage: /{cmd} <message>"));
            }
            let color = cmd.trim_start_matches("announce");
            let color = if color.is_empty() { "primary" } else { color };
            helix_send(
                "POST",
                &format!("chat/announcements?{base}"),
                &access,
                Some(serde_json::json!({ "message": msg, "color": color })),
            )?;
            Ok("Announcement sent".into())
        }
        "mod" | "unmod" => {
            let (id, name) = target()?;
            let method = if cmd == "mod" { "POST" } else { "DELETE" };
            helix_send(
                method,
                &format!("moderation/moderators?broadcaster_id={room_id}&user_id={id}"),
                &access,
                None,
            )?;
            Ok(if cmd == "mod" {
                format!("{name} is now a mod")
            } else {
                format!("{name} is no longer a mod")
            })
        }
        "vip" | "unvip" => {
            let (id, name) = target()?;
            let method = if cmd == "vip" { "POST" } else { "DELETE" };
            helix_send(
                method,
                &format!("channels/vips?broadcaster_id={room_id}&user_id={id}"),
                &access,
                None,
            )?;
            Ok(if cmd == "vip" {
                format!("{name} is now a VIP")
            } else {
                format!("{name} is no longer a VIP")
            })
        }
        "shoutout" | "so" => {
            let (id, name) = target()?;
            helix_send(
                "POST",
                &format!("chat/shoutouts?from_broadcaster_id={room_id}&to_broadcaster_id={id}&moderator_id={me_id}"),
                &access,
                None,
            )?;
            Ok(format!("Shoutout to {name}"))
        }
        "raid" => {
            let (id, name) = target()?;
            helix_send(
                "POST",
                &format!("raids?from_broadcaster_id={room_id}&to_broadcaster_id={id}"),
                &access,
                None,
            )?;
            Ok(format!("Raid to {name} started"))
        }
        "unraid" => {
            helix_send(
                "DELETE",
                &format!("raids?broadcaster_id={room_id}"),
                &access,
                None,
            )?;
            Ok("Raid cancelled".into())
        }
        "" => Err("Type a command after /".into()),
        other => Err(format!(
            "Snow's Widgets doesn't know /{other} yet. Type /help for the list."
        )),
    }
}

/// Emotes the signed-in user can use everywhere (their subscriptions, Turbo, follower emotes of
/// this channel...): name -> (url, owner channel name). Needs the user:read:emotes permission.
pub fn user_emotes(room_id: &str) -> Result<Vec<(String, String, String)>, String> {
    let (me_id, access) = me()?;
    let mut out = Vec::new();
    let mut cursor = String::new();
    let channel = if digits(room_id) {
        format!("&broadcaster_id={room_id}")
    } else {
        String::new()
    };
    for _ in 0..10 {
        let after = if cursor.is_empty() {
            String::new()
        } else {
            format!("&after={cursor}")
        };
        let v = match helix(
            &format!("chat/emotes/user?user_id={me_id}{channel}{after}"),
            &access,
        ) {
            Ok(v) => v,
            Err(e) if out.is_empty() => return Err(e),
            Err(_) => break,
        };
        let template = v["template"].as_str().unwrap_or(
            "https://static-cdn.jtvnw.net/emoticons/v2/{{id}}/{{format}}/{{theme_mode}}/{{scale}}",
        );
        for e in v["data"].as_array().into_iter().flatten() {
            let (Some(id), Some(name)) = (e["id"].as_str(), e["name"].as_str()) else {
                continue;
            };
            let url = template
                .replace("{{id}}", id)
                .replace("{{format}}", "default")
                .replace("{{theme_mode}}", "dark")
                .replace("{{scale}}", "1.0");
            let owner = match e["emote_type"].as_str() {
                Some("globals") | Some("smilies") => "Twitch".to_string(),
                _ => e["owner_id"].as_str().unwrap_or("Twitch").to_string(),
            };
            out.push((name.to_string(), url, owner));
        }
        cursor = v["pagination"]["cursor"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        if cursor.is_empty() {
            break;
        }
    }
    // Owner ids -> channel names for the picker's sections (one call, up to 100 ids).
    let mut ids: Vec<String> = out
        .iter()
        .map(|(_, _, o)| o.clone())
        .filter(|o| digits(o) && o != "0")
        .collect();
    ids.sort();
    ids.dedup();
    let mut names = HashMap::new();
    for chunk in ids.chunks(100) {
        let q: Vec<String> = chunk.iter().map(|id| format!("id={id}")).collect();
        if let Ok(v) = helix(&format!("users?{}", q.join("&")), &access) {
            for u in v["data"].as_array().into_iter().flatten() {
                if let (Some(id), Some(n)) = (u["id"].as_str(), u["display_name"].as_str()) {
                    names.insert(id.to_string(), n.to_string());
                }
            }
        }
    }
    Ok(out
        .into_iter()
        .map(|(n, u, o)| {
            let owner = names.get(&o).cloned().unwrap_or_else(|| {
                if digits(&o) {
                    "Twitch".to_string()
                } else {
                    o
                }
            });
            (n, u, owner)
        })
        .collect())
}

#[cfg(test)]
mod command_tests {
    #[test]
    fn durations() {
        assert_eq!(super::duration_secs("600"), Some(600));
        assert_eq!(super::duration_secs("10m"), Some(600));
        assert_eq!(super::duration_secs("2h"), Some(7200));
        assert_eq!(super::duration_secs("1w"), Some(604_800));
        assert_eq!(super::duration_secs("abc"), None);
        assert_eq!(super::duration_secs("5x"), None);
    }
}
