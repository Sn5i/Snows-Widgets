import { convertFileSrc } from "@tauri-apps/api/core";
import type { CSSProperties } from "react";
import type { Settings } from "./types";

/**
 * v0.9: the background photo (Settings › Theme) for popups and the Snow bar / floating bar, as
 * CSS variables read by `.snow-photo-on` in ui.css. The Hub draws its own photo layer, and the
 * taskbar zones never show it.
 */
export function photoStyle(s: Settings): CSSProperties {
  if (!s.backgroundImage) return {};
  return {
    "--snow-photo": `url("${convertFileSrc(s.backgroundImage)}")`,
    "--snow-photo-dim": `${Math.min(100, Math.max(0, s.backgroundDim ?? 65))}%`,
  } as CSSProperties;
}
