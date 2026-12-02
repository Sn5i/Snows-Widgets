import { useEffect, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api } from "../../lib/api";
import { glassStyle } from "../../lib/glass";
import type { WidgetProps } from "../types";
import type { LookConfig } from "./look";
import { hoverOpens, inBarWindow } from "./bar";

export const MENU_SIZE = { w: 224, h: 138 };

/**
 * Shared taskbar tile: glass box, hover popup, right-click menu and drag-to-reorder.
 * The window never resizes; popups open in the shared popup window.
 */
export default function Tile<C extends LookConfig>({
  instance,
  settings,
  popup,
  hover = true,
  onClick,
  width,
  children,
  title,
}: WidgetProps<C> & {
  popup: { w: number; h: number };
  hover?: boolean;
  onClick?: () => void;
  /** docked width in px (omit for a square tile) */
  width?: number;
  children: ReactNode;
  title?: string;
}) {
  const { id, config } = instance;
  const docked = settings.dock;

  useEffect(() => {
    if (width) api.setDockWidth(id, width).catch(() => {});
  }, [id, width]);

  const [openId, setOpenId] = useState<string | null>(null);
  const isOpen = useRef(false);
  isOpen.current = openId === id;
  const enterTimer = useRef<number | undefined>(undefined);
  const leaveTimer = useRef<number | undefined>(undefined);
  const down = useRef<{ x: number; y: number } | null>(null);
  const lockedRef = useRef(settings.locked);
  lockedRef.current = settings.locked;

  // A tile may unmount while a hover timer is pending (layout/reorder/reload).
  // Cancel those timers so a removed tile cannot open a stale popup.
  useEffect(
    () => () => {
      window.clearTimeout(enterTimer.current);
      window.clearTimeout(leaveTimer.current);
    },
    [],
  );

  useEffect(() => {
    const p = listen<string | null>("popup-state", (e) => setOpenId(e.payload));
    return () => {
      p.then((u) => u());
    };
  }, []);

  const open = (activate = true) =>
    api.openPopup(id, "main", popup.w, popup.h, false, activate).catch(() => {});

  const onEnter = () => {
    window.clearTimeout(leaveTimer.current);
    if (!hover || !hoverOpens(settings) || isOpen.current || down.current) return;
    window.clearTimeout(enterTimer.current);
    enterTimer.current = window.setTimeout(() => open(false), 120);
  };
  const onLeave = () => {
    window.clearTimeout(enterTimer.current);
    window.clearTimeout(leaveTimer.current);
    if (!hoverOpens(settings)) return; // the taskbar host closes taskbar popups
    leaveTimer.current = window.setTimeout(() => api.popupCloseIfAway().catch(() => {}), 300);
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

  const pad = docked ? 0 : 8;
  return (
    <div className="h-full w-full" style={{ padding: pad }} onContextMenu={(e) => e.preventDefault()}>
      <div
        title={hoverOpens(settings) ? (title ?? instance.name) : undefined}
        className={`snow-taskbar-tile flex h-full w-full cursor-default items-center justify-center ${docked ? "snow-docked" : ""} ${openId === id ? "snow-open" : ""}`}
        style={{ borderRadius: 10, ...glassStyle(config, 0, docked) }}
        onMouseDown={(e) => {
          if (e.button === 0 && !lockedRef.current) down.current = { x: e.clientX, y: e.clientY };
        }}
        onMouseUp={() => (down.current = null)}
        onMouseMove={onMove}
        onMouseEnter={onEnter}
        onMouseLeave={onLeave}
        onClick={() => {
          if (onClick) onClick();
          else if (!isOpen.current) open();
        }}
        onContextMenu={(e) => {
          e.preventDefault();
          window.clearTimeout(enterTimer.current);
          window.clearTimeout(leaveTimer.current);
          api.openPopup(id, "menu", MENU_SIZE.w, MENU_SIZE.h).catch(() => {});
        }}
      >
        {children}
      </div>
    </div>
  );
}
