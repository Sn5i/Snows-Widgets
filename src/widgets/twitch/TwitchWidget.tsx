import { useState } from "react";
import PixelIcon from "../common/PixelIcon";
import type { WidgetProps } from "../types";
import Tile from "../common/Tile";
import type { TwitchConfig } from "./types";
import { useTwitch } from "./useTwitch";

export const POPUP = { w: 300, h: 290 };

export default function TwitchWidget(p: WidgetProps<TwitchConfig>) {
  const { config } = p.instance;
  const t = useTwitch(config.channel, config.showFollowers, false, !!config.profileIcon);
  const [bad, setBad] = useState<string | null>(null);
  return (
    <Tile
      {...p}
      popup={{ ...POPUP, h: config.showPreview !== false ? 398 : POPUP.h }}
      width={t.unavailable ? 124 : 112}
      title={
        t.live
          ? `Twitch: ${t.viewers} viewers live`
          : t.unavailable
            ? "Twitch: unavailable"
            : "Twitch: offline"
      }
    >
      <span className="flex items-center gap-1.5 text-[12px] font-semibold tabular-nums">
        {config.profileIcon && t.avatar && bad !== t.avatar ? (
          <img
            src={t.avatar}
            alt=""
            width={20}
            height={20}
            className="rounded-sm shrink-0"
            onError={() => setBad(t.avatar)}
          />
        ) : (
          <PixelIcon name="twitch" size={16} />
        )}
        <span
          className="inline-block h-2.5 w-2.5 rounded-full"
          style={{ background: t.live ? "#ef4444" : "#6b7280" }}
        />
        <span className="snow-twitch-status-text">
          {!t.loaded ? "…" : t.live ? `${t.viewers} live` : t.unavailable ? "Unavailable" : "Offline"}
        </span>
      </span>
    </Tile>
  );
}
