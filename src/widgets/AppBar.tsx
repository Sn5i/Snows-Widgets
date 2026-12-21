import { widgetLook } from "../lib/glass";
import { useAppState } from "../lib/store";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/api";
import { TwitchBackground } from "./twitch/TwitchBackground";
import { registry } from "./registry";
import { photoStyle } from "../lib/photo";
import PixelIcon from "./common/PixelIcon";
import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { clearDragStyles, startBarDrag, type BarDrag } from "./barDrag";
import { GlassApps, GlassClock, GlassPill, GlassRegion, GlassStart, GlassStrip, GlassTray, showBarMenu } from "./glass/GlassBar";
import type { WidgetInstance } from "../lib/types";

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
    void api
      .windowsTaskbarTheme()
      .then(apply)
      .catch(() => {});
    const off = listen<{ light: boolean; accent: string | null }>("snow-windows-palette", (e) =>
      apply(e.payload),
    );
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
  // Glass bar: widgets sit inside 40 px pills in the taskbar's strip, so they're a bit smaller.
  const h = !floating && settings.barMode === "glass" ? 34 : settings.appbarHeight || 32;
  const vertical = floating && (settings.floatingEdge === "left" || settings.floatingEdge === "right");
  const cell = Math.max(h, 40);
  const tint = matchWindows && system?.accent && /^#[0-9a-f]{6}$/i.test(system.accent) ? system.accent : null;
  const style = tint ? ({ "--snow-windows-tint": tint } as CSSProperties) : undefined;
  const gap = Math.min(vertical ? 12 : 40, Math.max(0, settings.dockOffset ?? 6));
  const glass = !floating && settings.barMode === "glass";
  const renderTile = (w: WidgetInstance) => {
    const C = registry[w.type]?.Component;
    if (!C) return null;
    const width =
      floating && !vertical && w.type !== "metrics" && w.type !== "ram" ? h : Math.max(h, w.dockW ?? h);
    const tileH = vertical ? cell * (w.type === "metrics" ? Math.max(1, w.config.items?.length ?? 1) : 1) : h;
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
          if (e.button === 0 && !settings.locked && (floating || glass || (w.type !== "metrics" && w.type !== "twitch")))
            startBarDrag(e.nativeEvent, e.currentTarget, w.id, vertical, gap, drag);
        }}
      >
        <C instance={{ ...w, w: vertical ? cell : width, h: tileH }} settings={floating ? { ...settings, dock: true } : settings} />
      </div>
    );
  };
  if (glass) {
    const left = groups.find((g) => g.side === "left")?.items ?? [];
    const right = groups.filter((g) => g.side !== "left").flatMap((g) => g.items);
    const snowButton = (
      <button
        className="snow-glass-btn snow-glass-small"
        title="Snow's Widgets"
        aria-label="Open Snow's Widgets"
        onClick={() => void api.showHub()}
      >
        <PixelIcon name="snow" size={18} />
      </button>
    );
    const tiles = (items: WidgetInstance[], side: string) =>
      items.length > 0 && (
        <div className="snow-bar-group" data-snow-side={side} style={{ gap }}>
          {items.map(renderTile)}
        </div>
      );
    const split = settings.glassLayout === "split";
    return (
      <>
        {background}
        <div
          className="snow-appbar"
          data-glass="yes"
          data-glass-tint={settings.glassDarkness ?? "normal"}
          data-icon-size={settings.glassIconSize ?? "medium"}
          style={{ ...style, "--snow-bar-height": `${h}px` } as CSSProperties}
          onContextMenu={(e) => {
            e.preventDefault();
            // Widgets and apps have their own menus; everything else gets the bar menu.
            if ((e.target as HTMLElement).closest("[data-snow-widget]")) return;
            void showBarMenu(() => void api.setSettings({ ...settings, barMode: "taskbar" })).catch(() => {});
          }}
        >
          <GlassStrip />
          <GlassRegion />
          {split ? (
            <>
              {left.length > 0 && <GlassPill side="left">{tiles(left, "left")}</GlassPill>}
              <GlassPill className="snow-glass-center">
                <GlassStart />
                <span className="snow-glass-divider" />
                <GlassApps />
              </GlassPill>
              <GlassPill side="right" className="snow-glass-right">
                {tiles(right, "right")}
                <GlassTray />
                <GlassClock />
                {snowButton}
              </GlassPill>
            </>
          ) : (
            // Default: one bar in the middle with everything, like a dock.
            <GlassPill className="snow-glass-center">
              <GlassStart />
              <span className="snow-glass-divider" />
              <GlassApps />
              {enabled.length > 0 && <span className="snow-glass-divider" />}
              {tiles(enabled, "center")}
              <span className="snow-glass-divider" />
              <GlassTray />
              <GlassClock />
              {snowButton}
            </GlassPill>
          )}
        </div>
      </>
    );
  }
  return (
    <>
      {background}
      <div
        className={`snow-appbar ${settings.backgroundImage ? "snow-photo-on" : ""}`}
        data-floating={floating ? "yes" : undefined}
        data-vertical={vertical ? "yes" : undefined}
        data-center-align={floating ? undefined : settings.appbarAlignment}
        style={
          {
            ...photoStyle(settings),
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
                          (floating || glass || (w.type !== "metrics" && w.type !== "twitch"))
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
