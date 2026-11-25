import { defaultCompanionSlots } from "../popup/CompanionHost";
import Clips from "./Clips";
import CaptureControls from "./CaptureControls";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { convertFileSrc } from "@tauri-apps/api/core";
import { ask, open, message, save } from "@tauri-apps/plugin-dialog";
import { api } from "../lib/api";
import { THEME_OPTIONS } from "../lib/theme";
import { useAppState } from "../lib/store";
import type { Layer, WidgetInstance } from "../lib/types";
import { registry, widgetTypes } from "../widgets/registry";
import type { WidgetDefinition } from "../widgets/types";
import Themes from "./Themes";
import packageInfo from "../../package.json";

import PixelIcon from "../widgets/common/PixelIcon";

const APP_VERSION = `v${packageInfo.version}`;
/** Sounds that are on for a fresh install (matches sounds::default_events in Rust). */
const DEFAULT_SOUND_EVENTS = ["start", "stop", "error", "live"];

function Toggle({
  checked,
  onChange,
  disabled = false,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <button
      role="switch"
      disabled={disabled}
      type="button"
      aria-checked={checked}
      onClick={() => onChange(!checked)}
      className={`relative h-6 w-11 rounded-full transition ${checked ? "bg-violet-600" : "bg-zinc-700"}`}
    >
      <span
        className={`absolute top-0.5 h-5 w-5 rounded-full bg-white transition-all ${
          checked ? "left-[22px]" : "left-0.5"
        }`}
      />
    </button>
  );
}

function Row({ title, hint, children }: { title: string; hint?: string; children: React.ReactNode }) {
  return (
    <div className="snow-setting-row py-3">
      <div>
        <div className="text-sm text-zinc-100">{title}</div>
        {hint && <div className="text-xs text-zinc-500">{hint}</div>}
      </div>
      {children}
    </div>
  );
}

function AnimationPrompt({ onChoose }: { onChoose: (enabled: boolean) => Promise<void> }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    return () => element?.close();
  }, []);

  async function choose(enabled: boolean) {
    setSaving(true);
    setError("");
    try {
      await onChoose(enabled);
    } catch {
      setError("Could not save your animation choice. Try again.");
      setSaving(false);
    }
  }

  return (
    <dialog
      ref={dialog}
      className="snow-card snow-motion-dialog"
      aria-labelledby="snow-motion-title"
      onCancel={(event) => event.preventDefault()}
    >
      <h2 id="snow-motion-title" className="snow-display text-xl">
        Enable app animations?
      </h2>
      <p>
        Animations add falling pixel snow and stepped effects. When Windows animation effects are off, the
        snow stays still.
      </p>
      <p>You can change your choice anytime under Settings → Enable animations.</p>
      {error && <p role="alert">{error}</p>}
      <div className="flex flex-wrap gap-2">
        <button className="snow-action" disabled={saving} onClick={() => void choose(true)}>
          Enable animations
        </button>
        <button className="snow-action" autoFocus disabled={saving} onClick={() => void choose(false)}>
          Keep animations off
        </button>
      </div>
    </dialog>
  );
}

function EditorModal({
  instance,
  intent,
  onClose,
}: {
  instance: WidgetInstance;
  intent?: string;
  onClose: () => void;
}) {
  const def = registry[instance.type];
  const [draft, setDraft] = useState({ name: instance.name, config: instance.config });
  const timer = useRef<number | undefined>(undefined);
  if (!def) return null;
  const Editor = def.Editor;

  // Live-apply: widgets re-render as you tweak.
  const change = (p: { name?: string; config?: unknown }) => {
    const next = { name: p.name ?? draft.name, config: p.config ?? draft.config };
    setDraft(next);
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => api.updateWidget(instance.id, next.name, next.config), 120);
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-6">
      <div className="snow-editor hub-scroll max-h-full w-full max-w-4xl overflow-auto rounded-2xl border border-zinc-800 bg-zinc-900 p-6 shadow-2xl">
        <div className="mb-5 flex items-center justify-between">
          <h2 className="text-lg font-semibold">Edit {def.label}</h2>
          <button
            onClick={() => {
              window.clearTimeout(timer.current);
              void api
                .updateWidget(instance.id, draft.name, draft.config)
                .then(onClose)
                .catch((e) => message(String(e), { kind: "error" }));
            }}
            className="rounded-md bg-violet-600 px-4 py-1.5 text-sm text-white font-medium hover:bg-violet-500"
          >
            Done
          </button>
        </div>
        <p className="mb-4 text-xs text-zinc-500">
          Widget colors and glass settings are shown when Custom widget appearance is enabled in app Settings.
          Other changes apply immediately.
        </p>
        <Editor name={draft.name} config={draft.config} onChange={change} intent={intent} />
      </div>
    </div>
  );
}

interface EditRequest {
  id: string;
  intent?: string;
  nonce: number;
}

