import PixelIcon from "../common/PixelIcon";
import { useRef, useState } from "react";
import { api } from "../../lib/api";
import type { PopupProps } from "../types";
import type { FolderConfig } from "./types";
import AppIcon, { FolderGlyph } from "./AppIcon";
import { DRAWER_W, ROW_HEIGHT, drawerHeight, listHeight } from "./layout";
import { folderStyle } from "./utils";

export default function FolderPopup({ instance, settings, kind, rename, close }: PopupProps<FolderConfig>) {
  const { id, config } = instance;
  const [query, setQuery] = useState("");
  const [renaming, setRenaming] = useState(rename);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const leaveTimer = useRef<number | undefined>(undefined);

  const ordered = config.recentFirst
    ? [...config.apps].sort((a, b) => (b.lastUsed ?? 0) - (a.lastUsed ?? 0))
    : config.apps;
  const filtered = ordered.filter((a) => a.name.toLowerCase().includes(query.toLowerCase().trim()));
  const items = config.apps.map((a) => ({ target: a.target, admin: !!a.admin }));

  const run = (a: string) => {
    switch (a) {
      case "openAll":
        if (config.showOpenAll === false) return;
        api.launchMany(items, settings.openAllDelayMs);
        close();
        break;
      case "edit":
        api.editWidget(id);
        close();
        break;
      case "add":
        api.editWidget(id, "picker");
        close();
        break;
      case "rename":
        // re-open as the drawer, in rename mode
        api.openPopup(id, "drawer", DRAWER_W, drawerHeight(config.apps.length), true);
        break;
      case "snap":
        api.dockNow();
        close();
        break;
    }
  };

  const commitRename = (value: string) => {
    const v = value.trim();
    if (v && v !== instance.name) api.updateWidget(id, v, undefined);
    setRenaming(false);
  };

  const onEnter = () => window.clearTimeout(leaveTimer.current);
  const onLeave = () => {
    if (kind !== "drawer" || renaming) return;
    window.clearTimeout(leaveTimer.current);
    leaveTimer.current = window.setTimeout(() => api.popupCloseIfAway(), 300);
  };

  // ───────── right-click menu ─────────
  if (kind === "menu") {
    if (confirmDelete) {
      return (
        <div
          className="flex h-full w-full flex-col justify-between rounded-xl border border-snow-ink/10 p-4 shadow-2xl"
          style={{ background: "var(--snow-panel)" }}
        >
          <div>
            <div className="text-sm font-semibold text-zinc-100">Delete “{instance.name}”?</div>
            <div className="mt-1 text-xs text-zinc-400">
              The folder is removed from the taskbar. Your apps are not uninstalled.
            </div>
          </div>
          <div className="flex gap-2">
            <button
              onClick={() => setConfirmDelete(false)}
              className="h-9 flex-1 rounded-lg bg-snow-ink/10 text-sm text-zinc-100 hover:bg-snow-ink/15"
            >
              Cancel
            </button>
            <button
              onClick={() => api.deleteWidget(id)}
              className="h-9 flex-1 rounded-lg bg-red-600 text-sm font-medium text-white hover:bg-red-500"
            >
              Delete
            </button>
          </div>
        </div>
      );
    }
    return (
      <div
        className="h-full w-full rounded-xl border border-snow-ink/10 p-1.5 shadow-2xl"
        style={{ background: "var(--snow-panel)" }}
      >
        {config.showOpenAll !== false && (
          <MenuItem
            icon="launch"
            label="Open All"
            disabled={!config.apps.length}
            onClick={() => run("openAll")}
          />
        )}
        <MenuItem icon="settings" label="Edit Folder / Colors" onClick={() => run("edit")} />
        <MenuItem icon="edit" label="Rename Folder" onClick={() => run("rename")} />
        <MenuItem icon="plus" label="Add App..." onClick={() => run("add")} />
        <MenuItem
          icon="pin"
          label={settings.dock ? "Re-align on Taskbar" : "Pin to Taskbar"}
          onClick={() => run("snap")}
        />
        <div className="my-1 h-px bg-snow-ink/10" />
        <MenuItem icon="trash" label="Delete Folder" danger onClick={() => setConfirmDelete(true)} />
      </div>
    );
  }

  // ───────── hover drawer (list) ─────────
  const n = config.apps.length;
  return (
    <div
      className="flex h-full w-full flex-col rounded-2xl p-2.5"
      style={folderStyle(config, 0.93, true)}
      onMouseEnter={onEnter}
      onMouseLeave={onLeave}
    >
      <div className="snow-folder-title flex h-9 items-center gap-2 px-1">
        <FolderGlyph image={config.image} emoji={config.emoji} size={22} />
        {renaming ? (
          <input
            autoFocus
            defaultValue={instance.name}
            className="min-w-0 flex-1 rounded-md bg-snow-ink/15 px-2 py-0.5 text-sm outline-none"
            onKeyDown={(e) => {
              if (e.key === "Enter") commitRename(e.currentTarget.value);
              if (e.key === "Escape") {
                e.stopPropagation();
                setRenaming(false);
              }
            }}
            onBlur={(e) => commitRename(e.currentTarget.value)}
          />
        ) : (
          <span
            className="min-w-0 flex-1 truncate text-sm font-semibold"
            onDoubleClick={() => {
              if (kind !== "companion") setRenaming(true);
            }}
          >
            {instance.name}
          </span>
        )}
        <span className="text-[11px] opacity-60">{query.trim() ? `${filtered.length}/${n}` : n}</span>
      </div>

      {kind !== "companion" && (
        <input
          aria-label="Search applications"
          placeholder="Search apps…"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          className="snow-search"
        />
      )}
      <div
        className="hub-scroll my-1.5 overflow-y-auto"
        style={
          kind === "companion"
            ? { flex: 1, minHeight: 0 }
            : { height: listHeight(n), maxHeight: listHeight(n) }
        }
      >
        {n === 0 ? (
          <div className="flex h-full items-center justify-center px-4 text-center text-xs opacity-60">
            Empty. Use “Add” below, or drag programs onto the folder.
          </div>
        ) : filtered.length === 0 ? (
          <div className="p-3 text-xs opacity-70">No matches.</div>
        ) : (
          filtered.map((app) => (
            <button
              key={app.id}
              title={app.target}
              onClick={() => {
                api.launch(app.target, !!app.admin);
                api.updateWidget(id, undefined, {
                  ...config,
                  apps: config.apps.map((x) => (x.id === app.id ? { ...x, lastUsed: Date.now() } : x)),
                });
                close();
              }}
              className="snow-widget-row flex w-full items-center gap-3 rounded-md px-2 text-left transition hover:bg-snow-ink/15 active:scale-[0.98]"
              style={{ height: ROW_HEIGHT }}
            >
              <span className="flex h-8 w-8 shrink-0 items-center justify-center">
                <AppIcon app={app} size={28} />
              </span>
              <span className="min-w-0 flex-1 truncate text-[13px]">{app.name}</span>
              {app.admin && (
                <span title="Runs as administrator" className="text-xs opacity-70">
                  <PixelIcon name="shield" size={13} />
                </span>
              )}
            </button>
          ))
        )}
      </div>

      <div className="flex h-10 gap-2">
        {config.showOpenAll !== false && (
          <button
            disabled={!n}
            onClick={() => run("openAll")}
            className="flex-1 rounded-lg bg-snow-ink/15 text-[13px] font-medium transition hover:bg-snow-ink/25 disabled:opacity-40"
          >
            Open All
          </button>
        )}
        <button
          onClick={() => run("add")}
          className="w-24 rounded-lg border border-dashed border-snow-ink/30 text-[13px] opacity-80 transition hover:bg-snow-ink/10 hover:opacity-100"
        >
          + Add
        </button>
      </div>
    </div>
  );
}

function MenuItem({
  icon,
  label,
  danger,
  disabled,
  onClick,
}: {
  icon: string;
  label: string;
  danger?: boolean;
  disabled?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      disabled={disabled}
      onClick={onClick}
      className={`flex h-8 w-full items-center gap-2.5 rounded-md px-3 text-left text-[13px] transition ${
        disabled ? "opacity-40" : "hover:bg-snow-ink/10"
      } ${danger ? "text-red-400" : "text-zinc-100"}`}
    >
      <span className="w-4 text-center">
        <PixelIcon name={icon} size={16} />
      </span>
      {label}
    </button>
  );
}
