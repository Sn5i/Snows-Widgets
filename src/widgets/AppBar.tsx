import { widgetLook } from "../lib/glass";
import { useAppState } from "../lib/store";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/api";
import { TwitchBackground } from "./twitch/TwitchBackground";
import { registry } from "./registry";
import PixelIcon from "./common/PixelIcon";
import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";

// Native shell owns the window geometry; React only lays out the widgets within it.
export default function AppBar() {
  const state = useAppState();
  const floating = new URLSearchParams(window.location.search).get("floating") === "1";
  const drag = useRef<BarDrag | null>(null);
  const [floatingVisible, setFloatingVisible] = useState(false);
  useEffect(() => {
    if (!floating) return;
    let dead = false,
      stamp = 0;
    let off: (() => void) | undefined;
    void listen<boolean>("floating-visible", (e) => {
      stamp++;
      if (!dead) setFloatingVisible(e.payload);
    })
      .then(async (u) => {
        if (dead) {
          u();
          return;
        }
        off = u;
        const at = stamp;
        const v = await api.floatingVisible();
        if (!dead && stamp === at) setFloatingVisible(v);
      })
      .catch(() => {});
    return () => {
      dead = true;
      off?.();
    };
  }, [floating]);
  const matchWindows = !floating && state?.settings.dock === true && state.settings.appbarTheme === "windows";
  const [system, setSystem] = useState<{ light: boolean; accent: string | null } | null>(null);
  useEffect(() => {
    if (!matchWindows) {
      setSystem(null);
      return;
    }
    // The first value now; after that Rust pushes "snow-windows-palette" when Windows changes.
    let active = true;
    const apply = (v: { light: boolean; accent: string | null }) => {
      if (active) setSystem((old) => (old?.light === v.light && old.accent === v.accent ? old : v));
    };
    void api.windowsTaskbarTheme().then(apply).catch(() => {});
    const off = listen<{ light: boolean; accent: string | null }>("snow-windows-palette", (e) => apply(e.payload));
    return () => {
      active = false;
      void off.then((u) => u());
    };
  }, [matchWindows]);
  // After a drop, keep the slid tiles where they are until the new order arrives, then reset.
  const order = state?.widgets.map((w) => w.id).join() ?? "";
  useLayoutEffect(() => clearDragStyles(), [order]);
  if (!state) return null;
  const background = !floating ? <TwitchBackground widgets={state.widgets} /> : null;
  if (
    floating
      ? state.settings.dock || state.settings.undockedMode === "hidden" || !floatingVisible
      : !state.settings.dock
  )
    return <>{background}</>;
  const { settings } = state;
  const enabled = state.widgets.filter((w) => w.enabled !== false);
  const first = settings.twitchSide === "left" ? "twitch" : "metrics";
  const last = first === "twitch" ? "metrics" : "twitch";
  const widgets = floating
    ? enabled
    : [
        ...enabled.filter((w) => w.type === first),
        ...enabled.filter((w) => w.type !== first && w.type !== last),
        ...enabled.filter((w) => w.type === last),
      ];
  const groups = floating
    ? [{ side: "floating", items: widgets }]
    : [
        {
          side: "left",
          items: widgets.filter((w) => w.type === first || (first === "metrics" && w.type === "ram")),
        },
        {
          side: "center",
          items: widgets.filter((w) => w.type !== first && w.type !== last && w.type !== "ram"),
        },
        {
          side: "right",
          items: widgets.filter((w) => w.type === last || (last === "metrics" && w.type === "ram")),
        },
      ];
  const h = settings.appbarHeight || 32;
  const vertical = floating && (settings.floatingEdge === "left" || settings.floatingEdge === "right");
  const cell = Math.max(h, 40);
  const tint = matchWindows && system?.accent && /^#[0-9a-f]{6}$/i.test(system.accent) ? system.accent : null;
  const style = tint ? ({ "--snow-windows-tint": tint } as CSSProperties) : undefined;
  const gap = Math.min(vertical ? 12 : 40, Math.max(0, settings.dockOffset ?? 6));
  return (
    <>
      {background}
      <div
        className="snow-appbar"
        data-floating={floating ? "yes" : undefined}
        data-vertical={vertical ? "yes" : undefined}
        data-center-align={floating ? undefined : settings.appbarAlignment}
        style={
          {
            ...style,
            "--snow-bar-height": `${vertical ? cell : h}px`,
            "--snow-dock-gap": `${gap}px`,
          } as CSSProperties
        }
        data-windows-theme={matchWindows && system ? (system.light ? "light" : "dark") : undefined}
        data-windows-accent={tint ? "on" : undefined}
        onContextMenu={(e) => e.preventDefault()}
      >
        <button
          className="snow-bar-home"
          title="Open Snow's Widgets"
          aria-label="Open Snow's Widgets"
          onClick={() => void api.showHub()}
        >
          <PixelIcon name="snow" size={20} />
        </button>
        <div
          className="snow-bar-widgets"
          style={{
            [floating ? (vertical ? "paddingBlock" : "paddingInline") : "--snow-dock-inset"]:
              `${Math.min(vertical ? 16 : 400, Math.max(0, settings.dockLeftOffset ?? 6))}px`,
          }}
        >
          {groups
            .filter((group) => group.items.length > 0)
            .map((group) => (
              <div
                key={group.side}
                className="snow-bar-group"
                data-snow-side={group.side}
                data-align={floating ? settings.floatingAlignment : group.side}
                style={{ gap }}
              >
                {group.items.map((w) => {
                  const C = registry[w.type]?.Component;
                  if (!C) return null;
                  const width =
                    floating && !vertical && w.type !== "metrics" && w.type !== "ram"
                      ? h
                      : Math.max(h, w.dockW ?? h);
                  const tileH = vertical
                    ? cell * (w.type === "metrics" ? Math.max(1, w.config.items?.length ?? 1) : 1)
                    : h;
                  return (
                    <div
                      key={w.id}
                      data-snow-widget={w.id}
                      data-widget-kind={w.type}
                      data-custom-look={w.config.customLook ? "on" : undefined}
                      style={{
                        ...widgetLook(w.config),
                        width: vertical ? "100%" : width,
                        flex: `0 0 ${vertical ? tileH : width}px`,
                        height: vertical ? tileH : "100%",
                      }}
                      onPointerDownCapture={(e) => {
                        if (
                          e.button === 0 &&
                          !settings.locked &&
                          (floating || (w.type !== "metrics" && w.type !== "twitch"))
                        )
                          startBarDrag(e.nativeEvent, e.currentTarget, w.id, vertical, gap, drag);
                      }}
                    >
                      <C
                        instance={{ ...w, w: vertical ? cell : width, h: tileH }}
                        settings={floating ? { ...settings, dock: true } : settings}
                      />
                    </div>
                  );
                })}
              </div>
            ))}
        </div>
        <button
          className="snow-bar-home"
          title="Widget settings"
          aria-label="Widget settings"
          onClick={() => void api.showHub()}
        >
          <PixelIcon name="settings" size={18} />
        </button>
      </div>
    </>
  );
}

