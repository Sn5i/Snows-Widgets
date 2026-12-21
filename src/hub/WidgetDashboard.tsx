import { Component, useEffect, useRef, useState, type ReactNode } from "react";
import { companionList, setInCompanion } from "./settings/CompanionSection";
import { message } from "@tauri-apps/plugin-dialog";
import { api } from "../lib/api";
import type { Settings, WidgetInstance } from "../lib/types";
import PixelIcon from "../widgets/common/PixelIcon";
import { registry } from "../widgets/registry";
import type { Go } from "./nav";
import { Toggle } from "./ui";

/** If one widget's page breaks, show a message there instead of blanking the whole window. */
export class PageErrorBoundary extends Component<{ children: ReactNode }, { error: string | null }> {
  state = { error: null as string | null };
  static getDerivedStateFromError(e: unknown) {
    return { error: String(e) };
  }
  render() {
    if (this.state.error)
      return (
        <div className="snow-card space-y-2 text-sm">
          <p className="snow-display">This page couldn't be shown.</p>
          <p className="text-xs text-zinc-500">{this.state.error}</p>
          <p className="text-xs text-zinc-500">Use About › Report a bug to send the details.</p>
        </div>
      );
    return this.props.children;
  }
}

/**
 * One widget's own page: name, on/off and delete at the top, its Easy access card (live status and
 * quick actions), then all of its settings. Changes apply live, like the old edit window did.
 */
export default function WidgetDashboard({
  instance,
  settings,
  intent,
  go,
  onDelete,
}: {
  instance: WidgetInstance;
  settings: Settings;
  intent?: string;
  go: Go;
  onDelete: (w: WidgetInstance) => void;
}) {
  const def = registry[instance.type];
  // Older or hand-made configs can miss fields; fill them from the widget's defaults first.
  const [draft, setDraft] = useState(() => ({
    name: instance.name,
    config: def ? { ...def.defaultConfig(), ...instance.config } : instance.config,
  }));
  const pending = useRef<{ name: string; config: unknown } | null>(null);
  const timer = useRef<number | undefined>(undefined);

  // Save anything still waiting when leaving the page.
  useEffect(
    () => () => {
      window.clearTimeout(timer.current);
      if (pending.current) void api.updateWidget(instance.id, pending.current.name, pending.current.config);
    },
    [instance.id],
  );

  // Clipping mutes can change outside this page (the card above, a mute shortcut): follow them.
  const outsideMuted = JSON.stringify((instance.config as { mutedDevices?: unknown })?.mutedDevices ?? []);
  useEffect(() => {
    setDraft((d) => {
      const current = JSON.stringify((d.config as { mutedDevices?: unknown })?.mutedDevices ?? []);
      if (current === outsideMuted || pending.current) return d;
      return { ...d, config: { ...(d.config as object), mutedDevices: JSON.parse(outsideMuted) } };
    });
  }, [outsideMuted]);

  if (!def) return <p className="snow-card text-sm">This widget type isn't available in this version.</p>;
  const Editor = def.Editor;
  const Card = def.Card;

  const change = (p: { name?: string; config?: unknown }) => {
    const next = { name: p.name ?? draft.name, config: p.config ?? draft.config };
    setDraft(next);
    pending.current = next;
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      pending.current = null;
      void api
        .updateWidget(instance.id, next.name, next.config)
        .catch((e) => message(String(e), { kind: "error" }));
    }, 120);
  };

  return (
    <div className="space-y-4">
      <div className="snow-card flex flex-wrap items-center gap-3">
        <PixelIcon name={instance.type === "ram" ? "metrics" : instance.type} size={32} />
        <div className="min-w-0 flex-1">
          <div className="snow-display truncate text-lg">{draft.name}</div>
          <div className="text-xs text-zinc-500">
            {def.label}
            {instance.enabled === false ? " · Disabled" : ""}
          </div>
        </div>
        <span className="text-xs text-zinc-500">On the bar</span>
        <Toggle
          label={`${instance.name} enabled`}
          checked={instance.enabled !== false}
          onChange={(v) =>
            void api.setWidgetEnabled(instance.id, v).catch((e) => message(String(e), { kind: "error" }))
          }
        />
      </div>
      {Card && (
        <div className="snow-dashboard-card">
          <Card instance={instance} settings={settings} />
        </div>
      )}
      <div className="snow-card snow-editor">
        <Editor
          key={instance.id}
          name={draft.name}
          config={draft.config}
          onChange={change}
          intent={intent}
          id={instance.id}
          settings={settings}
          openSettings={() =>
            go({ kind: "settings", section: instance.type === "twitch" ? "channels" : "connections", nonce: Date.now() })
          }
        />
        <details className="snow-more mt-4">
          <summary>More options</summary>
          <div className="snow-more-body divide-y divide-zinc-800">
            <div className="snow-setting-row py-3">
              <div>
                <div className="text-sm text-zinc-100">Show around Start</div>
                <div className="text-xs text-zinc-500">Start Companion shows this widget when Start opens.</div>
              </div>
              <Toggle
                label={`Show ${instance.name} around Start`}
                checked={companionList(settings).includes(instance.id)}
                onChange={(v) =>
                  void setInCompanion(settings, instance.id, v).catch((e) =>
                    message(String(e), { kind: "error" }),
                  )
                }
              />
            </div>
            <div className="snow-setting-row py-3">
              <div>
                <div className="text-sm text-zinc-100">Delete this widget</div>
                <div className="text-xs text-zinc-500">Removes it and its settings. You can add it again later.</div>
              </div>
              <button className="snow-button snow-button-danger" onClick={() => onDelete(instance)}>
                Delete
              </button>
            </div>
          </div>
        </details>
      </div>
    </div>
  );
}