export default function Hub() {
  const state = useAppState();
  const [edit, setEdit] = useState<EditRequest | null>(null);
  const [addOpen, setAddOpen] = useState(false);
  const [page, setPage] = useState<"home" | "widgets" | "clips" | "settings" | "about">("home");
  const [autostart, setAutostart] = useState(false);
  const [switching, setSwitching] = useState(false);
  const [monitors, setMonitors] = useState<{ name: string; width: number; height: number }[]>([]);
  const [sidebarCollapsed, setSidebarCollapsed] = useState(
    () => localStorage.getItem("snow-sidebar-collapsed") === "yes",
  );
  useEffect(() => {
    if (page !== "settings") return;
    let dead = false;
    const refresh = () =>
      api
        .floatingMonitors()
        .then((v) => {
          if (!dead) setMonitors(v);
        })
        .catch(() => {});
    void refresh();
    const timer = window.setInterval(refresh, 5000);
    return () => {
      dead = true;
      window.clearInterval(timer);
    };
  }, [page]);
  useEffect(() => {
    localStorage.setItem("snow-sidebar-collapsed", sidebarCollapsed ? "yes" : "no");
  }, [sidebarCollapsed]);

  useEffect(() => {
    api.getAutostart().then(setAutostart);
    const subs = [
      listen<{ id: string; intent?: string | null }>("edit-widget", (e) =>
        setEdit({ id: e.payload.id, intent: e.payload.intent ?? undefined, nonce: Date.now() }),
      ),
      listen("open-add", () => {
        setPage("widgets");
        setAddOpen(true);
      }),
      listen("open-settings", () => {
        setPage("settings");
        setAddOpen(false);
      }),
      listen("state-changed", () => api.getAutostart().then(setAutostart)),
    ];
    return () => {
      subs.forEach((p) => p.then((u) => u()));
    };
  }, []);

  if (!state) return <div className="h-full bg-zinc-950" />;
  const { settings, widgets } = state;
  const verticalFloating =
    !settings.dock && (settings.floatingEdge === "left" || settings.floatingEdge === "right");
  const chooseAnimations = (animations: boolean) =>
    api.setSettings({ ...settings, animations, animationChoiceMade: true });
  const editingInstance = edit ? widgets.find((w) => w.id === edit.id) : undefined;

  const addWidget = async (def: WidgetDefinition) => {
    const widget: WidgetInstance = {
      id: crypto.randomUUID(),
      type: def.type,
      name: def.defaultName,
      w: def.defaultSize.w,
      h: def.defaultSize.h,
      freeW: def.defaultSize.w,
      freeH: def.defaultSize.h,
      dockZone: def.dock?.zone ?? "apps",
      config: def.defaultConfig(),
    };
    await api.createWidget(widget);
    setAddOpen(false);
    setEdit({ id: widget.id, nonce: Date.now() });
  };

  const remove = async (w: WidgetInstance) => {
    if (await ask(`Delete "${w.name}"?`, { title: "Delete widget", kind: "warning" }))
      await api.deleteWidget(w.id);
  };

  return (
    <div className="snow-frame">
      <div
        className="snow-titlebar"
        data-tauri-drag-region
        onDoubleClick={(e) => {
          if (e.target === e.currentTarget) void getCurrentWindow().toggleMaximize();
        }}
      >
        <span className="snow-title-brand" data-tauri-drag-region>
          <PixelIcon name="snow" size={16} /> SNOW’S WIDGETS
        </span>
        <div className="snow-window-controls">
          <button aria-label="Minimize" onClick={() => void getCurrentWindow().minimize()}>
            −
          </button>
          <button aria-label="Maximize or restore" onClick={() => void getCurrentWindow().toggleMaximize()}>
            □
          </button>
          <button aria-label="Close" onClick={() => void getCurrentWindow().close()}>
            ×
          </button>
        </div>
      </div>
      <div className="snow-shell">
        <aside
          className={`snow-sidebar ${sidebarCollapsed ? "snow-sidebar-collapsed" : ""}`}
          aria-label="Main navigation"
        >
          <button
            className="snow-action mb-3 self-end !p-2"
            title={sidebarCollapsed ? "Expand sidebar" : "Collapse sidebar"}
            aria-label={sidebarCollapsed ? "Expand sidebar" : "Collapse sidebar"}
            onClick={() => setSidebarCollapsed((v) => !v)}
            aria-expanded={!sidebarCollapsed}
          >
            <svg
              width="16"
              height="16"
              viewBox="0 0 16 16"
              aria-hidden="true"
              style={{
                display: "block",
                margin: "auto",
                transform: sidebarCollapsed ? "rotate(180deg)" : undefined,
              }}
            >
              <path
                fill="currentColor"
                shapeRendering="crispEdges"
                d="M10 1h3v3h-3z M7 4h3v3H7z M4 7h3v3H4z M7 10h3v3H7z M10 13h3v3h-3z"
              />
            </svg>
          </button>
          <div className="snow-sidebar-brand flex items-center gap-3 mb-5">
            <span style={{ color: "#A8DCFF" }}>
              <PixelIcon name="snow" size={32} />
            </span>
            <div>
              <div className="snow-display">SNOW</div>
            </div>
          </div>
          {(
            [
              ["home", "Home", "snow"],
              ["widgets", "Widgets", "folder"],
              ["clips", "Clips", "recorder"],
              ["settings", "Settings", "running"],
              ["about", "About", "snow"],
            ] as const
          ).map(([id, label, icon]) => (
            <button
              key={id}
              className="snow-nav"
              title={label}
              aria-label={label}
              aria-current={page === id ? "page" : undefined}
              onClick={() => {
                setPage(id);
                setAddOpen(false);
              }}
            >
              <PixelIcon name={icon} size={16} />
              <span>{label}</span>
            </button>
          ))}
          <div className="snow-sidebar-footer mt-auto text-xs opacity-80">
            CREATED BY SNOW
            <br />
            {APP_VERSION}
          </div>
        </aside>
        <main className="snow-content">
          <div className="snow-rc2-snow" aria-hidden="true" />
          <div className="snow-hub-scroll hub-scroll">
            {settings.backgroundImage && (
              <div aria-hidden="true" className="snow-background">
                <img
                  src={convertFileSrc(settings.backgroundImage)}
                  onError={(e) => {
                    e.currentTarget.style.display = "none";
                  }}
                  style={{ filter: `blur(${settings.backgroundBlur ?? 0}px)` }}
                />
                <div
                  style={{ background: "var(--snow-950)", opacity: (settings.backgroundDim ?? 65) / 100 }}
                />
              </div>
            )}
            <div
              className={`snow-hub-layout mx-auto w-full max-w-none space-y-6 p-4 md:p-6 2xl:p-8 ${settings.backgroundImage ? "snow-photo-content" : ""}`}
            >
              <header className="flex items-center justify-between">
                <div>
                  <h1 key={page} className="snow-display text-2xl snow-pixel-page">
                    {
                      {
                        home: "Welcome back",
                        widgets: "Widgets",
                        clips: "My clips",
                        settings: "Settings",
                        about: "About Snow",
                      }[page]
                    }
                  </h1>
                  <p className="text-sm text-zinc-500">
                    {settings.closeBehavior === "exit"
                      ? "Closing this window exits Snow’s Widgets."
                      : "Closing this window keeps your widgets running in the system tray."}
                  </p>
                </div>
                <div className="snow-add-widget">
                  <button
                    onClick={() => {
                      setPage("widgets");
                      setAddOpen((v) => !v);
                    }}
                    className="rounded-lg bg-violet-600 px-4 py-2 text-sm text-white font-medium hover:bg-violet-500"
                  >
                    + Add New Widget
                  </button>
                  {addOpen && (
                    <div className="snow-add-menu absolute z-40 mt-2 w-80 rounded-xl border border-zinc-800 bg-zinc-900 p-1.5 shadow-2xl">
                      {widgetTypes.map((d) => (
                        <button
                          key={d.type}
                          onClick={() => addWidget(d)}
                          className="flex w-full items-start gap-3 rounded-lg p-3 text-left hover:bg-zinc-800"
                        >
                          <PixelIcon name={d.type === "ram" ? "metrics" : d.type} size={28} />
                          <span>
                            <span className="block text-sm font-medium">{d.label}</span>
                            <span className="block text-xs text-zinc-500">{d.description}</span>
                          </span>
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              </header>

              {page === "home" && (
                <>
                  <div className="snow-card flex items-center gap-4">
                    <span style={{ color: "var(--snow-accent)" }}>
                      <PixelIcon name="snow" size={72} />
                    </span>
                    <div>
                      <h2 className="snow-display text-2xl">Your desktop. Your game. Your space.</h2>
                      <p className="text-sm text-zinc-500 mt-2">Native clipping · Desktop widgets</p>
                    </div>
                  </div>
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                    <div className="snow-card">
                      <p className="text-xs text-zinc-500">Configured widgets</p>
                      <p className="text-3xl font-semibold">{widgets.length}</p>
                    </div>
                    <div className="snow-card">
                      <p className="text-xs text-zinc-500">Capture backend</p>
                      <p className="text-xl font-semibold">Native libobs</p>
                    </div>
                  </div>
                  <button className="bg-violet-600 px-4 py-2" onClick={() => setPage("widgets")}>
                    Manage widgets
                  </button>
                </>
              )}
              {page === "home" && <CaptureControls widgets={widgets} />}
              {page === "clips" && (
                <Clips
                  dirs={widgets
                    .filter((w) => w.type === "recorder")
                    .map((w) => String(w.config?.videoDir ?? ""))}
                />
              )}
              {page === "about" && (
                <div className="snow-card flex flex-col items-center gap-4">
                  <span style={{ color: "var(--snow-accent)" }}>
                    <PixelIcon name="snow" size={96} />
                  </span>
                  <h2 className="snow-display text-2xl">Snow's Widgets</h2>
                  <p>Created by Snow · {APP_VERSION}</p>
                  <p className="text-sm text-zinc-500">Native libobs capture</p>
                  <div className="text-sm space-y-2">
                    <p>Discord: Sn5i</p>
                    <p>X: @xSnow55</p>
                  </div>
                </div>
              )}
              {page === "settings" && (
                <>
                  <nav className="snow-settings-jump" aria-label="Settings sections">
                    {[
                      ["appearance", "Appearance"],
                      ["display", "Display & startup"],
                      ["channels", "Twitch"],
                      ...(settings.customWidgetStyles ? [["themes", "Widget themes"]] : []),
                      ["backup", "Configuration"],
                    ].map(([id, label]) => (
                      <a
                        key={id}
                        href={`#settings-${id}`}
                        onClick={(e) => {
                          e.preventDefault();
                          document.getElementById(`settings-${id}`)?.scrollIntoView({ block: "start" });
                        }}
                      >
                        {label}
                      </a>
                    ))}
                  </nav>
                  <section id="settings-appearance" className="space-y-2 scroll-mt-16">
                    <h2 className="text-sm font-semibold text-zinc-500">Appearance &amp; behavior</h2>
                    <div className="divide-y divide-zinc-800 rounded-2xl border border-zinc-700 bg-zinc-900 px-5">
                      <Row
                        title="Theme"
                        hint={
                          (THEME_OPTIONS.find((t) => t.value === (settings.theme ?? "system"))?.hint ?? "") +
                          (settings.theme === "background" && !settings.backgroundImage
                            ? " · Choose a background photo below to use this theme."
                            : "")
                        }
                      >
                        <select
                          aria-label="Theme"
                          value={settings.theme ?? "system"}
                          onChange={(e) =>
                            api.setSettings({ ...settings, theme: e.target.value as typeof settings.theme })
                          }
                          className="rounded-lg bg-zinc-800 px-3 py-2 text-sm"
                        >
                          {THEME_OPTIONS.map((t) => (
                            <option key={t.value} value={t.value}>
                              {t.label}
                            </option>
                          ))}
                        </select>
                      </Row>
                      <Row
                        title="Background photo"
                        hint="Choose a local JPG, PNG or WebP. A copy is stored in app data."
                      >
                        <div className="flex gap-2">
                          <button
                            className="bg-zinc-800 px-3 py-2 text-sm"
                            onClick={async () => {
                              try {
                                const src = await open({
                                  multiple: false,
                                  filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp"] }],
                                });
                                if (typeof src === "string") {
                                  const file = await api.importImage(src);
                                  await api.setSettings({ ...settings, backgroundImage: file });
                                }
                              } catch (e) {
                                await message(String(e), {
                                  title: "Background import failed",
                                  kind: "error",
                                });
                              }
                            }}
                          >
                            Choose photo
                          </button>
                          {settings.backgroundImage && (
                            <button
                              className="bg-zinc-800 px-3 py-2 text-sm"
                              onClick={() => api.setSettings({ ...settings, backgroundImage: null })}
                            >
                              Remove
                            </button>
                          )}
                        </div>
                      </Row>
                      {settings.backgroundImage && (
                        <>
                          <Row title="Background dimming">
                            <input
                              aria-label="Background dimming"
                              type="range"
                              min={0}
                              max={90}
                              value={settings.backgroundDim ?? 65}
                              onChange={(e) =>
                                api.setSettings({ ...settings, backgroundDim: Number(e.target.value) })
                              }
                            />
                            <span>{settings.backgroundDim ?? 65}%</span>
                          </Row>
                          <Row title="Photo blur">
                            <input
                              aria-label="Photo blur"
                              type="range"
                              min={0}
                              max={20}
                              value={settings.backgroundBlur ?? 0}
                              onChange={(e) =>
                                api.setSettings({ ...settings, backgroundBlur: Number(e.target.value) })
                              }
                            />
                            <span>{settings.backgroundBlur ?? 0}px</span>
                          </Row>
                        </>
                      )}
                      <Row
                        title="Application sounds"
                        hint="Optional short local pixel-style tones. Uses the Windows default playback device."
                      >
                        <Toggle
                          checked={settings.soundsEnabled !== false}
                          onChange={(v) => api.setSettings({ ...settings, soundsEnabled: v })}
                        />
                      </Row>
                      {settings.soundsEnabled !== false && (
                        <>
                          <Row title="Sound volume">
                            <input
                              type="range"
                              aria-label="Sound volume"
                              min={0}
                              max={100}
                              value={settings.soundVolume ?? 25}
                              onChange={(e) =>
                                api.setSettings({ ...settings, soundVolume: Number(e.target.value) })
                              }
                            />
                            <span>{settings.soundVolume ?? 25}%</span>
                          </Row>
                          <div className="grid grid-cols-2 gap-2 py-3">
                            {(
                              [
                                ["popup", "Widget popup"],
                                ["button", "Button interaction"],
                                ["start", "Clipping enabled"],
                                ["stop", "Clipping disabled"],
                                ["saved", "Clip saved"],
                                ["error", "Clip error"],
                                ["live", "Twitch live"],
                              ] as const
                            ).map(([id, label]) => {
                              const events = settings.soundEvents ?? DEFAULT_SOUND_EVENTS;
                              return (
                                <label key={id} className="flex gap-2 text-xs items-center">
                                  <input
                                    type="checkbox"
                                    checked={events.includes(id)}
                                    onChange={(e) =>
                                      api.setSettings({
                                        ...settings,
                                        soundEvents: e.target.checked
                                          ? [...events, id]
                                          : events.filter((x) => x !== id),
                                      })
                                    }
                                  />
                                  {label}
                                </label>
                              );
                            })}
                          </div>
                        </>
                      )}
                      <Row
                        title="Enable animations"
                        hint="Controls decorative effects across the app. With Windows animation effects off, snow stays still."
                      >
                        <Toggle
                          checked={settings.animationChoiceMade && settings.animations}
                          onChange={chooseAnimations}
                        />
                      </Row>
                      <Row
                        title="When I close Snow’s Widgets"
                        hint="Stay in tray keeps widgets and an active replay buffer running. Exit stops clipping and closes all widgets."
                      >
                        <select
                          aria-label="Close behavior"
                          value={settings.closeBehavior ?? "tray"}
                          onChange={(e) =>
                            api.setSettings({
                              ...settings,
                              closeBehavior: e.target.value as typeof settings.closeBehavior,
                            })
                          }
                          className="rounded-lg bg-zinc-800 px-3 py-2 text-sm"
                        >
                          <option value="tray">Stay in tray</option>
                          <option value="exit">Exit application</option>
                        </select>
                      </Row>
                      <Row
                        title="Hide widgets in fullscreen"
                        hint="Hide the bar when a fullscreen app covers its display. Restore it when the desktop returns."
                      >
                        <Toggle
                          checked={settings.hideInFullscreen ?? true}
                          onChange={(v) => api.setSettings({ ...settings, hideInFullscreen: v })}
                        />
                      </Row>
                      <Row
                        title="Custom widget appearance"
                        hint="Optional: use your saved per-widget colors, glass and glow instead of the unified theme."
                      >
                        <Toggle
                          checked={settings.customWidgetStyles ?? false}
                          onChange={(v) => api.setSettings({ ...settings, customWidgetStyles: v })}
                        />
                      </Row>
                    </div>
                  </section>
                  <h2 id="settings-display" className="text-sm font-semibold text-zinc-500 scroll-mt-16">
                    Widget display &amp; startup
                  </h2>
                  <section className="divide-y divide-zinc-800 rounded-2xl border border-zinc-800 bg-zinc-900/60 px-5">
                    <Row
                      title="Widget display mode"
                      hint="AppBar reserves desktop space; floating and hidden modes do not."
                    >
                      <select
                        aria-label="Widget display mode"
                        disabled={switching}
                        className="bg-zinc-800 p-2 text-sm"
                        value={settings.dock ? "appbar" : settings.undockedMode}
                        onChange={async (e) => {
                          const v = e.target.value;
                          setSwitching(true);
                          try {
                            await api.setSettings({
                              ...settings,
                              dock: v === "appbar",
                              undockedMode: v === "hidden" ? "hidden" : "floating",
                            });
                          } catch (err) {
                            await message(String(err), { kind: "error" });
                          } finally {
                            setSwitching(false);
                          }
                        }}
                      >
                        <option value="appbar">AppBar</option>
                        <option value="floating">Floating bar</option>
                        <option value="hidden">Hidden</option>
                      </select>
                    </Row>
                    {!settings.dock && settings.undockedMode === "floating" && (
                      <>
                        <Row title="Display" hint="If disconnected, the primary display is used.">
                          <select
                            className="bg-zinc-800 p-2 text-sm"
                            value={settings.floatingMonitor}
                            onChange={(e) =>
                              api.setSettings({ ...settings, floatingMonitor: e.target.value })
                            }
                          >
                            <option value="">Primary display</option>
                            {settings.floatingMonitor &&
                              !monitors.some((m) => m.name === settings.floatingMonitor) && (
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
                            className="bg-zinc-800 p-2 text-sm"
                            value={settings.floatingEdge}
                            onChange={(e) =>
                              api.setSettings({
                                ...settings,
                                floatingEdge: e.target.value as typeof settings.floatingEdge,
                              })
                            }
                          >
                            <option value="top">Top</option>
                            <option value="bottom">Bottom</option>
                            <option value="left">Left</option>
                            <option value="right">Right</option>
                          </select>
                        </Row>
                        <Row title="Floating alignment">
                          <select
                            className="bg-zinc-800 p-2 text-sm"
                            value={settings.floatingAlignment}
                            onChange={(e) =>
                              api.setSettings({
                                ...settings,
                                floatingAlignment: e.target.value as typeof settings.floatingAlignment,
                              })
                            }
                          >
                            <option value="left">
                              {["left", "right"].includes(settings.floatingEdge) ? "Top" : "Left"}
                            </option>
                            <option value="center">Center</option>
                            <option value="right">
                              {["left", "right"].includes(settings.floatingEdge) ? "Bottom" : "Right"}
                            </option>
                          </select>
                        </Row>
                        <Row title="Edge spacing">
                          <input
                            aria-label="Edge spacing"
                            type="number"
                            min={0}
                            max={40}
                            value={settings.floatingGap}
                            onChange={(e) =>
                              api.setSettings({
                                ...settings,
                                floatingGap: Math.min(40, Math.max(0, Number(e.target.value) || 0)),
                              })
                            }
                          />
                          <span className="text-xs">px</span>
                        </Row>
                        <Row title="Default floating arrangement">
                          <button
                            className="snow-action"
                            onClick={() =>
                              api.setSettings({
                                ...settings,
                                floatingMonitor: "",
                                floatingEdge: "top",
                                floatingAlignment: "center",
                                floatingGap: 8,
                              })
                            }
                          >
                            Restore defaults
                          </button>
                        </Row>
                      </>
                    )}
                    {!settings.dock && settings.undockedMode === "hidden" && (
                      <p className="py-3 text-xs opacity-70">
                        Desktop widgets are hidden. The tray, clipping hotkey and Twitch notifications remain
                        independent.
                      </p>
                    )}
                    {settings.dock && (
                      <Row
                        title="AppBar appearance"
                        hint="Match the Windows taskbar light/dark mode and accent tint, independently of the main app theme."
                      >
                        <select
                          aria-label="AppBar appearance"
                          value={settings.appbarTheme ?? "snow"}
                          onChange={(e) =>
                            api.setSettings({
                              ...settings,
                              appbarTheme: e.target.value as typeof settings.appbarTheme,
                            })
                          }
                          className="bg-zinc-800 px-3 py-2 text-sm"
                        >
                          <option value="snow">Snow theme</option>
                          <option value="windows">Match Windows 11 taskbar</option>
                        </select>
                      </Row>
                    )}
                    {settings.dock && (
                      <Row
                        title="Twitch / Metrics sides"
                        hint="Swap the Twitch and Metrics groups; other widgets keep their relative order."
                      >
                        <select
                          aria-label="Twitch side"
                          value={settings.twitchSide ?? "right"}
                          onChange={(e) =>
                            api.setSettings({ ...settings, twitchSide: e.target.value as "left" | "right" })
                          }
                        >
                          <option value="right">Metrics left · Twitch right</option>
                          <option value="left">Twitch left · Metrics right</option>
                        </select>
                      </Row>
                    )}
                    {settings.dock && (
                      <Row
                        title="Center widget group alignment"
                        hint="Move the center group. Metrics, RAM Optimizer, and Twitch stay on their assigned sides."
                      >
                        <select
                          aria-label="Center widget group alignment"
                          value={settings.appbarAlignment ?? "center"}
                          onChange={(e) =>
                            api.setSettings({
                              ...settings,
                              appbarAlignment: e.target.value as typeof settings.appbarAlignment,
                            })
                          }
                          className="bg-zinc-800 px-3 py-2 text-sm"
                        >
                          <option value="left">Left</option>
                          <option value="center">Center (default)</option>
                          <option value="right">Right</option>
                        </select>
                      </Row>
                    )}
                    {settings.dock && (
                      <Row
                        title="Start Companion Mode"
                        hint="Open your widget panels around Windows Start. Choose which widgets appear around Start."
                      >
                        <Toggle
                          checked={settings.startCompanion !== false}
                          onChange={(v) => api.setSettings({ ...settings, startCompanion: v })}
                        />
                      </Row>
                    )}
                    {settings.dock && settings.startCompanion !== false && (
                      <div className="space-y-2 py-3">
                        <div className="text-sm font-semibold">Companion panel arrangement</div>
                        <p className="text-xs opacity-65">
                          Choose a position for each widget type. Selecting an occupied position moves the
                          other panel to the previous position. If the previous position was Hidden, the other
                          panel is hidden.
                        </p>
                        {(
                          [
                            ["folder", "App Folders"],
                            ["twitch", "Twitch"],
                            ["running", "Running Apps"],
                            ["recorder", "Clipping"],
                            ["ram", "RAM Optimizer"],
                          ] as const
                        ).map(([kind, name]) => {
                          const map = { ...defaultCompanionSlots, ...settings.companionSlots };
                          return (
                            <Row key={kind} title={name}>
                              <select
                                aria-label={`${name} companion position`}
                                value={map[kind] ?? "hidden"}
                                onChange={(e) => {
                                  const v = e.target.value;
                                  const next = { ...map };
                                  const other = Object.keys(next).find(
                                    (k) => k !== kind && next[k] === v && v !== "hidden",
                                  );
                                  if (other) next[other] = map[kind] ?? "hidden";
                                  next[kind] = v;
                                  void api.setSettings({ ...settings, companionSlots: next });
                                }}
                                className="rounded bg-zinc-800 px-2 py-1.5 text-sm"
                              >
                                <option value="upper-left">Upper left</option>
                                <option value="lower-left">Lower left</option>
                                <option value="right">Right</option>
                                <option value="above">Above Start</option>
                                <option value="hidden">Hidden</option>
                              </select>
                            </Row>
                          );
                        })}
                        <button
                          className="rounded border border-snow-ink/20 px-3 py-2 text-sm"
                          onClick={() =>
                            void api.setSettings({
                              ...settings,
                              companionSlots: { ...defaultCompanionSlots },
                            })
                          }
                        >
                          Restore default arrangement
                        </button>
                        {widgets.filter((w) => w.enabled !== false && w.type in defaultCompanionSlots)
                          .length > 0 && (
                          <>
                            <div className="mt-3 text-sm font-semibold">Individual widgets</div>
                            {widgets
                              .filter((w) => w.enabled !== false && w.type in defaultCompanionSlots)
                              .map((w) => (
                                <Row key={w.id} title={w.name} hint={registry[w.type]?.label}>
                                  <Toggle
                                    checked={!w.config.companionHidden}
                                    onChange={(v) =>
                                      api.updateWidget(w.id, undefined, { ...w.config, companionHidden: !v })
                                    }
                                  />
                                </Row>
                              ))}
                          </>
                        )}
                        <p className="text-xs opacity-65">
                          Companion mouse controls leave keyboard focus with Start. Text searching remains
                          available in normal popups.
                        </p>
                      </div>
                    )}
                    {(settings.dock || settings.undockedMode === "floating") && (
                      <Row
                        title="Widget bar height"
                        hint="32, 40 or 48 logical pixels. Windows adjusts for display scaling."
                      >
                        <select
                          value={settings.appbarHeight ?? 32}
                          onChange={(e) =>
                            api.setSettings({ ...settings, appbarHeight: Number(e.target.value) })
                          }
                          className="bg-zinc-800 px-3 py-2 text-sm"
                        >
                          {[32, 40, 48].map((h) => (
                            <option key={h} value={h}>
                              {h} px
                            </option>
                          ))}
                        </select>
                      </Row>
                    )}
                    {(settings.dock || settings.undockedMode === "floating") && (
                      <Row title="Widget spacing" hint="Gap between widgets in the current bar.">
                        <span className="flex items-center gap-2">
                          <input
                            type="number"
                            min={0}
                            max={verticalFloating ? 12 : 40}
                            step={2}
                            value={Math.min(verticalFloating ? 12 : 40, settings.dockOffset)}
                            onChange={(e) =>
                              api.setSettings({
                                ...settings,
                                dockOffset: Math.min(
                                  verticalFloating ? 12 : 40,
                                  Math.max(0, Number(e.target.value) || 0),
                                ),
                              })
                            }
                            className="w-20 rounded-md bg-zinc-800 px-3 py-1.5 text-right text-sm outline-none"
                          />
                          <span className="text-sm text-zinc-500">px</span>
                          <button
                            onClick={() => api.dockNow()}
                            className="rounded-md bg-zinc-800 px-3 py-1.5 text-sm hover:bg-zinc-700"
                          >
                            Re-align now
                          </button>
                        </span>
                      </Row>
                    )}
                    {(settings.dock || settings.undockedMode === "floating") && (
                      <Row title="Bar edge padding" hint="Symmetric padding around the widget group.">
                        <span className="flex items-center gap-2">
                          <input
                            type="number"
                            min={0}
                            max={verticalFloating ? 16 : 400}
                            step={2}
                            value={Math.min(verticalFloating ? 16 : 400, settings.dockLeftOffset)}
                            onChange={(e) =>
                              api.setSettings({
                                ...settings,
                                dockLeftOffset: Math.min(
                                  verticalFloating ? 16 : 400,
                                  Math.max(0, Number(e.target.value) || 0),
                                ),
                              })
                            }
                            className="w-20 rounded-md bg-zinc-800 px-3 py-1.5 text-right text-sm outline-none"
                          />
                          <span className="text-sm text-zinc-500">px</span>
                        </span>
                      </Row>
                    )}
                    <Row title="Start minimized" hint="Launch with only the taskbar widgets and tray icon.">
                      <Toggle
                        checked={settings.startMinimized ?? true}
                        onChange={(v) => api.setSettings({ ...settings, startMinimized: v })}
                      />
                    </Row>
                    <Row
                      title="Launch at Windows startup"
                      hint="Start the hub and restore your widgets at login"
                    >
                      <Toggle checked={autostart} onChange={(v) => api.setAutostart(v).then(setAutostart)} />
                    </Row>
                    <Row title="Lock widget positions" hint="Prevents dragging widgets by accident">
                      <Toggle
                        checked={settings.locked}
                        onChange={(v) => api.setSettings({ ...settings, locked: v })}
                      />
                    </Row>
                    {!settings.dock && settings.undockedMode === "floating" && (
                      <Row title="Window layer" hint="Always on top, normal, or pinned behind other windows">
                        <select
                          value={settings.layer}
                          onChange={(e) => api.setSettings({ ...settings, layer: e.target.value as Layer })}
                          className="rounded-md bg-zinc-800 px-3 py-1.5 text-sm outline-none"
                        >
                          <option value="top">Always on top</option>
                          <option value="normal">Normal</option>
                          <option value="bottom">Behind other windows</option>
                        </select>
                      </Row>
                    )}
                    <Row
                      title="“Open All” stagger delay"
                      hint="Pause between each app so your PC doesn't lag"
                    >
                      <span className="flex items-center gap-2">
                        <input
                          type="number"
                          min={0}
                          max={5000}
                          step={50}
                          value={settings.openAllDelayMs}
                          onChange={(e) =>
                            api.setSettings({
                              ...settings,
                              openAllDelayMs: Math.max(0, Number(e.target.value) || 0),
                            })
                          }
                          className="w-24 rounded-md bg-zinc-800 px-3 py-1.5 text-right text-sm outline-none"
                        />
                        <span className="text-sm text-zinc-500">ms</span>
                      </span>
                    </Row>
                  </section>

                  <section id="settings-channels" className="space-y-2 scroll-mt-16">
                    <div className="flex items-center justify-between">
                      <h2 className="text-sm font-semibold text-zinc-500">Twitch channels</h2>
                      <button
                        className="rounded bg-zinc-800 px-3 py-1.5 text-xs"
                        onClick={() => void addWidget(registry.twitch)}
                      >
                        + Add channel
                      </button>
                    </div>
                    <div className="divide-y divide-zinc-800 rounded-2xl border border-zinc-800 bg-zinc-900/60 px-5">
                      {!widgets.some((w) => w.type === "twitch") && (
                        <p className="py-3 text-xs opacity-65">
                          No channels configured. Add a channel to follow its live status.
                        </p>
                      )}
                      {widgets
                        .filter((w) => w.type === "twitch")
                        .map((w) => (
                          <Row key={w.id} title={w.name} hint={`twitch.tv/${w.config.channel || "…"}`}>
                            <div className="flex items-center gap-2">
                              <span className="text-xs">Notify</span>
                              <Toggle
                                checked={!!w.config.liveNotifications}
                                onChange={(v) =>
                                  api.updateWidget(w.id, undefined, { ...w.config, liveNotifications: v })
                                }
                              />
                              <button
                                className="rounded bg-zinc-800 px-2 py-1.5 text-xs"
                                onClick={() => setEdit({ id: w.id, nonce: Date.now() })}
                              >
                                Edit
                              </button>
                              <button
                                className="rounded bg-zinc-800 px-2 py-1.5 text-xs text-red-400"
                                onClick={() => void remove(w)}
                              >
                                Delete
                              </button>
                            </div>
                          </Row>
                        ))}
                    </div>
                  </section>
                  {settings.customWidgetStyles && <Themes widgets={widgets} />}
                  <section id="settings-backup" className="snow-card space-y-3 scroll-mt-16">
                    <h2 className="snow-display text-lg">Configuration backup</h2>
                    <p className="text-sm opacity-70">
                      Export widgets and settings to a local JSON file. Clips, images, icons and installed
                      programs are not copied. Import only backups you trust; existing configuration is backed
                      up before replacement.
                    </p>
                    <div className="flex flex-wrap gap-2">
                      <button
                        className="snow-action"
                        onClick={async () => {
                          try {
                            const path = await save({
                              defaultPath: "Snow-Widgets-config.json",
                              filters: [{ name: "JSON", extensions: ["json"] }],
                            });
                            if (path) {
                              await api.exportConfig(path);
                              await message("Configuration exported.");
                            }
                          } catch (e) {
                            await message(String(e), { kind: "error" });
                          }
                        }}
                      >
                        Export configuration
                      </button>
                      <button
                        className="snow-action"
                        onClick={async () => {
                          try {
                            const path = await open({
                              multiple: false,
                              filters: [{ name: "JSON", extensions: ["json"] }],
                            });
                            if (
                              typeof path === "string" &&
                              (await ask(
                                "Replace current widgets and settings with this trusted backup? Clipping must be stopped.",
                                { title: "Import configuration", kind: "warning" },
                              ))
                            ) {
                              await api.importConfig(path);
                              await message("Configuration imported.");
                            }
                          } catch (e) {
                            await message(String(e), { kind: "error" });
                          }
                        }}
                      >
                        Import configuration
                      </button>
                      <button
                        className="snow-action"
                        onClick={() =>
                          api.openDataFolder().catch((e) => message(String(e), { kind: "error" }))
                        }
                      >
                        Open backup folder
                      </button>
                    </div>
                  </section>
                  <p className="text-xs text-zinc-500">Snow’s Widgets {APP_VERSION}</p>
                </>
              )}

              {page === "widgets" && (
                <section>
                  <div className="mb-3 flex items-center justify-between">
                    <h2 className="text-sm font-semibold uppercase tracking-wide text-zinc-500">
                      Your widgets ({widgets.filter((w) => w.enabled !== false).length}/{widgets.length}{" "}
                      enabled)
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
                      {widgets.map((w, i) => {
                        const def = registry[w.type];
                        return (
                          <li
                            key={w.id}
                            className="flex items-center gap-3 rounded-xl border border-zinc-800 bg-zinc-900/60 p-4"
                          >
                            <PixelIcon name={w.type} size={32} />
                            <div className="snow-widget-name flex-1">
                              <div className="text-sm font-medium">{w.name}</div>
                              <div className="text-xs text-zinc-500">
                                {def?.label ?? w.type}
                                {w.enabled === false ? " · Disabled" : ""}
                                {Array.isArray(w.config?.apps) ? ` · ${w.config.apps.length} apps` : ""}
                              </div>
                            </div>
                            {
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
                            }
                            <Toggle
                              checked={w.enabled !== false}
                              onChange={(v) =>
                                void api
                                  .setWidgetEnabled(w.id, v)
                                  .catch((e) => message(String(e), { kind: "error" }))
                              }
                            />
                            <button
                              onClick={() => setEdit({ id: w.id, nonce: Date.now() })}
                              className="rounded-md bg-zinc-800 px-3 py-1.5 text-xs hover:bg-zinc-700"
                            >
                              Edit
                            </button>
                            <button
                              onClick={() => remove(w)}
                              className="rounded-md bg-zinc-800 px-3 py-1.5 text-xs text-red-400 hover:bg-zinc-700"
                            >
                              Delete
                            </button>
                          </li>
                        );
                      })}
                    </ul>
                  )}
                </section>
              )}
            </div>
          </div>
        </main>

        {!settings.animationChoiceMade && <AnimationPrompt onChoose={chooseAnimations} />}
        {editingInstance && edit && (
          <EditorModal
            key={`${edit.id}-${edit.nonce}`}
            instance={editingInstance}
            intent={edit.intent}
            onClose={() => setEdit(null)}
          />
        )}
      </div>
    </div>
  );
}
