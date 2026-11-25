import type { GlassConfig } from "../../lib/glass";

/** Look shared by the simple widgets (colours, glass, glow, outline). */
export interface LookConfig extends GlassConfig {
  accent: string;
}

export const defaultLook = (over: Partial<LookConfig> = {}): LookConfig => ({
  bg: "#0f172a",
  border: "#38bdf8",
  text: "#e2e8f0",
  accent: "#7dd3fc",
  opacity: 0.55,
  glow: 10,
  glowEnabled: false,
  noBorder: false,
  ...over,
});
