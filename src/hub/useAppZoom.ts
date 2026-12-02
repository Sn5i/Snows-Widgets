import { useEffect } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { api } from "../lib/api";
import type { Settings } from "../lib/types";

/** Zoom steps for the Home page (percent). */
export const ZOOM_STEPS = [80, 90, 100, 110, 125, 150];

/** The next zoom step up (+1) or down (-1) from `current`. */
export function stepZoom(current: number, dir: 1 | -1): number {
  if (dir > 0) return ZOOM_STEPS.find((z) => z > current) ?? ZOOM_STEPS[ZOOM_STEPS.length - 1];
  return [...ZOOM_STEPS].reverse().find((z) => z < current) ?? ZOOM_STEPS[0];
}

/**
 * Ctrl + / Ctrl - / Ctrl 0 make the Home page bigger, smaller or normal (this window only, not the
 * bar or popups). The size is saved in settings.appZoom.
 */
export function useAppZoom(settings: Settings | null) {
  const zoom = settings?.appZoom ?? 100;
  useEffect(() => {
    void getCurrentWebview()
      .setZoom(zoom / 100)
      .catch(() => undefined);
  }, [zoom]);
  useEffect(() => {
    if (!settings) return;
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey || e.metaKey) return;
      let next: number | null = null;
      if (e.key === "+" || e.key === "=" || e.code === "NumpadAdd") next = stepZoom(zoom, 1);
      else if (e.key === "-" || e.code === "NumpadSubtract") next = stepZoom(zoom, -1);
      else if (e.key === "0" || e.code === "Numpad0") next = 100;
      if (next === null) return;
      e.preventDefault();
      if (next !== zoom) void api.setSettings({ ...settings, appZoom: next });
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [settings, zoom]);
}
