//! Snow's Chat window: one light window that shows a Twitch chat (the chat itself runs in the
//! window's page). Closing it ends the connection, so nothing runs while it is closed.
//! The window remembers its place and size in `chat-window.json` (app data).

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
    WindowEvent,
};

const LABEL: &str = "chat";

#[derive(Serialize, Deserialize, Default, Clone, Copy)]
struct Bounds {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    on_top: bool,
}

fn bounds_file(app: &AppHandle) -> Option<std::path::PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("chat-window.json"))
}

fn load(app: &AppHandle) -> Option<Bounds> {
    let text = std::fs::read_to_string(bounds_file(app)?).ok()?;
    serde_json::from_str(&text).ok()
}

fn store(app: &AppHandle, b: Bounds) {
    if let Some(p) = bounds_file(app) {
        let _ = std::fs::write(p, serde_json::to_string(&b).unwrap_or_default());
    }
}

/// True when the rectangle still shows on one of the monitors (monitors change).
fn on_screen(app: &AppHandle, b: &Bounds) -> bool {
    app.available_monitors()
        .unwrap_or_default()
        .iter()
        .any(|m| {
            let (p, s) = (m.position(), m.size());
            b.x + 80 > p.x
                && b.y >= p.y - 10
                && b.x < p.x + s.width as i32 - 80
                && b.y < p.y + s.height as i32 - 60
        })
}

/// Open the chat window (or bring it to the front). `channel` switches it to that chat.
pub fn open(app: &AppHandle, channel: Option<&str>) -> Result<(), String> {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        if let Some(c) = channel {
            let _ = w.emit("chat-channel", c.to_string());
        }
        return Ok(());
    }
    let url = match channel {
        Some(c) if !c.is_empty() => format!("index.html?view=chat&channel={c}"),
        _ => "index.html?view=chat".to_string(),
    };
    let saved = load(app).filter(|b| b.w >= 260 && b.h >= 300 && on_screen(app, b));
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(url.into()))
        .title("Snow's Chat")
        .decorations(false)
        .transparent(false)
        .shadow(true)
        .resizable(true)
        .min_inner_size(260.0, 300.0)
        .inner_size(380.0, 620.0)
        .always_on_top(saved.map(|b| b.on_top).unwrap_or(false))
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    if let Some(b) = saved {
        let _ = w.set_position(PhysicalPosition::new(b.x, b.y));
        let _ = w.set_size(PhysicalSize::new(b.w, b.h));
    } else {
        let _ = w.center();
    }
    let _ = w.show();
    let _ = w.set_focus();
    let handle = app.clone();
    let last_save = std::sync::Mutex::new(std::time::Instant::now());
    w.on_window_event(move |e| {
        let closing = matches!(e, WindowEvent::CloseRequested { .. });
        let moved = matches!(e, WindowEvent::Moved(_) | WindowEvent::Resized(_));
        if moved {
            // A few writes per second at most while dragging; closing saves the final place.
            let mut t = last_save.lock().unwrap();
            if t.elapsed() < std::time::Duration::from_millis(400) {
                return;
            }
            *t = std::time::Instant::now();
        }
        if closing || moved {
            if let Some(w) = handle.get_webview_window(LABEL) {
                if w.is_minimized().unwrap_or(false) || w.is_maximized().unwrap_or(false) {
                    return;
                }
                if let (Ok(p), Ok(s)) = (w.outer_position(), w.outer_size()) {
                    store(
                        &handle,
                        Bounds {
                            x: p.x,
                            y: p.y,
                            w: s.width,
                            h: s.height,
                            on_top: w.is_always_on_top().unwrap_or(false),
                        },
                    );
                }
            }
        }
    });
    Ok(())
}

/// Shortcut / Remote control "chat.toggle": open it, or close it when it is in front.
pub fn toggle_window(app: &AppHandle) -> Result<(), String> {
    match app.get_webview_window(LABEL) {
        Some(w) if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) => {
            w.close().map_err(|e| e.to_string())
        }
        _ => open(app, None),
    }
}

/// Pin the chat window above other windows (and remember it).
pub fn set_on_top(app: &AppHandle, on: bool) -> Result<(), String> {
    let w = app.get_webview_window(LABEL).ok_or("Chat is closed")?;
    w.set_always_on_top(on).map_err(|e| e.to_string())?;
    if let Some(mut b) = load(app) {
        b.on_top = on;
        store(app, b);
    }
    Ok(())
}
