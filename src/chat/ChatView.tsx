import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api } from "../lib/api";
import { CHAT_THEMES, type ChatConfig } from "./config";
import { EMOTE_TABS, loadEmotes, type EmoteMap, type EmoteProvider } from "./emotes";
import { TwitchChat, type ChatMessage, type RoomModes } from "./irc";

type Auth = { login: string; token: string; canType: boolean; canMod: boolean; full?: boolean } | null;

/** Chat commands Snow's Widgets runs (Twitch's API does the work), for /help. */
const COMMANDS = [
  "/me <text>",
  "/ban <name> [reason]",
  "/unban <name>",
  "/timeout <name> [10m] [reason]",
  "/untimeout <name>",
  "/clear",
  "/slow [30]",
  "/slowoff",
  "/followers [10m]",
  "/followersoff",
  "/subscribers",
  "/subscribersoff",
  "/emoteonly",
  "/emoteonlyoff",
  "/uniquechat",
  "/uniquechatoff",
  "/announce <text>",
  "/shoutout <name>",
  "/mod <name>",
  "/unmod <name>",
  "/vip <name>",
  "/unvip <name>",
  "/raid <name>",
  "/unraid",
];
type Status = "connecting" | "connected" | "joined" | "disconnected";

/** Pixel squares for common badges when badge images aren't available (not logged in). */
const BADGE_COLORS: Record<string, string> = {
  broadcaster: "#e47d7d",
  moderator: "#4fc08d",
  vip: "#e05fb5",
  subscriber: "#9b7bff",
  founder: "#b48cff",
  partner: "#8f6bff",
  staff: "#ffb347",
};

/** Notice cards: Twitch's msg-id -> style. */
const NOTICE_KIND: Record<string, string> = {
  sub: "sub",
  resub: "sub",
  subgift: "gift",
  submysterygift: "gift",
  giftpaidupgrade: "sub",
  primepaidupgrade: "sub",
  anongiftpaidupgrade: "gift",
  raid: "raid",
  announcement: "announce",
  bitsbadgetier: "bits",
  snow: "snow",
};

const URL_RE = /^(https?:\/\/[^\s]+|www\.[^\s]+\.[a-z]{2,}[^\s]*)$/i;

/** Make a user's name color readable on this theme. */
function readable(hex: string, light: boolean): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex);
  if (!m) return light ? "#4a5360" : "#c5b8a6";
  let [r, g, b] = [0, 2, 4].map((i) => parseInt(m[1].slice(i, i + 2), 16));
  const lum = () => (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
  for (let i = 0; i < 6 && (light ? lum() > 0.55 : lum() < 0.45); i++) {
    const t = light ? 0 : 255;
    [r, g, b] = [r, g, b].map((v) => Math.round(v + (t - v) * 0.25));
  }
  return `rgb(${r},${g},${b})`;
}

const hhmm = (t: number) => new Date(t).toTimeString().slice(0, 5);

/** Does this message mention me (by @name or plain name)? */
export function mentions(text: string, me: string) {
  if (!me) return false;
  return new RegExp(`(^|[^a-z0-9_])@?${me.replace(/[^a-z0-9_]/gi, "")}([^a-z0-9_]|$)`, "i").test(text);
}

