//! App-level helpers: notify windows of state changes, show the Hub, quit cleanly.

use crate::state::save_now;
use crate::{appbar, capture, companion, widget_extras};
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager};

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
            }
            a.exit(0);
        });
    });
}
