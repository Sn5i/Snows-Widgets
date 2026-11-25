import { useEffect, useRef } from "react";
import { api } from "../../lib/api";
import type { WidgetInstance } from "../../lib/types";
import { useTwitch } from "./useTwitch";
import { prefetchPreview } from "./previewCache";
import type { TwitchConfig } from "./types";
function Watch({ config }: { config: TwitchConfig }) {
  const t = useTwitch(config.channel, false);
  const seen = useRef<{ key: string; live: boolean | null }>({ key: "", live: null });
  useEffect(() => {
    const key = config.channel.trim().toLowerCase() + "|" + !!config.liveNotifications;
    if (seen.current.key !== key) seen.current = { key, live: null };
    if (!t.loaded || t.unavailable) return;
    const old = seen.current.live;
    seen.current.live = t.live;
    if (old === false && t.live && config.liveNotifications)
      void api.notifyTwitch(config.channel, t.viewers).catch(() => {});
    if (t.live && config.showPreview !== false) {
      prefetchPreview(config.channel);
    }
  }, [config.channel, config.liveNotifications, config.showPreview, t]);
  return null;
}
export function TwitchBackground({ widgets }: { widgets: WidgetInstance[] }) {
  const unique = new Map<string, TwitchConfig>();
  for (const w of widgets.filter((w) => w.type === "twitch" && w.enabled !== false)) {
    const c = w.config as TwitchConfig;
    const k = c.channel.trim().toLowerCase();
    const old = unique.get(k);
    unique.set(
      k,
      old
        ? {
            ...c,
            liveNotifications: !!old.liveNotifications || !!c.liveNotifications,
            showPreview: old.showPreview !== false || c.showPreview !== false,
          }
        : c,
    );
  }
  return (
    <>
      {[...unique]
        .filter(([, c]) => c.liveNotifications || c.showPreview !== false)
        .map(([k, c]) => (
          <Watch key={k} config={c} />
        ))}
    </>
  );
}
