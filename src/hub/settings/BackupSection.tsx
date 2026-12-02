import { ask, message, open, save } from "@tauri-apps/plugin-dialog";
import { api } from "../../lib/api";
import { PageCard } from "../ui";

export default function BackupSection() {
  const exportConfig = async () => {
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
  };
  const importConfig = async () => {
    try {
      const path = await open({ multiple: false, filters: [{ name: "JSON", extensions: ["json"] }] });
      if (
        typeof path === "string" &&
        (await ask(
          "Replace current widgets and settings with this trusted backup? Clipping must be stopped.",
          {
            title: "Import configuration",
            kind: "warning",
          },
        ))
      ) {
        await api.importConfig(path);
        await message("Configuration imported.");
      }
    } catch (e) {
      await message(String(e), { kind: "error" });
    }
  };
  return (
    <PageCard
      id="settings-backup"
      title="Backup"
      hint="Export widgets and settings to a local JSON file. Clips, images, icons and installed programs are not copied. Import only backups you trust; existing configuration is backed up before replacement."
    >
      <div className="flex flex-wrap gap-2 py-3">
        <button className="snow-action" onClick={() => void exportConfig()}>
          Export configuration
        </button>
        <button className="snow-action" onClick={() => void importConfig()}>
          Import configuration
        </button>
        <button
          className="snow-action"
          onClick={() => api.openDataFolder().catch((e) => message(String(e), { kind: "error" }))}
        >
          Open backup folder
        </button>
      </div>
    </PageCard>
  );
}
