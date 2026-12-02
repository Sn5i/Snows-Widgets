import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api } from "../../lib/api";
import { glassStyle } from "../../lib/glass";
import { useMetrics } from "../../lib/useMetrics";
import type { WidgetProps } from "../types";
import Strip, { dockWidthFor, level } from "./Strip";
import { POPUP_SIZE, MENU_SIZE } from "./layout";
import type { MetricId, MetricsConfig } from "./types";
import { hoverOpens, inBarWindow } from "../common/bar";

/**
 * Metrics tile. Docks at the far left of the taskbar. Hover a metric to see which apps use
 * the most CPU / GPU / RAM; right-click for the menu; drag to move it (docked: snaps back).
 */
export default function MetricsWidget({ instance, settings }: WidgetProps<MetricsConfig>) {
  const { id, config } = instance;
  const docked = settings.dock;
  const m = useMetrics();
  const width = dockWidthFor(config.items.length);

  // last ~40 seconds of values for the little graphs
  const [history, setHistory] = useState<Partial<Record<MetricId, number[]>>>({});
  useEffect(() => {
    if (!m) return;
    setHistory((h) => {
      const next: Partial<Record<MetricId, number[]>> = {};
      for (const k of config.items) {
        const v = level(k, m);
        if (v == null) {
          next[k] = [];
          continue;
        }
        const arr = [...(h[k] ?? []), Math.min(100, Math.max(0, v))];
        next[k] = arr.slice(-40);
      }
      return next;
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [m]);

  // Tell Rust how wide this tile wants to be on the taskbar.
  useEffect(() => {
    api.setDockWidth(id, width).catch(() => {});
  }, [id, width]);

  const [openId, setOpenId] = useState<string | null>(null);
  const isOpen = useRef(false);
  isOpen.current = openId === id;
  const lastKind = useRef("");
  const hovered = useRef<MetricId | null>(null);
  const enterTimer = useRef<number | undefined>(undefined);
  const leaveTimer = useRef<number | undefined>(undefined);
  const down = useRef<{ x: number; y: number } | null>(null);
  const settingsRef = useRef(settings);
  settingsRef.current = settings;

  useEffect(() => {
    const p = listen<string | null>("popup-state", (e) => setOpenId(e.payload));
    return () => {
      p.then((u) => u());
    };
  }, []);

  useEffect(
    () => () => {
      window.clearTimeout(enterTimer.current);
      window.clearTimeout(leaveTimer.current);
    },
    [],
  );

  const openKind = (kind: string) =>
    api
      .openPopup(id, kind, POPUP_SIZE.w, POPUP_SIZE.h + (kind.startsWith("gpu") ? 42 : 0), false, false)
      .catch(() => {});

  const onCellEnter = (kind: MetricId) => {
    window.clearTimeout(leaveTimer.current);
    // In the taskbar a click opens the details (the tooltip shows the numbers on hover).
    if (!hoverOpens(settingsRef.current)) {
      hovered.current = kind;
      return;
    }
    if (isOpen.current && lastKind.current === kind) return;
    window.clearTimeout(enterTimer.current);
    enterTimer.current = window.setTimeout(() => {
      lastKind.current = kind;
      openKind(kind);
    }, 150);
  };

  const onLeave = () => {
    window.clearTimeout(enterTimer.current);
    window.clearTimeout(leaveTimer.current);
    if (!hoverOpens(settingsRef.current)) return; // the taskbar host closes taskbar popups
    leaveTimer.current = window.setTimeout(() => {
      api.popupCloseIfAway().catch(() => {});
    }, 300);
  };

  const onMove = async (e: React.MouseEvent) => {
    const d = down.current;
    if (!d || e.buttons !== 1) return;
    if (Math.hypot(e.clientX - d.x, e.clientY - d.y) > 5) {
      down.current = null;
      window.clearTimeout(enterTimer.current);
      api.popupRequestClose().catch(() => {});
      if (!inBarWindow()) await getCurrentWindow().startDragging();
    }
  };

  const pad = docked ? 0 : 8;

  return (
    <div className="h-full w-full" style={{ padding: pad }} onContextMenu={(e) => e.preventDefault()}>
      <div
        className={`snow-taskbar-tile h-full w-full cursor-default ${docked ? "snow-docked" : ""} ${openId === id ? "snow-open" : ""}`}
        style={{ borderRadius: 10, ...glassStyle(config, 0, docked) }}
        onMouseDown={(e) => {
          if (e.button === 0 && !settingsRef.current.locked) down.current = { x: e.clientX, y: e.clientY };
        }}
        onMouseUp={() => (down.current = null)}
        onMouseMove={onMove}
        onMouseLeave={onLeave}
        onClick={() => {
          if (hoverOpens(settingsRef.current)) return;
          const kind = hovered.current ?? config.items[0];
          if (!kind) return;
          if (isOpen.current && lastKind.current === kind) api.popupRequestClose().catch(() => {});
          else {
            lastKind.current = kind;
            openKind(kind);
          }
        }}
        onContextMenu={(e) => {
          e.preventDefault();
          window.clearTimeout(enterTimer.current);
          lastKind.current = "menu";
          api.openPopup(id, "menu", MENU_SIZE.w, MENU_SIZE.h).catch(() => {});
        }}
      >
        <Strip config={config} m={m} history={history} onCellEnter={onCellEnter} />
      </div>
    </div>
  );
}
