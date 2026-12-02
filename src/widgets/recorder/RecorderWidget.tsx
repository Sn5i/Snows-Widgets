import PixelIcon from "../common/PixelIcon";
import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../../lib/api";
import type { ReplayStatus } from "../../lib/types";
import type { WidgetProps } from "../types";
import Tile from "../common/Tile";
import { norm, type RecorderConfig } from "./types";

export const POPUP = { w: 328, h: 460 };

export default function RecorderWidget(props: WidgetProps<RecorderConfig>) {
  const cfg = norm(props.instance.config);
  const [status, setStatus] = useState<ReplayStatus | null>(null);
  useEffect(() => {
    // Fast only when it shows something that moves: audio meters while clipping (0.5 s).
    // Clipping on without meters: 1 s (the buffered seconds in the tooltip). Off: 3 s.
    let active = true;
    let timer = 0;
    const poll = async () => {
      let next = 3000;
      try {
        const s = await api.replayStatus();
        if (!active) return;
        setStatus(s);
        if (s?.saving) next = 500;
        else if (s?.running) next = cfg.showMeters ? 500 : 1000;
      } catch {
        /* preserve last known state */
      }
      if (active) {
        window.clearTimeout(timer);
        timer = window.setTimeout(poll, next);
      }
    };
    void poll();
    // Clipping on/off and saves (any window, shortcut or Stream Deck) refresh the tile at once.
    const off = listen("replay-changed", () => {
      window.clearTimeout(timer);
      void poll();
    });
    return () => {
      active = false;
      window.clearTimeout(timer);
      void off.then((u) => u());
    };
  }, [cfg.showMeters]);
  // Deliberately no replayStart() on component mount or Windows startup.
  return (
    <Tile
      {...props}
      popup={POPUP}
      title={`Clipping · ${status?.saving ? "Saving clip" : status?.running ? `${Math.min(status.elapsed, status.seconds)} / ${status.seconds}s buffered` : "Off"}`}
    >
      <div className="relative flex h-full w-full items-center justify-center">
        {cfg.showMeters && status?.running && status.meters?.length > 0 ? (
          <div className="flex h-6 items-end gap-0.5" aria-label="Audio meters">
            {status.meters.map((m, i) => (
              <div
                title={`${m.name}: ${m.db.toFixed(1)} dBFS`}
                key={i}
                className="relative h-full w-1 rounded bg-snow-ink/15 overflow-hidden"
              >
                <div
                  className="absolute bottom-0 w-full bg-emerald-400"
                  style={{ height: `${Math.max(0, Math.min(100, ((m.db + 60) / 60) * 100))}%` }}
                />
              </div>
            ))}
          </div>
        ) : (
          <PixelIcon name="recorder" size={24} />
        )}
        {status?.running && (
          <div className="absolute bottom-0 inset-x-1 h-[2px] bg-snow-ink/15" aria-hidden="true">
            <div
              className="h-full bg-emerald-400"
              style={{
                width: `${Math.min(100, Math.max(0, (100 * status.elapsed) / Math.max(1, status.seconds)))}%`,
              }}
            />
          </div>
        )}
        <span
          className={`absolute bottom-1 right-1 h-2 w-2 rounded-full ${status?.saving ? "bg-amber-400" : status?.running ? "bg-emerald-400" : "bg-zinc-500"}`}
        />
      </div>
    </Tile>
  );
}
