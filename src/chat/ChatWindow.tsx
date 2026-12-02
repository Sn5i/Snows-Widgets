import { getCurrentWindow } from "@tauri-apps/api/window";
import { SnowSpinner } from "../ui";
import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import { useAppState } from "../lib/store";
import PixelIcon from "../widgets/common/PixelIcon";
import ChatView from "./ChatView";
import { cleanChannel, normChat, pushRecent } from "./config";

/** The Snow's Chat window: its own title bar, a channel picker, and the chat. */
export default function ChatWindow() {
  const state = useAppState();
  const widget = state?.widgets.find((w) => w.type === "chat");
  const config = normChat(widget?.config as never);
  const start = cleanChannel(new URLSearchParams(location.search).get("channel") ?? "");
  const [channel, setChannel] = useState(start);
  const [picking, setPicking] = useState(false);
  const [typed, setTyped] = useState("");
  const [live, setLive] = useState<string[]>([]);
  const [pinned, setPinned] = useState(false);
  const [status, setStatus] = useState("connecting");
  const [roomId, setRoomId] = useState("");
  const [viewers, setViewers] = useState<Awaited<ReturnType<typeof api.twitchViewers>> | null>(null);
  const [showViewers, setShowViewers] = useState(false);
  const [viewerFilter, setViewerFilter] = useState("");
  // Text size: Ctrl + / Ctrl − / Ctrl 0, saved on the Chat widget.
  const [size, setSize] = useState<number | null>(null);
  const fontSize = size ?? config.fontSize;
  const saveSize = (n: number) => {
    const v = Math.max(10, Math.min(28, n));
    setSize(v);
    if (widget) void api.updateWidget(widget.id, undefined, { ...config, fontSize: v });
  };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey) return;
      if (e.key === "+" || e.key === "=" || e.code === "NumpadAdd") saveSize(fontSize + 1);
      else if (e.key === "-" || e.code === "NumpadSubtract") saveSize(fontSize - 1);
      else if (e.key === "0" || e.code === "Numpad0") saveSize(13);
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
  // Viewer count in the title bar (every minute; every 30 s while the viewers panel is open).
  useEffect(() => {
    if (!channel) return;
    let alive = true;
    const load = () =>
      void api
        .twitchViewers(channel, roomId)
        .then((v) => alive && setViewers(v))
        .catch(() => alive && setViewers(null));
    load();
    const t = window.setInterval(load, showViewers ? 30000 : 60000);
    return () => {
      alive = false;
      window.clearInterval(t);
    };
  }, [showViewers, channel, roomId]);
  useEffect(() => setViewers(null), [channel]);

  // First channel: the one asked for, else the widget's last one.
  useEffect(() => {
    if (!channel && config.channel) setChannel(config.channel);
  }, [channel, config.channel]);
  useEffect(() => {
    void getCurrentWindow()
      .isAlwaysOnTop()
      .then(setPinned)
      .catch(() => undefined);
    const off = listen<string>("chat-channel", (e) => switchTo(e.payload));
    return () => void off.then((u) => u());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  useEffect(() => {
    document.title = channel ? `#${channel} · Snow's Chat` : "Snow's Chat";
  }, [channel]);
  useEffect(() => {
    if (!picking) return;
    void api
      .twitchFollowedLive()
      .then(setLive)
      .catch(() => setLive([]));
  }, [picking]);

  const switchTo = (input: string) => {
    const c = cleanChannel(input);
    if (!c) return;
    setChannel(c);
    setPicking(false);
    setTyped("");
    // Remember it on the Chat widget (if there is one).
    void api.getState().then((s) => {
      const w = s.widgets.find((x) => x.type === "chat");
      if (!w) return;
      const cur = normChat(w.config as never);
      void api.updateWidget(w.id, undefined, { ...cur, channel: c, recent: pushRecent(cur.recent, c) });
    });
  };
  const onStatus = useCallback((s: string) => setStatus(s), []);
  const onRoom = useCallback((id: string) => setRoomId(id), []);
  const suggestions = Array.from(new Set([...live, ...config.recent])).filter((c) => c !== channel);

  return (
    <div className="snow-chat" dir="ltr" data-chat-theme={config.theme}>
      <header className="snow-chat-head" data-tauri-drag-region>
        <span className={`snow-obs-dot ${status === "joined" ? "on" : ""}`} />
        <button className="snow-chat-channel" title="Change channel" onClick={() => setPicking((v) => !v)}>
          {channel ? `#${channel}` : "Pick a channel"} ▾
        </button>
        <span className="flex-1" data-tauri-drag-region />
        {channel && (
          <button
            className={`snow-chat-icon wide ${showViewers ? "on" : ""}`}
            title={viewers?.live === false ? "Offline · click for chatters" : "Viewers · click for the list"}
            aria-pressed={showViewers}
            onClick={() => setShowViewers((v) => !v)}
          >
            <span className="snow-chat-live-dot" data-live={viewers?.live ? "yes" : undefined} />
            {viewers?.viewers != null
              ? viewers.viewers.toLocaleString()
              : viewers?.live === false
                ? "Offline"
                : "…"}
          </button>
        )}
        {widget && (
          <button
            className="snow-chat-icon"
            title="Chat settings"
            onClick={() => void api.editWidget(widget.id)}
          >
            <PixelIcon name="settings" size={14} />
          </button>
        )}
        <button
          className={`snow-chat-icon ${pinned ? "on" : ""}`}
          title={pinned ? "Stop keeping on top" : "Keep on top"}
          aria-pressed={pinned}
          onClick={() => void api.chatSetOnTop(!pinned).then(() => setPinned(!pinned))}
        >
          <PixelIcon name="pin" size={14} />
        </button>
        <button
          className="snow-chat-icon"
          title="Minimize"
          onClick={() => void getCurrentWindow().minimize()}
        >
          –
        </button>
        <button className="snow-chat-icon" title="Close" onClick={() => void getCurrentWindow().close()}>
          ×
        </button>
      </header>
      {picking && (
        <div className="snow-chat-picker">
          <form
            onSubmit={(e) => {
              e.preventDefault();
              switchTo(typed);
            }}
          >
            <input
              autoFocus
              aria-label="Streamer name"
              placeholder="Streamer name or twitch.tv link"
              value={typed}
              onChange={(e) => setTyped(e.target.value)}
            />
            <button type="submit" disabled={!cleanChannel(typed)}>
              Open
            </button>
          </form>
          {suggestions.length > 0 && (
            <div className="snow-chat-suggest">
              {suggestions.map((c) => (
                <button key={c} onClick={() => switchTo(c)}>
                  {live.includes(c) && <span className="snow-obs-dot live" />} {c}
                </button>
              ))}
            </div>
          )}
        </div>
      )}
      {showViewers && (
        <div className="snow-chat-viewers">
          {!viewers ? (
            <p className="flex items-center gap-2">
              <SnowSpinner /> Loading…
            </p>
          ) : (
            <>
              <p>
                {viewers.live
                  ? `${viewers.viewers?.toLocaleString() ?? "?"} watching now`
                  : `#${channel} is offline`}
                {viewers.chatterTotal != null && ` · ${viewers.chatterTotal.toLocaleString()} in chat`}
              </p>
              {viewers.chatters ? (
                <>
                  <input
                    aria-label="Find someone in chat"
                    placeholder="Find someone in chat"
                    value={viewerFilter}
                    onChange={(e) => setViewerFilter(e.target.value)}
                  />
                  <div className="snow-chat-viewer-list hub-scroll">
                    {viewers.chatters
                      .filter((n) => n.includes(viewerFilter.toLowerCase()))
                      .slice(0, 500)
                      .map((n) => (
                        <span key={n}>{n}</span>
                      ))}
                  </div>
                </>
              ) : (
                <p className="opacity-70">
                  Twitch shows the list of people in chat only to the streamer and moderators (signed in).
                </p>
              )}
            </>
          )}
        </div>
      )}
      <ChatView channel={channel} config={config} fontSize={fontSize} onStatus={onStatus} onRoom={onRoom} />
    </div>
  );
}
