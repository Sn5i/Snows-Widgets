/**
 * Twitch chat over Twitch's own WebSocket (wss://irc-ws.chat.twitch.tv). Reading works without
 * logging in (anonymous "justinfan" user); typing needs the Twitch login with chat permission.
 */

export interface ChatMessage {
  id: string;
  /** login (lower case) */
  user: string;
  /** numeric Twitch user id (for mod tools) */
  userId: string;
  name: string;
  color: string;
  /** "set/version" e.g. "moderator/1" */
  badges: string[];
  text: string;
  /** Twitch emotes: [emote id, first code point, last code point] */
  emotes: [string, number, number][];
  action: boolean;
  /** "↪ replying to @x: …" */
  reply?: { name: string; text: string };
  /** sub / resub / raid / announcement… (Twitch's system text) */
  notice?: string;
  /** Twitch's msg-id for notices: sub, resub, subgift, raid, announcement… */
  noticeKind?: string;
  /** cheered bits */
  bits?: number;
  /** a paid pinned message (Hype Chat): the amount text */
  pinned?: string;
  /** first message ever in this channel */
  firstMsg?: boolean;
  /** loaded from the recent history when the chat opened */
  history?: boolean;
  time: number;
  deleted?: boolean;
  /** our own message, shown right away */
  self?: boolean;
}

/** Chat modes from ROOMSTATE (shown at the top of the chat). */
export interface RoomModes {
  slow: number;
  subsOnly: boolean;
  emoteOnly: boolean;
  /** -1 = off, otherwise minutes you must follow */
  followersOnly: number;
  uniqueOnly: boolean;
}

export type ChatEvent =
  | { type: "status"; status: "connecting" | "connected" | "joined" | "disconnected"; detail?: string }
  | { type: "room"; roomId: string; modes: Partial<RoomModes> }
  | { type: "me"; badges: string[]; mod: boolean; color: string; displayName: string }
  | { type: "message"; message: ChatMessage }
  | { type: "clearchat"; user?: string }
  | { type: "clearmsg"; id: string }
  | { type: "notice"; text: string };

const unescapeTag = (v: string) =>
  v.replace(
    /\\(s|:|\\|r|n)/g,
    (_, c: string) => ({ s: " ", ":": ";", "\\": "\\", r: "\r", n: "\n" })[c] ?? c,
  );

/** One raw IRC line -> tags, prefix, command, params, trailing text. */
export function parseLine(line: string) {
  let rest = line;
  const tags: Record<string, string> = {};
  if (rest.startsWith("@")) {
    const end = rest.indexOf(" ");
    for (const part of rest.slice(1, end).split(";")) {
      const eq = part.indexOf("=");
      if (eq < 0) tags[part] = "";
      else tags[part.slice(0, eq)] = unescapeTag(part.slice(eq + 1));
    }
    rest = rest.slice(end + 1);
  }
  let prefix = "";
  if (rest.startsWith(":")) {
    const end = rest.indexOf(" ");
    prefix = rest.slice(1, end);
    rest = rest.slice(end + 1);
  }
  let trailing = "";
  const t = rest.indexOf(" :");
  if (t >= 0) {
    trailing = rest.slice(t + 2);
    rest = rest.slice(0, t);
  }
  const [command, ...params] = rest.split(" ").filter(Boolean);
  // A one-word message can come without the ":" marker ("PRIVMSG #chan !cssens").
  if (t < 0 && params.length >= 2) trailing = params.pop()!;
  return { tags, prefix, command: command ?? "", params, trailing };
}

/** "25:0-4,12-16/1902:6-10" -> [["25",0,4],["25",12,16],["1902",6,10]] */
export function parseEmotes(tag: string | undefined): [string, number, number][] {
  if (!tag) return [];
  const out: [string, number, number][] = [];
  for (const group of tag.split("/")) {
    const [id, ranges] = group.split(":");
    if (!id || !ranges) continue;
    for (const r of ranges.split(",")) {
      const [a, b] = r.split("-").map(Number);
      if (Number.isFinite(a) && Number.isFinite(b)) out.push([id, a, b]);
    }
  }
  return out.sort((x, y) => x[1] - y[1]);
}

