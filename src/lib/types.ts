export type Layer = "top" | "normal" | "bottom";
export type BarMode = "taskbar" | "snowbar" | "glass" | "floating" | "hidden";

export interface Settings {
  /** v0.9: always "snow" (older values are migrated on load). */
  theme: "snow" | "background";
  animations: boolean;
  animationChoiceMade: boolean;
  soundsEnabled?: boolean;
  soundVolume?: number;
  soundEvents?: string[];
  /** What shows when a clip is saved: Snow card above the bar, Windows notification, or nothing. */
  clipNotify?: "card" | "windows" | "off";
  startMinimized: boolean;
  backgroundImage: string | null;
  backgroundDim: number;
  backgroundBlur: number;
  closeBehavior: "tray" | "exit";
  customWidgetStyles: boolean;
  hideInFullscreen: boolean;
  locked: boolean;
  layer: Layer;
  openAllDelayMs: number;
  /** v0.9: where the widgets live (Settings → Bar). */
  barMode: BarMode;
  /** v0.9: never offer the Snow bar when the taskbar is full. */
  crowdedNeverAsk?: boolean;
  /** mirror of barMode: true when widgets are drawn as bar tiles (taskbar or Snow bar) */
  dock: boolean;
  undockedMode: "floating" | "hidden";
  floatingMonitor: string;
  floatingEdge: "top" | "bottom" | "left" | "right";
  floatingAlignment: "left" | "center" | "right";
  floatingGap: number;
  /** Floating Bar length: 0 = fitted to the tiles, 100 = the whole screen edge. */
  floatingLength?: number;
  appbarHeight: number;
  appbarTheme: "snow" | "windows";
  twitchSide?: "left" | "right";
  appbarAlignment: "left" | "center" | "right";
  /** Glass bar: one centred bar (default) or split into three pills. */
  glassLayout?: "one" | "split";
  /** Glass bar tint for the dock and its popups. */
  glassDarkness?: "clear" | "normal" | "dark";
  /** Glass bar app icon size. */
  glassIconSize?: "small" | "medium" | "large";
  startCompanion: boolean;
  companionSlots: Record<string, string>;
  /** gap (px) between your last taskbar app and the first docked folder */
  dockOffset: number;
  /** distance (px) from the taskbar's left edge for far-left widgets (Metrics) */
  dockLeftOffset: number;
  /** "Later" on the update reminder (managed by the app). */
  updateSnooze?: { version: string; untilUnix: number } | null;
  /** App version whose "What's new" was seen ("" = none yet). */
  lastSeenVersion?: string;
  /** v0.8 Shortcuts page: app-wide action id -> keys (widget shortcuts live in widget configs) */
  shortcuts?: Record<string, string>;
  obs?: { enabled: boolean; port: number; password: string };
  /** Remote control: local HTTP listener for Stream Deck buttons and scripts. */
  remote?: { enabled: boolean; port: number; key: string };
  /** Home page zoom in percent (80..150) */
  appZoom?: number;
  /** Companion panel (widget id) -> [x, y] in thousandths of the screen */
  companionPositions?: Record<string, [number, number]>;
  /** widgets shown around Start, in order (one panel each, max 8) */
  companionWidgets?: string[] | null;
  /** Start shape per Companion panel (widget type -> shape); missing = automatic or dragged */
  companionShapes?: Record<string, CompanionShape>;
  /** Windows shows the Phone Link panel beside Start: the Companion keeps clear of it */
  companionPhoneLink?: boolean;
  /** app language (texts from the Translations word list) */
  language?: "en" | "ar";
}

/** OBS link status (src-tauri/src/obs.rs). */
export interface ObsStatus {
  enabled: boolean;
  connected: boolean;
  error: string | null;
  streaming: boolean;
  streamSecs: number;
  recording: boolean;
  recordPaused: boolean;
  recordSecs: number;
  replayActive: boolean;
  scene: string;
  scenes: string[];
  /** OBS's audio mixer */
  audio: ObsAudio[];
}

export interface ObsAudio {
  name: string;
  muted: boolean;
  /** dB: 0 = full, -100 = silent */
  db: number;
}

/** Remote control listener status (src-tauri/src/remote.rs). */
export interface RemoteStatus {
  listening: boolean;
  port: number | null;
  error: string | null;
}

/** Settings › Companion sketch geometry, in physical pixels of the main display. */
export interface CompanionPreview {
  screen: [number, number];
  barTop: number;
  /** left, top, right, bottom */
  menu: [number, number, number, number];
  /** true once Start was opened and measured; false = estimated */
  measured: boolean;
  /** pieces of Start when measured: the menu and the phone panel beside it (Phone Link) */
  parts?: [number, number, number, number][];
  /** where panel i goes now: shape, automatic spot or dragged spot (null = no room) */
  panels: ([number, number, number, number] | null)[];
  /** Start shapes you can drop a panel on: [shape, rect] */
  zones: [CompanionShape, [number, number, number, number]][];
}

export type CompanionShape =
  | "long-left"
  | "short-left-top"
  | "short-left-bottom"
  | "long-right"
  | "short-right-top"
  | "short-right-bottom"
  | "above";

