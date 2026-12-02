import { useEffect, useState } from "react";
import { api } from "../lib/api";
import type { ReplayStatus, WidgetInstance } from "../lib/types";
import { audioLabel, clipQuality, norm, recOpts } from "../widgets/recorder/types";
export default function CaptureControls({ widgets }: { widgets: WidgetInstance[] }) {
  const options = widgets.filter((w) => w.type === "recorder" && w.enabled !== false);
  const [id, setId] = useState("");
  const selected = options.find((w) => w.id === id) ?? options[0];
  const [status, setStatus] = useState<ReplayStatus | null>(null),
    [busy, setBusy] = useState(false),
    [error, setError] = useState(""),
    // mute shown right away after a click; the saved settings follow a moment later
    [mutedNow, setMutedNow] = useState<string[] | null>(null);
  useEffect(() => {
    let alive = true,
      pending = false;
    const poll = async () => {
      if (!alive || pending || document.hidden) return;
      pending = true;
      try {
        const s = await api.replayStatus();
        if (alive) setStatus(s);
      } catch (e) {
        if (alive) setError(String(e));
      } finally {
        pending = false;
      }
    };
    void poll();
    const t = window.setInterval(poll, 1500);
    document.addEventListener("visibilitychange", poll);
    return () => {
      alive = false;
      clearInterval(t);
      document.removeEventListener("visibilitychange", poll);
    };
  }, []);
  const act = async (fn: () => Promise<unknown>) => {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      await fn();
      setStatus(await api.replayStatus());
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  if (!selected && !status?.running) return null;
  const c = selected ? norm(selected.config) : null;
  const quality = status?.running
    ? clipQuality(status.resolution, status.fps)
    : c
      ? clipQuality(c.resolution, c.fps)
      : null;
  const mutedList = mutedNow ?? c?.mutedDevices ?? [];
  const toggleMute = async (device: string) => {
    if (!selected) return;
    try {
      const on = await api.replayToggleMute(selected.id, device);
      const rest = mutedList.filter((d) => d !== device);
      setMutedNow(on ? [...rest, device] : rest);
    } catch (e) {
      setError(String(e));
    }
  };
  return (
    <section className="snow-card space-y-3">
      <h2 className="snow-display text-lg">Clipping controls</h2>
      <p className="text-sm opacity-70">
        {status?.running
          ? `Active · ${Math.min(status.elapsed, status.seconds)} / ${status.seconds}s buffered`
          : "Off · starts only when you enable it"}
      </p>
      {quality && <p className="text-xs opacity-75">{quality}</p>}
      {options.length > 1 && (
        <select
          aria-label="Capture configuration"
          value={selected?.id ?? ""}
          disabled={busy || !!status?.running}
          onChange={(e) => setId(e.target.value)}
        >
          {options.map((w) => (
            <option key={w.id} value={w.id}>
              {w.name}
            </option>
          ))}
        </select>
      )}
      <div className="flex flex-wrap gap-2">
        <button
          className="snow-action"
          disabled={busy || !status || (!status.running && !c)}
          onClick={() =>
            void act(() =>
              status?.running
                ? api.replayStop()
                : c
                  ? api.replayStart(recOpts(c), c.replaySeconds)
                  : Promise.reject(Error("No clipping widget")),
            )
          }
        >
          {status?.running ? "Stop clipping" : "Enable clipping"}
        </button>
        <button
          className="snow-action"
          disabled={busy || !status?.running || status.saving || status.elapsed < 3}
          onClick={() => void act(api.saveClip)}
        >
          Save clip
        </button>
      </div>
      {c && c.audioDevices.length > 0 && (
        <div className="flex flex-wrap items-center gap-1.5" aria-label="Audio in clips">
          <span className="text-xs opacity-60">Audio:</span>
          {c.audioDevices.map((n) => {
            const muted = mutedList.includes(n);
            return (
              <button
                key={n}
                className={`max-w-[12rem] truncate rounded-full px-2.5 py-1 text-xs ${muted ? "bg-rose-500/20 text-rose-300 line-through" : "bg-snow-ink/10 hover:bg-snow-ink/20"}`}
                aria-pressed={muted}
                title={
                  muted
                    ? `${audioLabel(n)}: muted in clips. Click to unmute.`
                    : `Mute ${audioLabel(n)} in clips`
                }
                onClick={() => void toggleMute(n)}
              >
                {audioLabel(n)}
              </button>
            );
          })}
        </div>
      )}
      {(error || status?.error) && <p className="text-sm text-red-400">{error || status?.error}</p>}
    </section>
  );
}
