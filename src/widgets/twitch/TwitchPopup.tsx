import { useEffect, useState } from "react";
import { widgetAccent } from "../../lib/glass";
import { api } from "../../lib/api";
import type { PopupProps } from "../types";
import Panel from "../common/Panel";
import StdMenu from "../common/StdMenu";
import type { TwitchConfig } from "./types";
import { useTwitch, previewUrl } from "./useTwitch";
import { cachedPreview } from "./previewCache";

export default function TwitchPopup({ instance, kind, close }: PopupProps<TwitchConfig>) {
  const { config } = instance;
  const t = useTwitch(config.channel, config.showFollowers, true);
  const login = config.channel.trim().toLowerCase();
  const candidate = t.live && config.showPreview !== false ? previewUrl(login) : null;
  const [preview, setPreview] = useState<{ channel: string; url: string } | null>(null);
  const [broken, setBroken] = useState(false);
  useEffect(() => {
    let dead = false;
    if (!candidate) return;
    setBroken(false);
    const img = new Image();
    img.onload = () => {
      if (!dead) setPreview({ channel: login, url: candidate });
    };
    img.onerror = () => {
      if (!dead) setBroken(true);
    };
    img.src = candidate;
    return () => {
      dead = true;
      img.onload = null;
      img.onerror = null;
    };
  }, [candidate, login]);
  const shown = candidate ? (preview?.channel === login ? preview.url : cachedPreview(login)) : null;
  if (kind === "menu") return <StdMenu instance={instance} close={close} editLabel="Channel settings…" />;

  const Row = ({ k, v }: { k: string; v: string }) => (
    <div className="flex items-baseline justify-between text-[13px]">
      <span className="opacity-60">{k}</span>
      <span className="font-semibold tabular-nums" style={{ color: widgetAccent(config.accent) }}>
        {v}
      </span>
    </div>
  );

  return (
    <Panel config={config}>
      <div className="mb-2 flex items-center justify-between">
        <div className="flex min-w-0 items-center gap-2">
          {t.avatar && (
            <img
              src={t.avatar}
              alt=""
              width={36}
              height={36}
              className="rounded-md"
              onError={(e) => {
                e.currentTarget.style.display = "none";
              }}
            />
          )}
          <span className="snow-display min-w-0 truncate text-sm">{config.channel}</span>
        </div>
        <span
          className="rounded-full px-2 py-0.5 text-[10px] font-bold uppercase"
          style={{ background: t.live ? "#67439D" : "#4b5563", color: "#FFFFFF" }}
        >
          {t.loaded ? (t.live ? "Live" : t.unavailable ? "Unavailable" : "Offline") : "…"}
        </span>
      </div>
      <div className="hub-scroll min-h-0 flex-1 space-y-2 overflow-y-auto">
        {shown ? (
          <img
            src={shown}
            alt={`Current live thumbnail for ${login}`}
            className="aspect-video w-full rounded-md object-cover"
          />
        ) : candidate ? (
          <p className="text-xs opacity-65">
            {broken ? "Stream preview unavailable." : "Loading stream preview…"}
          </p>
        ) : null}
        {t.live && t.title && <div className="break-words text-sm font-semibold">{t.title}</div>}
        {t.live && t.category && <Row k="Category" v={t.category} />}
        {t.unavailable && (
          <p className="text-xs opacity-65">
            Channel status could not be retrieved. Check the channel name or connection.
          </p>
        )}
        <Row k="Viewers" v={t.live && t.viewers != null ? String(t.viewers) : "—"} />
        <Row k="Uptime" v={t.live && t.uptime ? t.uptime : "—"} />
        {config.showFollowers && <Row k="Followers" v={t.followers ?? "—"} />}
      </div>
      <button
        onClick={() => {
          api.launch(`https://twitch.tv/${config.channel}`);
          close();
        }}
        className="mt-2 h-8 shrink-0 rounded-lg bg-snow-ink/15 text-[13px] font-medium hover:bg-snow-ink/25"
      >
        Open channel
      </button>
    </Panel>
  );
}
