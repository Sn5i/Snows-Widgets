import { useEffect, useState } from "react";
import type { Settings, WidgetInstance } from "../../lib/types";
import Themes from "../Themes";
import AppearanceSection from "./AppearanceSection";
import BackupSection from "./BackupSection";
import CompanionSection from "./CompanionSection";
import ConnectionsSection from "./ConnectionsSection";
import DisplaySection, { BarStyleSection } from "./DisplaySection";
import ShortcutsSection from "./ShortcutsSection";
import StartupSection from "./StartupSection";
import TwitchSection from "./TwitchSection";

function Chevron({ back = false }: { back?: boolean }) {
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true" className="snow-chevron">
      <path
        d={back ? "M10 3 5 8l5 5" : "M6 3l5 5-5 5"}
        fill="none"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/**
 * Settings: the basics (look, bar style, startup) on one short page, and everything else one
 * click away under More settings. `section` opens More settings at that section.
 */
export default function SettingsPage({
  settings,
  widgets,
  version,
  section,
  onAddChannel,
  onOpenWidget,
  onDeleteWidget,
}: {
  settings: Settings;
  widgets: WidgetInstance[];
  version: string;
  section?: string;
  onAddChannel: () => void;
  onOpenWidget: (id: string) => void;
  onDeleteWidget: (w: WidgetInstance) => void;
}) {
  const [more, setMore] = useState(!!section);
  const [jump, setJump] = useState(section);

  useEffect(() => {
    if (!more) return;
    const target = jump ? document.getElementById(`settings-${jump}`) : null;
    if (target) target.scrollIntoView({ block: "start" });
    else document.querySelector(".snow-settings-more-head")?.scrollIntoView({ block: "start" });
    setJump(undefined);
  }, [more, jump]);

  const openMore = (id?: string) => {
    setJump(id);
    setMore(true);
  };

  if (!more)
    return (
      <>
        <AppearanceSection settings={settings} part="basic" />
        <BarStyleSection settings={settings} onMore={() => openMore("display")} />
        <StartupSection settings={settings} />
        <button type="button" className="snow-card snow-more-link" onClick={() => openMore()}>
          <span>
            <span className="snow-display block text-lg">More settings</span>
            <span className="block text-xs text-zinc-500">
              Sounds, bar details, Companion, shortcuts, Twitch, OBS and backup
            </span>
          </span>
          <Chevron />
        </button>
        <p className="text-xs text-zinc-500">Snow’s Widgets {version}</p>
      </>
    );

  const sections = [
    ["appearance", "Appearance"],
    ["display", "Bar"],
    ["companion", "Companion"],
    ["shortcuts", "Shortcuts"],
    ["channels", "Twitch"],
    ["connections", "Connections"],
    ...(settings.customWidgetStyles ? [["themes", "Widget colors"]] : []),
    ["backup", "Backup"],
  ];
  return (
    <>
      <div className="snow-settings-more-head scroll-mt-16">
        <button type="button" className="snow-button snow-back" onClick={() => setMore(false)}>
          <Chevron back />
          Settings
        </button>
        <h1 className="snow-display text-xl">More settings</h1>
      </div>
      <nav className="snow-settings-jump" aria-label="Settings sections">
        {sections.map(([id, label]) => (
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
      <AppearanceSection settings={settings} part="more" />
      <DisplaySection settings={settings} />
      <CompanionSection settings={settings} widgets={widgets} />
      <ShortcutsSection settings={settings} widgets={widgets} />
      <TwitchSection
        widgets={widgets}
        onAddChannel={onAddChannel}
        onOpen={onOpenWidget}
        onDelete={onDeleteWidget}
      />
      <ConnectionsSection settings={settings} />
      {settings.customWidgetStyles && <Themes widgets={widgets} />}
      <BackupSection />
      <p className="text-xs text-zinc-500">Snow’s Widgets {version}</p>
    </>
  );
}
