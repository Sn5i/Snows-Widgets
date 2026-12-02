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
    locked: query.get("unlock") !== "1",
    language: query.get("lang") === "ar" ? "ar" : "en",
    companionWidgets: ["f1", "tw", "running", "recorder", "obs"],
    layer: "top",
    openAllDelayMs: 200,
    // preview-bar.html shows the Floating Bar: ?edge=top|bottom|left|right&length=0..100
    barMode:
      query.get("bar") ??
      (location.pathname.includes("preview-bar") && query.get("floating") !== "0" ? "floating" : "snowbar"),
    dock: !location.pathname.includes("preview-bar") || query.get("floating") === "0",
    undockedMode: "floating",
    floatingMonitor: "",
    floatingEdge: query.get("edge") ?? "top",
    floatingAlignment: query.get("align") ?? "center",
    floatingGap: 8,
    floatingLength: Number(query.get("length") ?? 0),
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
    { id: "obs", type: "obs", name: "OBS", w: 64, h: 64, enabled: true, config: {} },
    {
      id: "sb",
      type: "streamerbot",
      name: "Streamer.bot",
      w: 64,
      h: 64,
      enabled: true,
      config: { actions: ["a1", "a3"] },
    },
    {
      id: "chat",
      type: "chat",
      name: "Chat",
      w: 64,
      h: 64,
      enabled: true,
      config: {
        channel: "jynxzi",
        recent: ["jynxzi", "xqc", "shroud"],
        theme: new URLSearchParams(location.search).get("chatTheme") ?? "match",
      },
    },
  ],
};

/** Give the demo widgets every field a real saved widget has (the preview pages call this). */
export function fillDemoConfigs(defaults: Record<string, () => any>) {
  for (const w of state.widgets) w.config = { ...(defaults[w.type]?.() ?? {}), ...w.config };
}

