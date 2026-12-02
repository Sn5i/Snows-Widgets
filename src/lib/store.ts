import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import type { AppState } from "./types";
import { useTheme } from "./theme";
import { setLanguage } from "../i18n/translate";

/**
 * Subscribes a window to the single source of truth (Rust). Every mutation in Rust emits
 * "state-changed", so all windows (hub + every widget) stay in sync automatically.
 */
export function useAppState(): AppState | null {
  const [state, setState] = useState<AppState | null>(null);

  useEffect(() => {
    let dead = false;
    let unlisten: (() => void) | undefined;
    let generation = 0;
    const load = () => {
      const request = ++generation;
      api
        .getState()
        .then((s) => {
          if (!dead && request === generation) {
            const root = document.documentElement;
            root.dataset.buttonSound =
              s.settings.soundsEnabled && s.settings.soundEvents?.includes("button") ? "on" : "off";
            root.dataset.motion = s.settings.animationChoiceMade && s.settings.animations ? "on" : "off";
            root.dataset.widgetStyles = s.settings.customWidgetStyles ? "custom" : "unified";
            setState(s);
          }
        })
        .catch(() => {});
    };
    load();
    listen("state-changed", load).then((u) => {
      if (dead) u();
      else unlisten = u;
    });
    return () => {
      dead = true;
      unlisten?.();
    };
  }, []);

  useTheme(state?.settings ?? null);

  // Language: every window translates; the taskbar bar keeps its left-to-right order.
  const language = state?.settings.language === "ar" ? "ar" : "en";
  useEffect(() => {
    const view = new URLSearchParams(location.search).get("view");
    setLanguage(language, view !== "appbar" && view !== "widget");
  }, [language]);

  const desktop = new URLSearchParams(location.search).get("view");
  const windowsTheme =
    state?.settings.appbarTheme === "windows" &&
    state.settings.barMode === "snowbar" &&
    (desktop === "popup" || desktop === "companion");
  useEffect(() => {
    const root = document.documentElement;
    let alive = true;
    let off: (() => void) | undefined;
    const clear = () => {
      delete root.dataset.windowsTheme;
      delete root.dataset.windowsAccent;
      root.style.removeProperty("--snow-windows-tint");
    };
    if (!windowsTheme) {
      clear();
      return;
    }
    const apply = (v: { light: boolean; accent: string | null }) => {
      if (!alive) return;
      root.dataset.windowsTheme = v.light ? "light" : "dark";
      if (v.accent && /^#[0-9a-f]{6}$/i.test(v.accent)) {
        root.dataset.windowsAccent = "on";
        root.style.setProperty("--snow-windows-tint", v.accent);
      } else {
        delete root.dataset.windowsAccent;
        root.style.removeProperty("--snow-windows-tint");
      }
    };
    void listen<{ light: boolean; accent: string | null }>("snow-windows-palette", (e) => apply(e.payload))
      .then((u) => {
        if (alive) off = u;
        else u();
      })
      .catch(() => {});
    void api
      .windowsTaskbarTheme()
      .then(apply)
      .catch(() => {});
    return () => {
      alive = false;
      off?.();
      clear();
    };
  }, [windowsTheme]);
  return state;
}