/** Message text with Twitch emotes (by position), BTTV / 7TV / FFZ emotes (by word) and links. */
export function MessageText({
  m,
  emotes,
  me,
  onLink,
}: {
  m: ChatMessage;
  emotes: EmoteMap;
  me: string;
  onLink?: (url: string) => void;
}) {
  const chars = Array.from(m.text);
  const parts: ReactNode[] = [];
  let i = 0;
  const pushWords = (text: string, key: string) => {
    text.split(/(\s+)/).forEach((w, j) => {
      const e = emotes.get(w);
      if (e)
        parts.push(<img key={`${key}-${j}`} className="snow-chat-emote" src={e.url} alt={w} title={w} />);
      else if (me && w.toLowerCase().replace(/[^a-z0-9_@]/g, "") === `@${me}`)
        parts.push(
          <mark key={`${key}-${j}`} className="snow-chat-mention">
            {w}
          </mark>,
        );
      else if (onLink && URL_RE.test(w))
        parts.push(
          <button
            key={`${key}-${j}`}
            className="snow-chat-link"
            onClick={(ev) => {
              ev.stopPropagation();
              onLink(w.startsWith("http") ? w : `https://${w}`);
            }}
          >
            {w}
          </button>,
        );
      else if (w) parts.push(w);
    });
  };
  for (const [id, a, b] of m.emotes) {
    if (a < i) continue;
    if (a > i) pushWords(chars.slice(i, a).join(""), `t${i}`);
    const name = chars.slice(a, b + 1).join("");
    parts.push(
      <img
        key={`e${a}`}
        className="snow-chat-emote"
        src={`https://static-cdn.jtvnw.net/emoticons/v2/${id}/default/dark/1.0`}
        alt={name}
        title={name}
      />,
    );
    i = b + 1;
  }
  if (i < chars.length) pushWords(chars.slice(i).join(""), `t${i}`);
  return <>{parts}</>;
}

/** A small yes / no box inside the chat (open a channel or a link). */
function Confirm({
  title,
  detail,
  yes,
  onYes,
  onNo,
  children,
}: {
  title: string;
  detail?: string;
  yes: string;
  onYes: () => void;
  onNo: () => void;
  children?: ReactNode;
}) {
  return (
    <div className="snow-chat-overlay" onClick={onNo}>
      <div className="snow-chat-card" role="dialog" aria-label={title} onClick={(e) => e.stopPropagation()}>
        <strong>{title}</strong>
        {detail && <p className="snow-chat-card-detail">{detail}</p>}
        {children}
        <div className="snow-chat-card-buttons">
          <button className="snow-chat-btn primary" onClick={onYes}>
            {yes}
          </button>
          <button className="snow-chat-btn" onClick={onNo}>
            No
          </button>
        </div>
      </div>
    </div>
  );
}

/**
 * A Twitch chat: connects while mounted, loads the last messages, and (when logged in) lets you
 * type, reply and use mod tools. Used by the chat window and, read-only, by the Chat popup.
 */
