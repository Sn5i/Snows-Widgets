//! Commands for launching apps, managing running windows and picking apps.

use crate::{icons, running_windows};
use serde::Deserialize;
use std::time::Duration;
use tauri::AppHandle;

#[derive(Deserialize)]
pub(crate) struct LaunchItem {
    pub(crate) target: String,
    #[serde(default)]
    pub(crate) admin: bool,
}

/// Start a program elevated; Windows shows its normal UAC prompt.
#[cfg(windows)]
fn run_as_admin(path: &str) {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let wide = |s: &str| {
        s.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let (verb, file) = (wide("runas"), wide(path));
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

#[cfg(not(windows))]
fn run_as_admin(path: &str) {
    let _ = open::that_detached(path);
}

pub(crate) fn launch_one(target: &str, admin: bool) {
    let t = target.trim();
    let is_plain_path = !t.contains("://") && !t.to_lowercase().starts_with("shell:");
    if admin && is_plain_path {
        run_as_admin(t);
    } else {
        let _ = open::that_detached(t);
    }
}

#[tauri::command]
pub(crate) fn launch(target: String, admin: Option<bool>) {
    launch_one(&target, admin.unwrap_or(false));
}

/// Launch several targets sequentially with `delay_ms` between each (staggered "Open All").
#[tauri::command]
pub(crate) fn launch_many(items: Vec<LaunchItem>, delay_ms: u64) {
    std::thread::spawn(move || {
        for (i, it) in items.iter().enumerate() {
            if i > 0 && delay_ms > 0 {
                std::thread::sleep(Duration::from_millis(delay_ms));
            }
            launch_one(&it.target, it.admin);
        }
    });
}

#[cfg(windows)]
#[tauri::command]
pub(crate) async fn running_windows_list(
    app: AppHandle,
) -> Result<Vec<running_windows::AppWindow>, String> {
    tauri::async_runtime::spawn_blocking(move || running_windows::list(&app))
        .await
        .map_err(|e| e.to_string())
}
#[cfg(windows)]
#[tauri::command]
pub(crate) async fn running_window_action(
    hwnd: String,
    pid: u32,
    action: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || running_windows::act(&hwnd, pid, &action))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub(crate) async fn inspect_path(app: AppHandle, path: String) -> Result<icons::Inspected, String> {
    tauri::async_runtime::spawn_blocking(move || icons::inspect(&app, &path))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) async fn scan_apps(app: AppHandle) -> Result<Vec<icons::ScannedApp>, String> {
    tauri::async_runtime::spawn_blocking(move || icons::scan(&app))
        .await
        .map_err(|e| e.to_string())
}
