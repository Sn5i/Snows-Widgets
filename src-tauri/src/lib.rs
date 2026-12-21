mod actions;
mod app;
#[cfg(windows)]
mod appbar;
mod appearance;
mod bug_report;
mod capture;
mod chat;
mod commands;
#[cfg(windows)]
mod companion;
#[cfg(windows)]
mod floating;
#[cfg(windows)]
mod glass;
#[cfg(windows)]
mod glass_preview;
#[cfg(windows)]
mod glass_net;
#[cfg(windows)]
mod glass_apps;
mod hotkeys;
mod http;
mod icons;
mod layout;
mod library;
#[cfg(windows)]
mod memory;
mod metrics;
mod obs;
mod popup;
#[cfg(windows)]
mod running_windows;
mod shell;
mod sounds;
mod remote;
mod state;
mod taskbar_fit;
#[cfg(windows)]
mod taskbar_host;
mod taskbar_scan;
#[cfg(windows)]
mod theme_watch;
mod trim;
#[cfg(windows)]
mod twitch;
mod update_reminder;
mod updates;
mod webview_memory;
#[cfg(windows)]
mod widget_extras;
mod win;

use state::{save_soon, Store};
use std::{fs, sync::atomic::Ordering, time::Duration};
use tauri::{
    menu::{CheckMenuItem, CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent, Wry,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

pub(crate) const APP_NAME: &str = "Snow's Widgets";

pub(crate) const TRAY_ICON: &[u8] = include_bytes!("../icons/tray.rgba");

pub(crate) struct TrayHandles {
    lock: CheckMenuItem<Wry>,
    startup: CheckMenuItem<Wry>,
    pub(crate) tray: tauri::tray::TrayIcon<Wry>,
    pub(crate) menu: tauri::menu::Menu<Wry>,
    /// Version offered by the update items at the top of the tray menu ("" = none).
    pub(crate) update_version: std::sync::Mutex<String>,
    pub(crate) install_item: std::sync::Mutex<Option<tauri::menu::MenuItem<Wry>>>,
}
use crate::app::{emit_changed, quit_app, show_hub, EXITING};
use crate::commands::clipping::save_clip_with_sound;
use crate::hotkeys::register_hotkeys;
use crate::layout::{apply_settings, request_dock, sync_floating, sync_layout};
use crate::popup::{create_popup, hide_popup};

/// Start another copy of this exe with `args`, with no window, not tied to this process.
pub fn spawn_detached(args: &[&str]) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        let Ok(exe) = std::env::current_exe() else { return false };
        std::process::Command::new(exe)
            .args(args)
            .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
            .spawn()
            .is_ok()
    }
    #[cfg(not(windows))]
    {
        let _ = args;
        false
    }
}

/// `snows-widgets --taskbar-guard <pid>`: see appbar::taskbar_guard.
pub fn taskbar_guard(pid: u32) {
    #[cfg(windows)]
    appbar::taskbar_guard(pid);
    #[cfg(not(windows))]
    let _ = pid;
}

