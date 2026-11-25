import { defaultLook, type LookConfig } from "../common/look";

/** The legacy config keys are retained so existing user settings and widget IDs survive. */
export interface RecorderConfig extends LookConfig {
  ffmpegPath: string;
  videoDir: string;
  pictureDir: string; // legacy, no longer exposed
  fps: number;
  resolution: ClipResolution;
  audioDevices: string[];
  audioGains?: Record<string, number>;
  experimentalMixer?: boolean;
  knownAudio: string[];
  separateTracks: boolean;
  mixedTrack: boolean;
  showMeters: boolean;
  shotMonitors: number[]; // legacy
  recMonitors: number[];
  encoder: string;
  capture: string;
  replayEnabled: boolean; // legacy. Clipping starts ONLY by clicking Start
  replaySeconds: number;
  clipHotkey: string;
  /** optional global shortcut that turns clipping on or off */
  toggleHotkey?: string;
  audioDevice?: string;
}

export type ClipResolution = 1080 | 1440;

export function clipQuality(resolution: ClipResolution, fps: number) {
  return `${resolution}p · ${fps} FPS`;
}

export const CLIP_DURATIONS = [30, 60, 120, 180, 240, 300, 420, 480, 540];

export const defaultRecorderConfig = (): RecorderConfig => ({
  ...defaultLook({ bg: "#171824", border: "#5c6b91", accent: "#a5b4fc", text: "#ffffff", opacity: 0.65 }),
  ffmpegPath: "",
  videoDir: "",
  pictureDir: "",
  fps: 30,
  resolution: 1080,
  audioDevices: [],
  knownAudio: [],
  separateTracks: true,
  mixedTrack: true,
  showMeters: false,
  shotMonitors: [],
  recMonitors: [],
  encoder: "amf",
  capture: "ddagrab",
  replayEnabled: false,
  replaySeconds: 30,
  clipHotkey: "Ctrl+Alt+C",
  toggleHotkey: "",
});

export function norm(raw: RecorderConfig): RecorderConfig {
  const c = raw || ({} as RecorderConfig);
  const d = defaultRecorderConfig();
  const m = { ...d, ...c };
  if (!Array.isArray(c.audioDevices)) m.audioDevices = c.audioDevice ? [c.audioDevice] : [];
  if (!c.audioGains || typeof c.audioGains !== "object" || Array.isArray(c.audioGains)) m.audioGains = {};
  if (!Array.isArray(c.knownAudio)) m.knownAudio = [];
  if (!Array.isArray(c.recMonitors)) m.recMonitors = [];
  if (typeof c.mixedTrack !== "boolean") m.mixedTrack = true;
  if (!CLIP_DURATIONS.includes(m.replaySeconds)) m.replaySeconds = 30;
  if (m.resolution !== 1440) m.resolution = 1080;
  if (![30, 60].includes(m.fps)) m.fps = 30;
  return m;
}
export const isOutput = (name: string) => name.startsWith("out:");
export const audioLabel = (name: string) =>
  name.includes("\t") ? name.slice(name.indexOf("\t") + 1) : isOutput(name) ? name.slice(4) : name;
export const recOpts = (c: RecorderConfig) => ({
  dir: c.videoDir,
  fps: c.fps,
  resolution: c.resolution,
  audioDevices: c.audioDevices,
  separateTracks: c.separateTracks,
  experimentalMixer: c.experimentalMixer === true,
  audioGains: c.audioDevices.map((n) => {
    const v = c.audioGains?.[n];
    return typeof v === "number" && Number.isFinite(v) ? Math.round(Math.max(0, Math.min(150, v))) : 100;
  }),
  mixedTrack: c.mixedTrack,
  monitors: c.recMonitors,
});
