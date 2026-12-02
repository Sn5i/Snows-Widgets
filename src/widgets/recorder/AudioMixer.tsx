import { useEffect, useRef, useState } from "react";
import { api } from "../../lib/api";
import { audioLabel, type RecorderConfig } from "./types";

/**
 * Mute + volume for each audio source in clips. Works live while clipping and is saved.
 * Used by the Clipping popup and its Start Companion panel.
 */
export default function AudioMixer({
  widgetId,
  config,
  compact = false,
}: {
  widgetId: string;
  config: RecorderConfig;
  compact?: boolean;
}) {
  // Shown right away; the saved settings follow a moment later.
  const [muted, setMuted] = useState<string[]>(config.mutedDevices ?? []);
  const [gains, setGains] = useState<Record<string, number>>(config.audioGains ?? {});
  const [note, setNote] = useState("");
  const timers = useRef<Record<string, number>>({});
  const savedMuted = JSON.stringify(config.mutedDevices ?? []);
  const savedGains = JSON.stringify(config.audioGains ?? {});
  useEffect(() => setMuted(JSON.parse(savedMuted)), [savedMuted]);
  useEffect(() => setGains(JSON.parse(savedGains)), [savedGains]);

  if (config.audioDevices.length === 0)
    return <p className="text-xs opacity-60">No audio sources. Pick them in Clipping settings › Audio.</p>;

  const toggle = async (device: string) => {
    try {
      const on = await api.replayToggleMute(widgetId, device);
      setMuted((m) => (on ? [...m.filter((d) => d !== device), device] : m.filter((d) => d !== device)));
    } catch (e) {
      setNote(String(e));
    }
  };
  const volume = (device: string, pct: number) => {
    setGains((g) => ({ ...g, [device]: pct }));
    // Send at most ~12 times a second while the slider moves.
    window.clearTimeout(timers.current[device]);
    timers.current[device] = window.setTimeout(
      () => void api.replaySetVolume(widgetId, device, pct).catch((e) => setNote(String(e))),
      80,
    );
  };

  return (
    <div className={`${compact ? "space-y-1" : "space-y-2"} text-xs`}>
      {config.audioDevices.map((d) => {
        const m = muted.includes(d);
        const v = gains[d] ?? 100;
        return (
          <div key={d} className="flex items-center gap-2">
            <button
              className={`w-12 shrink-0 rounded-md px-1.5 py-1 text-[11px] font-medium ${m ? "bg-rose-500/25 text-rose-200" : "bg-snow-ink/10 hover:bg-snow-ink/20"}`}
              aria-pressed={m}
              title={m ? "Muted in clips. Click to unmute." : "Mute in clips"}
              onClick={() => void toggle(d)}
            >
              {m ? "Muted" : "Mute"}
            </button>
            <span
              className={`w-24 shrink-0 truncate ${m ? "line-through opacity-50" : ""}`}
              title={audioLabel(d)}
            >
              {audioLabel(d)}
            </span>
            <input
              aria-label={`${audioLabel(d)} volume in clips`}
              className="min-w-0 flex-1"
              type="range"
              min={0}
              max={150}
              step={5}
              value={v}
              disabled={m}
              onChange={(e) => volume(d, Number(e.target.value))}
              onDoubleClick={() => volume(d, 100)}
            />
            <span className="w-9 shrink-0 text-right tabular-nums">{v}%</span>
          </div>
        );
      })}
      {note && (
        <p className="truncate opacity-75" title={note}>
          {note}
        </p>
      )}
    </div>
  );
}
