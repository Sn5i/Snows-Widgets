import { getCurrentWindow } from "@tauri-apps/api/window";
import { api } from "../../lib/api";
import type { Settings, WidgetInstance } from "../../lib/types";

/** Windows that draw widgets as bar tiles (Snow bar, floating bar, the two taskbar zones). */
const BAR_WINDOWS = ["appbar", "floating", "tb-left", "tb-right"];

/** Is this widget drawn inside a bar (so dragging re-orders instead of moving a window)? */
export const inBarWindow = () => BAR_WINDOWS.includes(getCurrentWindow().label);

/**
 * v0.9: in the Windows taskbar, popups open on click (hover shows a tooltip instead) and the
 * taskbar host closes them when the mouse goes away. The Snow bar and floating bar keep v0.8's
 * hover drawers.
 */
export const hoverOpens = (s: Settings) => s.barMode !== "taskbar";

/**
 * The menu's "pin" item. In the taskbar: move the widget to the other side (dragging between
 * the two zone windows isn't possible). Elsewhere: v0.8's re-align / pin to taskbar.
 */
export function pinAction(s: Settings, w: WidgetInstance): { label: string; run: () => void } {
  if (s.barMode === "taskbar") {
    const other = w.dockZone === "left" ? "right" : "left";
    return { label: `Move to ${other} side`, run: () => void api.setWidgetSide(w.id, other).catch(() => {}) };
  }
  return {
    label: s.dock ? "Re-align on Taskbar" : "Pin to Taskbar",
    run: () => void api.dockNow().catch(() => {}),
  };
}
