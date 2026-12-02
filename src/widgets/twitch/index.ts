import type { WidgetDefinition } from "../types";
import { defaultTwitchConfig, type TwitchConfig } from "./types";
import TwitchWidget from "./TwitchWidget";
import TwitchPopup from "./TwitchPopup";
import TwitchEditor from "./TwitchEditor";
import { TwitchCard } from "../common/Cards";

export const twitchWidget: WidgetDefinition<TwitchConfig> = {
  type: "twitch",
  label: "Twitch Stats",
  description: "Live status, viewer count, uptime and followers for your channel.",
  icon: "💜",
  defaultSize: { w: 120, h: 64 },
  defaultName: "Twitch",
  defaultConfig: defaultTwitchConfig,
  Component: TwitchWidget,
  Popup: TwitchPopup,
  Editor: TwitchEditor,
  Card: TwitchCard,
};
