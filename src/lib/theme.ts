import { useEffect, useState } from "react";
import { api } from "./api";
import type { Palette, Settings } from "./types";

/** Every app theme the user can pick in Settings > Appearance. */
export type ThemeChoice = Settings["theme"];

export const THEME_OPTIONS: { value: ThemeChoice; label: string; hint: string }[] = [
  { value: "snow", label: "Snow", hint: "Clean and modern; dark or light like Windows" },
  { value: "background", label: "Match background", hint: "Colours taken from your background photo" },
];

/**
 * v0.9 themes:
 * - "snow": dark or light follows Windows' app mode; Snow blue accent, never Windows' accent.
 * - "background": the same clean style, with colours taken from the background photo.
 * The photo itself shows only in the app window (and the Snow bar / floating bar), never on
 * popups, cards or the taskbar zones.
 */
function apply(light: boolean, palette: Palette | null) {
  const root = document.documentElement;
  root.dataset.palette = palette
    ? palette.light
      ? "bg-light"
      : "bg-dark"
    : light
      ? "snow-light"
      : "snow-dark";
  root.dataset.style = "fluent";
  root.dataset.material = "solid";
  const set = (name: string, value: string | null) =>
    value ? root.style.setProperty(name, value) : root.style.removeProperty(name);
  set("--theme-accent", palette?.accent ?? null);
  set("--theme-accent-text", palette ? textOn(palette.accent) : null);
  set("--theme-base", palette?.base ?? null);
}

/** Black or white text, whichever reads better on `hex`. */
function textOn(hex: string): string {
  const n = parseInt(hex.slice(1), 16);
  const luminance = (0.2126 * ((n >> 16) & 255) + 0.7152 * ((n >> 8) & 255) + 0.0722 * (n & 255)) / 255;
  return luminance > 0.6 ? "#111111" : "#ffffff";
}

/** Keep the page's theme in sync with the setting, Windows' light/dark mode and the photo. */
export function useTheme(settings: Settings | null) {
  const [prefersLight, setPrefersLight] = useState(() => matchMedia("(prefers-color-scheme: light)").matches);
  const [palette, setPalette] = useState<Palette | null>(null);

  useEffect(() => {
    const query = matchMedia("(prefers-color-scheme: light)");
    const onChange = () => setPrefersLight(query.matches);
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  }, []);

  const theme = settings?.theme ?? "snow";
  const background = settings?.backgroundImage ?? null;
  useEffect(() => {
    if (theme !== "background" || !background) {
      setPalette(null);
      return;
    }
    let alive = true;
    api
      .backgroundPalette(background)
      .then((p) => alive && setPalette(p))
      .catch(() => alive && setPalette(null));
    return () => {
      alive = false;
    };
  }, [theme, background]);

  const ready = !!settings;
  useEffect(() => {
    if (!ready) return;
    apply(prefersLight, theme === "background" ? palette : null);
  }, [ready, prefersLight, theme, palette]);
}
