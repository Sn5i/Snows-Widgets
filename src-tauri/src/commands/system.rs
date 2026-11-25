//! Commands for metrics, Twitch requests, window previews and notifications.

use crate::{companion, http, metrics, sounds, twitch, widget_extras};
use std::time::Duration;
use tauri::{AppHandle, Manager};

#[tauri::command]
pub(crate) fn metrics_history() -> Vec<metrics::Snapshot> {
    metrics::history()
}

#[tauri::command]
pub(crate) fn get_metrics() -> Option<metrics::Snapshot> {
    metrics::last()
}

#[tauri::command]
pub(crate) async fn http_get(url: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || http::http_get(&url))
        .await
        .map_err(|e| e.to_string())?
}

/// Run blocking network work on a worker thread.
async fn off_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) fn twitch_account() -> twitch::Account {
    twitch::account()
}

/// Gets a sign-in code and opens twitch.tv/activate in the browser.
#[tauri::command]
pub(crate) async fn twitch_sign_in() -> Result<twitch::DeviceCode, String> {
    let code = off_thread(twitch::start_sign_in).await?;
    let _ = open::that_detached(&code.verification_uri);
    Ok(code)
}

/// Resolves once the user approved the code on twitch.tv (or it expired / was cancelled).
#[tauri::command]
pub(crate) async fn twitch_sign_in_wait() -> Result<twitch::Account, String> {
    off_thread(twitch::finish_sign_in).await
}

#[tauri::command]
pub(crate) fn twitch_sign_in_cancel() {
    twitch::cancel_sign_in();
}

#[tauri::command]
pub(crate) async fn twitch_sign_out() -> Result<(), String> {
    off_thread(|| {
        twitch::sign_out();
        Ok(())
    })
    .await
}

/// Channel info from the official API; fails with "not-connected" when nobody signed in.
#[tauri::command]
pub(crate) async fn twitch_channel(
    login: String,
    followers: bool,
) -> Result<twitch::ChannelInfo, String> {
    off_thread(move || twitch::channel(&login, followers)).await
}

// Native operations are serialized on the UI thread. The async command awaits the actual
// result without blocking the Windows message pump.
#[cfg(windows)]
#[tauri::command]
pub(crate) async fn window_preview(
    window: tauri::WebviewWindow,
    request: Option<widget_extras::PreviewRequest>,
    sequence: u64,
) -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let app = window.app_handle().clone();
    app.run_on_main_thread(move || {
        let _ = tx.send(widget_extras::preview(&window, request, sequence));
    })
    .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        rx.recv_timeout(Duration::from_secs(3))
            .map_err(|e| e.to_string())?
    })
    .await
    .map_err(|e| e.to_string())?
}
#[cfg(windows)]
#[tauri::command]
pub(crate) async fn notify_twitch_live(
    app: AppHandle,
    channel: String,
    viewers: Option<u64>,
    test: bool,
) -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let a = app.clone();
    app.run_on_main_thread(move || {
        let r = widget_extras::notify(&a, &channel, viewers, test).map(|shown| {
            if shown {
                sounds::play("live");
            }
        });
        let _ = tx.send(r);
    })
    .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        rx.recv_timeout(Duration::from_secs(3))
            .map_err(|e| e.to_string())?
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) fn companion_visible(slot: usize) -> bool {
    #[cfg(windows)]
    {
        companion::visible(slot)
    }
    #[cfg(not(windows))]
    {
        let _ = slot;
        false
    }
}

/// Free RAM now. `deep` also clears the standby cache (only works as administrator).
#[cfg(windows)]
#[tauri::command]
pub(crate) async fn optimize_ram(deep: bool) -> Result<crate::memory::OptimizeResult, String> {
    tauri::async_runtime::spawn_blocking(move || crate::memory::optimize(deep))
        .await
        .map_err(|e| e.to_string())
}

/// Whether the app runs as administrator (needed for the RAM Optimizer's deep clean).
#[cfg(windows)]
#[tauri::command]
pub(crate) fn is_elevated() -> bool {
    crate::memory::is_elevated()
}
