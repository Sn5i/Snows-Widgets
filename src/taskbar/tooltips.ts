import { api } from "../lib/api";
import type { WidgetInstance } from "../lib/types";

const pct = (v: number | null | undefined) => (v == null ? "–" : `${Math.round(v)}%`);
const temp = (v: number | null | undefined) => (v == null ? "" : ` · ${Math.round(v)} °C`);
const clock = (secs: number) => {
  const h = Math.floor(secs / 3600),
    m = Math.floor((secs % 3600) / 60),
    s = Math.floor(secs % 60);
  const mm = String(m).padStart(h ? 2 : 1, "0"),
    ss = String(s).padStart(2, "0");
  return h ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
};

/** Twitch answers come from the network: ask at most once a minute per channel. */
const twitchCache = new Map<string, { at: number; text: string }>();

/**
 * v0.9 hover text for a taskbar chip, with live numbers so a peek doesn't need a popup.
 * Examples: "CPU 34% · 61 °C", "RAM 61% · 9.8 of 16 GB", "snow_x5 · live · 248 viewers".
 */
export async function tooltipFor(w: WidgetInstance): Promise<string> {
  try {
    switch (w.type) {
      case "metrics": {
        const m = await api.getMetrics();
        if (!m) return w.name;
        const items: string[] = w.config?.items ?? ["cpu", "ram", "gpu"];
        const has = (prefix: string) => items.some((k) => k.startsWith(prefix));
        const lines: string[] = [];
        if (has("cpu")) lines.push(`CPU ${pct(m.cpu)}${temp(m.cpuTemp)}`);
        if (has("gpu")) lines.push(`GPU ${pct(m.gpu)}${temp(m.gpuTemp)}`);
        if (has("ram"))
          lines.push(`RAM ${pct(m.ramPct)} · ${m.ramUsedGb.toFixed(1)} of ${Math.round(m.ramTotalGb)} GB`);
        return lines.length ? lines.join("\n") : w.name;
      }
      case "ram": {
        const m = await api.getMetrics();
        return m
          ? `RAM ${pct(m.ramPct)} · ${m.ramUsedGb.toFixed(1)} of ${Math.round(m.ramTotalGb)} GB`
          : w.name;
      }
      case "obs": {
        const s = await api.obsStatus();
        if (!s.enabled || !s.connected) return "OBS · not connected";
        if (s.streaming) return `OBS · live ${clock(s.streamSecs)}`;
        if (s.recording) return `OBS · recording ${clock(s.recordSecs)}`;
        return `OBS · ${s.scene || "connected"}`;
      }
      case "twitch": {
        const login = String(w.config?.channel ?? "").trim();
        if (!login) return w.name;
        const hit = twitchCache.get(login);
        if (hit && Date.now() - hit.at < 60_000) return hit.text;
        const c = await api.twitchChannel(login, false);
        const text = !c.found
          ? `${login} · not found`
          : c.live
            ? `${login} · live · ${c.viewers ?? 0} viewers`
            : `${login} · offline`;
        twitchCache.set(login, { at: Date.now(), text });
        return text;
      }
      default:
        return w.name;
    }
  } catch {
    return w.name;
  }
}