pub fn run() {
    // Glass bar safety net: if the app ever crashes, give the user their Windows taskbar back.
    #[cfg(windows)]
    {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            appbar::restore_taskbar();
            previous(info);
        }));
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_hub(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .on_window_event(|window, event| {
            let label = window.label().to_string();
            match event {
                // Closing the hub follows the persisted app-wide preference.
                WindowEvent::CloseRequested { api, .. } if label == "hub" => {
                    api.prevent_close();
                    let app = window.app_handle();
                    let exit = app
                        .state::<Store>()
                        .state
                        .lock()
                        .unwrap()
                        .settings
                        .close_behavior
                        == "exit";
                    if exit {
                        quit_app(app);
                    } else {
                        let _ = window.hide();
                    }
                }
                // Clicking anywhere else closes the popup.
                WindowEvent::Focused(false) if label == "popup" => {
                    let app = window.app_handle();
                    let recent = app
                        .state::<Store>()
                        .popup_shown
                        .lock()
                        .unwrap()
                        .map(|t| t.elapsed() < Duration::from_millis(350))
                        .unwrap_or(false);
                    if !recent {
                        hide_popup(app);
                    }
                }
                WindowEvent::Moved(pos) if label.starts_with("widget-") => {
                    let app = window.app_handle();
                    let store = app.state::<Store>();
                    let id = &label[7..];
                    {
                        let mut s = store.state.lock().unwrap();
                        if !s.settings.dock {
                            if let Some(w) = s.widgets.iter_mut().find(|w| w.id == id) {
                                w.x = Some(pos.x);
                                w.y = Some(pos.y);
                            }
                        }
                    }
                    save_soon(app);
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            crate::commands::widgets::get_state,
            crate::commands::settings::floating_monitors,
            crate::commands::settings::floating_visible,
            library::clip_access,
            library::clip_manage,
            library::export_config,
            library::import_config,
            library::open_data_folder,
            crate::commands::system::companion_visible,
            crate::commands::system::optimize_ram,
            crate::commands::system::is_elevated,
            crate::commands::system::window_preview,
            crate::commands::system::notify_twitch_live,
            crate::commands::clipping::open_clips_page,
            crate::commands::widgets::reorder_widget,
            crate::commands::widgets::move_widget,
            crate::commands::widgets::set_widget_enabled,
            sounds::play_ui_sound,
            crate::commands::system::get_metrics,
            crate::commands::system::metrics_history,
            crate::commands::widgets::create_widget,
            crate::commands::widgets::update_widget,
            crate::commands::widgets::set_dock_width,
            crate::commands::widgets::delete_widget,
            crate::commands::settings::set_settings,
            crate::commands::settings::windows_taskbar_theme,
            crate::commands::settings::windows_appearance,
            crate::commands::settings::background_palette,
            crate::commands::settings::set_window_material,
            crate::commands::settings::get_autostart,
            crate::commands::settings::set_autostart,
            crate::popup::open_popup,
            crate::popup::close_popup,
            crate::popup::popup_hold,
            #[cfg(windows)]
            crate::taskbar_host::taskbar_set_widths,
            #[cfg(windows)]
            crate::taskbar_host::taskbar_log,
            #[cfg(windows)]
            crate::taskbar_host::taskbar_fit,
            #[cfg(windows)]
            crate::taskbar_host::taskbar_look,
            crate::popup::popup_request_close,
            crate::popup::popup_close_if_away,
            crate::commands::widgets::dock_now,
            crate::commands::widgets::set_widget_side,
            crate::commands::widgets::edit_widget,
            crate::commands::widgets::show_hub_window,
            crate::commands::launch::launch,
            crate::commands::launch::launch_many,
            crate::commands::launch::inspect_path,
            crate::commands::launch::scan_apps,
            crate::commands::settings::import_image,
            crate::commands::launch::running_windows_list,
            crate::commands::launch::running_window_action,
            crate::commands::system::open_start_menu,
            #[cfg(windows)]
            crate::commands::system::glass_backdrop,
            #[cfg(windows)]
            crate::commands::system::glass_taskbar_pins,
            #[cfg(windows)]
            crate::commands::system::glass_autohide,
            #[cfg(windows)]
            crate::commands::system::glass_region,
            #[cfg(windows)]
            crate::commands::system::glass_overflow,
            #[cfg(windows)]
            crate::commands::system::glass_quick,
            #[cfg(windows)]
            crate::commands::system::glass_jump_list,
            #[cfg(windows)]
            crate::commands::system::glass_close_jump,
            #[cfg(windows)]
            crate::commands::system::glass_network,
            #[cfg(windows)]
            crate::commands::system::glass_preview,
            crate::commands::system::end_task,
            crate::commands::system::shell_key,
            crate::commands::system::http_get,
            crate::commands::system::twitch_account,
            crate::commands::system::twitch_sign_in,
            crate::commands::system::twitch_sign_in_wait,
            crate::commands::system::twitch_sign_in_cancel,
            crate::commands::system::twitch_sign_out,
            crate::commands::system::twitch_channel,
            crate::updates::check_update,
            crate::updates::install_update,
            crate::update_reminder::snooze_update,
            crate::bug_report::create_bug_report,
            crate::commands::clipping::open_folder,
            crate::commands::clipping::default_dir,
            crate::commands::clipping::list_monitors,
            crate::commands::clipping::list_audio,
            crate::commands::clipping::replay_start,
            crate::commands::clipping::capture_caps,
            crate::commands::clipping::replay_toggle_mute,
            crate::commands::clipping::replay_set_muted,
            crate::commands::clipping::replay_set_volume,
            crate::library::trim_clip,
            crate::commands::settings::list_actions,
            crate::commands::settings::run_action,
            crate::commands::settings::obs_status,
            crate::commands::settings::obs_test,
            crate::commands::settings::obs_set_volume,
            crate::commands::settings::remote_status,
            crate::commands::settings::remote_new_key,
            #[cfg(windows)]
            crate::commands::settings::companion_preview,
            crate::commands::settings::chat_open,
            crate::commands::settings::chat_set_on_top,
            crate::commands::settings::twitch_chat_auth,
            crate::commands::settings::twitch_chat_badges,
            crate::commands::settings::twitch_followed_live,
            crate::commands::settings::twitch_mod_action,
            crate::commands::settings::twitch_chat_command,
            crate::commands::settings::twitch_user_emotes,
            crate::commands::settings::twitch_viewers,
            crate::commands::clipping::replay_stop,
            crate::commands::clipping::replay_status,
            crate::commands::clipping::list_clips,
            crate::commands::clipping::save_clip,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let dir = handle.path().app_data_dir()?;
            state::migrate_old_data_dir(&dir);
            fs::create_dir_all(dir.join("icons")).ok();
            fs::create_dir_all(dir.join("images")).ok();
            icons::install_scripts(&dir);
            app.manage(Store::load(&dir));
            twitch::init(&dir);

            let (locked, widgets) = {
                let store = handle.state::<Store>();
                let s = store.state.lock().unwrap();
                (s.settings.locked, s.widgets.clone())
            };
            let autostart_on = crate::commands::settings::restore_autostart(&handle);

            // â”€â”€ System tray â”€â”€
            let lock_item = CheckMenuItemBuilder::with_id("lock", "Lock widget positions")
                .checked(locked)
                .build(app)?;
            let startup_item =
                CheckMenuItemBuilder::with_id("startup", "Launch at Windows startup")
                    .checked(autostart_on)
                    .build(app)?;
            let menu = MenuBuilder::new(app)
                .item(&MenuItemBuilder::with_id("hub", "Open Home page").build(app)?)
                .item(&MenuItemBuilder::with_id("settings", "Settings").build(app)?)
                .item(&MenuItemBuilder::with_id("add", "Add New Widgetâ€¦").build(app)?)
                .item(&MenuItemBuilder::with_id("clip-save", "Save clip").build(app)?)
                .item(&MenuItemBuilder::with_id("clip-stop", "Disable clipping").build(app)?)
                .item(&MenuItemBuilder::with_id("redock", "Restore taskbar widgets").build(app)?)
                .item(&MenuItemBuilder::with_id("bug", "Report a bugâ€¦").build(app)?)
                .separator()
                .item(&lock_item)
                .item(&startup_item)
                .separator()
                .item(&MenuItemBuilder::with_id("quit", "Exit Snowâ€™s Widgets").build(app)?)
                .build()?;
            let tray = TrayIconBuilder::new()
                .icon(tauri::image::Image::new(TRAY_ICON, 32, 32))
                .tooltip(APP_NAME)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "hub" => show_hub(app),
                    "settings" => {
                        show_hub(app);
                        let _ = app.emit_to("hub", "open-settings", ());
                    }
                    "add" => {
                        show_hub(app);
                        let _ = app.emit_to("hub", "open-add", ());
                    }
                    "redock" => request_dock(app),
                    "clip-save" => {
                        let app = app.clone();
                        std::thread::spawn(move || {
                            if let Err(e) = save_clip_with_sound(&app) {
                                eprintln!("[tray] {e}");
                            }
                        });
                    }
                    "clip-stop" => {
                        std::thread::spawn(|| {
                            capture::replay_stop();
                            sounds::play("stop");
                        });
                    }
                    "lock" => {
                        let checked = app
                            .state::<TrayHandles>()
                            .lock
                            .is_checked()
                            .unwrap_or(false);
                        let mut s = app.state::<Store>().state.lock().unwrap().settings.clone();
                        s.locked = checked;
                        apply_settings(app, s);
                    }
                    "startup" => {
                        let checked = app
                            .state::<TrayHandles>()
                            .startup
                            .is_checked()
                            .unwrap_or(false);
                        let m = app.autolaunch();
                        let _ = if checked { m.enable() } else { m.disable() };
                        crate::commands::settings::remember_autostart(app, checked);
                        emit_changed(app);
                    }
                    "quit" => quit_app(app),
                    "bug" => {
                        if bug_report::create_bug_report(app.clone()).is_ok() {
                            let _ = std::process::Command::new("explorer.exe")
                                .arg("https://github.com/Sn5i/Snows-Widgets/issues/new")
                                .spawn();
                        }
                    }
                    "update-install" => {
                        update_reminder::open_update(app);
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = updates::install_update(app).await;
                        });
                    }
                    "update-later" => {
                        let version = update_reminder::offered_version(app);
                        if !version.is_empty() {
                            update_reminder::snooze(app, &version, update_reminder::now_unix());
                        }
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_hub(tray.app_handle());
                    }
                })
                .build(app)?;
            app.manage(TrayHandles {
                lock: lock_item,
                startup: startup_item,
                tray,
                menu,
                update_version: std::sync::Mutex::new(String::new()),
                install_item: std::sync::Mutex::new(None),
            });

            // Shared AppBar HWND is the only registered shell window.
            create_popup(&handle)?;
            WebviewWindowBuilder::new(
                &handle,
                "appbar",
                WebviewUrl::App("index.html?view=appbar".into()),
            )
            .title("Snow AppBar")
            .decorations(false)
            // Transparent so the Glass bar can show frosted glass; the Snow bar paints its own
            // solid background, so it looks the same as before.
            .transparent(true)
            .shadow(false)
            .resizable(false)
            .skip_taskbar(true)
            .focused(false)
            .visible(false)
            .inner_size(800.0, 32.0)
            .build()?;
            // The Floating Bar window is created only when it is used (layout::sync_floating),
            // so people with the docked bar don't keep a second hidden WebView around.
            #[cfg(windows)]
            appbar::install(&handle).map_err(std::io::Error::other)?;
            #[cfg(windows)]
            crate::taskbar_host::install(&handle);
            #[cfg(windows)]
            if let Err(e) = companion::install(&handle) {
                appbar::layout_note(&handle, &format!("COMPANION install failed: {e}"));
            }
            sync_layout(&handle);
            let monitor_app = handle.clone();
            std::thread::spawn(move || {
                let pending = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                while !EXITING.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(400));
                    let enabled = {
                        let store = monitor_app.state::<Store>();
                        let s = store.state.lock().unwrap();
                        s.settings.bar() == crate::state::BarMode::Floating
                            && s.widgets.iter().any(|w| w.enabled)
                    };
                    if enabled && !pending.swap(true, Ordering::AcqRel) {
                        let a = monitor_app.clone();
                        let flag = pending.clone();
                        if monitor_app
                            .run_on_main_thread(move || {
                                if !EXITING.load(Ordering::SeqCst) {
                                    let s = a.state::<Store>().state.lock().unwrap().clone();
                                    sync_floating(&a, &s);
                                }
                                flag.store(false, Ordering::Release);
                            })
                            .is_err()
                        {
                            pending.store(false, Ordering::Release);
                        }
                    }
                }
            });
            register_hotkeys(&handle);
            metrics::start(handle.clone());
            obs::start(&handle);
            remote::start(&handle);
            #[cfg(windows)]
            memory::start_auto(handle.clone());
            webview_memory::start(handle.clone());
            theme_watch::start(handle.clone());
            #[cfg(not(debug_assertions))]
            updates::check_in_background(handle.clone());
            let show_on_start = {
                let store = handle.state::<Store>();
                let state = store.state.lock().unwrap();
                !state.settings.start_minimized || !state.settings.animation_choice_made
            };
            if widgets.is_empty() || show_on_start {
                show_hub(&handle);
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Snow's Widgets")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                #[cfg(windows)]
                {
                    widget_extras::shutdown();
                    companion::shutdown();
                    appbar::shutdown();
                    crate::taskbar_host::shutdown();
                }
                capture::replay_stop();
            }
        });
}
