import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { api } from "../../lib/api";
import type { WidgetProps } from "../types";
import type { FolderConfig } from "./types";
import { FolderGlyph } from "./AppIcon";
import { DRAWER_W, MENU_SIZE, PAD_FREE, drawerHeight } from "./layout";
import { appsFromPaths, folderStyle, mergeApps } from "./utils";
import { hoverOpens, inBarWindow } from "../common/bar";

/**
 * The folder tile itself. This window NEVER resizes: the hover drawer and the right-click menu
 * are shown in the shared popup window (see FolderPopup), which is what keeps it smooth.
 */
export default function FolderWidget({ instance, settings }: WidgetProps<FolderConfig>) {
  const { id, config } = instance;
  const docked = settings.dock;
  const pad = docked ? 0 : PAD_FREE;

  const [openId, setOpenId] = useState<string | null>(null);
  const [dropActive, setDropActive] = useState(false);

  const latest = useRef({ instance, settings });
  latest.current = { instance, settings };
  const isOpen = useRef(false);
  isOpen.current = openId === id;

  const enterTimer = useRef<number | undefined>(undefined);
  const leaveTimer = useRef<number | undefined>(undefined);
  const down = useRef<{ x: number; y: number } | null>(null);

  const openDrawer = useCallback(
    (activate = true) => {
      const n = latest.current.instance.config.apps.length;
      api.openPopup(id, "drawer", DRAWER_W, drawerHeight(n), false, activate).catch(() => {});
    },
    [id],
  );

  // popup-state: which widget currently has the popup open.  hotkey: toggle this folder.
  useEffect(() => {
    const subs = [
      listen<string | null>("popup-state", (e) => setOpenId(e.payload)),
      listen<string>("hotkey", (e) => {
        if (e.payload !== id) return;
        if (isOpen.current) api.popupRequestClose().catch(() => {});
        else openDrawer();
      }),
    ];
    return () => {
      subs.forEach((p) => p.then((u) => u()));
    };
  }, [openDrawer]);

  // ── native drag & drop of .exe / .lnk files onto the tile ──
  const addPaths = useCallback(async (paths: string[]) => {
    const cur = latest.current.instance;
    const added = await appsFromPaths(paths);
    if (!added.length) return;
    await api.updateWidget(cur.id, undefined, {
      ...cur.config,
      apps: mergeApps(cur.config.apps, added),
    });
  }, []);

  useEffect(() => {
    let dead = false;
    let un: (() => void) | undefined;
    getCurrentWebview()
      .onDragDropEvent(async (e) => {
        const p = e.payload;
        if (inBarWindow() && (p.type === "enter" || p.type === "over" || p.type === "drop")) {
          const tile = Array.from(document.querySelectorAll<HTMLElement>("[data-snow-widget]")).find(
            (e) => e.dataset.snowWidget === id,
          );
          const rect = tile?.getBoundingClientRect();
          const x = p.position.x / window.devicePixelRatio,
            y = p.position.y / window.devicePixelRatio;
          if (!rect || x < rect.left || x >= rect.right || y < rect.top || y >= rect.bottom) {
            setDropActive(false);
            return;
          }
        }
        if (p.type === "enter" || p.type === "over") setDropActive(true);
        else if (p.type === "leave") setDropActive(false);
        else if (p.type === "drop") {
          setDropActive(false);
          await addPaths(p.paths);
        }
      })
      .then((u) => {
        if (dead) u();
        else un = u;
      });
    return () => {
      dead = true;
      un?.();
    };
  }, [addPaths, id]);

  // ── hover / click / right-click ──
  const onEnter = () => {
    window.clearTimeout(leaveTimer.current);
    if (!hoverOpens(latest.current.settings) || isOpen.current || down.current) return;
    window.clearTimeout(enterTimer.current);
    enterTimer.current = window.setTimeout(() => openDrawer(false), 120);
  };

  const onLeave = () => {
    window.clearTimeout(enterTimer.current);
    window.clearTimeout(leaveTimer.current);
    if (!hoverOpens(latest.current.settings)) return; // the taskbar host closes taskbar popups
    // Rust checks whether the cursor really left both the tile and the drawer.
    leaveTimer.current = window.setTimeout(() => {
      api.popupCloseIfAway().catch(() => {});
    }, 300);
  };

  const onMove = async (e: React.MouseEvent) => {
    const d = down.current;
    if (!d || e.buttons !== 1) return;
    if (Math.hypot(e.clientX - d.x, e.clientY - d.y) > 5) {
      down.current = null;
      window.clearTimeout(enterTimer.current);
      api.popupRequestClose().catch(() => {});
      if (!inBarWindow()) await getCurrentWindow().startDragging();
    }
  };

  const glyph = docked ? Math.round(Math.min(instance.w, instance.h) * 0.56) : 36;
  const radius = docked ? 10 : 16;

  return (
    <div className="h-full w-full" style={{ padding: pad }} onContextMenu={(e) => e.preventDefault()}>
      <div
        title={hoverOpens(settings) ? instance.name : undefined}
        className={`snow-taskbar-tile relative flex h-full w-full cursor-default flex-col items-center justify-center ${docked ? "snow-docked" : ""} ${openId === id ? "snow-open" : ""}`}
        style={{
          borderRadius: radius,
          ...folderStyle(config, 0, docked),
          ...(dropActive ? { filter: "brightness(1.6)" } : {}),
        }}
        onMouseDown={(e) => {
          // drag to move (free mode) or to re-order along the taskbar (docked mode)
          if (e.button === 0 && !latest.current.settings.locked)
            down.current = { x: e.clientX, y: e.clientY };
        }}
        onMouseUp={() => (down.current = null)}
        onMouseMove={onMove}
        onMouseEnter={onEnter}
        onMouseLeave={onLeave}
        onClick={() => {
          if (!isOpen.current) openDrawer();
        }}
        onContextMenu={(e) => {
          e.preventDefault();
          window.clearTimeout(enterTimer.current);
          api.openPopup(id, "menu", MENU_SIZE.w, MENU_SIZE.h).catch(() => {});
        }}
      >
        <FolderGlyph image={config.image} emoji={config.emoji} size={glyph} />
        {!docked && <div className="mt-1 max-w-[68px] truncate text-[11px] font-medium">{instance.name}</div>}
        {!docked && config.apps.length > 0 && (
          <div
            className="absolute -right-1.5 -top-1.5 flex h-5 min-w-5 items-center justify-center rounded-full px-1 text-[10px] font-bold"
            style={{ background: config.border, color: "#000" }}
          >
            {config.apps.length}
          </div>
        )}
      </div>
    </div>
  );
}
