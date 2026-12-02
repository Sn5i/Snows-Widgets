import { useEffect, useState } from "react";
import { message } from "@tauri-apps/plugin-dialog";
import { api } from "../../lib/api";
import type { Layer, Settings } from "../../lib/types";
import { PageCard, Row, Toggle } from "../ui";
import { useAppState } from "../../lib/store";

const BAR_MODES: { value: Settings["barMode"]; title: string; hint: string }[] = [
  {
    value: "taskbar",
    title: "In the Windows taskbar",
    hint: "Widgets sit in the taskbar's free space. New in 0.9.",
  },
  { value: "snowbar", title: "Snow bar", hint: "The 0.8 bar, in its own strip above the taskbar." },
  { value: "floating", title: "Floating bar", hint: "A bar on top of everything, on any screen edge." },
  { value: "hidden", title: "Hidden", hint: "No bar. Open widgets from the tray or Home." },
];

/** Taskbar mode: pick which side of the taskbar each widget sits on. */
function WidgetSides() {
  const state = useAppState();
  const widgets = state?.widgets.filter((w) => w.enabled) ?? [];
  if (!widgets.length) return null;
  return (
    <Row
      title="Widget sides"
      hint="Left: the free space left of your apps. Right: the space before the clock."
    >
      <div className="flex w-full flex-col gap-1">
        {widgets.map((w) => {
          const side = w.dockZone === "left" ? "left" : "right";
          return (
            <div key={w.id} className="flex items-center justify-between gap-3">
              <span className="truncate text-sm" data-no-translate>
                {w.name}
              </span>
              <span className="flex gap-1">
                {(["left", "right"] as const).map((s) => (
                  <button
                    key={s}
                    type="button"
                    className="snow-button px-3 py-1 text-xs"
                    aria-pressed={side === s}
                    onClick={() => void api.setWidgetSide(w.id, s).catch(() => {})}
                  >
                    {s === "left" ? "Left" : "Right"}
                  </button>
                ))}
              </span>
            </div>
          );
        })}
      </div>
    </Row>
  );
}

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
  const floating = settings.barMode === "floating";
  const verticalFloating =
    floating && (settings.floatingEdge === "left" || settings.floatingEdge === "right");
  const barShown = settings.barMode === "snowbar" || floating;
  const spacingMax = verticalFloating ? 12 : 40;
  const paddingMax = verticalFloating ? 16 : 400;

  return (
    <PageCard id="settings-display" title="Bar">
      <div role="radiogroup" aria-label="Where widgets show" className="flex flex-col gap-2 py-2">
        {BAR_MODES.map((m) => (
          <label
            key={m.value}
            className={`snow-card flex cursor-pointer items-start gap-3 p-3 ${switching ? "opacity-60" : ""}`}
          >
            <input
              type="radio"
              name="bar-mode"
              className="mt-1 accent-[#4fb3ff]"
              disabled={switching}
              checked={settings.barMode === m.value}
              onChange={async () => {
                setSwitching(true);
                try {
                  await set({ barMode: m.value });
                } catch (err) {
                  await message(String(err), { kind: "error" });
                } finally {
                  setSwitching(false);
                }
              }}
            />
            <span>
              <span className="block text-sm font-semibold">{m.title}</span>
              <span className="block text-xs opacity-70">{m.hint}</span>
            </span>
          </label>
        ))}
      </div>
      {settings.barMode === "taskbar" && <WidgetSides />}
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
      {settings.barMode === "hidden" && (
        <p className="py-3 text-xs opacity-70">
          Desktop widgets are hidden. The tray, clipping hotkey and Twitch notifications remain independent.
        </p>
      )}
      {settings.barMode === "snowbar" && (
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
