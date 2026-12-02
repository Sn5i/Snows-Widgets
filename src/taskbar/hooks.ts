import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/api";

/** The display scale (1 = 100 %, 1.25 = 125 %), updated live when it changes in Settings. */
export function useDpr(): number {
  const [dpr, setDpr] = useState(window.devicePixelRatio);
  useEffect(() => {
    let mq: MediaQueryList | undefined;
    const watch = () => {
      setDpr(window.devicePixelRatio);
      mq = matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
      mq.addEventListener("change", watch, { once: true });
    };
    watch();
    return () => mq?.removeEventListener("change", watch);
  }, []);
  return dpr;
}

/** The ids this zone shows and the ids folded into its "+N" chip (Rust decides). */
export function useZoneFit(zone: string): [string[], string[]] {
  const [fit, setFit] = useState<[string[], string[]]>([[], []]);
  useEffect(() => {
    let dead = false,
      heard = false;
    // Both zones hear every "taskbar-fit"; take only our own. Listen first, then ask: a fit
    // sent while the listener was still being set up would otherwise be lost, leaving the
    // zone on a stale answer (everything under "+N").
    const off = listen<[string, string[], string[]]>("taskbar-fit", (e) => {
      if (e.payload[0] !== zone) return;
      heard = true;
      setFit([e.payload[1], e.payload[2]]);
    });
    void off
      .then(() => api.taskbarFit(zone))
      .then((f) => !dead && !heard && setFit(f))
      .catch(() => {});
    return () => {
      dead = true;
      void off.then((u) => u());
    };
  }, [zone]);
  return fit;
}

/** The taskbar's own look: light mode and transparency effects (never the accent colour). */
export function useTaskbarLook() {
  const [look, setLook] = useState({ light: false, transparent: true });
  useEffect(() => {
    let dead = false,
      heard = false;
    // Listen first, then ask (same race as useZoneFit).
    const off = listen<{ light: boolean; transparent: boolean }>("taskbar-look", (e) => {
      heard = true;
      setLook(e.payload);
    });
    void off
      .then(() => api.taskbarLook())
      .then((l) => !dead && !heard && setLook(l))
      .catch(() => {});
    return () => {
      dead = true;
      void off.then((u) => u());
    };
  }, []);
  return look;
}

/** v0.9 Game mode: true while a fullscreen app hid the bar (live widgets pause). */
export function useGameMode(): boolean {
  const [on, setOn] = useState(false);
  useEffect(() => {
    const off = listen<boolean>("game-mode", (e) => setOn(e.payload));
    return () => void off.then((u) => u());
  }, []);
  return on;
}
