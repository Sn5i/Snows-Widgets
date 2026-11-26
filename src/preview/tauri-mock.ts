// Design preview only (npm run preview:design). Stands in for @tauri-apps/* so the real Hub
// renders in a normal browser with demo data. Never part of the app build.
/* eslint-disable @typescript-eslint/no-explicit-any */

const query = new URLSearchParams(location.search);
const GiB = 1024 ** 3;

const folder = (id: string, name: string, emoji: string, apps: string[]) => ({
  id,
  type: "folder",
  name,
  w: 64,
  h: 64,
  enabled: true,
  config: {
    emoji,
    showOpenAll: true,
    hotkey: "",
    openAllHotkey: "",
    apps: apps.map((a, i) => ({ id: `${id}${i}`, name: a, target: a, kind: "file" })),
  },
});

const state: any = {
  settings: {
    theme: query.get("theme") ?? "system",
    animations: true,
    animationChoiceMade: query.get("welcome") !== "1",
    soundsEnabled: true,
    soundVolume: 25,
    soundEvents: ["start", "stop", "error", "live"],
    startMinimized: true,
    backgroundImage: query.get("bg") === "1" ? "/preview-bg.jpg" : null,
    backgroundDim: 55,
    backgroundBlur: 0,
    closeBehavior: "tray",
    customWidgetStyles: false,
    hideInFullscreen: true,
    locked: true,
    layer: "top",
    openAllDelayMs: 200,
    dock: true,
    undockedMode: "floating",
    floatingMonitor: "",
    floatingEdge: "top",
    floatingAlignment: "center",
    floatingGap: 8,
    appbarHeight: 32,
    appbarTheme: "snow",
    twitchSide: "right",
    appbarAlignment: "center",
    startCompanion: true,
    companionSlots: {},
    dockOffset: 6,
    dockLeftOffset: 6,
  },
  widgets: [
    {
      id: "metrics",
      type: "metrics",
      name: "Metrics",
      w: 64,
      h: 64,
      enabled: true,
      config: { items: ["cpu", "gpu", "ram"] },
    },
    { id: "ram", type: "ram", name: "RAM Optimizer", w: 64, h: 64, enabled: true, config: {} },
    { id: "running", type: "running", name: "Running apps", w: 64, h: 64, enabled: true, config: {} },
    {
      id: "recorder",
      type: "recorder",
      name: "Clipping",
      w: 64,
      h: 64,
      enabled: true,
      config: { replaySeconds: 60, videoDir: "" },
    },
    folder("f1", "Gaming", "game", ["Discord", "Spotify", "VALORANT"]),
    folder("f2", "Streaming", "twitch", ["OBS Studio", "Twitch", "Discord"]),
    folder("f3", "AI", "star", ["ChatGPT", "Claude"]),
    { id: "tw", type: "twitch", name: "Jynxzi", w: 64, h: 64, enabled: true, config: { channel: "Jynxzi" } },
  ],
};

const handlers: Record<string, (args: any) => any> = {
  get_state: () => state,
  get_autostart: () => true,
  twitch_account: () => ({ available: true, connected: false, login: null }),
  windows_appearance: () => ({
    appsLight: query.get("light") === "1",
    systemLight: query.get("light") === "1",
    accent: query.get("accent") ?? "#e81123",
    transparency: query.get("mica") === "1",
  }),
  background_palette: () => ({ base: "#5a6478", accent: "#7fb4ff", light: query.get("light") === "1" }),
  list_clips: () =>
    [
      "VALORANT 2026-11-24 21-49-07.mp4",
      "ARC Raiders 2026-11-23 23-12-40.mp4",
      "VALORANT 2026-11-23 20-31-55.mp4",
    ].map((name, i) => ({
      name,
      path: `C:/Clips/${name}`,
      bytes: (40 + i * 9) * 1048576,
      modified: 1795592947 - i * 86400,
    })),
  replay_status: () => ({
    running: false,
    resolution: 1440,
    fps: 60,
    error: null,
    seconds: 60,
    elapsed: 0,
    frames: 0,
    lagged: 0,
    skipped: 0,
    cpu: 0,
    ram: 0,
    saving: false,
    meters: [],
  }),
  get_metrics: () => ({
    cpu: 11,
    ramPct: 37,
    ramUsedGb: 11.4,
    ramTotalGb: 31.1,
    gpu: 2,
    cpuTemp: null,
    gpuTemp: null,
    lhm: false,
    topCpu: [],
    topGpu: [],
    topMem: [{ name: "chrome", value: 1.7 * GiB }],
  }),
  metrics_history: () => [],
  floating_monitors: () => [],
  default_dir: () => "C:/Users/Snow/Videos/Snow's Widgets",
  clip_access: (a) => a.path,
  is_elevated: () => false,
};

export async function invoke<T>(cmd: string, args: any = {}): Promise<T> {
  const handler = handlers[cmd];
  return (handler ? handler(args) : undefined) as T;
}
export const convertFileSrc = (path: string) => path;
const noop = async (..._args: any[]): Promise<any> => undefined;
export async function listen<T = any>(_event: string, _cb: (e: { payload: T }) => void) {
  return () => {};
}
export const emit = noop;
const windowStub: any = new Proxy({}, { get: (_t, k) => (k === "label" ? "hub" : async () => () => {}) });
export const getCurrentWindow = (): any => windowStub;
export const getCurrentWebview = (): any => windowStub;
export const ask = async () => false;
export const open = async (): Promise<any> => null;
export const save = async (): Promise<any> => null;
export const message = noop;
