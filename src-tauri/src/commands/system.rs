//! Commands for metrics, Twitch requests, window previews and notifications.

use crate::{companion, http, metrics, sounds, widget_extras};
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
