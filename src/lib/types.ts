export type Layer = "top" | "normal" | "bottom";

export interface Settings {
  theme: "light" | "dark" | "system" | "windows" | "windows-dark" | "windows-light" | "background";
  animations: boolean;
  animationChoiceMade: boolean;
  soundsEnabled?: boolean;
  soundVolume?: number;
  soundEvents?: string[];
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
  /** dock widgets on the Windows taskbar, left of the Start button */
  dock: boolean;
  undockedMode: "floating" | "hidden";
  floatingMonitor: string;
  floatingEdge: "top" | "bottom" | "left" | "right";
  floatingAlignment: "left" | "center" | "right";
  floatingGap: number;
  appbarHeight: number;
  appbarTheme: "snow" | "windows";
  twitchSide?: "left" | "right";
  appbarAlignment: "left" | "center" | "right";
  startCompanion: boolean;
  companionSlots: Record<string, string>;
  /** gap (px) between your last taskbar app and the first docked folder */
  dockOffset: number;
  /** distance (px) from the taskbar's left edge for far-left widgets (Metrics) */
  dockLeftOffset: number;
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
  dockZone?: "apps" | "left" | null;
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
  resolution?: 1080 | 1440;
  audioDevices: string[];
  experimentalMixer?: boolean;
  audioGains?: number[];
  separateTracks: boolean;
  mixedTrack: boolean;
  monitors: number[];
}

export interface ReplayStatus {
  running: boolean;
  resolution: 1080 | 1440;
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