function toMessage(p: ReturnType<typeof parseLine>, notice?: string): ChatMessage {
  const user = p.tags.login || p.prefix.split("!")[0] || "";
  let text = p.trailing;
  let action = false;
  if (text.startsWith("\u0001ACTION ") && text.endsWith("\u0001")) {
    text = text.slice(8, -1);
    action = true;
  }
  const replyName = p.tags["reply-parent-display-name"];
  const pinnedAmount = p.tags["pinned-chat-paid-amount"];
  const pinnedCurrency = p.tags["pinned-chat-paid-currency"];
  const pinnedExp = Number(p.tags["pinned-chat-paid-exponent"] || 2);
  return {
    id: p.tags.id || `${Date.now()}-${Math.random()}`,
    user,
    userId: p.tags["user-id"] || "",
    name: p.tags["display-name"] || user,
    color: p.tags.color || "",
    badges: (p.tags.badges || "").split(",").filter(Boolean),
    text,
    emotes: parseEmotes(p.tags.emotes),
    action,
    reply: replyName ? { name: replyName, text: p.tags["reply-parent-msg-body"] || "" } : undefined,
    notice,
    noticeKind: notice ? p.tags["msg-id"] : undefined,
    bits: Number(p.tags.bits) || undefined,
    pinned: pinnedAmount
      ? `${(Number(pinnedAmount) / 10 ** pinnedExp).toFixed(pinnedExp)} ${pinnedCurrency ?? ""}`.trim()
      : undefined,
    firstMsg: p.tags["first-msg"] === "1",
    history: p.tags.historical === "1",
    time: Number(p.tags["tmi-sent-ts"]) || Number(p.tags["rm-received-ts"]) || Date.now(),
  };
}

export class TwitchChat {
  private ws: WebSocket | null = null;
  private channel = "";
  private auth: { login: string; token: string } | null = null;
  private closed = false;
  private retry = 0;
  private timer: number | undefined;

  /**
   * `freshAuth` gets a current token before reconnecting: Twitch tokens last a few hours, and a
   * chat left open overnight would otherwise come back signed out.
   */
  constructor(
    private emit: (e: ChatEvent) => void,
    private freshAuth?: () => Promise<{ login: string; token: string } | null>,
  ) {}

  get canSend() {
    return !!this.auth && this.ws?.readyState === WebSocket.OPEN;
  }
  get login() {
    return this.auth?.login ?? "";
  }

