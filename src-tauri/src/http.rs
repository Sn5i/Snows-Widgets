//! Small HTTPS client for the Twitch widget, using Windows' own TLS (SChannel).
//!
//! `http_get` serves the public decapi.me fallback and caches answers for 30 seconds so
//! several Twitch widgets polling the same channel cost one request.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

const CACHE_FOR: Duration = Duration::from_secs(30);

/// Shared agent: keeps connections alive between polls and times out quickly.
pub fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        let mut builder = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(15)) // decapi.me can take ~10 s
            .user_agent(concat!("SnowsWidgets/", env!("CARGO_PKG_VERSION")));
        if let Ok(tls) = native_tls::TlsConnector::new() {
            builder = builder.tls_connector(Arc::new(tls));
        }
        builder.build()
    })
}

fn cache() -> &'static Mutex<HashMap<String, (Instant, String)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, String)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// GET a small text resource (only decapi.me is allowed), cached for 30 s.
pub fn http_get(url: &str) -> Result<String, String> {
    if !url.starts_with("https://decapi.me/") {
        return Err("url not allowed".into());
    }
    if let Some((fetched, body)) = cache().lock().unwrap().get(url) {
        if fetched.elapsed() < CACHE_FOR {
            return Ok(body.clone());
        }
    }
    let body = agent()
        .get(url)
        .call()
        .map_err(|e| format!("request failed: {e}"))?
        .into_string()
        .map_err(|e| format!("request failed: {e}"))?;
    let body = body.trim().to_string();
    if body.is_empty() {
        return Err("request failed: empty answer".into());
    }
    cache()
        .lock()
        .unwrap()
        .insert(url.to_string(), (Instant::now(), body.clone()));
    Ok(body)
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_other_hosts() {
        assert!(super::http_get("https://example.com/").is_err());
    }

    /// Needs the internet: `cargo test --lib -- --ignored decapi_answers`
    #[test]
    #[ignore]
    fn decapi_answers() {
        let body = super::http_get("https://decapi.me/twitch/uptime/twitch").unwrap();
        assert!(!body.is_empty());
    }
}
