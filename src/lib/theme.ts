import { useEffect, useState } from "react";
import { api } from "./api";
import type { Palette, Settings, WindowsAppearance } from "./types";

/** Every app theme the user can pick in Settings > Theme. */
export type ThemeChoice = Settings["theme"];

export const THEME_OPTIONS: { value: ThemeChoice; label: string; hint: string }[] = [
  { value: "system", label: "Snow · System Sync", hint: "Snow pixel style, light or dark like Windows" },
  { value: "dark", label: "Snow · Dark", hint: "Snow pixel style, dark" },
  { value: "light", label: "Snow · Light", hint: "Snow pixel style, light" },
  {
    value: "windows",
    label: "Match Windows",
    hint: "Windows 11 look: your light/dark mode, accent color and transparency",
  },
  { value: "windows-dark", label: "Windows Dark", hint: "Windows 11 dark look with your accent color" },
  { value: "windows-light", label: "Windows Light", hint: "Windows 11 light look with your accent color" },
  { value: "background", label: "Match background", hint: "Colors taken from your background photo" },
];

/** What the page actually renders with (set as data attributes on <html>). */
interface ResolvedTheme {
  palette: "snow-dark" | "snow-light" | "win-dark" | "win-light" | "bg-dark" | "bg-light";
  style: "pixel" | "fluent";
  /** Accent override (#rrggbb), or null to keep the palette's own accent. */
  accent: string | null;
  /** Base color of the background photo, for the Match background palettes. */
  base: string | null;
  /** Windows 11 Mica behind the Hub. */
  mica: boolean;
}

const isWindowsTheme = (theme: ThemeChoice) =>
  theme === "windows" || theme === "windows-dark" || theme === "windows-light";

function resolve(
  theme: ThemeChoice,
  prefersLight: boolean,
  windows: WindowsAppearance | null,
  palette: Palette | null,
): ResolvedTheme {
  const windowsAccent = windows?.accent ?? null;
  switch (theme) {
    case "windows":
      return {
        palette: (windows?.appsLight ?? prefersLight) ? "win-light" : "win-dark",
        style: "fluent",
        accent: windowsAccent,
        base: null,
        mica: !!windows?.transparency,
      };
    case "windows-dark":
    case "windows-light":
      return {
        palette: theme === "windows-dark" ? "win-dark" : "win-light",
        style: "fluent",
        accent: windowsAccent,
        base: null,
        mica: !!windows?.transparency,
      };
    case "background":
      if (palette) {
        return {
          palette: palette.light ? "bg-light" : "bg-dark",
          style: "pixel",
          accent: palette.accent,
          base: palette.base,
          mica: false,
        };
      }
      return { palette: "snow-dark", style: "pixel", accent: null, base: null, mica: false };
    case "light":
      return { palette: "snow-light", style: "pixel", accent: null, base: null, mica: false };
    case "dark":
      return { palette: "snow-dark", style: "pixel", accent: null, base: null, mica: false };
    default:
      return {
        palette: prefersLight ? "snow-light" : "snow-dark",
        style: "pixel",
        accent: null,
        base: null,
        mica: false,
      };
  }
}

/** Black or white text, whichever reads better on `hex`. */
function textOn(hex: string): string {
  const n = parseInt(hex.slice(1), 16);
  const luminance = (0.2126 * ((n >> 16) & 255) + 0.7152 * ((n >> 8) & 255) + 0.0722 * (n & 255)) / 255;
  return luminance > 0.6 ? "#111111" : "#ffffff";
}

function apply(resolved: ResolvedTheme) {
  const root = document.documentElement;
  root.dataset.palette = resolved.palette;
  root.dataset.style = resolved.style;
  root.dataset.material = resolved.mica ? "mica" : "solid";
  const setColor = (name: string, value: string | null) =>
    value ? root.style.setProperty(name, value) : root.style.removeProperty(name);
  setColor("--theme-accent", resolved.accent);
  setColor("--theme-accent-text", resolved.accent ? textOn(resolved.accent) : null);
  setColor("--theme-base", resolved.base);
}

/**
 * Keep the page's theme in sync with the setting, the Windows appearance (polled every few
 * seconds while a Windows theme is active) and the background photo. Runs in every window.
 */
export function useTheme(settings: Settings | null) {
  const theme: ThemeChoice = settings?.theme ?? "system";
  const background = settings?.backgroundImage ?? null;
  const [prefersLight, setPrefersLight] = useState(() => matchMedia("(prefers-color-scheme: light)").matches);
  const [windows, setWindows] = useState<WindowsAppearance | null>(null);
  const [palette, setPalette] = useState<Palette | null>(null);

  useEffect(() => {
    const query = matchMedia("(prefers-color-scheme: light)");
    const onChange = () => setPrefersLight(query.matches);
    query.addEventListener("change", onChange);
    return () => query.removeEventListener("change", onChange);
  }, []);

  useEffect(() => {
    if (!isWindowsTheme(theme)) return;
    let alive = true;
    const read = () =>
      void api
        .windowsAppearance()
        .then((value) => {
          if (alive)
            setWindows((old) => (old && JSON.stringify(old) === JSON.stringify(value) ? old : value));
        })
        .catch(() => {});
    read();
    const timer = window.setInterval(read, 4000);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [theme]);

  useEffect(() => {
    if (theme !== "background" || !background) {
      setPalette(null);
      return;
    }
    let alive = true;
    void api
      .backgroundPalette(background)
      .then((value) => alive && setPalette(value))
      .catch(() => alive && setPalette(null));
    return () => {
      alive = false;
    };
  }, [theme, background]);

  const resolved = settings ? resolve(theme, prefersLight, windows, palette) : null;
  const key = resolved ? JSON.stringify(resolved) : "";
  useEffect(() => {
    if (!resolved) return;
    apply(resolved);
    // Only the Hub has a transparent window that can show Mica.
    if (new URLSearchParams(location.search).get("view") === "hub" || !location.search.includes("view=")) {
      void api.setWindowMaterial(resolved.mica ? "mica" : "none").catch(() => {});
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);
}
