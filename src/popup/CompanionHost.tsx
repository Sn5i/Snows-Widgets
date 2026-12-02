import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/api";
import { useAppState } from "../lib/store";
import { widgetLook } from "../lib/glass";
import { registry } from "../widgets/registry";
import { companionMax, companionPanels } from "../hub/settings/CompanionSection";
/** Widget types that have a Companion view (all of them; kept for older settings). */
export const defaultCompanionSlots: Record<string, string> = {
  folder: "upper-left",
  twitch: "lower-left",
  running: "right",
  recorder: "above",
  ram: "hidden",
  obs: "hidden",
  chat: "hidden",
};

/** One WebView per Companion panel: panel `slot` shows one widget type, its widgets as tabs. */
export default function CompanionHost({ slot }: { slot: number }) {
  const state = useAppState();
  const [visible, setVisible] = useState(false);
  const [chosen, setChosen] = useState("");
  useEffect(() => {
    let dead = false,
      stamp = 0,
      unlisten: (() => void) | undefined;
    void listen<boolean>("companion-visible", (e) => {
      stamp++;
      if (!dead) setVisible(e.payload);
    })
      .then(async (u) => {
        if (dead) {
          u();
          return;
        }
        unlisten = u;
        const at = stamp;
        const v = await api.companionVisible(slot);
        if (!dead && stamp === at) setVisible(v);
      })
      .catch(() => {});
    return () => {
      dead = true;
      unlisten?.();
    };
  }, [slot]);
  const panel = state
    ? companionPanels(state.settings.companionWidgets ?? [], state.widgets, companionMax(state.settings))[
        slot
      ]
    : undefined;
  const widgets = panel?.widgets.filter((w) => w.enabled !== false) ?? [];
  const current = widgets.find((w) => w.id === chosen) ?? widgets[0];
  const Popup = current ? registry[current.type]?.Popup : undefined;
  if (!state || !current || !Popup) return null;
  return (
    <div
      className="snow-companion-host flex h-full w-full flex-col overflow-hidden"
      data-custom-look={current.config.customLook ? "on" : undefined}
      style={widgetLook(current.config)}
      data-tabbed={widgets.length > 1 ? "yes" : undefined}
      onContextMenu={(e) => e.preventDefault()}
      onMouseDown={(e) => {
        if ((e.target as HTMLElement).closest("button,a")) e.preventDefault();
      }}
    >
      {widgets.length > 1 && (
        <div
          className="snow-companion-tabs flex shrink-0 overflow-x-auto"
          style={{
            background: "var(--snow-widget-panel,var(--snow-panel))",
            color: "var(--snow-widget-text,var(--snow-ink))",
          }}
        >
          {widgets.map((w) => (
            <button
              key={w.id}
              type="button"
              title={w.name}
              aria-pressed={w.id === current.id}
              className={`snow-companion-tab flex min-w-0 max-w-full shrink-0 items-center justify-center gap-1.5 px-3 py-2 text-xs ${w.id === current.id ? "active" : ""}`}
              onClick={() => setChosen(w.id)}
            >
              <span className="min-w-0 truncate">{w.name}</span>
            </button>
          ))}
        </div>
      )}
      <div className="min-h-0 flex-1 overflow-hidden" style={{ position: "relative" }}>
        {visible ? (
          <div className={`h-full w-full ${state.settings.animations === false ? "" : "snow-companion-in"}`}>
            <Popup
              key={current.id}
              instance={current}
              settings={state.settings}
              kind="companion"
              up={true}
              rename={false}
              close={() => {}}
            />
          </div>
        ) : (
          <div
            className="snow-popup flex h-full items-center justify-center rounded-md"
            style={{
              background: "var(--snow-widget-panel,var(--snow-panel))",
              color: "var(--snow-widget-text,var(--snow-ink))",
            }}
          >
            <span className="snow-display">{current.name}</span>
          </div>
        )}
      </div>
    </div>
  );
}
