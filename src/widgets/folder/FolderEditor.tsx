import PixelIcon from "../common/PixelIcon";
import { LookFields } from "../common/Fields";
import HotkeyField from "../common/HotkeyField";
import { widgetLook } from "../../lib/glass";
import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import type { EditorProps } from "../types";
import type { FolderConfig } from "./types";
import AppIcon, { FolderGlyph } from "./AppIcon";
import AppPicker from "./AppPicker";
import {
  appFromUrl,
  appsFromPaths,
  canRunAsAdmin,
  folderStyle,
  mergeApps,
  pickFiles,
  pickImage,
} from "./utils";

const ICONS = [
  "folder",
  "running",
  "recorder",
  "twitch",
  "metrics",
  "settings",
  "globe",
  "music",
  "star",
  "launch",
  "camera",
  "game",
];

export default function FolderEditor({
  name,
  config,
  onChange,
  intent,
  settings,
}: EditorProps<FolderConfig>) {
  const [dragId, setDragId] = useState<string | null>(null);
  const [url, setUrl] = useState("");
  const [picker, setPicker] = useState(intent === "picker");
  useEffect(() => {
    if (intent === "picker") setPicker(true);
  }, [intent]);

  const set = (patch: Partial<FolderConfig>) => onChange({ config: { ...config, ...patch } });

  const move = (i: number, d: -1 | 1) => {
    const apps = [...config.apps];
    const j = i + d;
    if (j < 0 || j >= apps.length) return;
    [apps[i], apps[j]] = [apps[j], apps[i]];
    set({ apps });
  };

  const addFiles = async () => {
    const paths = await pickFiles();
    if (paths.length) set({ apps: mergeApps(config.apps, await appsFromPaths(paths)) });
  };

  const addUrl = () => {
    const a = appFromUrl(url);
    if (a) set({ apps: mergeApps(config.apps, [a]) });
    setUrl("");
  };

  const chooseImage = async () => {
    const src = await pickImage();
    if (!src) return;
    try {
      set({ image: await api.importImage(src) });
    } catch {
      /* ignore unreadable image */
    }
  };

  return (
    <div className="grid grid-cols-[1fr_260px] gap-6">
      <div className="space-y-5">
        <section className="space-y-3">
          <h3 className="text-xs font-semibold uppercase tracking-wide text-zinc-500">Identity</h3>
          <label className="flex items-center justify-between gap-3 text-sm text-zinc-300">
            Name
            <input
              value={name}
              onChange={(e) => onChange({ name: e.target.value })}
              className="w-56 rounded-md bg-zinc-800 px-3 py-1.5 text-sm outline-none ring-violet-500 focus:ring-1"
            />
          </label>

          <div className="flex items-center justify-between gap-3 text-sm text-zinc-300">
            Icon image
            <span className="flex items-center gap-2">
              {config.image && (
                <button
                  onClick={() => set({ image: null })}
                  className="rounded-md bg-zinc-800 px-3 py-1.5 text-xs text-zinc-300 hover:bg-zinc-700"
                >
                  Remove
                </button>
              )}
              <button
                onClick={chooseImage}
                className="rounded-md bg-zinc-800 px-3 py-1.5 text-xs text-zinc-100 hover:bg-zinc-700"
              >
                {config.image ? "Change image…" : "Choose image…"}
              </button>
            </span>
          </div>

          <div className="flex flex-wrap items-center gap-1.5">
            <span className="mr-1 text-xs text-zinc-500">
              {config.image ? "Pixel icon (unused):" : "Pixel icon:"}
            </span>
            {ICONS.map((e) => (
              <button
                key={e}
                onClick={() => set({ emoji: e })}
                className={`h-9 w-9 rounded-lg text-xl transition hover:bg-zinc-700 ${
                  config.emoji === e ? "bg-violet-600/40 ring-1 ring-violet-400" : "bg-zinc-800"
                }`}
              >
                <PixelIcon name={e} size={22} />
              </button>
            ))}
          </div>

          <label className="flex items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={config.showOpenAll !== false}
              onChange={(e) => set({ showOpenAll: e.target.checked })}
            />{" "}
            Show Open All in this folder
          </label>
          {config.showOpenAll !== false && (
            <label className="flex items-center justify-between gap-3 text-sm text-zinc-300">
              <span>
                Open All shortcut
                <span className="block text-xs text-zinc-500">
                  Launches every app in this folder · Backspace clears
                </span>
              </span>
              <HotkeyField
                label="Open All shortcut"
                value={config.openAllHotkey ?? ""}
                onChange={(v) => set({ openAllHotkey: v })}
              />
            </label>
          )}
          {config.showOpenAll !== false && settings && (
            <label className="flex items-center justify-between gap-3 text-sm text-zinc-300">
              <span>
                Pause between apps
                <span className="block text-xs text-zinc-500">
                  Open All waits this long between apps so your PC doesn&apos;t lag (all folders)
                </span>
              </span>
              <span className="flex items-center gap-2">
                <input
                  aria-label="Pause between apps"
                  type="number"
                  min={0}
                  max={5000}
                  step={50}
                  value={settings.openAllDelayMs}
                  onChange={(e) =>
                    void api.setSettings({
                      ...settings,
                      openAllDelayMs: Math.max(0, Number(e.target.value) || 0),
                    })
                  }
                  className="snow-select w-24 text-right"
                />
                <span className="text-sm text-zinc-500">ms</span>
              </span>
            </label>
          )}
          <label className="flex items-center justify-between gap-3 text-sm text-zinc-300">
            <span>
              Keyboard shortcut
              <span className="block text-xs text-zinc-500">
                Opens this folder from anywhere · Backspace clears
              </span>
            </span>
            <HotkeyField value={config.hotkey ?? ""} onChange={(v) => set({ hotkey: v })} />
          </label>
        </section>

        <section className="space-y-3">
          <LookFields config={{ ...config, accent: config.accent || config.border }} set={set} />
          <label className="flex items-center justify-between gap-3 text-sm text-zinc-300">
            Recently used apps first
            <input
              type="checkbox"
              checked={!!config.recentFirst}
              onChange={(e) => set({ recentFirst: e.target.checked })}
            />
          </label>
        </section>

        <section className="space-y-3">
          <div className="flex items-center justify-between gap-2">
            <h3 className="text-xs font-semibold uppercase tracking-wide text-zinc-500">
              Apps ({config.apps.length})
            </h3>
            <span className="flex gap-2">
              <button
                onClick={() => setPicker(true)}
                className="rounded-md bg-violet-600 px-3 py-1 text-xs font-medium text-white hover:bg-violet-500"
              >
                Browse installed apps…
              </button>
              <button
                onClick={addFiles}
                className="rounded-md bg-zinc-700 px-3 py-1 text-xs text-zinc-100 hover:bg-zinc-600"
              >
                + Add file…
              </button>
            </span>
          </div>
          <div className="flex gap-2">
            <input
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && addUrl()}
              placeholder="Add a URL, e.g. youtube.com"
              className="flex-1 rounded-md bg-zinc-800 px-3 py-1.5 text-sm outline-none ring-violet-500 focus:ring-1"
            />
            <button onClick={addUrl} className="rounded-md bg-zinc-700 px-3 text-sm hover:bg-zinc-600">
              Add
            </button>
          </div>
          <ul className="space-y-1">
            {config.apps.map((a, i) => (
              <li
                key={a.id}
                className="flex items-center gap-2 rounded-lg bg-zinc-800/70 p-1.5"
                onDragOver={(e) => {
                  if (dragId) e.preventDefault();
                }}
                onDrop={(e) => {
                  if (!dragId) return;
                  e.preventDefault();
                  const apps = [...config.apps];
                  const from = apps.findIndex((x) => x.id === dragId);
                  if (from >= 0 && from !== i) {
                    const [item] = apps.splice(from, 1);
                    apps.splice(i, 0, item);
                    set({ apps, recentFirst: false });
                  }
                  setDragId(null);
                }}
              >
                <span
                  draggable
                  onDragStart={(e) => {
                    setDragId(a.id);
                    e.dataTransfer.setData("text/plain", a.id);
                    e.dataTransfer.effectAllowed = "move";
                  }}
                  onDragEnd={() => setDragId(null)}
                  className="cursor-grab px-1 opacity-60"
                  title="Drag to reorder"
                >
                  ⠿
                </span>
                <div className="flex h-9 w-9 items-center justify-center">
                  <AppIcon app={a} size={30} />
                </div>
                <div className="min-w-0 flex-1">
                  <input
                    value={a.name}
                    onChange={(e) =>
                      set({
                        apps: config.apps.map((x) => (x.id === a.id ? { ...x, name: e.target.value } : x)),
                      })
                    }
                    className="w-full bg-transparent text-sm outline-none"
                  />
                  <div className="truncate text-[11px] text-zinc-500">{a.target}</div>
                </div>
                {canRunAsAdmin(a) && (
                  <label
                    title="Run this app as administrator (Windows will ask for permission)"
                    className="flex cursor-pointer items-center gap-1 rounded-md px-1.5 text-[11px] text-zinc-400 hover:text-zinc-100"
                  >
                    <input
                      type="checkbox"
                      checked={!!a.admin}
                      onChange={(e) =>
                        set({
                          apps: config.apps.map((x) =>
                            x.id === a.id ? { ...x, admin: e.target.checked } : x,
                          ),
                        })
                      }
                      className="accent-violet-500"
                    />
                    Admin
                  </label>
                )}
                <button onClick={() => move(i, -1)} className="px-1.5 text-zinc-400 hover:text-white">
                  ▲
                </button>
                <button onClick={() => move(i, 1)} className="px-1.5 text-zinc-400 hover:text-white">
                  ▼
                </button>
                <button
                  onClick={() => set({ apps: config.apps.filter((x) => x.id !== a.id) })}
                  className="px-1.5 text-red-400 hover:text-red-300"
                >
                  ✕
                </button>
              </li>
            ))}
            {config.apps.length === 0 && (
              <li className="rounded-lg border border-dashed border-zinc-700 p-4 text-center text-xs text-zinc-500">
                Nothing here yet. Click “Browse installed apps”, or drag .exe / .lnk files onto the folder.
              </li>
            )}
          </ul>
        </section>
      </div>

      {/* live preview: a taskbar-style tile */}
      <div>
        <h3 className="mb-3 text-xs font-semibold uppercase tracking-wide text-zinc-500">Preview</h3>
        <div
          className="flex h-56 items-end justify-center rounded-xl pb-5"
          style={{
            background:
              "linear-gradient(135deg,#0f172a,#312e81 50%,#831843), repeating-conic-gradient(#0000 0 25%, #fff1 0 50%) 0 0/16px 16px",
          }}
        >
          <div className="flex h-12 w-full items-center justify-center gap-2 bg-black/50 backdrop-blur">
            <div
              className="flex h-10 w-10 items-center justify-center"
              style={{ borderRadius: 10, ...widgetLook(config), ...folderStyle(config, 0, true) }}
              title={name}
            >
              <FolderGlyph image={config.image} emoji={config.emoji} size={22} />
            </div>
            <div className="h-6 w-6 rounded bg-sky-500/80" title="Start button" />
          </div>
        </div>
        <p className="mt-2 text-xs text-zinc-500">Shown as it sits on the taskbar, left of Start.</p>
      </div>

      {picker && (
        <AppPicker
          existing={config.apps}
          onAdd={(added) => set({ apps: mergeApps(config.apps, added) })}
          onClose={() => setPicker(false)}
        />
      )}
    </div>
  );
}
