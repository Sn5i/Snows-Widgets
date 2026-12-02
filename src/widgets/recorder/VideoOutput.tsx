import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import type { CaptureCaps, Monitor } from "../../lib/types";
import {
  CODECS,
  ENCODERS,
  FRAME_RATES,
  PERFORMANCE_MODE,
  QUALITY_LEVELS,
  RESOLUTIONS,
  bitrateKbps,
  isPerformanceMode,
  outputSize,
  type ClipCodec,
  type ClipEncoder,
  type ClipQualityLevel,
  type RecorderConfig,
} from "./types";

const inputClass =
  "rounded-lg border border-snow-ink/10 bg-zinc-800 px-3 py-2 text-sm outline-none focus:border-indigo-400 disabled:opacity-50";
const card = "rounded-xl border border-zinc-700/80 bg-zinc-800/40 p-4";

const RES_LABEL: Record<number, string> = {
  720: "720p (1280 × 720)",
  1080: "1080p (1920 × 1080)",
  1440: "1440p / 2K (2560 × 1440)",
  0: "Native (your monitor's size)",
};
const QUALITY_LABEL: Record<ClipQualityLevel, string> = {
  low: "Low (smaller files)",
  medium: "Medium (recommended)",
  high: "High (bigger files)",
  custom: "Custom bitrate",
};
const ENCODER_LABEL: Record<ClipEncoder, string> = {
  auto: "Auto (best for this PC)",
  amd: "AMD",
  nvidia: "NVIDIA",
  intel: "Intel",
  cpu: "CPU (x264, uses more CPU)",
};
const CODEC_LABEL: Record<ClipCodec, string> = {
  h264: "H.264 (plays everywhere)",
  hevc: "HEVC / H.265 (smaller)",
  av1: "AV1 (smallest, newer GPUs)",
};

/** Clipping settings > Video: Snow Engine output (size, FPS, quality, encoder, codec, format). */
export default function VideoOutput({
  cfg,
  set,
  monitors,
}: {
  cfg: RecorderConfig;
  set: (patch: Partial<RecorderConfig>) => void;
  monitors: Monitor[];
}) {
  const [caps, setCaps] = useState<CaptureCaps | null>(null);
  const [capsNote, setCapsNote] = useState("Checking what your PC can record with…");
  useEffect(() => {
    let alive = true;
    api
      .captureCaps()
      .then((c) => {
        if (!alive) return;
        setCaps(c);
        setCapsNote("");
      })
      .catch(
        () => alive && setCapsNote("Stop clipping once to check your encoders. All choices stay usable."),
      );
    return () => {
      alive = false;
    };
  }, []);

  const brandOk = (e: ClipEncoder) => e === "auto" || !caps || caps.brands.includes(e);
  const codecOk = (c: ClipCodec) => !caps || caps.codecs.includes(c);

  const mon =
    monitors.find((m) => m.index === cfg.recMonitors[0]) ?? monitors.find((m) => m.primary) ?? monitors[0];
  const [w, h] = outputSize(cfg.resolution, mon?.w ?? 1920, mon?.h ?? 1080);
  const kbps = bitrateKbps(cfg.quality ?? "medium", w, h, cfg.fps, cfg.customMbps ?? 20);
  const mbPerMinute = Math.round(((kbps + 192) * 60) / 8 / 1024);
  const perf = isPerformanceMode(cfg);

  const select = <T extends string | number>(
    label: string,
    value: T,
    options: readonly T[],
    text: (v: T) => string,
    onChange: (v: T) => void,
    ok: (v: T) => boolean = () => true,
  ) => (
    <label className="space-y-1.5 text-xs text-zinc-400">
      {label}
      <select
        className={`${inputClass} block w-full`}
        value={String(value)}
        onChange={(e) => {
          const picked = options.find((o) => String(o) === e.target.value);
          if (picked !== undefined) onChange(picked);
        }}
      >
        {options.map((o) => (
          <option key={String(o)} value={String(o)} disabled={!ok(o)}>
            {text(o)}
            {ok(o) ? "" : " — not on this PC"}
          </option>
        ))}
      </select>
    </label>
  );

  return (
    <div className={card}>
      <div className="mb-3 flex flex-wrap items-center justify-between gap-3">
        <div>
          <h3 className="text-sm font-semibold">Video output · Snow Engine</h3>
          <p className="mt-0.5 text-xs text-zinc-400">
            {w} × {h} · {cfg.fps} FPS · about {(kbps / 1000).toFixed(kbps % 1000 ? 1 : 0)} Mbps · ~
            {mbPerMinute} MB per minute of clip
          </p>
        </div>
        <button
          className={`rounded-lg px-3 py-2 text-sm font-medium transition ${perf ? "bg-emerald-500/20 text-emerald-300 ring-1 ring-emerald-400/40" : "bg-zinc-700 text-zinc-100 hover:bg-zinc-600"}`}
          title="720p · 30 FPS · Low quality · Auto encoder · H.264. Lightest on low-end PCs."
          onClick={() => set(perf ? { resolution: 1080, quality: "medium" } : PERFORMANCE_MODE)}
        >
          {perf ? "Performance mode: on" : "Performance mode"}
        </button>
      </div>
      <div className="grid gap-4 sm:grid-cols-2">
        {select(
          "Resolution",
          cfg.resolution,
          RESOLUTIONS,
          (r) => RES_LABEL[r],
          (resolution) => set({ resolution }),
        )}
        {select(
          "Frame rate",
          cfg.fps,
          FRAME_RATES,
          (f) => `${f} FPS`,
          (fps) => set({ fps }),
        )}
        {select(
          "Quality",
          cfg.quality ?? "medium",
          QUALITY_LEVELS,
          (q) => QUALITY_LABEL[q],
          (quality) => set({ quality }),
        )}
        {select(
          "Format",
          cfg.container ?? "mp4",
          ["mp4", "mkv"] as const,
          (c) => (c === "mp4" ? "MP4 (plays everywhere)" : "MKV (safe if the PC crashes)"),
          (container) => set({ container }),
        )}
        {select(
          "Encoder",
          cfg.encoder ?? "auto",
          ENCODERS,
          (e) => ENCODER_LABEL[e],
          (encoder) => set({ encoder }),
          brandOk,
        )}
        {select(
          "Codec",
          cfg.codec ?? "h264",
          CODECS,
          (c) => CODEC_LABEL[c],
          (codec) => set({ codec }),
          codecOk,
        )}
        {cfg.quality === "custom" && (
          <label className="space-y-1.5 text-xs text-zinc-400">
            Custom bitrate (Mbps, 2 – 80)
            <input
              type="number"
              min={2}
              max={80}
              className={`${inputClass} block w-full`}
              value={cfg.customMbps ?? 20}
              onChange={(e) => set({ customMbps: Math.max(2, Math.min(80, Number(e.target.value) || 20)) })}
            />
          </label>
        )}
      </div>
      <p className="mt-3 text-xs text-zinc-400">
        Restart clipping to apply changes. Snow's Widgets never records bigger than your monitor. HEVC and AV1 make
        smaller files, but some phones and editors can&apos;t play AV1 yet. Trimming in the Clips library
        works on MP4 + H.264 clips.
      </p>
      {capsNote && <p className="mt-1 text-xs text-zinc-500">{capsNote}</p>}
      <p className="mt-1 text-xs text-zinc-500">
        Recorded by the Snow Engine (built on libobs). On Auto it uses your GPU&apos;s encoder (AMD, NVIDIA or
        Intel); without one it records on the CPU. The encoder in use shows in the Clipping popup.
      </p>
    </div>
  );
}
