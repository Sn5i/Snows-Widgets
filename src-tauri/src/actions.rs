//! Snow actions: everything a shortcut, a Streamer.bot request or a Stream Deck hotkey can do,
//! in one place. An action is an id with an optional argument after ':', e.g. "ram.optimize",
//! "clip.mute:2" (2nd audio source) or "obs.scene:Gameplay".

use crate::capture::{self, RecOpts};
use crate::commands::clipping::{save_clip_with_sound, toggle_device_mute};
use crate::commands::launch::{launch_many, LaunchItem};
use crate::sounds;
use crate::state::{Store, WidgetInstance};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

/// One action the Shortcuts page and Streamer.bot can use.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ActionInfo {
    pub id: String,
    pub label: String,
    /// Settings group shown on the Shortcuts page.
    pub group: String,
}

fn info(id: impl Into<String>, label: impl Into<String>, group: &str) -> ActionInfo {
    ActionInfo {
        id: id.into(),
        label: label.into(),
        group: group.into(),
    }
}

/// App-wide actions available right now (OBS scenes and Streamer.bot actions when connected).
pub fn list(app: &AppHandle) -> Vec<ActionInfo> {
    let widgets = widgets(app);
    let mut v = vec![
        info("app.home", "Open / close the Home page", "App"),
        info("ram.optimize", "Optimize RAM now", "App"),
        info("chat.toggle", "Open / close Snow's Chat", "Chat"),
    ];
    if let Some(rec) = first_recorder(&widgets) {
        v.push(info("clip.save", "Save a clip", "Clipping"));
        v.push(info("clip.toggle", "Clipping on / off", "Clipping"));
        for (i, d) in devices(rec).iter().enumerate() {
            v.push(info(
                format!("clip.mute:{}", i + 1),
                format!("Mute / unmute {}", device_label(d)),
                "Clipping",
            ));
        }
    }
    for w in widgets.iter().filter(|w| w.kind == "folder") {
        v.push(info(
            format!("folder.open:{}", w.id),
            format!("Open {}", w.name),
            "Folders",
        ));
        v.push(info(
            format!("folder.openall:{}", w.id),
            format!("Open all apps in {}", w.name),
            "Folders",
        ));
    }
    v.extend(crate::obs::actions());
    v.extend(crate::streamerbot::actions());
    v
}

/// Run one action. Returns a short message for Streamer.bot / the UI.
pub fn run(app: &AppHandle, action: &str) -> Result<String, String> {
    let (name, arg) = match action.split_once(':') {
        Some((n, a)) => (n, Some(a)),
        None => (action, None),
    };
    match name {
        "app.home" => {
            toggle_home(app);
            Ok("Home page".into())
        }
        "ram.optimize" => {
            let r = crate::memory::optimize(false);
            Ok(format!("Freed {} MB", r.freed_bytes / 1_048_576))
        }
        "clip.save" => save_clip_with_sound(app),
        "clip.toggle" => {
            let rec = first_recorder(&widgets(app))
                .cloned()
                .ok_or("No Clipping widget")?;
            toggle_clipping(app, &rec.config)
        }
        "clip.mute" => {
            let rec = first_recorder(&widgets(app))
                .cloned()
                .ok_or("No Clipping widget")?;
            let list = devices(&rec);
            let arg = arg.ok_or("Which audio source? e.g. clip.mute:1")?;
            let device = arg
                .parse::<usize>()
                .ok()
                .and_then(|n| list.get(n.checked_sub(1)?))
                .or_else(|| {
                    let a = arg.to_lowercase();
                    list.iter()
                        .find(|d| device_label(d).to_lowercase().contains(&a))
                })
                .ok_or("No such audio source")?
                .clone();
            let muted = toggle_device_mute(app, &rec.id, &device)?;
            sounds::play(if muted { "stop" } else { "start" });
            Ok(if muted { "Muted" } else { "Unmuted" }.into())
        }
        "folder.open" => {
            let w = find_widget(app, arg.unwrap_or(""))?;
            toggle_drawer(app, &w.id);
            Ok(format!("{} opened", w.name))
        }
        "folder.openall" => {
            let w = find_widget(app, arg.unwrap_or(""))?;
            open_all(app, &w.config);
            Ok(format!("Opening apps in {}", w.name))
        }
        "chat.toggle" => crate::chat::toggle_window(app).map(|_| "Chat".into()),
        n if n.starts_with("obs.") => crate::obs::run(n, arg),
        "sb.action" => crate::streamerbot::run_action(arg.ok_or("Which Streamer.bot action?")?),
        _ => Err(format!("Unknown action: {action}")),
    }
}

