import { useState } from "react";
import { message } from "@tauri-apps/plugin-dialog";
import { api } from "../lib/api";
import type { Settings, WidgetInstance } from "../lib/types";
import PixelIcon from "../widgets/common/PixelIcon";
import { registry } from "../widgets/registry";
import { widgetPage, type Go } from "./nav";
import { Toggle } from "./ui";

/** Manage the widget list: order, on/off, lock, delete. Settings live on each widget's dashboard. */
export default function WidgetsPage({
  settings,
  widgets,
  go,
  onDelete,
}: {
  settings: Settings;
  widgets: WidgetInstance[];
  go: Go;
  onDelete: (w: WidgetInstance) => void;
}) {
  const [menu, setMenu] = useState<string | null>(null);
  return (
    <section>
      <div className="mb-3 flex items-center justify-between">
        <h2 className="snow-section-title">
          Your widgets ({widgets.filter((w) => w.enabled !== false).length}/{widgets.length} enabled)
        </h2>
        <button
          className="snow-action flex items-center gap-2"
          onClick={() => api.setSettings({ ...settings, locked: !settings.locked })}
        >
          <PixelIcon name={settings.locked ? "lock" : "unlock"} size={16} />
          {settings.locked ? "Locked" : "Unlocked"}
        </button>
      </div>
      {widgets.length === 0 ? (
        <div className="rounded-2xl border border-dashed border-zinc-800 p-10 text-center text-sm text-zinc-500">
          No widgets yet. Click <b>Add New Widget</b> to create your first widget.
        </div>
      ) : (
        <ul className="snow-widget-list gap-3">
          {widgets.map((w, i) => (
            <li
              key={w.id}
              className="flex items-center gap-3 rounded-xl border border-zinc-800 bg-zinc-900/60 p-4"
            >
              <PixelIcon name={w.type === "ram" ? "metrics" : w.type} size={32} />
              <div className="snow-widget-name flex-1">
                <div className="text-sm font-medium">{w.name}</div>
                <div className="text-xs text-zinc-500">
                  {registry[w.type]?.label ?? w.type}
                  {w.enabled === false ? " · Disabled" : ""}
                  {Array.isArray(w.config?.apps) ? ` · ${w.config.apps.length} apps` : ""}
                </div>
              </div>
              <div className="flex flex-col gap-1">
                <button
                  disabled={i === 0 || settings.locked}
                  aria-label={`Move ${w.name} left`}
                  title="Move left"
                  onClick={() => void api.reorderWidget(w.id, -1)}
                >
                  <PixelIcon name="left" size={16} />
                </button>
                <button
                  disabled={i === widgets.length - 1 || settings.locked}
                  aria-label={`Move ${w.name} right`}
                  title="Move right"
                  onClick={() => void api.reorderWidget(w.id, 1)}
                >
                  <PixelIcon name="right" size={16} />
                </button>
              </div>
              <Toggle
                label={`${w.name} enabled`}
                checked={w.enabled !== false}
                onChange={(v) =>
                  void api.setWidgetEnabled(w.id, v).catch((e) => message(String(e), { kind: "error" }))
                }
              />
              <button onClick={() => go(widgetPage(w.id))} className="snow-button">
                Open
              </button>
              <div
                className="snow-row-menu"
                onBlur={(e) => {
                  if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setMenu(null);
                }}
              >
                <button
                  className="snow-button snow-icon-button"
                  aria-label={`More for ${w.name}`}
                  aria-haspopup="menu"
                  aria-expanded={menu === w.id}
                  onClick={() => setMenu((m) => (m === w.id ? null : w.id))}
                >
                  <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
                    <circle cx="3.5" cy="8" r="1.4" fill="currentColor" />
                    <circle cx="8" cy="8" r="1.4" fill="currentColor" />
                    <circle cx="12.5" cy="8" r="1.4" fill="currentColor" />
                  </svg>
                </button>
                {menu === w.id && (
                  <div role="menu" className="snow-row-menu-list">
                    <button
                      role="menuitem"
                      className="snow-quiet-danger"
                      onClick={() => {
                        setMenu(null);
                        onDelete(w);
                      }}
                    >
                      Delete widget
                    </button>
                  </div>
                )}
              </div>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
