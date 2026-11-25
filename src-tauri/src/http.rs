//! Tiny cached HTTP GET used by the Twitch widget (public decapi.me endpoints only).

use crate::shell::powershell;
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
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
    let out = powershell(&script).ok_or("powershell failed")?;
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