/// Run an action from a shortcut: off the shortcut thread, with an error sound when it fails.
pub fn run_from_hotkey(app: &AppHandle, action: String) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = run(&app, &action) {
            eprintln!("action {action} failed: {e}");
            sounds::play("error");
        }
    });
}

fn widgets(app: &AppHandle) -> Vec<WidgetInstance> {
    app.state::<Store>().state.lock().unwrap().widgets.clone()
}

fn first_recorder(widgets: &[WidgetInstance]) -> Option<&WidgetInstance> {
    widgets
        .iter()
        .find(|w| w.kind == "recorder" && w.enabled)
        .or_else(|| widgets.iter().find(|w| w.kind == "recorder"))
}

fn devices(rec: &WidgetInstance) -> Vec<String> {
    rec.config
        .get("audioDevices")
        .and_then(|v| v.as_array())
        .map(|l| {
            l.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// "out:{id}\tHeadphones (HyperX)" -> "Headphones (HyperX)"
pub fn device_label(device: &str) -> String {
    match device.split_once('\t') {
        Some((_, label)) => label.to_string(),
        None => device.trim_start_matches("out:").to_string(),
    }
}

/// A widget by id or (case-insensitive) name.
fn find_widget(app: &AppHandle, key: &str) -> Result<WidgetInstance, String> {
    let list = widgets(app);
    list.iter()
        .find(|w| w.id == key)
        .or_else(|| list.iter().find(|w| w.name.eq_ignore_ascii_case(key)))
        .cloned()
        .ok_or_else(|| format!("No widget '{key}'"))
}

fn toggle_home(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("hub") {
        let showing = w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false);
        if showing {
            let _ = w.hide();
        } else {
            crate::app::show_hub(app);
        }
    }
}

/// Open or close a widget's drawer on the bar.
pub(crate) fn toggle_drawer(app: &AppHandle, id: &str) {
    let mode = app.state::<Store>().state.lock().unwrap().settings.bar();
    let targets: &[&str] = match mode {
        // The zone that shows this widget handles it; the other ignores unknown ids.
        crate::state::BarMode::Taskbar => &["tb-left", "tb-right"],
        crate::state::BarMode::Snowbar => &["appbar"],
        _ => &["floating"],
    };
    for target in targets {
        let _ = app.emit_to(*target, "hotkey", id.to_string());
    }
}

/// Turn clipping on with this widget's settings, or off if it is already running.
pub(crate) fn toggle_clipping(
    app: &AppHandle,
    config: &serde_json::Value,
) -> Result<String, String> {
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let result = if capture::replay_status().running {
        capture::replay_stop();
        sounds::play("stop");
        Ok("Clipping off".into())
    } else {
        let (options, seconds) = RecOpts::from_widget_config(config);
        let started = capture::replay_start(&data_dir, options, seconds);
        sounds::play(if started.is_ok() { "start" } else { "error" });
        started.map(|_| "Clipping on".into())
    };
    let _ = app.emit("replay-changed", ());
    result
}

/// Launch every app in a folder, honouring "Show Open All" and the stagger delay.
pub(crate) fn open_all(app: &AppHandle, config: &serde_json::Value) {
    if config.get("showOpenAll").and_then(|v| v.as_bool()) == Some(false) {
        return;
    }
    let items: Vec<LaunchItem> = config
        .get("apps")
        .and_then(|v| v.as_array())
        .map(|apps| {
            apps.iter()
                .filter_map(|app| {
                    Some(LaunchItem {
                        target: app.get("target")?.as_str()?.to_string(),
                        admin: app.get("admin").and_then(|v| v.as_bool()).unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let delay_ms = app
        .state::<Store>()
        .state
        .lock()
        .unwrap()
        .settings
        .open_all_delay_ms;
    launch_many(items, delay_ms);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_labels() {
        assert_eq!(
            device_label("out:{a}\tHeadphones (HyperX)"),
            "Headphones (HyperX)"
        );
        assert_eq!(device_label("out:Speakers"), "Speakers");
        assert_eq!(device_label("Mic"), "Mic");
    }
}
