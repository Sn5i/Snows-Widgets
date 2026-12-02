import type { Settings, WidgetInstance } from "../../lib/types";
import Themes from "../Themes";
import AppearanceSection from "./AppearanceSection";
import BackupSection from "./BackupSection";
import CompanionSection from "./CompanionSection";
import ConnectionsSection from "./ConnectionsSection";
import DisplaySection from "./DisplaySection";
import ShortcutsSection from "./ShortcutsSection";
import StartupSection from "./StartupSection";
import TwitchSection from "./TwitchSection";

/** One scrolling page: a jump strip on top, then one card per section. */
export default function SettingsPage({
  settings,
  widgets,
  version,
  onAddChannel,
  onOpenWidget,
  onDeleteWidget,
}: {
  settings: Settings;
  widgets: WidgetInstance[];
  version: string;
  onAddChannel: () => void;
  onOpenWidget: (id: string) => void;
  onDeleteWidget: (w: WidgetInstance) => void;
}) {
  const sections = [
    ["appearance", "Appearance"],
    ["display", "Bar & display"],
    ["companion", "Companion"],
    ["shortcuts", "Shortcuts"],
    ["channels", "Twitch"],
    ["connections", "Connections"],
    ["startup", "Startup"],
    ...(settings.customWidgetStyles ? [["themes", "Widget colors"]] : []),
    ["backup", "Backup"],
  ];
  return (
    <>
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
      <AppearanceSection settings={settings} />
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
      <StartupSection settings={settings} />
      {settings.customWidgetStyles && <Themes widgets={widgets} />}
      <BackupSection />
      <p className="text-xs text-zinc-500">Snow’s Widgets {version}</p>
    </>
  );
}
