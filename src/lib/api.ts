import { invoke } from "@tauri-apps/api/core";
import type {
  AppState,
  AppWindow,
  Inspected,
  LaunchItem,
  MetricsSnapshot,
  OptimizeResult,
  UpdateInfo,
  TwitchAccount,
  TwitchChannelInfo,
  TwitchDeviceCode,
  Palette,
  WindowsAppearance,
  Monitor,
  RecOpts,
  ReplayStatus,
  ScannedApp,
  Settings,
  WidgetInstance,
} from "./types";

/** Thin typed wrapper over the Rust commands. */
export const api = {
  playUiSound: (event: "button" | "popup") => invoke<void>("play_ui_sound", { event }),
  floatingVisible: () => invoke<boolean>("floating_visible"),
  floatingMonitors: () => invoke<{ name: string; width: number; height: number }[]>("floating_monitors"),
  clipAccess: (path: string) => invoke<string>("clip_access", { path }),
  clipManage: (path: string, action: "rename" | "delete", name?: string) =>
    invoke<string | null>("clip_manage", { path, action, name }),
  exportConfig: (path: string) => invoke<void>("export_config", { path }),
  importConfig: (path: string) => invoke<void>("import_config", { path }),
  openDataFolder: () => invoke<void>("open_data_folder"),
  listClips: (dir: string) =>
    invoke<{ name: string; path: string; bytes: number; modified: number }[]>("list_clips", { dir }),
  windowPreview: (
    request: { hwnd: string; pid: number; rect: [number, number, number, number] } | null,
    sequence: number,
  ) => invoke<void>("window_preview", { request, sequence }),
  notifyTwitch: (channel: string, viewers: number | null, test = false) =>
    invoke<void>("notify_twitch_live", { channel, viewers, test }),
  companionVisible: (slot: number) => invoke<boolean>("companion_visible", { slot }),
  getState: () => invoke<AppState>("get_state"),
  createWidget: (widget: WidgetInstance) => invoke<void>("create_widget", { widget }),
  updateWidget: (id: string, name?: string, config?: unknown) =>
    invoke<void>("update_widget", { id, name, config }),
  deleteWidget: (id: string) => invoke<void>("delete_widget", { id }),
  /** a widget tells Rust how wide it wants to be on the taskbar (logical px) */
  setDockWidth: (id: string, width: number) => invoke<void>("set_dock_width", { id, width }),
  metricsHistory: () => invoke<MetricsSnapshot[]>("metrics_history"),
  /** Free RAM now; `deep` also clears the standby cache (administrator only). */
  optimizeRam: (deep: boolean) => invoke<OptimizeResult>("optimize_ram", { deep }),
  isElevated: () => invoke<boolean>("is_elevated"),
  getMetrics: () => invoke<MetricsSnapshot | null>("get_metrics"),
  setSettings: (settings: Settings) => invoke<void>("set_settings", { settings }),
  windowsTaskbarTheme: () => invoke<{ light: boolean; accent: string | null }>("windows_taskbar_theme"),
  windowsAppearance: () => invoke<WindowsAppearance>("windows_appearance"),
  backgroundPalette: (path: string) => invoke<Palette>("background_palette", { path }),
  /** Mica ("mica") or nothing ("none") behind the calling window. */
  setWindowMaterial: (material: "mica" | "none") => invoke<void>("set_window_material", { material }),
  getAutostart: () => invoke<boolean>("get_autostart"),
  setAutostart: (enabled: boolean) => invoke<boolean>("set_autostart", { enabled }),

  // shared popup window (hover drawer / right-click menu)
  openPopup: (id: string, kind: string, width: number, height: number, rename = false, activate = true) => {
    const tile = Array.from(document.querySelectorAll<HTMLElement>("[data-snow-widget]")).find(
      (e) => e.dataset.snowWidget === id,
    );
    const r = tile?.getBoundingClientRect();
    return invoke<void>("open_popup", {
      id,
      kind,
      width,
      height,
      rename,
      activate,
      anchor: r ? [r.x, r.y, r.width, r.height] : null,
    });
  },
  setWidgetEnabled: (id: string, enabled: boolean) => invoke<void>("set_widget_enabled", { id, enabled }),
  reorderWidget: (id: string, direction: number) => invoke<void>("reorder_widget", { id, direction }),
  closePopup: () => invoke<void>("close_popup"),
  popupRequestClose: () => invoke<void>("popup_request_close"),
  popupCloseIfAway: () => invoke<void>("popup_close_if_away"),

  dockNow: () => invoke<void>("dock_now"),
  editWidget: (id: string, intent?: string) => invoke<void>("edit_widget", { id, intent }),
  showHub: () => invoke<void>("show_hub_window"),

  launch: (target: string, admin = false) => invoke<void>("launch", { target, admin }),
  launchMany: (items: LaunchItem[], delayMs: number) => invoke<void>("launch_many", { items, delayMs }),
  inspectPath: (path: string) => invoke<Inspected>("inspect_path", { path }),
  scanApps: () => invoke<ScannedApp[]>("scan_apps"),
  runningWindows: () => invoke<AppWindow[]>("running_windows_list"),
  windowAction: (hwnd: string, pid: number, action: "activate" | "minimize" | "close") =>
    invoke<void>("running_window_action", { hwnd, pid, action }),
  httpGet: (url: string) => invoke<string>("http_get", { url }),
  checkUpdate: () => invoke<UpdateInfo | null>("check_update"),
  /** Downloads, installs and restarts the app. */
  installUpdate: () => invoke<void>("install_update"),
  twitchAccount: () => invoke<TwitchAccount>("twitch_account"),
  /** Gets a code and opens twitch.tv/activate; then await twitchSignInWait(). */
  twitchSignIn: () => invoke<TwitchDeviceCode>("twitch_sign_in"),
  twitchSignInWait: () => invoke<TwitchAccount>("twitch_sign_in_wait"),
  twitchSignInCancel: () => invoke<void>("twitch_sign_in_cancel"),
  twitchSignOut: () => invoke<void>("twitch_sign_out"),
  /** Rejects with "not-connected" when no account is signed in. */
  twitchChannel: (login: string, followers: boolean) =>
    invoke<TwitchChannelInfo>("twitch_channel", { login, followers }),
  openFolder: (path: string) => invoke<void>("open_folder", { path }),
  defaultDir: (kind: "video" | "picture") => invoke<string>("default_dir", { kind }),
  listMonitors: () => invoke<Monitor[]>("list_monitors"),
  listAudio: () => invoke<string[]>("list_audio"),
  replayStart: (opts: RecOpts, seconds: number) => invoke<void>("replay_start", { opts, seconds }),
  replayStop: () => invoke<void>("replay_stop"),
  replayStatus: () => invoke<ReplayStatus>("replay_status"),
  saveClip: () => invoke<string>("save_clip"),
  importImage: (src: string) => invoke<string>("import_image", { src }),
};
