import { useEffect, useState } from "react";
import { message } from "@tauri-apps/plugin-dialog";
import { api } from "../../lib/api";
import type { Layer, Settings } from "../../lib/types";
import { PageCard, Row, Toggle } from "../ui";

/** Monitors for the Floating Bar display picker; polled only while this section is on screen. */
function useFloatingMonitors() {
  const [monitors, setMonitors] = useState<{ name: string; width: number; height: number }[]>([]);
  useEffect(() => {
    let dead = false;
    const refresh = () =>
      api
        .floatingMonitors()
        .then((v) => {
          if (!dead) setMonitors(v);
        })
        .catch(() => {});
    void refresh();
    // Only while Home is on screen; refresh at once when it comes back.
    const timer = window.setInterval(() => !document.hidden && void refresh(), 5000);
    const onShow = () => !document.hidden && void refresh();
    document.addEventListener("visibilitychange", onShow);
    return () => {
      dead = true;
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", onShow);
    };
  }, []);
  return monitors;
}

export default function DisplaySection({ settings }: { settings: Settings }) {
  const monitors = useFloatingMonitors();
  const [switching, setSwitching] = useState(false);
  const set = (patch: Partial<Settings>) => api.setSettings({ ...settings, ...patch });
  const floating = !settings.dock && settings.undockedMode === "floating";
  const verticalFloating =
    !settings.dock && (settings.floatingEdge === "left" || settings.floatingEdge === "right");
  const barShown = settings.dock || settings.undockedMode === "floating";
  const spacingMax = verticalFloating ? 12 : 40;
  const paddingMax = verticalFloating ? 16 : 400;

  return (
    <PageCard id="settings-display" title="Bar & display">
      <Row
        title="Where widgets show"
        hint="On the taskbar keeps windows from covering the bar. The floating bar sits on top of everything."
      >
        <select
          aria-label="Where widgets show"
          disabled={switching}
          className="snow-select"
          value={settings.dock ? "appbar" : settings.undockedMode}
          onChange={async (e) => {
            const v = e.target.value;
            setSwitching(true);
            try {
              await set({ dock: v === "appbar", undockedMode: v === "hidden" ? "hidden" : "floating" });
            } catch (err) {
              await message(String(err), { kind: "error" });
            } finally {
              setSwitching(false);
            }
          }}
        >
          <option value="appbar">On the taskbar</option>
          <option value="floating">Floating bar</option>
          <option value="hidden">Hidden</option>
        </select>
      </Row>
      {floating && (
        <>
          <Row title="Display" hint="If disconnected, the primary display is used.">
            <select
              className="snow-select"
              value={settings.floatingMonitor}
              onChange={(e) => set({ floatingMonitor: e.target.value })}
            >
              <option value="">Primary display</option>
              {settings.floatingMonitor && !monitors.some((m) => m.name === settings.floatingMonitor) && (
                <option value={settings.floatingMonitor}>Disconnected display</option>
              )}
              {monitors
                .filter((m) => m.name)
                .map((m) => (
                  <option key={m.name} value={m.name}>
                    {m.name} · {m.width} × {m.height}
                  </option>
                ))}
            </select>
          </Row>
          <Row title="Screen edge">
            <select
              className="snow-select"
              value={settings.floatingEdge}
              onChange={(e) => set({ floatingEdge: e.target.value as typeof settings.floatingEdge })}
            >
              <option value="top">Top</option>
              <option value="bottom">Bottom</option>
              <option value="left">Left</option>
              <option value="right">Right</option>
            </select>
          </Row>
          <Row title="Alignment">
            <select
              className="snow-select"
              value={settings.floatingAlignment}
              onChange={(e) =>
                set({ floatingAlignment: e.target.value as typeof settings.floatingAlignment })
              }
            >
              <option value="left">{verticalFloating ? "Top" : "Left"}</option>
              <option value="center">Center</option>
              <option value="right">{verticalFloating ? "Bottom" : "Right"}</option>
            </select>
          </Row>
          <Row
            title="Bar length"
            hint="Make the bar longer than its widgets, up to the whole screen edge. The widgets follow Alignment."
          >
            <span className="flex items-center gap-2">
              <input
                aria-label="Bar length"
                type="range"
                min={0}
                max={100}
                step={5}
                value={settings.floatingLength ?? 0}
                onChange={(e) => set({ floatingLength: Number(e.target.value) })}
              />
              <span className="w-16 text-right text-sm">
                {(settings.floatingLength ?? 0) === 0
                  ? "Fit"
                  : (settings.floatingLength ?? 0) === 100
                    ? "Full edge"
                    : `${settings.floatingLength}%`}
              </span>
            </span>
          </Row>
          <Row title="Distance from screen edge">
            <span className="flex items-center gap-2">
              <input
                aria-label="Edge spacing"
                type="number"
                min={0}
                max={40}
                value={settings.floatingGap}
                onChange={(e) => set({ floatingGap: Math.min(40, Math.max(0, Number(e.target.value) || 0)) })}
                className="snow-select w-20 text-right"
              />
              <span className="text-sm text-zinc-500">px</span>
            </span>
          </Row>
        </>
      )}
      {!settings.dock && settings.undockedMode === "hidden" && (
        <p className="py-3 text-xs opacity-70">
          Desktop widgets are hidden. The tray, clipping hotkey and Twitch notifications remain independent.
        </p>
      )}
      {settings.dock && (
        <>
          <Row
            title="Bar colors"
            hint="Snow theme, or match the Windows taskbar's light/dark mode and accent color."
          >
            <select
              aria-label="Bar colors"
              value={settings.appbarTheme ?? "snow"}
              onChange={(e) => set({ appbarTheme: e.target.value as typeof settings.appbarTheme })}
              className="snow-select"
            >
              <option value="snow">Snow theme</option>
              <option value="windows">Match Windows 11 taskbar</option>
            </select>
          </Row>
          <Row title="Swap Metrics and Twitch sides" hint="Metrics goes right and Twitch goes left.">
            <Toggle
              label="Swap Metrics and Twitch sides"
              checked={settings.twitchSide === "left"}
              onChange={(v) => void set({ twitchSide: v ? "left" : "right" })}
            />
          </Row>
          <Row title="Middle widgets" hint="Where the widgets between Metrics and Twitch sit.">
            <select
              aria-label="Middle widgets"
              value={settings.appbarAlignment ?? "center"}
              onChange={(e) => set({ appbarAlignment: e.target.value as typeof settings.appbarAlignment })}
              className="snow-select"
            >
              <option value="left">Left</option>
              <option value="center">Center (default)</option>
              <option value="right">Right</option>
            </select>
          </Row>
        </>
      )}
      {barShown && (
        <>
          <Row title="Bar height" hint="Windows scales it with your display scaling.">
            <select
              value={settings.appbarHeight ?? 32}
              onChange={(e) => set({ appbarHeight: Number(e.target.value) })}
              className="snow-select"
            >
              {[32, 40, 48].map((h) => (
                <option key={h} value={h}>
                  {h} px
                </option>
              ))}
            </select>
          </Row>
          <Row title="Widget spacing" hint="Gap between widgets in the current bar.">
            <span className="flex items-center gap-2">
              <input
                type="number"
                min={0}
                max={spacingMax}
                step={2}
                value={Math.min(spacingMax, settings.dockOffset)}
                onChange={(e) =>
                  set({ dockOffset: Math.min(spacingMax, Math.max(0, Number(e.target.value) || 0)) })
                }
                className="snow-select w-20 text-right"
              />
              <span className="text-sm text-zinc-500">px</span>
            </span>
          </Row>
          <Row title="Space at the bar ends" hint="Empty space before the first and after the last widget.">
            <span className="flex items-center gap-2">
              <input
                type="number"
                min={0}
                max={paddingMax}
                step={2}
                value={Math.min(paddingMax, settings.dockLeftOffset)}
                onChange={(e) =>
                  set({ dockLeftOffset: Math.min(paddingMax, Math.max(0, Number(e.target.value) || 0)) })
                }
                className="snow-select w-20 text-right"
              />
              <span className="text-sm text-zinc-500">px</span>
            </span>
          </Row>
        </>
      )}
      <Row title="Lock widget positions" hint="Stops widgets from being dragged by accident.">
        <Toggle checked={settings.locked} onChange={(v) => set({ locked: v })} />
      </Row>
      {floating && (
        <Row title="Window layer" hint="Always on top, normal, or pinned behind other windows.">
          <select
            value={settings.layer}
            onChange={(e) => set({ layer: e.target.value as Layer })}
            className="snow-select"
          >
            <option value="top">Always on top</option>
            <option value="normal">Normal</option>
            <option value="bottom">Behind other windows</option>
          </select>
        </Row>
      )}
      <Row title="Hide widgets in fullscreen" hint="Hide the bar while a fullscreen game or video covers it.">
        <Toggle
          label="Hide widgets in fullscreen"
          checked={settings.hideInFullscreen ?? true}
          onChange={(v) => void set({ hideInFullscreen: v })}
        />
      </Row>
      {floating && (
        <Row title="Reset bar" hint="Primary display, top edge, centered, fitted, 8 px from the edge.">
          <button
            className="snow-action"
            onClick={() =>
              void set({
                floatingMonitor: "",
                floatingEdge: "top",
                floatingAlignment: "center",
                floatingGap: 8,
                floatingLength: 0,
              })
            }
          >
            Reset
          </button>
        </Row>
      )}
    </PageCard>
  );
}
