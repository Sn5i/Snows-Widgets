import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import type { ActionInfo, Settings, WidgetInstance } from "../../lib/types";
import HotkeyField from "../../widgets/common/HotkeyField";
import { audioLabel } from "../../widgets/recorder/types";
import { PageCard } from "../ui";

/** One shortcut row: what it does, the keys, an optional Try button, and a clash warning. */
type Item = {
  key: string;
  label: string;
  group: string;
  value: string;
  set: (v: string) => void;
  /** action id to try it now (app-wide actions only) */
  action?: string;
};

const norm = (keys: string) => keys.trim().toLowerCase().replace(/\s+/g, "");

/**
 * Settings › Shortcuts: every Snow action in one list. Widget shortcuts (save clip, folder drawer…)
 * are stored in each widget's settings as before; app-wide ones in settings.shortcuts.
 */
export default function ShortcutsSection({
  settings,
  widgets,
}: {
  settings: Settings;
  widgets: WidgetInstance[];
}) {
  const [actions, setActions] = useState<ActionInfo[]>([]);
  const [note, setNote] = useState("");
  const widgetKey = widgets.map((w) => w.id + w.name + JSON.stringify(w.config?.audioDevices ?? "")).join();
  useEffect(() => {
    api
      .listActions()
      .then(setActions)
      .catch(() => setActions([]));
  }, [widgetKey, settings.obs?.enabled, settings.streamerbot?.connect]);

  const shortcuts = settings.shortcuts ?? {};
  const setGlobal = (id: string, keys: string) =>
    void api.setSettings({ ...settings, shortcuts: { ...shortcuts, [id]: keys } });
  const setWidget = (w: WidgetInstance, patch: Record<string, unknown>) =>
    void api.updateWidget(w.id, undefined, { ...(w.config as object), ...patch });

  const items: Item[] = [];
  for (const w of widgets.filter((w) => w.type === "recorder")) {
    const c = w.config as Record<string, unknown>;
    const mute = (c.muteHotkeys as Record<string, string>) ?? {};
    items.push(
      {
        key: `${w.id}:save`,
        label: "Save a clip",
        group: `Clipping · ${w.name}`,
        value: String(c.clipHotkey ?? ""),
        set: (v) => setWidget(w, { clipHotkey: v }),
      },
      {
        key: `${w.id}:toggle`,
        label: "Clipping on / off",
        group: `Clipping · ${w.name}`,
        value: String(c.toggleHotkey ?? ""),
        set: (v) => setWidget(w, { toggleHotkey: v }),
      },
      ...((c.audioDevices as string[]) ?? []).map((d) => ({
        key: `${w.id}:mute:${d}`,
        label: `Mute / unmute ${audioLabel(d)}`,
        group: `Clipping · ${w.name}`,
        value: mute[d] ?? "",
        set: (v: string) => setWidget(w, { muteHotkeys: { ...mute, [d]: v } }),
      })),
    );
  }
  for (const w of widgets.filter((w) => w.type === "folder" || w.config?.hotkey)) {
    const c = w.config as Record<string, unknown>;
    items.push({
      key: `${w.id}:drawer`,
      label: w.type === "folder" ? "Open / close the folder" : "Open / close the popup",
      group: `${w.type === "folder" ? "Folder" : "Widget"} · ${w.name}`,
      value: String(c.hotkey ?? ""),
      set: (v) => setWidget(w, { hotkey: v }),
    });
    if (w.type === "folder")
      items.push({
        key: `${w.id}:openall`,
        label: "Open all apps",
        group: `Folder · ${w.name}`,
        value: String(c.openAllHotkey ?? ""),
        set: (v) => setWidget(w, { openAllHotkey: v }),
      });
  }
  // App-wide actions; clipping and folder actions are already listed above with their widget.
  for (const a of actions.filter((a) => !a.id.startsWith("clip.") && !a.id.startsWith("folder."))) {
    items.push({
      key: a.id,
      label: a.label,
      group: a.group,
      value: shortcuts[a.id] ?? "",
      set: (v) => setGlobal(a.id, v),
      action: a.id,
    });
  }

  const owners = new Map<string, string[]>();
  for (const it of items) {
    if (!it.value.trim()) continue;
    const k = norm(it.value);
    owners.set(k, [...(owners.get(k) ?? []), it.label]);
  }
  const groups = Array.from(new Set(items.map((i) => i.group)));

  return (
    <PageCard
      id="settings-shortcuts"
      title="Shortcuts"
      hint="Click a box, then press the keys. Backspace clears. They work everywhere, even in games."
    >
      <p className="py-2 text-xs text-zinc-400">
        Using a Stream Deck? Add a <b>Hotkey</b> button and press the same keys there.
      </p>
      {groups.map((g) => (
        <div key={g} className="py-3">
          <div className="mb-1 text-xs font-semibold uppercase tracking-wide text-zinc-400">{g}</div>
          {items
            .filter((i) => i.group === g)
            .map((it) => {
              const clash = it.value.trim()
                ? (owners.get(norm(it.value)) ?? []).filter((l) => l !== it.label)
                : [];
              return (
                <div key={it.key} className={`flex flex-wrap items-center gap-2 py-1 ${clash.length ? "snow-clash-row" : ""}`}>
                  <span className="min-w-0 flex-1 text-sm">
                    {it.label}
                    {clash.length > 0 && (
                      <span className="snow-clash block text-xs font-semibold">Same keys as: {clash.join(", ")}</span>
                    )}
                  </span>
                  <HotkeyField
                    label={it.label}
                    value={it.value}
                    placeholder="No shortcut"
                    onChange={it.set}
                  />
                  {it.action && (
                    <button
                      className="snow-button"
                      title="Run it now"
                      onClick={() =>
                        void api
                          .runAction(it.action!)
                          .then(setNote)
                          .catch((e) => setNote(String(e)))
                      }
                    >
                      Try
                    </button>
                  )}
                </div>
              );
            })}
        </div>
      ))}
      {note && (
        <p className="py-2 text-xs text-zinc-400" role="status">
          {note}
        </p>
      )}
    </PageCard>
  );
}
