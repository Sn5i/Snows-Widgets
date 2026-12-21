import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { convertFileSrc } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import packageInfo from "../../package.json";
import { api } from "../lib/api";
import { useAppState } from "../lib/store";
import { useAppZoom } from "./useAppZoom";
import type { WidgetInstance } from "../lib/types";
import PixelIcon from "../widgets/common/PixelIcon";
import { registry, widgetTypes } from "../widgets/registry";
import type { WidgetDefinition } from "../widgets/types";
import Clips from "./Clips";
import HomePage from "./HomePage";
import { widgetPage, type Page } from "./nav";
import SettingsPage from "./settings/SettingsPage";
import Sidebar from "./Sidebar";
import About from "./About";
import { useUpdateAvailable } from "./Updates";
import WhatsNew from "./WhatsNew";
import Welcome from "./Welcome";
import WidgetDashboard, { PageErrorBoundary } from "./WidgetDashboard";
import WidgetsPage from "./WidgetsPage";

const APP_VERSION = `v${packageInfo.version}`;

const TITLES = {
  home: "Welcome back",
  widgets: "Widgets",
  clips: "My clips",
  settings: "Settings",
  about: "About Snow's Widgets",
} as const;

/** One line under each page title. */
const SUBTITLES = {
  widgets: "Add, arrange and open your widgets.",
  clips: "Every clip you saved, ready to watch and share.",
  settings: "Look, bar style and startup. Everything else is under More settings.",
  about: "Version and credits.",
} as const;

