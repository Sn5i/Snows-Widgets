import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import type { RecStatus } from "../../lib/types";

/** Polls the recorder state once a second. */
export function useRec(): RecStatus | null {
  const [s, setS] = useState<RecStatus | null>(null);
  useEffect(() => {
    let dead = false,
      pending = false;
    const tick = async () => {
      if (dead || pending) return;
      pending = true;
      try {
        const v = await api.recordStatus();
        if (!dead) setS(v);
      } catch {
        /* preserve last known state */
      } finally {
        pending = false;
      }
    };
    tick();
    const t = window.setInterval(tick, 1000);
    return () => {
      dead = true;
      window.clearInterval(t);
    };
  }, []);
  return s;
}

export const mmss = (secs: number) => `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, "0")}`;
