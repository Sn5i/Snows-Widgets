import { defaultLook, type LookConfig } from "../widgets/common/look";

export type ChatTheme = "match" | "snow-dark" | "snow-light" | "pixel" | "neon" | "clean" | "midnight";

export const CHAT_THEMES: { id: ChatTheme; label: string; light?: boolean }[] = [
  { id: "match", label: "Match app theme" },
  { id: "snow-dark", label: "Snow Dark" },
  { id: "snow-light", label: "Snow Light", light: true },
  { id: "pixel", label: "Pixel" },
  { id: "neon", label: "Neon" },
  { id: "clean", label: "Clean (light)", light: true },
  { id: "midnight", label: "Midnight" },
];

/** Snow's Chat settings (stored in the Chat widget's config). */
export interface ChatConfig extends LookConfig {
  /** channel login, e.g. "shroud" */
  channel: string;
  /** recently opened channels, newest first */
  recent: string[];
  theme: ChatTheme;
  fontSize: number;
  timestamps: boolean;
  badges: boolean;
  bttv: boolean;
  seventv: boolean;
  ffz: boolean;
  /** extra words that highlight a message (your name always does) */
  highlights?: string[];
  /** stop scrolling while the mouse is over the chat */
  pauseOnHover?: boolean;
}

export const defaultChatConfig = (): ChatConfig => ({
  ...defaultLook(),
  channel: "",
  recent: [],
  theme: "match",
  fontSize: 13,
  timestamps: false,
  badges: true,
  bttv: true,
  seventv: true,
  ffz: true,
  highlights: [],
  pauseOnHover: true,
});

export const normChat = (c: Partial<ChatConfig> | undefined): ChatConfig => {
  const d = defaultChatConfig();
  const m = { ...d, ...(c ?? {}) } as ChatConfig;
  if (!CHAT_THEMES.some((t) => t.id === m.theme)) m.theme = "match";
  m.fontSize = Math.max(10, Math.min(22, Number(m.fontSize) || 13));
  if (!Array.isArray(m.recent)) m.recent = [];
  if (!Array.isArray(m.highlights)) m.highlights = [];
  m.channel = cleanChannel(m.channel);
  return m;
};

/** "https://twitch.tv/Shroud" / "#Shroud" / " shroud " -> "shroud" ("" when not a valid login) */
export function cleanChannel(input: string | undefined): string {
  const v = (input ?? "")
    .trim()
    .replace(/^https?:\/\/(www\.)?twitch\.tv\//i, "")
    .replace(/^#/, "")
    .split(/[/?#\s]/)[0]
    .toLowerCase();
  return /^[a-z0-9_]{1,25}$/.test(v) ? v : "";
}

/** Add a channel to the front of the recent list (max 8). */
export const pushRecent = (recent: string[], channel: string) =>
  [channel, ...recent.filter((c) => c !== channel)].slice(0, 8);
