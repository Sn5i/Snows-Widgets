import type { CSSProperties } from "react";

export function rgba(hex: string, alpha: number): string {
  const h = hex.replace("#", "");
  const full =
    h.length === 3
      ? h
          .split("")
          .map((c) => c + c)
          .join("")
      : h;
  const n = parseInt(full, 16);
  return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${alpha})`;
}

export interface GlassConfig {
  customLook?: boolean;
  accent?: string;
  bg: string;
  border: string;
  text: string;
  /** background opacity 0..1 (glass effect) */
  opacity: number;
  /** glow radius in px */
  glow: number;
  /** master switch for the glow (undefined = on) */
  glowEnabled?: boolean;
  /** no outline, so the tile sits flush against the real taskbar */
  noBorder?: boolean;
}

/**
 * Glass style shared by every widget. `inset` keeps the glow inside the box, which docked tiles
 * need because their window is exactly the size of the tile (an outer glow would be clipped).
 */
export function glassStyle(c: GlassConfig, minOpacity = 0, inset = false): CSSProperties {
  const g = c.glowEnabled === false ? 0 : c.glow;
  let shadow = "none";
  if (g > 0) {
    shadow = inset
      ? `inset 0 0 ${g}px ${rgba(c.border, 0.7)}`
      : `0 0 ${g}px ${rgba(c.border, 0.75)}, inset 0 0 ${g / 2}px ${rgba(c.border, 0.25)}`;
  }
  return {
    background: `var(${minOpacity >= 0.9 ? "--snow-widget-panel" : "--snow-widget-tile"}, ${rgba(c.bg, Math.max(c.opacity, minOpacity))})`,
    border: `var(--snow-widget-border, ${c.noBorder ? "none" : `1.5px solid ${c.border}`})`,
    color: `var(--snow-widget-text, ${c.text})`,
    boxShadow: `var(--snow-widget-shadow, ${shadow})`,
  };
}

export const widgetAccent = (color: string) => `var(--snow-widget-accent, ${color})`;
export const widgetText = (color: string) => `var(--snow-widget-text, ${color})`;

/** Per-instance CSS variables; missing customLook deliberately follows the theme. */
export function widgetLook(config: GlassConfig): CSSProperties {
  if (!config.customLook) return {};
  const valid = (v: string | undefined, f: string) => (v && /^#[0-9a-f]{6}$/i.test(v) ? v : f);
  const bg = valid(config.bg, "#393E46"),
    border = valid(config.border, "#948979"),
    text = valid(config.text, "#DFD0B8"),
    accent = valid(config.accent, border);
  const opacity = Math.max(0.05, Math.min(1, Number.isFinite(config.opacity) ? config.opacity : 1));
  return {
    "--snow-widget-tile": rgba(bg, opacity),
    "--snow-widget-panel": rgba(bg, opacity),
    "--snow-widget-border": config.noBorder ? "none" : `1px solid ${border}`,
    "--snow-widget-text": text,
    "--snow-widget-accent": accent,
    "--snow-widget-shadow": config.glowEnabled
      ? `inset 0 0 ${Math.min(28, Math.max(1, config.glow || 10))}px ${rgba(accent, 0.7)}`
      : "none",
    "--snow-ink": text,
    "--snow-accent": accent,
    "--snow-100": text,
    "--snow-panel": rgba(bg, opacity),
  } as CSSProperties;
}