const handlers: Record<string, (args: any) => any> = {
  // A fresh copy each time, so React sees changes (e.g. tile widths) and redraws.
  get_state: () => ({ ...state, widgets: state.widgets.map((w: any) => ({ ...w })) }),
  set_settings: ({ settings }: any) => {
    state.settings = settings;
  },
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
    muted: [],
  }),
  capture_caps: () => ({
    vendor: 4098,
    encoders: ["h264_texture_amf", "h265_texture_amf", "av1_texture_amf", "obs_x264"],
    brands: ["amd", "cpu"],
    codecs: ["h264", "hevc", "av1"],
  }),
  replay_toggle_mute: () => true,
  list_audio: () => [
    "out:{a}	Headphones (HyperX Cloud III Wireless)",
    "out:{b}	Game (Elgato Virtual Audio)",
    "out:{c}	Music (Elgato Virtual Audio)",
    "in:{d}	Stream Mix (Elgato Virtual Audio)",
    "in:{e}	Wave Mic << (Elgato Virtual Audio)",
  ],
  replay_set_muted: () => [],
  replay_set_volume: () => null,
  list_actions: () => [
    { id: "app.home", label: "Open / close the Home page", group: "App" },
    { id: "ram.optimize", label: "Optimize RAM now", group: "App" },
    { id: "chat.toggle", label: "Open / close Snow's Chat", group: "Chat" },
    { id: "obs.stream", label: "Start / stop streaming", group: "OBS" },
    { id: "obs.record", label: "Start / stop recording", group: "OBS" },
    { id: "obs.replay", label: "Save OBS replay", group: "OBS" },
    { id: "obs.scene:Gameplay", label: "Switch to scene: Gameplay", group: "OBS" },
  ],
  run_action: () => "Done",
  // ?phone=1: PC 2's Start with the Phone Link panel (1920x1080).
  companion_preview: () =>
    new URLSearchParams(location.search).has("phone")
      ? {
          screen: [1920, 1080],
          barTop: 1032,
          menu: [398, 102, 1512, 992],
          measured: true,
          parts: [
            [398, 112, 1230, 976],
            [1236, 112, 1512, 976],
          ],
          panels: [
            [30, 102, 390, 539],
            [30, 547, 390, 984],
            [1520, 102, 1880, 984],
            [398, 8, 1512, 94],
          ],
          zones: [
            ["long-left", [30, 102, 390, 1024]],
            ["long-right", [1520, 102, 1880, 1024]],
            ["above", [398, 8, 1512, 94]],
          ],
        }
      : {
          screen: [2560, 1440],
          barTop: 1392,
          menu: [959, 538, 1601, 1380],
          measured: false,
          parts: [[959, 538, 1601, 1380]],
          panels: [
            [591, 538, 951, 955],
            [591, 963, 951, 1380],
            [1609, 538, 1969, 1380],
            [959, 370, 1601, 530],
            [223, 538, 583, 955],
            [223, 963, 583, 1380],
            [1977, 538, 2337, 955],
            [1977, 963, 2337, 1380],
          ],
          zones: [
            ["long-left", [591, 538, 951, 1380]],
            ["short-left-top", [591, 538, 951, 955]],
            ["short-left-bottom", [591, 963, 951, 1380]],
            ["long-right", [1609, 538, 1969, 1380]],
            ["short-right-top", [1609, 538, 1969, 955]],
            ["short-right-bottom", [1609, 963, 1969, 1380]],
            ["above", [959, 370, 1601, 530]],
          ],
        },
  move_widget: () => null,
  obs_status: () => ({
    enabled: true,
    connected: true,
    error: null,
    streaming: true,
    streamSecs: 3725,
    recording: false,
    recordPaused: false,
    recordSecs: 0,
    replayActive: true,
    scene: "Game",
    scenes: ["Game", "OFF", "N", "Clip"],
    audio: [
      { name: "Desktop Audio", muted: false, db: -7.6 },
      { name: "Mic/Aux", muted: false, db: -2.4 },
      { name: "Discord", muted: false, db: -10.3 },
      { name: "follow", muted: true, db: 0 },
    ],
  }),
  obs_set_volume: () => null,
  obs_test: () => "Connected to OBS 33.0.3",
  sb_status: () => ({
    listening: true,
    listenError: null,
    connected: true,
    error: null,
    actions: [
      { id: "a1", name: "Clip it", group: "Snow" },
      { id: "a2", name: "Hydrate reminder", group: "Snow" },
      { id: "a3", name: "BRB scene", group: "Scenes" },
    ],
  }),
  sb_test: () => "Connected to Streamer.bot · 12 actions",
  sb_new_key: () => "3f9a0c2b7e5d41a8b6c0f2e4d6a8b0c1",
  chat_open: () => null,
  chat_set_on_top: () => null,
  twitch_chat_auth: () => Promise.reject("not-connected"),
  twitch_chat_badges: () => ({}),
  twitch_followed_live: () => [],
  twitch_mod_action: () => null,
  twitch_chat_command: () => "Slow mode on (30 s)",
  twitch_user_emotes: () => [
    ["snowHi", "https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/1.0", "SnowStreams"],
    ["Kappa", "https://static-cdn.jtvnw.net/emoticons/v2/25/default/dark/1.0", "Twitch"],
  ],
  twitch_viewers: () => ({ live: true, viewers: 4213, chatters: null, chatterTotal: null }),
  trim_clip: () => ["C:/Clips/VALORANT 2026-11-24 21-49-07 (trim).mp4", 2],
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
  floating_visible: () => true,
  list_monitors: () => [],
  running_windows_list: () => [],
  default_dir: () => "C:/Users/Snow/Videos/Snow's Widgets",
  clip_access: (a) => a.path,
  is_elevated: () => false,
  // Tiles report the width they need (Metrics, a LIVE timer, a channel name); the real app
  // stores it as dockW and the bar re-lays out. Without this every tile stayed a square.
  set_dock_width: ({ id, width }: { id: string; width: number }) => {
    const w = state.widgets.find((x: any) => x.id === id);
    if (w && w.dockW !== width) {
      w.dockW = width;
      setTimeout(() => fire("state-changed", state), 0);
    }
    return null;
  },
};

export async function invoke<T>(cmd: string, args: any = {}): Promise<T> {
  const handler = handlers[cmd];
  return (handler ? handler(args) : undefined) as T;
}
export const convertFileSrc = (path: string) => path;
const noop = async (..._args: any[]): Promise<any> => undefined;
const listeners = new Map<string, Set<(e: { payload: any }) => void>>();
function fire(event: string, payload: any) {
  listeners.get(event)?.forEach((cb) => cb({ payload }));
}
export async function listen<T = any>(event: string, cb: (e: { payload: T }) => void) {
  if (!listeners.has(event)) listeners.set(event, new Set());
  listeners.get(event)!.add(cb);
  return () => {
    listeners.get(event)?.delete(cb);
  };
}
export const emit = noop;
const windowStub: any = new Proxy({}, { get: (_t, k) => (k === "label" ? "hub" : async () => () => {}) });
export const getCurrentWindow = (): any => windowStub;
export const getCurrentWebview = (): any => windowStub;
export const ask = async () => false;
export const open = async (): Promise<any> => null;
export const save = async (): Promise<any> => null;
export const message = noop;