/** One Snow action (Shortcuts page, Remote control). */
export interface ActionInfo {
  id: string;
  label: string;
  group: string;
}

/** Generic widget instance. `config` is owned by the widget module (see src/widgets). */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export interface WidgetInstance<C = any> {
  enabled?: boolean;
  id: string;
  type: string;
  name: string;
  x?: number | null;
  y?: number | null;
  /** window size, logical px (the tile size when docked) */
  w: number;
  h: number;
  freeW?: number | null;
  freeH?: number | null;
  /** "apps" (right after the taskbar apps, default) or "left" (far-left of the taskbar) */
  dockZone?: "left" | "right" | null;
  /** docked width in px, reported by the widget itself */
  dockW?: number | null;
  config: C;
}

export interface AppState {
  settings: Settings;
  widgets: WidgetInstance[];
}

export interface Inspected {
  name: string;
  kind: "file" | "url";
  iconPath: string | null;
}

export interface ScannedApp {
  name: string;
  target: string;
  kind: string;
  iconPath: string | null;
}

export interface LaunchItem {
  target: string;
  admin: boolean;
}

export interface TopApp {
  name: string;
  value: number;
}

/** Live numbers sampled by the Rust side once per second (see src-tauri/src/metrics.rs). */
export interface MetricsSnapshot {
  cpu: number;
  ramPct: number;
  ramUsedGb: number;
  ramTotalGb: number;
  gpu: number | null;
  gpu3d?: number | null;
  gpuCodec?: number | null;
  cpuTemp: number | null;
  gpuTemp: number | null;
  /** LibreHardwareMonitor's web server answered */
  lhm: boolean;
  /** % of total CPU */
  topCpu: TopApp[];
  /** % GPU engine utilisation */
  topGpu: TopApp[];
  /** bytes */
  topMem: TopApp[];
}

export interface AppWindow {
  hwnd: string;
  pid: number;
  title: string;
  path: string;
  name: string;
  iconPath: string | null;
  /** The app id Windows groups the window under ("" if none). */
  aumid?: string;
  active: boolean;
  minimized: boolean;
}

export interface Monitor {
  index: number;
  /** number shown in Windows display settings */
  number: number;
  name: string;
  x: number;
  y: number;
  w: number;
  h: number;
  primary: boolean;
}

export interface RecOpts {
  dir: string;
  fps: number;
  resolution?: 0 | 720 | 1080 | 1440;
  audioDevices: string[];
  experimentalMixer?: boolean;
  audioGains?: number[];
  separateTracks: boolean;
  mixedTrack: boolean;
  monitors: number[];
  quality?: "low" | "medium" | "high" | "custom";
  customMbps?: number;
  encoder?: "auto" | "amd" | "nvidia" | "intel" | "cpu";
  codec?: "h264" | "hevc" | "av1";
  container?: "mp4" | "mkv";
  muted?: boolean[];
  nameAfterGame?: boolean;
}

/** What this PC's Snow Engine can record with (from the device scan). */
export interface CaptureCaps {
  vendor: number;
  encoders: string[];
  brands: ("amd" | "nvidia" | "intel" | "cpu")[];
  codecs: ("h264" | "hevc" | "av1")[];
}

export interface ReplayStatus {
  running: boolean;
  /** recorded height (720, 1080, 1440, or the monitor's own) */
  resolution: number;
  fps: number;
  error: string | null;
  seconds: number;
  elapsed: number;
  frames: number;
  lagged: number;
  skipped: number;
  cpu: number;
  ram: number;
  saving: boolean;
  meters: { name: string; db: number }[];
  /** libobs H.264 encoder in use while clipping, and why it was chosen. */
  encoder?: string | null;
  encoderReason?: string | null;
  /** one flag per audio device while clipping (true = muted) */
  muted?: boolean[];
}

/** Result of one RAM Optimizer run (see src-tauri/src/memory.rs). */
/** Twitch account used for the official API (see src-tauri/src/twitch.rs). */
export interface TwitchAccount {
  /** This build has a Twitch Client ID, so signing in is possible. */
  available: boolean;
  connected: boolean;
  login: string | null;
}

export interface TwitchDeviceCode {
  userCode: string;
  verificationUri: string;
  expiresIn: number;
}

/** One channel as reported by the official Twitch API. */
export interface TwitchChannelInfo {
  found: boolean;
  live: boolean;
  viewers: number | null;
  startedAt: string | null;
  title: string | null;
  category: string | null;
  avatar: string | null;
  followers: number | null;
}

/** A newer release found by the updater (see src-tauri/src/updates.rs). */
export interface UpdateInfo {
  version: string;
  notes: string | null;
}

export interface OptimizeResult {
  freedBytes: number;
  trimmedProcesses: number;
  deepCleaned: boolean;
  usedBefore: number;
  usedAfter: number;
}

/** Windows personalization the "Match Windows" themes follow (see src-tauri/src/appearance.rs). */
export interface WindowsAppearance {
  appsLight: boolean;
  systemLight: boolean;
  accent: string | null;
  transparency: boolean;
}

/** Colors taken from the background photo, for the "Match background" theme. */
export interface Palette {
  base: string;
  accent: string;
  light: boolean;
}
