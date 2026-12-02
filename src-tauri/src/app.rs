//! App-level helpers: notify windows of state changes, show the Hub, quit cleanly.

use crate::state::save_now;
use crate::{appbar, capture, companion, widget_extras};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager};

/// v0.9 Game mode: a fullscreen app hid the bar, so live widgets stop updating.
pub(crate) static GAME_MODE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub(crate) fn set_game_mode(app: &AppHandle, on: bool) {
    if GAME_MODE.swap(on, Ordering::SeqCst) != on {
        let _ = app.emit("game-mode", on);
        appbar::layout_note(app, if on { "GAME on" } else { "GAME off" });
    }
}

/// Does Game mode pause this kind of work? Only live readouts pause; the clip buffer,
/// recording and hotkeys never do (a game is exactly when they matter).
pub(crate) fn paused(kind: &str, game: bool) -> bool {
    game && matches!(kind, "metrics" | "ram" | "twitch" | "obs" | "tooltip")
}

pub(crate) fn game_paused(kind: &str) -> bool {
    paused(kind, GAME_MODE.load(Ordering::Relaxed))
}

pub(crate) fn emit_changed(app: &AppHandle) {
    let _ = app.emit("state-changed", ());
}

pub(crate) fn show_hub(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("hub") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

// Both the hub's Close action and Tray > Quit share the same cleanup path.
pub(crate) static EXITING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
pub(crate) fn quit_app(app: &AppHandle) {
    if EXITING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        save_now(&app);
        capture::replay_stop();
        let a = app.clone();
        let _ = app.run_on_main_thread(move || {
            #[cfg(windows)]
            {
                widget_extras::shutdown();
                companion::shutdown();
                appbar::shutdown();
                crate::taskbar_host::shutdown();
            }
            a.exit(0);
        });
    });
}

#[cfg(test)]
mod game_tests {
    use super::paused;

    #[test]
    fn game_mode_never_pauses_capture() {
        for k in ["capture", "clip", "recorder", "hotkeys"] {
            assert!(!paused(k, true), "{k} must keep running in Game mode");
        }
        for k in ["metrics", "ram", "twitch"] {
            assert!(paused(k, true));
            assert!(!paused(k, false));
        }
    }
}