  connect(channel: string, auth: { login: string; token: string } | null) {
    this.channel = channel.toLowerCase().replace(/^#/, "").trim();
    this.auth = auth;
    this.closed = false;
    void this.loadHistory();
    this.open();
  }

  /**
   * The last messages before you opened the chat (Twitch keeps no history itself; this free
   * service, also used by Chatterino, does).
   */
  private async loadHistory() {
    const channel = this.channel;
    try {
      const r = await fetch(
        `https://recent-messages.robotty.de/api/v2/recent-messages/${channel}?limit=10&hide_moderation_messages=true`,
      );
      if (!r.ok || this.channel !== channel) return;
      const v = (await r.json()) as { messages?: string[] };
      for (const line of v.messages ?? []) {
        const p = parseLine(line);
        if (p.command === "PRIVMSG")
          this.emit({ type: "message", message: { ...toMessage(p), history: true } });
      }
    } catch {
      /* history is a nice-to-have */
    }
  }

  private open() {
    this.ws?.close();
    window.clearTimeout(this.timer);
    if (!this.channel || this.closed) return;
    this.emit({ type: "status", status: "connecting" });
    const ws = new WebSocket("wss://irc-ws.chat.twitch.tv:443");
    this.ws = ws;
    ws.onopen = () => {
      ws.send("CAP REQ :twitch.tv/tags twitch.tv/commands");
      if (this.auth) {
        ws.send(`PASS oauth:${this.auth.token}`);
        ws.send(`NICK ${this.auth.login}`);
      } else {
        ws.send(`NICK justinfan${10000 + Math.floor(Math.random() * 80000)}`);
      }
      ws.send(`JOIN #${this.channel}`);
      this.emit({ type: "status", status: "connected" });
    };
    ws.onmessage = (e) => {
      for (const line of String(e.data).split("\r\n")) if (line) this.handle(line);
    };
    ws.onclose = () => {
      if (this.ws !== ws) return;
      this.emit({ type: "status", status: "disconnected" });
      if (!this.closed) {
        // Reconnect: 1 s, 2 s, 4 s … up to 30 s.
        const wait = Math.min(30000, 1000 * 2 ** this.retry++);
        this.timer = window.setTimeout(async () => {
          if (this.auth && this.freshAuth) {
            const a = await this.freshAuth().catch(() => null);
            if (a) this.auth = a;
          }
          this.open();
        }, wait);
      }
    };
  }

  private handle(line: string) {
    const p = parseLine(line);
    switch (p.command) {
      case "PING":
        this.ws?.send(`PONG :${p.trailing}`);
        break;
      case "JOIN":
        this.retry = 0;
        this.emit({ type: "status", status: "joined" });
        break;
      case "ROOMSTATE": {
        const modes: Partial<RoomModes> = {};
        if ("slow" in p.tags) modes.slow = Number(p.tags.slow) || 0;
        if ("subs-only" in p.tags) modes.subsOnly = p.tags["subs-only"] === "1";
        if ("emote-only" in p.tags) modes.emoteOnly = p.tags["emote-only"] === "1";
        if ("followers-only" in p.tags) modes.followersOnly = Number(p.tags["followers-only"]);
        if ("r9k" in p.tags) modes.uniqueOnly = p.tags.r9k === "1";
        this.emit({ type: "room", roomId: p.tags["room-id"] ?? "", modes });
        break;
      }
      case "USERSTATE": {
        const badges = (p.tags.badges || "").split(",").filter(Boolean);
        const mod = p.tags.mod === "1" || badges.some((b) => b.startsWith("broadcaster/"));
        this.emit({
          type: "me",
          badges,
          mod,
          color: p.tags.color || "",
          displayName: p.tags["display-name"] || "",
        });
        break;
      }
      case "PRIVMSG":
        this.emit({ type: "message", message: toMessage(p) });
        break;
      case "USERNOTICE":
        this.emit({
          type: "message",
          message: toMessage(p, p.tags["system-msg"] || p.tags["msg-id"] || "Notice"),
        });
        break;
      case "CLEARCHAT":
        this.emit({ type: "clearchat", user: p.trailing || undefined });
        break;
      case "CLEARMSG":
        if (p.tags["target-msg-id"]) this.emit({ type: "clearmsg", id: p.tags["target-msg-id"] });
        break;
      case "NOTICE":
        if (p.trailing.includes("Login authentication failed"))
          this.emit({ type: "notice", text: "Twitch login failed. Sign in again in Settings › Twitch." });
        else this.emit({ type: "notice", text: p.trailing });
        break;
      case "RECONNECT":
        this.open();
        break;
    }
  }

  /** Send a chat message (only when logged in), optionally as a reply. False when it can't. */
  send(text: string, replyToId?: string) {
    const t = text.replace(/[\r\n]+/g, " ").trim();
    if (!t || !this.canSend) return false;
    const tag = replyToId && /^[\w-]{1,64}$/.test(replyToId) ? `@reply-parent-msg-id=${replyToId} ` : "";
    // "/me waves" goes out as an IRC action (Twitch shows it in the name's colour).
    const me = /^\/me\s+(.+)/i.exec(t);
    const body = me ? `\u0001ACTION ${me[1]}\u0001` : t;
    this.ws!.send(`${tag}PRIVMSG #${this.channel} :${body}`);
    return true;
  }

  close() {
    this.closed = true;
    window.clearTimeout(this.timer);
    this.ws?.close();
    this.ws = null;
  }
}
