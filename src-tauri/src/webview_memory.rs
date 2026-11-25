//! Lower the memory of hidden windows.
//!
//! The Hub and the popup spend most of their time hidden (closed to the tray). WebView2 can be
//! told a window is inactive (memory usage target "low"): it then trims caches and swaps out
//! what it can, and goes back to normal as soon as the window is shown again.

use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewWindow};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
};
use windows::core::Interface;

const MOSTLY_HIDDEN: [&str; 2] = ["hub", "popup"];

fn set_low(window: &WebviewWindow, low: bool) {
    let _ = window.with_webview(move |webview| unsafe {
        let Ok(core) = webview.controller().CoreWebView2() else {
            return;
        };
        if let Ok(core) = core.cast::<ICoreWebView2_19>() {
            let _ = core.SetMemoryUsageTargetLevel(if low {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            });
        }
    });
}

/// Every 15 s, mark hidden Hub/popup windows as low-memory and visible ones as normal.
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let mut was_low = [false; MOSTLY_HIDDEN.len()];
        loop {
            std::thread::sleep(Duration::from_secs(15));
            for (i, label) in MOSTLY_HIDDEN.iter().enumerate() {
                if let Some(window) = app.get_webview_window(label) {
                    let low = !window.is_visible().unwrap_or(true);
                    if low != was_low[i] {
                        set_low(&window, low);
                        was_low[i] = low;
                    }
                }
            }
        }
    });
}
