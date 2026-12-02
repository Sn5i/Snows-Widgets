import { useEffect, useRef, useState } from "react";
import { api } from "../../lib/api";
import type { ObsAudio } from "../../lib/types";

/** OBS's fader goes from silent to 0 dB; below -60 dB we show "-inf" like OBS. */
const MIN_DB = -60;
const label = (db: number) => (db <= MIN_DB ? "-inf" : `${db.toFixed(1)} dB`);

/**
 * OBS's audio mixer: mute + volume for every OBS audio source, live both ways (a change in OBS
 * shows here within a second). Used by the OBS popup and its Start Companion panel.
 */
export default function ObsMixer({ audio, compact = false }: { audio: ObsAudio[]; compact?: boolean }) {
  // Slider values while you drag (OBS's own value comes back with the next status).
  const [dragging, setDragging] = useState<Record<string, number>>({});
  const [note, setNote] = useState("");
  const timers = useRef<Record<string, number>>({});
  useEffect(() => () => Object.values(timers.current).forEach((t) => window.clearTimeout(t)), []);

  if (audio.length === 0) return <p className="opacity-60">No OBS audio sources.</p>;

  const setDb = (name: string, db: number) => {
    setDragging((d) => ({ ...d, [name]: db }));
    window.clearTimeout(timers.current[name]);
    timers.current[name] = window.setTimeout(() => {
      void api
        .obsSetVolume(name, db <= MIN_DB ? -100 : db)
        .catch((e) => setNote(String(e)))
        .finally(() =>
          window.setTimeout(
            () =>
              setDragging((d) => {
                const n = { ...d };
                delete n[name];
                return n;
              }),
            1200,
          ),
        );
    }, 80);
  };
  const toggle = (name: string) => void api.runAction(`obs.mute:${name}`).catch((e) => setNote(String(e)));

  return (
    <div className={compact ? "space-y-1" : "space-y-1.5"}>
      {audio.map((a) => {
        const db = dragging[a.name] ?? Math.max(MIN_DB, a.db);
        return (
          <div key={a.name} className="flex items-center gap-2">
            <button
              className={`w-12 shrink-0 rounded-md px-1.5 py-1 text-[11px] font-medium ${a.muted ? "bg-rose-500/25 text-rose-200" : "bg-snow-ink/10 hover:bg-snow-ink/20"}`}
              aria-pressed={a.muted}
              title={a.muted ? `${a.name} is muted in OBS. Click to unmute.` : `Mute ${a.name} in OBS`}
              onClick={() => toggle(a.name)}
            >
              {a.muted ? "Muted" : "Mute"}
            </button>
            <span
              className={`w-24 shrink-0 truncate ${a.muted ? "line-through opacity-50" : ""}`}
              title={a.name}
            >
              {a.name}
            </span>
            <input
              aria-label={`${a.name} volume in OBS`}
              className="min-w-0 flex-1"
              type="range"
              min={MIN_DB}
              max={0}
              step={0.5}
              value={db}
              onChange={(e) => setDb(a.name, Number(e.target.value))}
              onDoubleClick={() => setDb(a.name, 0)}
            />
            <span className="w-14 shrink-0 text-right tabular-nums">{label(db)}</span>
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
