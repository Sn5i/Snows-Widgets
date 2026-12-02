import { useState } from "react";
import ChatView from "../../chat/ChatView";
import {
  CHAT_THEMES,
  cleanChannel,
  defaultChatConfig,
  normChat,
  pushRecent,
  type ChatConfig,
} from "../../chat/config";
import { api } from "../../lib/api";
import { Check, LookFields, TextField } from "../common/Fields";
import Panel from "../common/Panel";
import PixelIcon from "../common/PixelIcon";
import StdMenu from "../common/StdMenu";
import Tile from "../common/Tile";
import type { CardProps, EditorProps, PopupProps, WidgetDefinition, WidgetProps } from "../types";

const POPUP_SIZE = { w: 340, h: 440 };

function ChatTile(props: WidgetProps<ChatConfig>) {
  const c = normChat(props.instance.config);
  return (
    <Tile
      {...props}
      popup={POPUP_SIZE}
      width={c.channel ? 124 : 92}
      title={c.channel ? `Chat · #${c.channel}` : "Snow's Chat"}
    >
      <span className="snow-obs-readout">
        <PixelIcon name="chat" size={14} />
        <strong className="max-w-[80px] truncate">{c.channel ? c.channel : "Chat"}</strong>
      </span>
    </Tile>
  );
}

/** Channel box + recent channels; opens the chat window on that channel. */
function OpenChat({
  config,
  widgetId,
  onOpened,
}: {
  config: ChatConfig;
  widgetId: string;
  onOpened?: () => void;
}) {
  const [typed, setTyped] = useState("");
  const open = (input: string) => {
    const c = cleanChannel(input) || config.channel;
    void api.chatOpen(c || undefined).then(() => {
      if (c && c !== config.channel)
        void api.updateWidget(widgetId, undefined, {
          ...config,
          channel: c,
          recent: pushRecent(config.recent, c),
        });
      onOpened?.();
    });
  };
  return (
    <div className="space-y-2 text-xs">
      <form
        className="flex gap-1.5"
        onSubmit={(e) => {
          e.preventDefault();
          open(typed);
        }}
      >
        <input
          className="min-w-0 flex-1 rounded-md bg-snow-ink/10 px-2 py-1.5"
          aria-label="Streamer name"
          placeholder={config.channel ? `#${config.channel}` : "Streamer name"}
          value={typed}
          onChange={(e) => setTyped(e.target.value)}
        />
        <button className="snow-action" type="submit">
          Open chat
        </button>
      </form>
      {config.recent.length > 0 && (
        <div className="flex flex-wrap gap-1">
          {config.recent.map((c) => (
            <button
              key={c}
              className="rounded-md bg-snow-ink/10 px-2 py-1 hover:bg-snow-ink/20"
              onClick={() => open(c)}
            >
              {c}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function ChatPopup({ instance, kind, close }: PopupProps<ChatConfig>) {
  const c = normChat(instance.config);
  if (kind === "menu") return <StdMenu instance={instance} close={close} editLabel="Chat settings…" />;
  return (
    <Panel config={instance.config} className={kind === "companion" ? "!p-2" : ""}>
      <div className="mb-2 flex shrink-0 items-center justify-between gap-2">
        <strong className="snow-display">{c.channel ? `#${c.channel}` : "Snow's Chat"}</strong>
      </div>
      {c.channel && (
        <div className="snow-chat snow-chat-mini mb-2 min-h-0 flex-1" data-chat-theme={c.theme}>
          <ChatView
            channel={c.channel}
            config={{ ...c, fontSize: Math.min(c.fontSize, 12) }}
            compact
            keep={40}
          />
        </div>
      )}
      <div className="shrink-0">
        <OpenChat config={c} widgetId={instance.id} onOpened={kind === "companion" ? undefined : close} />
      </div>
    </Panel>
  );
}

function ChatCard({ instance }: CardProps<ChatConfig>) {
  return <OpenChat config={normChat(instance.config)} widgetId={instance.id} />;
}

function ChatEditor({ name, config, onChange }: EditorProps<ChatConfig>) {
  const c = normChat(config);
  const set = (patch: Partial<ChatConfig>) => onChange({ config: { ...c, ...patch } });
  return (
    <section className="space-y-4">
      <TextField label="Widget name" value={name} onChange={(value) => onChange({ name: value })} wide />
      <TextField
        label="Channel"
        value={c.channel}
        placeholder="Streamer name"
        onChange={(v) => set({ channel: cleanChannel(v) || v.toLowerCase().trim() })}
        wide
      />
      <label className="block text-sm">
        Theme
        <select
          className="mt-1 block w-full rounded-lg border border-snow-ink/10 bg-zinc-800 px-3 py-2 text-sm"
          value={c.theme}
          onChange={(e) => set({ theme: e.target.value as ChatConfig["theme"] })}
        >
          {CHAT_THEMES.map((t) => (
            <option key={t.id} value={t.id}>
              {t.label}
            </option>
          ))}
        </select>
      </label>
      <label className="block text-sm">
        Text size ({c.fontSize}px)
        <input
          className="mt-2 block w-full"
          type="range"
          min={10}
          max={22}
          value={c.fontSize}
          onChange={(e) => set({ fontSize: Number(e.target.value) })}
        />
      </label>
      <Check label="Show times" checked={c.timestamps} onChange={(v) => set({ timestamps: v })} />
      <Check
        label="Show badges"
        hint="Badge pictures need the Twitch login; without it Snow's Widgets shows small colored squares."
        checked={c.badges}
        onChange={(v) => set({ badges: v })}
      />
      <TextField
        label="Highlight words"
        value={(c.highlights ?? []).join(", ")}
        placeholder="e.g. snow, valorant (your name always highlights in red)"
        onChange={(v) =>
          set({
            highlights: v
              .split(",")
              .map((x) => x.trim())
              .filter(Boolean),
          })
        }
        wide
      />
      <Check
        label="Pause chat while the mouse is over it"
        hint="Read in peace; it keeps scrolling when you move the mouse away."
        checked={c.pauseOnHover !== false}
        onChange={(v) => set({ pauseOnHover: v })}
      />
      <div className="space-y-1">
        <div className="text-sm">Extra emotes</div>
        <Check label="BetterTTV" checked={c.bttv} onChange={(v) => set({ bttv: v })} />
        <Check label="7TV" checked={c.seventv} onChange={(v) => set({ seventv: v })} />
        <Check label="FrankerFaceZ" checked={c.ffz} onChange={(v) => set({ ffz: v })} />
      </div>
      <p className="text-xs text-zinc-400">
        Reading chat needs no login. To type, reply and use mod tools, sign in with Twitch in Settings ›
        Twitch. Ctrl + / Ctrl − in the chat window change the text size. Give "Open / close Snow&apos;s Chat"
        a key in Settings › Shortcuts.
      </p>
      <LookFields config={c} set={set} />
    </section>
  );
}

export const chatWidget: WidgetDefinition<ChatConfig> = {
  type: "chat",
  label: "Snow's Chat",
  description: "A light Twitch chat window for any streamer, with BetterTTV, 7TV and FFZ emotes.",
  icon: "CHAT",
  defaultSize: { w: 124, h: 62 },
  defaultName: "Chat",
  defaultConfig: defaultChatConfig,
  Component: ChatTile,
  Popup: ChatPopup,
  Editor: ChatEditor,
  Card: ChatCard,
};
