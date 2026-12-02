//! Commands that create, edit, reorder, enable and delete widgets.

use crate::app::{emit_changed, show_hub};
use crate::hotkeys::register_hotkeys;
use crate::layout::dock_all;
use crate::popup::hide_popup;
use crate::state::{save_now, AppState, Store, WidgetInstance};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
pub(crate) fn reorder_widget(app: AppHandle, id: String, direction: i32) {
    {
        let store = app.state::<Store>();
        let mut state = store.state.lock().unwrap();
        if state.settings.locked {
            return;
        }
        if let Some(i) = state.widgets.iter().position(|w| w.id == id) {
            let j = i as i32 + direction.signum();
            if j >= 0 && (j as usize) < state.widgets.len() {
                state.widgets.swap(i, j as usize);
            }
        }
    }
    hide_popup(&app);
    dock_all(&app);
    save_now(&app);
    emit_changed(&app);
}

/// Put widget `id` where `target` is (after it when moving right/down, before it when moving
/// left/up). One move, one save: used when a tile is dropped on the bar.
pub(crate) fn move_in_list<T>(list: &mut Vec<T>, from: usize, to: usize) {
    if from >= list.len() || to >= list.len() || from == to {
        return;
    }
    let item = list.remove(from);
    list.insert(to, item);
}

#[tauri::command]
pub(crate) fn move_widget(app: AppHandle, id: String, target: String) {
    {
        let store = app.state::<Store>();
        let mut state = store.state.lock().unwrap();
        if state.settings.locked {
            return;
        }
        let from = state.widgets.iter().position(|w| w.id == id);
        let to = state.widgets.iter().position(|w| w.id == target);
        if let (Some(from), Some(to)) = (from, to) {
            move_in_list(&mut state.widgets, from, to);
        }
    }
    hide_popup(&app);
    dock_all(&app);
    save_now(&app);
    emit_changed(&app);
}

#[cfg(test)]
mod move_tests {
    #[test]
    fn moves_over_hidden_neighbours() {
        // a b(hidden) c d: dropping a on d puts it after d; dropping d on a puts it before a.
        let mut v = vec!["a", "b", "c", "d"];
        super::move_in_list(&mut v, 0, 3);
        assert_eq!(v, ["b", "c", "d", "a"]);
        let mut v = vec!["a", "b", "c", "d"];
        super::move_in_list(&mut v, 3, 0);
        assert_eq!(v, ["d", "a", "b", "c"]);
    }
}

#[tauri::command]
pub(crate) fn set_widget_enabled(app: AppHandle, id: String, enabled: bool) -> Result<(), String> {
    {
        let store = app.state::<Store>();
        let mut s = store.state.lock().unwrap();
        let w = s
            .widgets
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or("Widget not found")?;
        w.enabled = enabled;
    }
    hide_popup(&app);
    register_hotkeys(&app);
    dock_all(&app);
    save_now(&app);
    emit_changed(&app);
    Ok(())
}
#[tauri::command]
pub(crate) fn get_state(store: State<Store>) -> AppState {
    store.state.lock().unwrap().clone()
}

#[tauri::command]
pub(crate) async fn create_widget(app: AppHandle, widget: WidgetInstance) -> Result<(), String> {
    let (layer, dock, idx) = {
        let store = app.state::<Store>();
        let mut s = store.state.lock().unwrap();
        s.widgets.push(widget.clone());
        (
            s.settings.layer.clone(),
            s.settings.dock,
            s.widgets.len() - 1,
        )
    };
    let _ = (layer, dock, idx);
    dock_all(&app);
    register_hotkeys(&app);
    save_now(&app);
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub(crate) fn update_widget(
    app: AppHandle,
    store: State<Store>,
    id: String,
    name: Option<String>,
    config: Option<serde_json::Value>,
) -> Result<(), String> {
    {
        let mut s = store.state.lock().unwrap();
        let w = s
            .widgets
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or("widget not found")?;
        if let Some(n) = name {
            w.name = n;
        }
        if let Some(c) = config {
            w.config = c;
        }
    }
    register_hotkeys(&app);
    save_now(&app);
    emit_changed(&app);
    Ok(())
}

/// A widget reports how wide it wants to be on the taskbar (logical px).
#[tauri::command]
pub(crate) fn set_dock_width(app: AppHandle, id: String, width: f64) {
    if !width.is_finite() || !(1.0..=640.0).contains(&width) {
        return;
    }
    let (changed, dock) = {
        let store = app.state::<Store>();
        let mut s = store.state.lock().unwrap();
        let dock = s.settings.dock;
        let mut changed = false;
        if let Some(w) = s.widgets.iter_mut().find(|w| w.id == id) {
            if w.dock_w.map(|d| (d - width).abs() > 0.5).unwrap_or(true) {
                w.dock_w = Some(width);
                changed = true;
            }
        }
        (changed, dock)
    };
    if changed {
        save_now(&app);
        if !dock {
            dock_all(&app);
        }
        emit_changed(&app);
    }
}

#[tauri::command]
pub(crate) async fn delete_widget(app: AppHandle, id: String) -> Result<(), String> {
    let label = format!("widget-{id}");
    let dock = {
        let store = app.state::<Store>();
        let mut s = store.state.lock().unwrap();
        s.widgets.retain(|w| w.id != id);
        s.settings.dock
    };
    let popup_for_this = app
        .state::<Store>()
        .popup
        .lock()
        .unwrap()
        .as_ref()
        .map(|(pid, _)| pid == &id)
        .unwrap_or(false);
    if popup_for_this {
        hide_popup(&app);
    }
    if let Some(win) = app.get_webview_window(&label) {
        let _ = win.destroy();
    }
    let _ = dock;
    dock_all(&app);
    register_hotkeys(&app);
    save_now(&app);
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub(crate) fn dock_now(app: AppHandle) {
    dock_all(&app);
}

#[tauri::command]
pub(crate) fn edit_widget(app: AppHandle, id: String, intent: Option<String>) {
    show_hub(&app);
    let _ = app.emit_to("hub", "edit-widget", json!({ "id": id, "intent": intent }));
}

#[tauri::command]
pub(crate) fn show_hub_window(app: AppHandle) {
    show_hub(&app);
}

/// v0.9: only "left" and "right" are taskbar sides.
pub(crate) fn valid_side(side: &str) -> bool {
    matches!(side, "left" | "right")
}

/// v0.9 taskbar mode: move a widget to the other side of the taskbar (menu item and Bar page).
#[tauri::command]
pub(crate) fn set_widget_side(app: AppHandle, id: String, side: String) -> Result<(), String> {
    if !valid_side(&side) {
        return Err(format!("unknown side: {side}"));
    }
    {
        let store = app.state::<Store>();
        let mut state = store.state.lock().unwrap();
        let w = state
            .widgets
            .iter_mut()
            .find(|w| w.id == id)
            .ok_or("no such widget")?;
        w.dock_zone = Some(side);
    }
    hide_popup(&app);
    dock_all(&app);
    #[cfg(windows)]
    crate::taskbar_host::refit(&app);
    save_now(&app);
    emit_changed(&app);
    Ok(())
}

#[cfg(test)]
mod side_tests {
    use super::valid_side;

    #[test]
    fn set_side_rejects_unknown() {
        assert!(valid_side("left"));
        assert!(valid_side("right"));
        assert!(!valid_side("apps"));
        assert!(!valid_side(""));
        assert!(!valid_side("Left"));
    }
}
