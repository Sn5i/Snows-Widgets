//! Commands for metrics, Twitch requests, window previews and notifications.

use crate::{companion, http, metrics, sounds, twitch, widget_extras};
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// Glass bar: a picture of the desktop behind the bar, for the frosted look (None: unknown).
#[cfg(windows)]
#[tauri::command]
pub(crate) async fn glass_backdrop(app: AppHandle) -> Option<crate::glass::GlassBackdrop> {
    tauri::async_runtime::spawn_blocking(move || crate::glass::backdrop(&app))
        .await
        .ok()
        .flatten()
}

/// Glass bar: the apps pinned to the Windows taskbar, in its order.
#[cfg(windows)]
#[tauri::command]
pub(crate) async fn glass_taskbar_pins(app: AppHandle) -> Vec<crate::glass::TaskbarPin> {
    tauri::async_runtime::spawn_blocking(move || {
        let t = std::time::Instant::now();
        let pins = crate::glass::taskbar_pins(&app);
        let ms = t.elapsed().as_millis();
        if ms > 150 {
            crate::appbar::log(&format!("PINS read took {ms} ms"));
        }
        pins
    })
        .await
        .unwrap_or_default()
}

/// Glass bar Start button: press the Windows key, so the real Start menu opens as usual.
#[tauri::command]
pub(crate) fn open_start_menu() {
    shell_key("start".into());
}

/// Glass bar buttons that open Windows' own panels by pressing their shortcut:
/// start (Win), quick (Win+A: sound, Wi-Fi...), notify (Win+N: calendar + notifications),
/// tray (Win+B: hidden tray icons), volup / voldown (the volume keys).
#[tauri::command]
pub(crate) fn shell_key(kind: String) {
    #[cfg(windows)]
    if matches!(kind.as_str(), "start" | "quick" | "notify") {
        // Glass auto-hide: cover the strip first so Windows' taskbar rises out of sight.
        std::thread::spawn(move || {
            crate::appbar::cover_taskbar_soon();
            press(&kind);
        });
        return;
    }
    press(&kind);
}

/// Press the keys for `kind` (see `shell_key`).
pub(crate) fn press(kind: &str) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_ESCAPE, VK_F10, VK_LWIN, VK_SHIFT,
            VK_VOLUME_DOWN, VK_VOLUME_UP,
        };
        let keys: &[u16] = match kind {
            "start" => &[VK_LWIN],
            "quick" => &[VK_LWIN, b'A' as u16],
            "notify" => &[VK_LWIN, b'N' as u16],
            "tray" => &[VK_LWIN, b'B' as u16],
            "menu" => &[VK_SHIFT, VK_F10],
            "escape" => &[VK_ESCAPE],
            "overflow" => {
                crate::glass::open_tray_overflow(None);
                return;
            }
            "volup" => &[VK_VOLUME_UP],
            "voldown" => &[VK_VOLUME_DOWN],
            _ => return,
        };
        let key = |vk: u16, flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        // Press all, then release in reverse order.
        let mut inputs: Vec<INPUT> = keys.iter().map(|&k| key(k, 0)).collect();
        inputs.extend(keys.iter().rev().map(|&k| key(k, KEYEVENTF_KEYUP)));
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}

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

/// Glass bar auto-hide: read (on = None) or set Windows' "Automatically hide the taskbar".
#[cfg(windows)]
#[tauri::command]
pub(crate) fn glass_autohide(on: Option<bool>) -> bool {
    crate::appbar::taskbar_autohide(on)
}

/// Glass bar: the dock's pills, so auto-hide can show only them.
#[cfg(windows)]
#[tauri::command]
pub(crate) fn glass_region(rects: Vec<[i32; 4]>) {
    crate::appbar::set_glass_region(rects);
}

/// Glass bar: live previews of an open app's windows above its button.
#[cfg(windows)]
#[tauri::command]
pub(crate) fn glass_preview(app: tauri::AppHandle, hwnds: Vec<String>, button: Option<[i32; 4]>) {
    match button {
        Some(b) if !hwnds.is_empty() => crate::glass_preview::show(&app, hwnds, b),
        _ => crate::glass_preview::hide(&app),
    }
}

/// Glass bar: "End task" on an app's right-click menu (closes it at once, like Windows does).
#[tauri::command]
pub(crate) fn end_task(pids: Vec<u32>) {
    for pid in pids {
        // Never our own process.
        if pid == std::process::id() || pid == 0 {
            continue;
        }
        let mut cmd = std::process::Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T", "/F"]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let _ = cmd.spawn();
    }
}

/// Glass bar ^: open Windows' hidden icons right above our ^ (`button`: pixels in the bar).
#[cfg(windows)]
#[tauri::command]
pub(crate) fn glass_overflow(button: Option<[i32; 4]>) {
    crate::glass::open_tray_overflow(button);
}

/// Glass bar sound/network button: Windows' Quick Settings, opened right above it.
#[cfg(windows)]
#[tauri::command]
pub(crate) fn glass_quick(button: Option<[i32; 4]>) {
    crate::glass::open_quick(button);
}

/// Glass bar right-click on an app: Windows' own taskbar menu for it (false: no such button,
/// show our own menu instead).
#[cfg(windows)]
#[tauri::command]
pub(crate) async fn glass_jump_list(names: Vec<String>, paths: Vec<String>, button: [i32; 4]) -> bool {
    tauri::async_runtime::spawn_blocking(move || crate::glass::open_jump_list(names, paths, button))
        .await
        .unwrap_or(false)
}

/// Glass bar network icon: Wi-Fi (with signal), Ethernet, or offline.
#[cfg(windows)]
#[tauri::command]
pub(crate) async fn glass_network() -> crate::glass_net::NetStatus {
    tauri::async_runtime::spawn_blocking(crate::glass_net::status)
        .await
        .unwrap_or_default()
}

/// Glass bar left-click: close an app's right-click menu if it's still open.
#[cfg(windows)]
#[tauri::command]
pub(crate) async fn glass_close_jump() {
    let _ = tauri::async_runtime::spawn_blocking(crate::glass::close_jump).await;
}
