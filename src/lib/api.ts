import { invoke } from "@tauri-apps/api/core";
import type {
  ActionInfo,
  CompanionPreview,
  AppState,
  ObsStatus,
  RemoteStatus,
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
  CaptureCaps,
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
  companionPreview: () => invoke<CompanionPreview>("companion_preview"),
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
      // v0.9: which taskbar zone the widget is in (null outside the taskbar)
      zone: new URLSearchParams(location.search).get("zone"),
    });
  },
  setWidgetEnabled: (id: string, enabled: boolean) => invoke<void>("set_widget_enabled", { id, enabled }),
  reorderWidget: (id: string, direction: number) => invoke<void>("reorder_widget", { id, direction }),
  /** Drop a tile: move widget `id` to where widget `target` is (one save). */
  moveWidget: (id: string, target: string) => invoke<void>("move_widget", { id, target }),
  closePopup: () => invoke<void>("close_popup"),
  popupRequestClose: () => invoke<void>("popup_request_close"),
  popupCloseIfAway: () => invoke<void>("popup_close_if_away"),
  /** Snow's Chat: keep the popup open while the message box has unsent text. */
  popupHold: (hold: boolean) => invoke<void>("popup_hold", { hold }),
  /** v0.9 taskbar zones: every chip's CSS width and the display scale. */
  taskbarSetWidths: (items: [string, number][], dpr: number) =>
    invoke<void>("taskbar_set_widths", { items, dpr }),
  taskbarLog: (msg: string) => invoke<void>("taskbar_log", { msg }),
  taskbarFit: (zone: string) => invoke<[string[], string[]]>("taskbar_fit", { zone }),
  taskbarLook: () => invoke<{ light: boolean; transparent: boolean }>("taskbar_look"),
  setWidgetSide: (id: string, side: "left" | "right") => invoke<void>("set_widget_side", { id, side }),

  dockNow: () => invoke<void>("dock_now"),
  editWidget: (id: string, intent?: string) => invoke<void>("edit_widget", { id, intent }),
  showHub: () => invoke<void>("show_hub_window"),

  launch: (target: string, admin = false) => invoke<void>("launch", { target, admin }),
  launchMany: (items: LaunchItem[], delayMs: number) => invoke<void>("launch_many", { items, delayMs }),
  inspectPath: (path: string) => invoke<Inspected>("inspect_path", { path }),
  scanApps: () => invoke<ScannedApp[]>("scan_apps"),
  runningWindows: () => invoke<AppWindow[]>("running_windows_list"),
  /** Glass bar Start button: opens the real Windows Start menu. */
  openStartMenu: () => invoke<void>("open_start_menu"),
  /** Glass bar: open a Windows panel by its shortcut (quick settings, notifications, tray) or change volume. */
  shellKey: (kind: "start" | "quick" | "notify" | "tray" | "overflow" | "volup" | "voldown") => invoke<void>("shell_key", { kind }),
  /** Glass bar: the apps pinned to the Windows taskbar, in its order. */
  glassTaskbarPins: () =>
    invoke<{ lnk: string; target: string; name: string; iconPath: string | null; aumid: string }[]>("glass_taskbar_pins"),
  /** Glass bar: a picture of the desktop behind the bar (a JPEG in app data), or null. */
  /** Glass bar auto-hide: read (no argument) or set Windows' "Automatically hide the taskbar". */
  /** Glass bar: where the dock's pills are (window pixels), for auto-hide's dock-only look. */
  glassRegion: (rects: [number, number, number, number][]) => invoke<void>("glass_region", { rects }),
  /** Glass bar: live previews of these windows above the app button (window pixels); none hides them. */
  glassPreview: (hwnds: string[], button: [number, number, number, number] | null) =>
    invoke<void>("glass_preview", { hwnds, button }),
  /** Close an app at once (its whole process tree), like "End task" on the Windows taskbar. */
  endTask: (pids: number[]) => invoke<void>("end_task", { pids }),
  /** Glass bar ^: open Windows' hidden icons right above this button (window pixels). */
  glassOverflow: (button: [number, number, number, number]) => invoke<void>("glass_overflow", { button }),
  glassQuick: (button: [number, number, number, number]) => invoke<void>("glass_quick", { button }),
  glassJumpList: (names: string[], paths: string[], button: [number, number, number, number]) =>
    invoke<boolean>("glass_jump_list", { names, paths, button }),
  /** Glass bar: close an app's right-click menu if it is still open. */
  glassCloseJump: () => invoke<void>("glass_close_jump"),
  glassNetwork: () => invoke<{ kind: "wifi" | "ethernet" | "none"; signal: number }>("glass_network"),
  glassAutohide: (on?: boolean) => invoke<boolean>("glass_autohide", { on: on ?? null }),
  glassBackdrop: () =>
    invoke<{ path: string; pad: number; bar: [number, number, number, number] } | null>("glass_backdrop"),
  windowAction: (hwnd: string, pid: number, action: "activate" | "minimize" | "close") =>
    invoke<void>("running_window_action", { hwnd, pid, action }),
  httpGet: (url: string) => invoke<string>("http_get", { url }),
  checkUpdate: () => invoke<UpdateInfo | null>("check_update"),
  /** Downloads, installs and restarts the app. */
  installUpdate: () => invoke<void>("install_update"),
  /** "Later" on the update banner: no new-version notification for a day. */
  snoozeUpdate: () => invoke<void>("snooze_update"),
  /** Zips the logs (user name removed) on the Desktop; returns the zip's path. */
  createBugReport: () => invoke<string>("create_bug_report"),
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
  captureCaps: () => invoke<CaptureCaps>("capture_caps"),
  /** Mute / unmute one audio source of a Clipping widget (saved, and live while clipping). */
  replayToggleMute: (widgetId: string, device: string) =>
    invoke<boolean>("replay_toggle_mute", { widgetId, device }),
  /** Live only, while clipping: mute audio device number `index` (settings save it separately). */
  replaySetMuted: (index: number, on: boolean) => invoke<boolean[]>("replay_set_muted", { index, on }),
  /** Volume of one audio source in clips (0-150 %): saved, and live while clipping. */
  replaySetVolume: (widgetId: string, device: string, percent: number) =>
    invoke<void>("replay_set_volume", { widgetId, device, percent }),
  /** Lossless trim to "<name> (trim).mp4". Returns [new path, real start in seconds]. */
  trimClip: (path: string, start: number, end: number) =>
    invoke<[string, number]>("trim_clip", { path, start, end }),
  saveClip: () => invoke<string>("save_clip"),
  openClipsPage: () => invoke<void>("open_clips_page"),
  /** Actions for the Shortcuts page and Remote control. */
  listActions: () => invoke<ActionInfo[]>("list_actions"),
  runAction: (action: string) => invoke<string>("run_action", { action }),
  obsStatus: () => invoke<ObsStatus>("obs_status"),
  /** OBS mixer: volume of one OBS audio source in dB (-100 = silent, 0 = full). */
  obsSetVolume: (name: string, db: number) => invoke<void>("obs_set_volume", { name, db }),
  /** Settings › Connections › OBS › Test connection */
  obsTest: (port: number, password: string) => invoke<string>("obs_test", { port, password }),
  remoteStatus: () => invoke<RemoteStatus>("remote_status"),
  remoteNewKey: () => invoke<string>("remote_new_key"),
  /** Open Snow's Chat (on `channel`, or the last one). */
  chatOpen: (channel?: string) => invoke<void>("chat_open", { channel: channel ?? null }),
  chatSetOnTop: (on: boolean) => invoke<void>("chat_set_on_top", { on }),
  /** Twitch login for chat; rejects "not-connected" when signed out. */
  twitchChatAuth: () =>
    invoke<{ login: string; token: string; canType: boolean; canMod: boolean; full: boolean }>(
      "twitch_chat_auth",
    ),
  /** Snow's Chat mod tools (Twitch checks you are a mod of that channel). */
  twitchChatCommand: (roomId: string, text: string) =>
    invoke<string>("twitch_chat_command", { roomId, text }),
  twitchUserEmotes: (roomId: string) => invoke<[string, string, string][]>("twitch_user_emotes", { roomId }),
  twitchModAction: (
    action: "delete" | "timeout" | "ban" | "unban",
    roomId: string,
    userId?: string,
    messageId?: string,
    seconds?: number,
  ) => invoke<void>("twitch_mod_action", { action, roomId, userId, messageId, seconds }),
  /** Viewer count, and the chatter list when you're the streamer or a mod. */
  twitchViewers: (login: string, roomId: string) =>
    invoke<{ live: boolean; viewers: number | null; chatters: string[] | null; chatterTotal: number | null }>(
      "twitch_viewers",
      { login, roomId },
    ),
  twitchChatBadges: (roomId: string) => invoke<Record<string, string>>("twitch_chat_badges", { roomId }),
  twitchFollowedLive: () => invoke<string[]>("twitch_followed_live"),
  importImage: (src: string) => invoke<string>("import_image", { src }),
};