/** The Home page window: titlebar, sidebar and the current page. */
export default function Hub() {
  const state = useAppState();
  useAppZoom(state?.settings ?? null);
  const [page, setPage] = useState<Page>({ kind: "home" });
  const [addOpen, setAddOpen] = useState(false);
  const [updateLater, setUpdateLater] = useState(false);
  const [whatsNewOpen, setWhatsNewOpen] = useState(false);
  const [whatsNewSeen, setWhatsNewSeen] = useState(false);
  const update = useUpdateAvailable();
  const [sidebarCollapsed, setSidebarCollapsed] = useState(
    () => localStorage.getItem("snow-sidebar-collapsed") === "yes",
  );
  useEffect(() => {
    localStorage.setItem("snow-sidebar-collapsed", sidebarCollapsed ? "yes" : "no");
  }, [sidebarCollapsed]);

  const go = (next: Page) => {
    setPage(next);
    setAddOpen(false);
  };

  useEffect(() => {
    const subs = [
      // "Edit" from a widget's menu or popup opens that widget's dashboard.
      listen<{ id: string; intent?: string | null }>("edit-widget", (e) =>
        go(widgetPage(e.payload.id, e.payload.intent ?? undefined)),
      ),
      listen("open-add", () => {
        setPage({ kind: "widgets" });
        setAddOpen(true);
      }),
      listen("open-settings", () => go({ kind: "settings" })),
      // Clicking the "new version" notification or the tray's "Update to …".
      listen("open-about", () => go({ kind: "about" })),
      // Clicking the "Clip saved" card or notification.
      listen("open-clips", () => go({ kind: "clips" })),
    ];
    return () => {
      subs.forEach((p) => p.then((u) => u()));
    };
  }, []);

  if (!state) return <div className="h-full bg-zinc-950" />;
  const { settings, widgets } = state;
  const openWidget = page.kind === "widget" ? widgets.find((w) => w.id === page.id) : undefined;
  // The open widget was deleted (here, from its menu, or by an import): show Home instead.
  const current: Page = page.kind === "widget" && !openWidget ? { kind: "home" } : page;

  const addWidget = async (def: WidgetDefinition) => {
    const widget: WidgetInstance = {
      id: crypto.randomUUID(),
      type: def.type,
      name: def.defaultName,
      w: def.defaultSize.w,
      h: def.defaultSize.h,
      freeW: def.defaultSize.w,
      freeH: def.defaultSize.h,
      dockZone: def.dock?.zone ?? "right",
      config: def.defaultConfig(),
    };
    await api.createWidget(widget);
    go(widgetPage(widget.id));
  };

  const remove = async (w: WidgetInstance) => {
    if (await ask(`Delete "${w.name}"?`, { title: "Delete widget", kind: "warning" })) {
      await api.deleteWidget(w.id);
      if (current.kind === "widget" && current.id === w.id) go({ kind: "home" });
    }
  };

  const title = current.kind === "widget" ? (openWidget?.name ?? "") : TITLES[current.kind];
  const subtitle =
    current.kind === "home"
      ? settings.closeBehavior === "exit"
        ? "Closing this window exits Snow’s Widgets."
        : "Closing this window keeps your widgets running in the system tray."
      : current.kind === "widget"
        ? `${openWidget ? (registry[openWidget.type]?.label ?? "Widget") : "Widget"} dashboard`
        : SUBTITLES[current.kind];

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
        <Sidebar
          page={current}
          go={go}
          widgets={widgets}
          collapsed={sidebarCollapsed}
          setCollapsed={setSidebarCollapsed}
          version={APP_VERSION}
        />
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
                <div className="min-w-0">
                  <h1
                    key={current.kind === "widget" ? current.id : current.kind}
                    className="snow-display snow-pixel-page truncate text-2xl"
                  >
                    {title}
                  </h1>
                  <p className="snow-page-subtitle">{subtitle}</p>
                </div>
                {/* Adding widgets belongs to Home and Widgets only. */}
                {(current.kind === "home" || current.kind === "widgets") && (
                <div className="snow-add-widget">
                  <button onClick={() => setAddOpen((v) => !v)} className="snow-action">
                    + Add New Widget
                  </button>
                  {addOpen && (
                    <div className="snow-add-menu absolute z-40 mt-2 w-80 rounded-xl border border-zinc-800 bg-zinc-900 p-1.5 shadow-2xl">
                      {widgetTypes.map((d) => (
                        <button
                          key={d.type}
                          onClick={() => void addWidget(d)}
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
                )}
              </header>

              {update && !updateLater && current.kind !== "about" && (
                <div className="snow-card mb-4 flex flex-wrap items-center justify-between gap-3 text-sm">
                  <span>Snow&apos;s Widgets {update.version} is available.</span>
                  <span className="flex gap-2">
                    <button
                      className="snow-button"
                      onClick={() => {
                        setUpdateLater(true);
                        void api.snoozeUpdate().catch(() => {});
                      }}
                    >
                      Later
                    </button>
                    <button className="snow-action" onClick={() => go({ kind: "about" })}>
                      See update
                    </button>
                  </span>
                </div>
              )}

              {current.kind === "home" && (
                <HomePage settings={settings} widgets={widgets} go={go} onAdd={() => setAddOpen(true)} />
              )}
              {current.kind === "widgets" && (
                <WidgetsPage settings={settings} widgets={widgets} go={go} onDelete={(w) => void remove(w)} />
              )}
              {current.kind === "widget" && openWidget && (
                <PageErrorBoundary key={`${current.id}-${current.nonce}`}>
                  <WidgetDashboard
                    instance={openWidget}
                    settings={settings}
                    intent={current.intent}
                    go={go}
                    onDelete={(w) => void remove(w)}
                  />
                </PageErrorBoundary>
              )}
              {current.kind === "clips" && (
                <Clips
                  dirs={widgets
                    .filter((w) => w.type === "recorder")
                    .map((w) => String(w.config?.videoDir ?? ""))}
                />
              )}
              {current.kind === "settings" && (
                <SettingsPage
                  key={current.nonce ?? 0}
                  section={current.section}
                  settings={settings}
                  widgets={widgets}
                  version={APP_VERSION}
                  onAddChannel={() => void addWidget(registry.twitch)}
                  onOpenWidget={(id) => go(widgetPage(id))}
                  onDeleteWidget={(w) => void remove(w)}
                />
              )}
              {current.kind === "about" && (
                <About version={APP_VERSION} update={update} onWhatsNew={() => setWhatsNewOpen(true)} />
              )}
            </div>
          </div>
        </main>

        {!settings.animationChoiceMade && <Welcome settings={settings} />}
        {settings.animationChoiceMade &&
          (whatsNewOpen || (!whatsNewSeen && (settings.lastSeenVersion ?? "") !== packageInfo.version)) && (
            <WhatsNew
              version={packageInfo.version}
              onClose={() => {
                setWhatsNewOpen(false);
                setWhatsNewSeen(true);
                if (settings.lastSeenVersion !== packageInfo.version)
                  void api.setSettings({ ...settings, lastSeenVersion: packageInfo.version });
              }}
            />
          )}
      </div>
    </div>
  );
}