/** A tile being dragged along the bar (all positions in px along the bar's axis). */
type BarDrag = {
  id: string;
  el: HTMLElement;
  start: number;
  vertical: boolean;
  gap: number;
  moved: boolean;
  tiles: { id: string; el: HTMLElement; mid: number; size: number }[];
  from: number;
  target: number;
  frame: number;
  delta: number;
};

const DRAG_START_PX = 6;

/** Remove every transform left from a drag (after the new order is on screen). */
function clearDragStyles() {
  document.querySelectorAll<HTMLElement>("[data-snow-widget]").forEach((el) => {
    el.style.transform = "";
    el.style.transition = "";
    el.style.zIndex = "";
    el.classList.remove("snow-tile-dragging");
  });
}

/**
 * Drag a tile along its group. The tile follows the mouse every frame (a transform, no React
 * re-render), the others slide aside, and the drop saves once with move_widget.
 * A press that doesn't move stays a normal click (opens the popup).
 */
function startBarDrag(
  down: PointerEvent,
  el: HTMLElement,
  id: string,
  vertical: boolean,
  gap: number,
  ref: { current: BarDrag | null },
) {
  const axis = (e: { clientX: number; clientY: number }) => (vertical ? e.clientY : e.clientX);
  const d: BarDrag = {
    id,
    el,
    start: axis(down),
    vertical,
    gap,
    moved: false,
    tiles: [],
    from: 0,
    target: 0,
    frame: 0,
    delta: 0,
  };
  ref.current = d;

  const paint = () => {
    d.frame = 0;
    const me = d.tiles[d.from];
    const center = me.mid + d.delta;
    // Where it would land: after every other tile whose middle it has passed.
    let target = 0;
    d.tiles.forEach((t, i) => {
      if (i !== d.from && t.mid < center) target++;
    });
    d.target = target;
    const shift = me.size + d.gap;
    const move = (px: number) => (vertical ? `translateY(${px}px)` : `translateX(${px}px)`);
    d.tiles.forEach((t, i) => {
      if (i === d.from) {
        t.el.style.transform = `${move(d.delta)} scale(1.04)`;
        return;
      }
      const offset =
        d.from < target && i > d.from && i <= target
          ? -shift
          : target < d.from && i >= target && i < d.from
            ? shift
            : 0;
      t.el.style.transform = offset ? move(offset) : "";
    });
  };

  const onMove = (e: PointerEvent) => {
    d.delta = axis(e) - d.start;
    if (!d.moved) {
      if (Math.abs(d.delta) < DRAG_START_PX) return;
      d.moved = true;
      const group = el.parentElement!;
      d.tiles = Array.from(group.querySelectorAll<HTMLElement>(":scope > [data-snow-widget]")).map((t) => {
        const r = t.getBoundingClientRect();
        return {
          id: t.dataset.snowWidget!,
          el: t,
          mid: vertical ? r.top + r.height / 2 : r.left + r.width / 2,
          size: vertical ? r.height : r.width,
        };
      });
      d.from = d.tiles.findIndex((t) => t.id === id);
      d.target = d.from;
      if (d.from < 0) return finish(false);
      for (const t of d.tiles) t.el.style.transition = t.el === el ? "none" : "transform 120ms ease-out";
      el.style.zIndex = "5";
      el.classList.add("snow-tile-dragging");
    }
    if (!d.frame) d.frame = requestAnimationFrame(paint);
  };

  const finish = (drop: boolean) => {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    window.removeEventListener("pointercancel", onCancel);
    if (d.frame) cancelAnimationFrame(d.frame);
    ref.current = null;
    if (!d.moved) return;
    // The drag ended: swallow the click that follows so the popup doesn't open.
    window.addEventListener("click", (c) => c.stopPropagation(), { capture: true, once: true });
    if (drop && d.target !== d.from) {
      // Rest the tile in its new spot; the new order arrives right after and clears this.
      const before = d.tiles.slice(Math.min(d.from, d.target), Math.max(d.from, d.target) + 1);
      const span = before.filter((t) => t.id !== id).reduce((sum, t) => sum + t.size + d.gap, 0);
      const px = d.target > d.from ? span : -span;
      el.style.transition = "transform 120ms ease-out";
      el.style.transform = vertical ? `translateY(${px}px)` : `translateX(${px}px)`;
      void api.moveWidget(id, d.tiles[d.target].id).catch(clearDragStyles);
      window.setTimeout(clearDragStyles, 1500);
    } else clearDragStyles();
  };
  const onUp = () => finish(true);
  const onCancel = () => finish(false);
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
  window.addEventListener("pointercancel", onCancel);
}
