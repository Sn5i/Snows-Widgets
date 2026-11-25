import { widgetLook } from "../lib/glass";
import { useAppState } from "../lib/store";
import { emit, listen } from "@tauri-apps/api/event";
import { api } from "../lib/api";
import { TwitchBackground } from "./twitch/TwitchBackground";
import { registry } from "./registry";
import PixelIcon from "./common/PixelIcon";
import { useEffect, useRef, useState, type CSSProperties } from "react";

// Native shell owns the window geometry; React only lays out the widgets within it.
export default function AppBar() {
  const state = useAppState();
  const floating = new URLSearchParams(window.location.search).get("floating") === "1";
  const drag = useRef<{ id: string; x: number } | null>(null);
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
    let active = true,
      pending = false;
    let prior = "";
    const refresh = async () => {
      if (!active || pending) return;
      pending = true;
      try {
        const v = await api.windowsTaskbarTheme();
        if (active) {
          setSystem((old) => (old?.light === v.light && old.accent === v.accent ? old : v));
          const key = JSON.stringify(v);
          if (key !== prior) {
            prior = key;
            void emit("snow-windows-palette", v).catch(() => {});
          }
        }
      } catch {
        /* preserve last valid color */
      } finally {
        pending = false;
      }
    };
    void refresh();
    const timer = window.setInterval(refresh, 2000);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [matchWindows]);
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
                          drag.current = { id: w.id, x: vertical ? e.clientY : e.clientX };
                      }}
                      onPointerUpCapture={(e) => {
                        const d = drag.current;
                        drag.current = null;
                        if (
                          d &&
                          (floating || (w.type !== "metrics" && w.type !== "twitch")) &&
                          Math.abs((vertical ? e.clientY : e.clientX) - d.x) > 8
                        ) {
                          const from = widgets.findIndex((v) => v.id === d.id),
                            to = widgets.findIndex((v) => v.id === w.id);
                          if (from >= 0 && to >= 0 && from !== to)
                            void api.reorderWidget(d.id, Math.sign(to - from));
                        }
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
