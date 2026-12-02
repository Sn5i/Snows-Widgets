//! Update reminder: decides when to show the "new version" notification and draws the tray dot.
//!
//! One notification per version per day at most. "Later" (or ignoring the notification) snoozes
//! that version for 24 hours; a newer version is announced right away.

use serde::{Deserialize, Serialize};

/// Accent blue of the dot drawn on the tray icon while an update is waiting (#a8dcff).
const DOT: [u8; 3] = [0xa8, 0xdc, 0xff];
const DAY: u64 = 86_400;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateSnooze {
    pub version: String,
    pub until_unix: u64,
}

/// True when the notification for `version` may show now.
pub fn should_notify(version: &str, now_unix: u64, snooze: Option<&UpdateSnooze>) -> bool {
    match snooze {
        Some(s) if s.version == version => now_unix >= s.until_unix,
        _ => true,
    }
}

/// Silence `version` for the next 24 hours.
pub fn snooze_for_a_day(version: &str, now_unix: u64) -> UpdateSnooze {
    UpdateSnooze {
        version: version.to_string(),
        until_unix: now_unix + DAY,
    }
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// The tray icon (`size`×`size` RGBA) with an 8×8 dot and a 1 px dark outline in its top-right corner.
pub fn with_update_dot(rgba: &[u8], size: u32) -> Vec<u8> {
    let mut out = rgba.to_vec();
    let size = size as i64;
    let (x0, y0) = (size - 10, 0);
    for y in y0..y0 + 10 {
        for x in x0..x0 + 10 {
            if x < 0 || y < 0 || x >= size || y >= size {
                continue;
            }
            let i = ((y * size + x) * 4) as usize;
            let edge = x == x0 || y == y0 || x == x0 + 9 || y == y0 + 9;
            let [r, g, b] = if edge { [0x0b, 0x1d, 0x3c] } else { DOT };
            out[i..i + 4].copy_from_slice(&[r, g, b, 0xff]);
        }
    }
    out
}

// ---- glue: tray, notification, "Later" ----

use crate::state::{save_now, Store};
use tauri::{
    menu::{MenuItemBuilder, PredefinedMenuItem},
    AppHandle, Emitter, Manager,
};

/// Called each time a check finds `version`: tray dot + tray items, then the notification if due.
pub fn on_update_found(app: &AppHandle, version: &str) {
    show_in_tray(app, version);
    let current = app
        .state::<Store>()
        .state
        .lock()
        .unwrap()
        .settings
        .update_snooze
        .clone();
    let now = now_unix();
    if should_notify(version, now, current.as_ref()) {
        let (host, v) = (app.clone(), version.to_string());
        let _ = app.run_on_main_thread(move || {
            let _ = crate::widget_extras::show_notice(
                &host,
                &format!("update-{v}"),
                &format!("Snow's Widgets {v} is ready"),
                "Click to update.",
                true,
                Some(open_update),
                true,
            );
        });
        // Ignoring the notification counts as "Later": it comes back tomorrow.
        snooze(app, version, now);
    }
}

/// Clicking the notification: open the Home page on About, where the update is ready.
pub fn open_update(app: &AppHandle) {
    crate::app::show_hub(app);
    let _ = app.emit_to("hub", "open-about", ());
}

/// "Later" / "Remind me tomorrow".
pub fn snooze(app: &AppHandle, version: &str, now: u64) {
    {
        let store = app.state::<Store>();
        let mut s = store.state.lock().unwrap();
        s.settings.update_snooze = Some(snooze_for_a_day(version, now));
    }
    save_now(app);
}

/// The version currently offered in the tray (empty when none).
pub fn offered_version(app: &AppHandle) -> String {
    app.try_state::<crate::TrayHandles>()
        .map(|h| h.update_version.lock().unwrap().clone())
        .unwrap_or_default()
}

fn show_in_tray(app: &AppHandle, version: &str) {
    let Some(h) = app.try_state::<crate::TrayHandles>() else {
        return;
    };
    let mut offered = h.update_version.lock().unwrap();
    if *offered == version {
        return;
    }
    let first_time = offered.is_empty();
    *offered = version.to_string();
    let _ = h.tray.set_icon(Some(tauri::image::Image::new_owned(
        with_update_dot(crate::TRAY_ICON, 32),
        32,
        32,
    )));
    if first_time {
        if let (Ok(install), Ok(later), Ok(sep)) = (
            MenuItemBuilder::with_id("update-install", format!("Update to {version}")).build(app),
            MenuItemBuilder::with_id("update-later", "Remind me tomorrow").build(app),
            PredefinedMenuItem::separator(app),
        ) {
            let _ = h.menu.insert(&install, 0);
            let _ = h.menu.insert(&later, 1);
            let _ = h.menu.insert(&sep, 2);
            *h.install_item.lock().unwrap() = Some(install);
        }
    } else if let Some(item) = h.install_item.lock().unwrap().as_ref() {
        let _ = item.set_text(format!("Update to {version}"));
    }
}

/// Home page banner "Later".
#[tauri::command]
pub(crate) fn snooze_update(app: AppHandle) {
    let version = offered_version(&app);
    if !version.is_empty() {
        snooze(&app, &version, now_unix());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notifies_without_snooze() {
        assert!(should_notify("0.8.1", 1000, None));
    }

    #[test]
    fn silent_while_snoozed_same_version() {
        let s = snooze_for_a_day("0.8.1", 1000);
        assert!(!should_notify("0.8.1", 1000 + 3600, Some(&s)));
    }

    #[test]
    fn notifies_after_a_day() {
        let s = snooze_for_a_day("0.8.1", 1000);
        assert!(should_notify("0.8.1", 1000 + 86_400, Some(&s)));
    }

    #[test]
    fn new_version_ignores_old_snooze() {
        let s = snooze_for_a_day("0.8.1", 1000);
        assert!(should_notify("0.8.2", 1001, Some(&s)));
    }

    #[test]
    fn dot_changes_only_the_corner() {
        let icon = vec![0u8; 32 * 32 * 4];
        let out = with_update_dot(&icon, 32);
        let px = |x: usize, y: usize| &out[(y * 32 + x) * 4..(y * 32 + x) * 4 + 4];
        assert_eq!(px(28, 3), &[0xa8, 0xdc, 0xff, 0xff]);
        assert_eq!(px(22, 0), &[0x0b, 0x1d, 0x3c, 0xff]);
        for y in 0..32 {
            for x in 0..32 {
                if !(22..32).contains(&x) || y >= 10 {
                    assert_eq!(px(x, y), &[0, 0, 0, 0], "pixel {x},{y} changed");
                }
            }
        }
    }

    #[test]
    fn settings_without_update_snooze_load_as_none() {
        let old: crate::state::Settings = serde_json::from_str(r#"{"dock":true}"#).unwrap();
        assert_eq!(old.update_snooze, None);
        assert_eq!(old.last_seen_version, "");
    }
}