export default function ChatView({
  channel,
  config,
  compact = false,
  keep = 300,
  fontSize,
  onStatus,
  onRoom,
}: {
  channel: string;
  config: ChatConfig;
  compact?: boolean;
  /** how many messages to keep */
  keep?: number;
  /** overrides config.fontSize (Ctrl + / Ctrl − in the chat window) */
  fontSize?: number;
  onStatus?: (s: Status) => void;
  /** the channel's numeric id once joined (for the viewers button) */
  onRoom?: (roomId: string) => void;
}) {
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [status, setStatus] = useState<Status>("connecting");
  const [notice, setNotice] = useState("");
  const [auth, setAuth] = useState<Auth | undefined>(undefined);
  const [emotes, setEmotes] = useState<EmoteMap>(new Map());
  /** your own Twitch emotes (subscriptions…), used in the picker and your sent messages */
  const [myEmotes, setMyEmotes] = useState<EmoteMap>(new Map());
  const [pickerTab, setPickerTab] = useState<EmoteProvider | "all">("all");
  const [badgeImgs, setBadgeImgs] = useState<Record<string, string>>({});
  const [roomId, setRoomId] = useState("");
  const [modes, setModes] = useState<Partial<RoomModes>>({});
  const [iAmMod, setIAmMod] = useState(false);
  const [draft, setDraft] = useState("");
  const [replyTo, setReplyTo] = useState<ChatMessage | null>(null);
  const [atBottom, setAtBottom] = useState(true);
  const [hovering, setHovering] = useState(false);
  const [card, setCard] = useState<ChatMessage | null>(null);
  const [menu, setMenu] = useState<{ m: ChatMessage; x: number; y: number } | null>(null);
  const [meInfo, setMeInfo] = useState<{ name: string; color: string; badges: string[] }>({
    name: "",
    color: "",
    badges: [],
  });
  const body = useRef<HTMLDivElement>(null);
  const [link, setLink] = useState("");
  const [picker, setPicker] = useState(false);
  const [pickerFilter, setPickerFilter] = useState("");
  const [toast, setToast] = useState("");
  const chat = useRef<TwitchChat | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const pending = useRef<ChatMessage[]>([]);
  const sent = useRef<string[]>([]);
  const tabState = useRef<{ prefix: string; index: number } | null>(null);
  const light =
    !!CHAT_THEMES.find((t) => t.id === config.theme)?.light ||
    (config.theme === "match" && /light/.test(document.documentElement.dataset.palette ?? ""));
  const me = auth?.login ?? "";
  const highlights = useMemo(
    () => (config.highlights ?? []).map((h) => h.trim().toLowerCase()).filter(Boolean),
    [config.highlights],
  );
  const canModHere = iAmMod && !!auth?.canMod && !!roomId;
  const paused = hovering && config.pauseOnHover !== false && !compact;

  // Who we are (anonymous when signed out or the sign-in can't chat yet).
  useEffect(() => {
    let alive = true;
    api
      .twitchChatAuth()
      .then((a) => alive && setAuth(a))
      .catch(() => alive && setAuth(null));
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    if (!channel || auth === undefined) return;
    setMessages([]);
    setNotice("");
    setModes({});
    setIAmMod(false);
    setRoomId("");
    pending.current = [];
    const c = new TwitchChat((e) => {
      switch (e.type) {
        case "status":
          setStatus(e.status);
          onStatus?.(e.status);
          break;
        case "room":
          setModes((m) => ({ ...m, ...e.modes }));
          if (!e.roomId) break;
          setRoomId(e.roomId);
          onRoom?.(e.roomId);
          void loadEmotes(e.roomId, { bttv: config.bttv, seventv: config.seventv, ffz: config.ffz }).then(
            setEmotes,
          );
          if (auth?.full)
            void api
              .twitchUserEmotes(e.roomId)
              .then((list) =>
                setMyEmotes(new Map(list.map(([name, url, owner]) => [name, { url, provider: "twitch", owner }]))),
              )
              .catch(() => undefined);
          if (config.badges && auth)
            void api
              .twitchChatBadges(e.roomId)
              .then(setBadgeImgs)
              .catch(() => undefined);
          break;
        case "me":
          setIAmMod(e.mod);
          setMeInfo({ name: e.displayName, color: e.color, badges: e.badges });
          break;
        case "message":
          pending.current.push(e.message);
          break;
        case "clearchat":
          setMessages((l) => (e.user ? l.map((m) => (m.user === e.user ? { ...m, deleted: true } : m)) : []));
          break;
        case "clearmsg":
          setMessages((l) => l.map((m) => (m.id === e.id ? { ...m, deleted: true } : m)));
          break;
        case "notice":
          setNotice(e.text);
          break;
      }
    }, () => api.twitchChatAuth().then((a) => (a.canType ? a : null)));
    chat.current = c;
    c.connect(channel, auth?.canType ? auth : null);
    // Busy chats: add new messages in one go 10 times a second, not one render per message.
    const flush = window.setInterval(() => {
      if (!pending.current.length) return;
      const add = pending.current;
      pending.current = [];
      setMessages((l) => [...l, ...add].slice(-keep));
    }, 100);
    return () => {
      window.clearInterval(flush);
      c.close();
      chat.current = null;
    };
  }, [channel, auth, config.bttv, config.seventv, config.ffz, config.badges, keep, onStatus, onRoom]);

  // Stay at the newest message unless the user scrolled up, or the mouse is over the chat.
  useLayoutEffect(() => {
    const el = list.current;
    if (el && atBottom && !paused) el.scrollTop = el.scrollHeight;
  }, [messages, atBottom, paused]);

  const flash = (t: string) => {
    setToast(t);
    window.setTimeout(() => setToast(""), 2500);
  };

  /** A line from Snow's Widgets itself (command results, /help). */
  const say = (text: string) =>
    setMessages((l) =>
      [
        ...l,
        {
          id: `snow-${Date.now()}-${Math.random()}`,
          user: "",
          userId: "",
          name: "",
          badges: [],
          color: "",
          text: "",
          emotes: [],
          action: false,
          notice: text,
          noticeKind: "snow",
          time: Date.now(),
          self: true,
        } as ChatMessage,
      ].slice(-keep),
    );

  const send = () => {
    const text = draft.trim();
    if (!text) return;
    // Slash commands (except /me) go through Twitch's API; Twitch ignores them as chat text.
    const cmd = /^\/(\w+)/.exec(text)?.[1]?.toLowerCase();
    if (cmd && cmd !== "me") {
      sent.current = [text, ...sent.current.filter((t) => t !== text)].slice(0, 20);
      setDraft("");
      setAtBottom(true);
      if (cmd === "help" || cmd === "commands") {
        say(`Commands: ${COMMANDS.join(" · ")}`);
        return;
      }
      void api
        .twitchChatCommand(roomId, text)
        .then(say)
        .catch((err) => {
          const e = String(err);
          say(
            auth?.full === false && /Not allowed|Sign in|missing/i.test(e)
              ? "Sign in to Twitch again once (Settings › Twitch) so chat commands work."
              : e,
          );
        });
      return;
    }
    if (!chat.current?.send(text, replyTo?.id)) return;
    sent.current = [text, ...sent.current.filter((t) => t !== text)].slice(0, 20);
    setDraft("");
    const reply = replyTo ? { name: replyTo.name, text: replyTo.text } : undefined;
    setReplyTo(null);
    setMessages((l) =>
      [
        ...l,
        {
          id: `self-${Date.now()}`,
          user: me,
          userId: "",
          name: meInfo.name || me || "you",
          badges: meInfo.badges,
          color: meInfo.color,
          text: text.replace(/^\/me\s+/i, ""),
          emotes: [],
          action: /^\/me\s/i.test(text),
          reply,
          time: Date.now(),
          self: true,
        } as ChatMessage,
      ].slice(-keep),
    );
    setAtBottom(true);
  };

  /** Tab completes @names of people who chatted; ↑ brings back your last message. */
  const onKey = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter") return send();
    if (e.key === "ArrowUp" && !draft && sent.current[0]) {
      e.preventDefault();
      setDraft(sent.current[0]);
      return;
    }
    if (e.key === "Escape") {
      setReplyTo(null);
      setPicker(false);
      return;
    }
    if (e.key !== "Tab") {
      tabState.current = null;
      return;
    }
    e.preventDefault();
    const words = draft.split(" ");
    const last = words.pop() ?? "";
    const t = tabState.current ?? { prefix: last.replace(/^@/, "").toLowerCase(), index: -1 };
    if (!t.prefix) return;
    const names = Array.from(new Set([...messages].reverse().map((m) => m.name))).filter((n) =>
      n.toLowerCase().startsWith(t.prefix),
    );
    if (!names.length) return;
    t.index = (t.index + 1) % names.length;
    tabState.current = t;
    setDraft([...words, `@${names[t.index]} `].join(" ").replace(/ $/, " "));
  };

  const mod = async (action: "delete" | "timeout" | "ban" | "unban", m: ChatMessage, seconds?: number) => {
    try {
      await api.twitchModAction(action, roomId, m.userId || undefined, m.id, seconds);
      flash(
        action === "delete"
          ? "Message deleted"
          : action === "timeout"
            ? `${m.name} timed out (${seconds! >= 3600 ? `${seconds! / 3600} h` : `${seconds! / 60} min`})`
            : action === "ban"
              ? `${m.name} banned`
              : `${m.name} unbanned`,
      );
    } catch (err) {
      flash(String(err));
    }
  };

  const modeText = [
    modes.slow ? `Slow ${modes.slow}s` : "",
    modes.subsOnly ? "Sub-only" : "",
    modes.emoteOnly ? "Emote-only" : "",
    modes.followersOnly !== undefined && modes.followersOnly >= 0
      ? `Followers${modes.followersOnly ? ` ${modes.followersOnly} min` : ""}`
      : "",
    modes.uniqueOnly ? "Unique" : "",
  ].filter(Boolean);
  /** Your sent messages show your own Twitch emotes too. */
  const selfEmotes = useMemo(() => new Map([...emotes, ...myEmotes]), [emotes, myEmotes]);
  /** Picker sections: your Twitch emotes by channel, then 7TV, BTTV, FFZ. */
  const pickerSections = useMemo(() => {
    const f = pickerFilter.toLowerCase();
    const all = Array.from(selfEmotes.entries()).filter(([name]) => !f || name.toLowerCase().includes(f));
    const out: { tab: EmoteProvider; title: string; items: typeof all }[] = [];
    for (const t of EMOTE_TABS) {
      if (pickerTab !== "all" && pickerTab !== t.id) continue;
      const mine = all.filter(([, e]) => e.provider === t.id);
      if (t.id === "twitch") {
        // This channel's emotes first, then your other subscriptions, then Twitch's own.
        const owners = Array.from(new Set(mine.map(([, e]) => e.owner ?? "Twitch"))).sort((a, b) =>
          a.toLowerCase() === channel ? -1 : b.toLowerCase() === channel ? 1 : a === "Twitch" ? 1 : b === "Twitch" ? -1 : a.localeCompare(b),
        );
        for (const o of owners)
          out.push({ tab: t.id, title: o, items: mine.filter(([, e]) => (e.owner ?? "Twitch") === o) });
      } else if (mine.length) out.push({ tab: t.id, title: t.label, items: mine.slice(0, 400) });
    }
    return out.filter((s) => s.items.length);
  }, [selfEmotes, pickerFilter, pickerTab, channel]);

  return (
    <div ref={body} className="snow-chat-body" dir="ltr" style={{ fontSize: fontSize ?? config.fontSize }}>
      {!compact && modeText.length > 0 && <div className="snow-chat-modes">{modeText.join(" · ")}</div>}
      <div
        ref={list}
        className="snow-chat-list hub-scroll"
        dir="ltr"
        onMouseEnter={() => setHovering(true)}
        onMouseLeave={() => setHovering(false)}
        onScroll={(e) => {
          const el = e.currentTarget;
          setAtBottom(el.scrollHeight - el.scrollTop - el.clientHeight < 40);
        }}
      >
        {!channel && <p className="snow-chat-hint">Pick a channel to see its chat.</p>}
        {channel && status !== "joined" && messages.length === 0 && (
          <p className="snow-chat-hint">
            {status === "disconnected" ? "Reconnecting…" : `Joining #${channel}…`}
          </p>
        )}
        {channel && status === "joined" && messages.length === 0 && (
          <p className="snow-chat-hint">Welcome to #{channel}. Messages show here.</p>
        )}
        {messages.map((m, idx) => {
          const mentioned = !m.self && mentions(m.text, me);
          const lowered = m.text.toLowerCase();
          const highlighted = !mentioned && highlights.some((h) => lowered.includes(h));
          const kind = m.noticeKind ? (NOTICE_KIND[m.noticeKind] ?? "other") : "";
          const firstLive = !m.history && messages[idx - 1]?.history;
          return (
            <div key={m.id}>
              {firstLive && <div className="snow-chat-divider">Live</div>}
              <div
                className={`snow-chat-line ${m.notice ? `notice ${kind}` : ""} ${m.deleted ? "deleted" : ""} ${
                  m.self ? "self" : ""
                } ${mentioned ? "mentioned" : ""} ${highlighted ? "highlighted" : ""} ${m.pinned ? "pinned" : ""} ${
                  m.history ? "history" : ""
                }`}
              >
                {m.notice && <div className="snow-chat-notice">{m.notice}</div>}
                {m.pinned && <div className="snow-chat-notice">Pinned · {m.pinned}</div>}
                {m.firstMsg && !compact && <div className="snow-chat-first">First message in this chat</div>}
                {m.reply && !compact && (
                  <div className="snow-chat-reply" data-no-translate>
                    ↪ @{m.reply.name}: {m.reply.text}
                  </div>
                )}
                {(!m.notice || m.text) && (
                  <div>
                    {config.timestamps && <span className="snow-chat-time">{hhmm(m.time)} </span>}
                    {config.badges &&
                      m.badges.map((b) =>
                        badgeImgs[b] ? (
                          <img
                            key={b}
                            className="snow-chat-badge"
                            src={badgeImgs[b]}
                            alt={b.split("/")[0]}
                            title={b.split("/")[0]}
                          />
                        ) : BADGE_COLORS[b.split("/")[0]] ? (
                          <span
                            key={b}
                            className="snow-chat-badge square"
                            title={b.split("/")[0]}
                            style={{ background: BADGE_COLORS[b.split("/")[0]] }}
                          />
                        ) : null,
                      )}
                    <button
                      className="snow-chat-name"
                      data-no-translate
                      style={{ color: readable(m.color, light) }}
                      onClick={() => !compact && !m.self && setCard(m)}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        if (compact || m.self || m.notice) return;
                        const r = body.current!.getBoundingClientRect();
                        setMenu({ m, x: e.clientX - r.left, y: e.clientY - r.top });
                      }}
                      title={compact ? m.name : `${m.name} · click: channel · right-click: reply / mod`}
                    >
                      {m.name}
                    </button>
                    {m.bits ? <span className="snow-chat-bits"> {m.bits} bits</span> : null}
                    <span
                      className={m.action ? "snow-chat-action" : ""}
                      style={m.action ? { color: readable(m.color, light) } : undefined}
                    >
                      {m.action ? " " : ": "}
                      {m.deleted ? (
                        <i>message deleted</i>
                      ) : (
                        <span data-no-translate>
                          <MessageText m={m} emotes={m.self ? selfEmotes : emotes} me={me} onLink={compact ? undefined : setLink} />
                        </span>
                      )}
                    </span>
                  </div>
                )}
              </div>
            </div>
          );
        })}
      </div>
      {paused && atBottom && messages.length > 0 && (
        <div className="snow-chat-paused">Chat paused · move the mouse away</div>
      )}
      {!atBottom && (
        <button className="snow-chat-more" onClick={() => setAtBottom(true)}>
          New messages ↓
        </button>
      )}
      {toast && <p className="snow-chat-noticebar">{toast}</p>}
      {notice && !toast && <p className="snow-chat-noticebar">{notice}</p>}
      {!compact && (
        <>
          {picker && (
            <div className="snow-chat-picker-emotes">
              <input
                autoFocus
                aria-label="Find an emote"
                placeholder="Find an emote"
                value={pickerFilter}
                onChange={(e) => setPickerFilter(e.target.value)}
              />
              <div className="snow-chat-emote-tabs" role="tablist">
                {[{ id: "all" as const, label: "All" }, ...EMOTE_TABS].map((t) => (
                  <button
                    key={t.id}
                    role="tab"
                    aria-selected={pickerTab === t.id}
                    className={pickerTab === t.id ? "on" : ""}
                    onClick={() => setPickerTab(t.id)}
                  >
                    {t.label}
                  </button>
                ))}
              </div>
              <div className="snow-chat-emote-scroll hub-scroll">
                {pickerSections.length === 0 && (
                  <p className="snow-chat-hint">
                    {pickerTab === "twitch" && auth && !auth.full
                      ? "Sign in to Twitch again once (Settings › Twitch) to see your emotes."
                      : "No emotes here."}
                  </p>
                )}
                {pickerSections.map((sec) => (
                  <section key={`${sec.tab}:${sec.title}`}>
                    <h4 className="snow-chat-emote-head" data-no-translate>
                      {sec.title}
                    </h4>
                    <div className="snow-chat-emote-grid">
                      {sec.items.map(([name, e]) => (
                        <button
                          key={name}
                          title={name}
                          onClick={() => {
                            setDraft((d) => `${d}${d && !d.endsWith(" ") ? " " : ""}${name} `);
                            input.current?.focus();
                          }}
                        >
                          <img src={e.url} alt={name} loading="lazy" />
                        </button>
                      ))}
                    </div>
                  </section>
                ))}
              </div>
            </div>
          )}
          {replyTo && (
            <div className="snow-chat-replying">
              <span className="min-w-0 flex-1 truncate">
                Replying to <b>@{replyTo.name}</b>: {replyTo.text}
              </span>
              <button title="Cancel reply" onClick={() => setReplyTo(null)}>
                ×
              </button>
            </div>
          )}
          <div className="snow-chat-input">
            {auth?.canType ? (
              <>
                <input
                  ref={input}
                  aria-label={`Send a message in #${channel}`}
                  placeholder={channel ? `Send a message in #${channel}` : "Pick a channel first"}
                  maxLength={500}
                  disabled={!channel || status !== "joined"}
                  value={draft}
                  onChange={(e) => setDraft(e.target.value)}
                  onKeyDown={onKey}
                />
                <button
                  className={`snow-chat-emote-btn ${picker ? "on" : ""}`}
                  title="Emotes"
                  aria-pressed={picker}
                  onClick={() => setPicker((p) => !p)}
                >
                  :)
                </button>
              </>
            ) : (
              <button className="snow-chat-login" onClick={() => void api.showHub()}>
                {auth === null
                  ? "Log in with Twitch to chat (Settings › Twitch)"
                  : "Sign in to Twitch again to type (Settings › Twitch)"}
              </button>
            )}
          </div>
        </>
      )}
      {card && (
        <Confirm
          title={card.name}
          detail={`Open ${card.name}'s Twitch channel in your browser?`}
          yes="Open channel"
          onYes={() => {
            void api.launch(`https://www.twitch.tv/${card.user}`);
            setCard(null);
          }}
          onNo={() => setCard(null)}
        >
          <div className="snow-chat-card-history hub-scroll" data-no-translate>
            {messages
              .filter((x) => x.user === card.user && !x.notice)
              .slice(-5)
              .map((x) => (
                <div key={x.id}>
                  <span className="snow-chat-time">{hhmm(x.time)}</span> {x.text}
                </div>
              ))}
          </div>
        </Confirm>
      )}
      {menu && (
        <div
          className="snow-chat-overlay clear"
          onClick={() => setMenu(null)}
          onContextMenu={(e) => {
            e.preventDefault();
            setMenu(null);
          }}
        >
          <div
            className="snow-chat-menu"
            role="menu"
            style={{ left: Math.min(menu.x, (body.current?.clientWidth ?? 300) - 180), top: menu.y }}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="snow-chat-menu-title" data-no-translate>
              {menu.m.name}
            </div>
            {auth?.canType && (
              <button
                role="menuitem"
                onClick={() => {
                  setReplyTo(menu.m);
                  setMenu(null);
                  input.current?.focus();
                }}
              >
                Reply
              </button>
            )}
            {canModHere ? (
              <>
                <button
                  role="menuitem"
                  onClick={() => {
                    void mod("delete", menu.m);
                    setMenu(null);
                  }}
                >
                  Delete message
                </button>
                <button
                  role="menuitem"
                  onClick={() => {
                    void mod("timeout", menu.m, 60);
                    setMenu(null);
                  }}
                >
                  Timeout 1 min
                </button>
                <button
                  role="menuitem"
                  onClick={() => {
                    void mod("timeout", menu.m, 600);
                    setMenu(null);
                  }}
                >
                  Timeout 10 min
                </button>
                <button
                  role="menuitem"
                  onClick={() => {
                    void mod("timeout", menu.m, 3600);
                    setMenu(null);
                  }}
                >
                  Timeout 1 h
                </button>
                <button
                  role="menuitem"
                  className="danger"
                  onClick={() => {
                    void mod("ban", menu.m);
                    setMenu(null);
                  }}
                >
                  Ban
                </button>
                <button
                  role="menuitem"
                  onClick={() => {
                    void mod("unban", menu.m);
                    setMenu(null);
                  }}
                >
                  Unban
                </button>
              </>
            ) : (
              iAmMod &&
              !auth?.canMod && (
                <div className="snow-chat-menu-note">Sign in to Twitch again to use mod tools here.</div>
              )
            )}
            <button
              role="menuitem"
              onClick={() => {
                setCard(menu.m);
                setMenu(null);
              }}
            >
              Open channel
            </button>
          </div>
        </div>
      )}
      {link && (
        <Confirm
          title="Open this link?"
          detail={link}
          yes="Open"
          onYes={() => {
            void api.launch(link);
            setLink("");
          }}
          onNo={() => setLink("")}
        />
      )}
    </div>
  );
}
