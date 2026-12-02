import {
  Component,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import { api } from "../lib/api";
import { useAppState } from "../lib/store";
import type { Settings, WidgetInstance } from "../lib/types";
import { registry } from "../widgets/registry";
import PixelIcon from "../widgets/common/PixelIcon";
import { clearDragStyles, startBarDrag, type BarDrag } from "../widgets/barDrag";
import { useDpr, useTaskbarLook, useZoneFit } from "./hooks";
import { tooltipFor } from "./tooltips";
import { listen } from "@tauri-apps/api/event";
import { DRAWER_W, drawerHeight } from "../widgets/folder/layout";
import "./taskbar.css";

// Zone windows have no dev tools in a release build: send script errors to the app log.
window.addEventListener("error", (e) => void api.taskbarLog(`zone error: ${e.message}`).catch(() => {}));
window.addEventListener(
  "unhandledrejection",
  (e) => void api.taskbarLog(`zone rejection: ${String(e.reason)}`).catch(() => {}),
);

/** Chip height (CSS px); the zone window is as tall as the taskbar and centres the chips. */
export const CHIP_H = 40;
export const LOGO_W = 40;
export const MORE_W = 44;
/** Same as the Rust side's PAD_CSS. */
const GAP = 4;

/** Width of a widget's chip in the taskbar (CSS px): as wide as it was in the Snow bar. */
export function chipWidth(w: WidgetInstance): number {
  return Math.max(CHIP_H, w.dockW ?? CHIP_H);
}

/**
 * One taskbar zone (`?view=taskbar&zone=left|right`): the widgets Rust fitted into this side of
 * the Windows taskbar, drawn as chips that look like taskbar buttons.
 */
export default function TaskbarZone({ zone }: { zone: "left" | "right" }) {
  const state = useAppState();
  const dpr = useDpr();
  const look = useTaskbarLook();
  const [ids, more] = useZoneFit(zone);
  const drag = useRef<BarDrag | null>(null);

  // A Folder's shortcut while the folder is folded under "+N": no chip is drawn to hear it, so
  // the zone that holds it opens (or closes) its drawer, anchored to the "+N" chip.
  const latest = useRef({ more, state });
  latest.current = { more, state };
  useEffect(() => {
    let openId: string | null = null;
    const subs = [
      listen<string | null>("popup-state", (e) => {
        openId = e.payload;
      }),
      listen<string>("hotkey", (e) => {
        const { more, state } = latest.current;
        const w = state?.widgets.find((x) => x.id === e.payload);
        if (!w || w.type !== "folder" || !more.includes(w.id)) return;
        if (openId === w.id) void api.popupRequestClose().catch(() => {});
        else
          void api
            .openPopup(w.id, "drawer", DRAWER_W, drawerHeight(w.config?.apps?.length ?? 0))
            .catch(() => {});
      }),
    ];
    return () => subs.forEach((p) => void p.then((u) => u()));
  }, []);

  const enabled = state?.widgets.filter((w) => w.enabled !== false) ?? [];

  // Report every chip's width (both zones send the same list; Rust ignores repeats).
  const widths = JSON.stringify(enabled.map((w) => [w.id, chipWidth(w)]));
  useEffect(() => {
    if (!state) return;
    const items = [...(JSON.parse(widths) as [string, number][]), ["__logo", LOGO_W], ["__more", MORE_W]] as [
      string,
      number,
    ][];
    void api.taskbarSetWidths(items, dpr).catch(() => {});
  }, [widths, dpr, !!state]);

  // After a drop, keep the slid chips where they are until the new order arrives, then reset.
  const order = ids.join();
  useLayoutEffect(() => clearDragStyles(), [order]);

  if (!state) return null;
  const { settings } = state;
  const byId = new Map(enabled.map((w) => [w.id, w]));
  const shown = ids.map((id) => (id === "__logo" ? "__logo" : byId.get(id))).filter(Boolean) as (
    "__logo" | WidgetInstance
  )[];

  return (
    <div
      className="tb-zone"
      data-zone={zone}
      data-light={look.light ? "yes" : undefined}
      data-transparent={look.transparent ? "yes" : undefined}
      style={{ "--tb-chip-h": `${CHIP_H}px`, gap: GAP, paddingInline: GAP / 2 } as CSSProperties}
      onContextMenu={(e) => e.preventDefault()}
    >
      {shown.map((w) =>
        w === "__logo" ? (
          <button
            key="__logo"
            className="tb-chip tb-logo"
            style={{ width: LOGO_W }}
            title="Snow's Widgets"
            aria-label="Open Snow's Widgets"
            onClick={() => void api.showHub()}
          >
            <PixelIcon name="snow" size={20} />
          </button>
        ) : (
          <ChipBoundary key={w.id} id={w.id} kind={w.type} version={JSON.stringify(w.config ?? {})}>
            <WidgetChip w={w} settings={settings} drag={drag} />
          </ChipBoundary>
        ),
      )}
      {more.length > 0 && (
        <button
          className="tb-chip tb-more"
          data-snow-widget={more[0]}
          style={{ width: MORE_W }}
          title={`${more.length} more: ${more.map((id) => byId.get(id)?.name ?? id).join(", ")}`}
          aria-label={`${more.length} more widgets`}
          onClick={() =>
            void api.openPopup(more[0], "more", 320, Math.min(520, 76 + more.length * 96)).catch(() => {})
          }
        >
          +{more.length}
        </button>
      )}
    </div>
  );
}

function WidgetChip({
  w,
  settings,
  drag,
}: {
  w: WidgetInstance;
  settings: Settings;
  drag: { current: BarDrag | null };
}) {
  const C = registry[w.type]?.Component;
  const { tip, onMouseEnter, onMouseLeave } = useTooltip(w);
  if (!C) return null;
  const width = chipWidth(w);
  return (
    <div
      className="tb-chip tb-widget"
      data-snow-widget={w.id}
      data-widget-kind={w.type}
      title={tip}
      onMouseEnter={onMouseEnter}
      onMouseLeave={onMouseLeave}
      style={{ width, flex: `0 0 ${width}px` }}
      onPointerDownCapture={(e) => {
        if (e.button === 0 && !settings.locked)
          startBarDrag(e.nativeEvent, e.currentTarget, w.id, false, GAP, drag);
      }}
    >
      <C instance={{ ...w, w: width, h: CHIP_H }} settings={settings} />
    </div>
  );
}

/** One widget that fails to draw leaves an empty slot and a log line, not a blank taskbar zone. */
class ChipBoundary extends Component<
  { id: string; kind: string; version: string; children: ReactNode },
  { failed: boolean }
> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  componentDidUpdate(prev: { version: string }) {
    // The widget's settings changed: give it another try.
    if (this.state.failed && prev.version !== this.props.version) this.setState({ failed: false });
  }
  componentDidCatch(error: unknown) {
    const e =
      error instanceof Error
        ? `${error.message} @ ${error.stack?.split("\n")[1]?.trim() ?? ""}`
        : String(error);
    void api.taskbarLog(`chip ${this.props.kind} failed: ${e}`).catch(() => {});
  }
  render() {
    return this.state.failed ? <div className="tb-chip" style={{ width: CHIP_H }} /> : this.props.children;
  }
}

/** Live hover text for a chip: fetched when the mouse arrives, refreshed every 2 s while it stays. */
function useTooltip(w: WidgetInstance) {
  const [tip, setTip] = useState(w.name);
  const [over, setOver] = useState(false);
  useEffect(() => {
    if (!over) return;
    let alive = true;
    const tick = () => void tooltipFor(w).then((t) => alive && setTip(t));
    tick();
    const t = window.setInterval(tick, 2000);
    return () => {
      alive = false;
      window.clearInterval(t);
    };
  }, [w, over]);
  return { tip, onMouseEnter: () => setOver(true), onMouseLeave: () => setOver(false) };
}
