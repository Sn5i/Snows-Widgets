//! Lower the memory of hidden windows.
//!
//! The Hub, the popup, the Floating Bar, the chat window and the Start Companion panels spend
//! most of their time hidden (the panels are pre-created so they appear instantly with Start).
//! WebView2 can be
//! told a window is inactive (memory usage target "low"): it then trims caches and swaps out
//! what it can, and goes back to normal as soon as the window is shown again.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewWindow};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
};
use windows::core::Interface;

/// Which windows are currently set to low memory (label -> low).
static LOW: Mutex<Option<HashMap<String, bool>>> = Mutex::new(None);

/// Back to normal right before a window is shown (the popup), so it never paints empty.
pub fn wake(window: &WebviewWindow) {
    let mut map = LOW.lock().unwrap();
    let map = map.get_or_insert_with(HashMap::new);
    if map.get(window.label()) != Some(&false) {
        set_low(window, false);
        map.insert(window.label().to_string(), false);
    }
}

/// The docked bar is always on screen, so it keeps the normal level.
const ALWAYS_SHOWN: &str = "appbar";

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

/// Every 5 s, mark every hidden window as low-memory and visible ones as normal.
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(5));
            for (label, window) in app.webview_windows() {
                if label == ALWAYS_SHOWN {
                    continue;
                }
                let low = !window.is_visible().unwrap_or(true);
                let mut map = LOW.lock().unwrap();
                let map = map.get_or_insert_with(HashMap::new);
                if map.get(&label) != Some(&low) {
                    set_low(&window, low);
                    map.insert(label, low);
                }
            }
        }
    });
}
