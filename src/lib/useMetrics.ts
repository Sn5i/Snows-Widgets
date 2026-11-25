import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import type { MetricsSnapshot } from "./types";

/** Latest system metrics (updates about once per second while a visible widget uses it). */
export function useMetrics(): MetricsSnapshot | null {
  const [m, setM] = useState<MetricsSnapshot | null>(null);

  useEffect(() => {
    let dead = false;
    let unlisten: (() => void) | undefined;
    api
      .getMetrics()
      .then((v) => {
        if (!dead && v) setM(v);
      })
      .catch(() => {});
    listen<MetricsSnapshot>("metrics", (e) => setM(e.payload)).then((u) => {
      if (dead) u();
      else unlisten = u;
    });
    return () => {
      dead = true;
      unlisten?.();
    };
  }, []);

  return m;
}
