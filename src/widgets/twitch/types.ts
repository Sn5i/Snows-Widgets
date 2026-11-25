import { defaultLook, type LookConfig } from "../common/look";

export interface TwitchConfig extends LookConfig {
  channel: string;
  profileIcon?: boolean;
  liveNotifications?: boolean;
  showPreview?: boolean;
  showFollowers: boolean;
}

export const defaultTwitchConfig = (): TwitchConfig => ({
  ...defaultLook({ bg: "#1a1030", border: "#9146ff", accent: "#c4a1ff", text: "#ffffff", opacity: 0.6 }),
  channel: "Snow_x5",
  showFollowers: true,
  showPreview: true,
  liveNotifications: false,
});
