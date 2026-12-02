import { defaultLook, type LookConfig } from "../common/look";

/** Clipping widget settings. Recorded by the Snow Engine (our libobs helpers). */
export interface RecorderConfig extends LookConfig {
  videoDir: string;
  fps: number;
  resolution: ClipResolution;
  audioDevices: string[];
  audioGains?: Record<string, number>;
  experimentalMixer?: boolean;
  knownAudio: string[];
  separateTracks: boolean;
  mixedTrack: boolean;
  showMeters: boolean;
  recMonitors: number[];
  replayEnabled: boolean; // legacy. Clipping starts ONLY by clicking Start
  replaySeconds: number;
  clipHotkey: string;
  /** optional global shortcut that turns clipping on or off */
  toggleHotkey?: string;
  audioDevice?: string;
  /** v0.8 output settings */
  quality?: ClipQualityLevel;
  customMbps?: number;
  encoder?: ClipEncoder;
  codec?: ClipCodec;
  container?: "mp4" | "mkv";
  /** audio sources left out of clips (same strings as audioDevices) */
  mutedDevices?: string[];
  /** optional shortcut per audio source that mutes / unmutes it */
  muteHotkeys?: Record<string, string>;
  /** rename saved clips after the game in front, e.g. "VALORANT 2026-11-28 21-49-07.mp4" */
  nameAfterGame?: boolean;
}

/** 0 = the monitor's own size */
export type ClipResolution = 0 | 720 | 1080 | 1440;
export type ClipQualityLevel = "low" | "medium" | "high" | "custom";
export type ClipEncoder = "auto" | "amd" | "nvidia" | "intel" | "cpu";
export type ClipCodec = "h264" | "hevc" | "av1";

export const RESOLUTIONS: ClipResolution[] = [720, 1080, 1440, 0];
export const FRAME_RATES = [15, 30, 60, 120];
export const QUALITY_LEVELS: ClipQualityLevel[] = ["low", "medium", "high", "custom"];
export const ENCODERS: ClipEncoder[] = ["auto", "amd", "nvidia", "intel", "cpu"];
export const CODECS: ClipCodec[] = ["h264", "hevc", "av1"];

/** One click for low-end PCs: 720p · 30 FPS · Low · Auto · H.264 */
export const PERFORMANCE_MODE: Partial<RecorderConfig> = {
  resolution: 720,
  fps: 30,
  quality: "low",
  encoder: "auto",
  codec: "h264",
};
export const isPerformanceMode = (c: RecorderConfig) =>
  c.resolution === 720 && c.fps === 30 && c.quality === "low" && c.encoder === "auto" && c.codec === "h264";

export const resolutionLabel = (r: number) => (r === 0 ? "Native" : `${r}p`);

/** Recorded size for a choice on a monitor (never upscales). Mirrors output.rs `output_size`. */
export function outputSize(resolution: number, monW: number, monH: number): [number, number] {
  const even = (v: number) => Math.max(2, v) & ~1;
  if (resolution === 0) return [even(monW), even(monH)];
  for (const [h, w] of [
    [1440, 2560],
    [1080, 1920],
    [720, 1280],
  ]) {
    if (h <= resolution && h <= monH) return [w, h];
  }
  return [even(monW), even(monH)];
}

/** Video bitrate in kbps. Mirrors output.rs `bitrate_kbps` (Medium = 0.7's bitrates). */
export function bitrateKbps(quality: string, w: number, h: number, fps: number, customMbps: number) {
  if (quality === "custom") return Math.max(2, Math.min(80, customMbps)) * 1000;
  const medium =
    w === 1280 && h === 720
      ? 10000
      : w === 1920 && h === 1080
        ? 20000
        : w === 2560 && h === 1440
          ? 30000
          : (20000 * w * h) / (1920 * 1080);
  const fpsFactor = fps <= 15 ? 0.6 : fps <= 60 ? 1 : 1.5;
  const level = quality === "low" ? 0.5 : quality === "high" ? 1.5 : 1;
  return Math.max(2000, Math.min(80000, Math.round((medium * fpsFactor * level) / 500) * 500));
}

export function clipQuality(resolution: number, fps: number) {
  return `${resolutionLabel(resolution)} · ${fps} FPS`;
}

export const CLIP_DURATIONS = [30, 60, 120, 180, 240, 300, 420, 480, 540];

export const defaultRecorderConfig = (): RecorderConfig => ({
  ...defaultLook({ bg: "#171824", border: "#5c6b91", accent: "#a5b4fc", text: "#ffffff", opacity: 0.65 }),
  videoDir: "",
  fps: 30,
  resolution: 1080,
  audioDevices: [],
  knownAudio: [],
  separateTracks: true,
  mixedTrack: true,
  showMeters: false,
  recMonitors: [],
  replayEnabled: false,
  replaySeconds: 30,
  clipHotkey: "Ctrl+Alt+C",
  toggleHotkey: "",
  quality: "medium",
  customMbps: 20,
  encoder: "auto",
  codec: "h264",
  container: "mp4",
  mutedDevices: [],
  muteHotkeys: {},
  nameAfterGame: true,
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
  if (!RESOLUTIONS.includes(m.resolution)) m.resolution = 1080;
  if (!FRAME_RATES.includes(m.fps)) m.fps = 30;
  if (!QUALITY_LEVELS.includes(m.quality as ClipQualityLevel)) m.quality = "medium";
  const mbps = Number(m.customMbps);
  m.customMbps = Number.isFinite(mbps) ? Math.round(Math.max(2, Math.min(80, mbps))) : 20;
  if (!ENCODERS.includes(m.encoder as ClipEncoder)) m.encoder = "auto";
  if (!CODECS.includes(m.codec as ClipCodec)) m.codec = "h264";
  if (m.container !== "mkv") m.container = "mp4";
  if (!Array.isArray(c.mutedDevices)) m.mutedDevices = [];
  if (!c.muteHotkeys || typeof c.muteHotkeys !== "object" || Array.isArray(c.muteHotkeys)) m.muteHotkeys = {};
  if (typeof c.nameAfterGame !== "boolean") m.nameAfterGame = true;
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
  // Since v0.8 both helpers are the same Snow Engine: always use the one with per-source volume.
  experimentalMixer: true,
  audioGains: c.audioDevices.map((n) => {
    const v = c.audioGains?.[n];
    return typeof v === "number" && Number.isFinite(v) ? Math.round(Math.max(0, Math.min(150, v))) : 100;
  }),
  mixedTrack: c.mixedTrack,
  monitors: c.recMonitors,
  quality: c.quality,
  customMbps: c.customMbps,
  encoder: c.encoder,
  codec: c.codec,
  container: c.container,
  muted: c.audioDevices.map((d) => (c.mutedDevices ?? []).includes(d)),
  nameAfterGame: c.nameAfterGame !== false,
});
