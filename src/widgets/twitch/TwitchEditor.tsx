import { useState } from "react";
import { api } from "../../lib/api";
import type { EditorProps } from "../types";
import { Check, LookFields, Section, TextField } from "../common/Fields";
import type { TwitchConfig } from "./types";
import TwitchAccountField from "./TwitchAccountField";

export default function TwitchEditor({ name, config, onChange }: EditorProps<TwitchConfig>) {
  const [notice, setNotice] = useState("");
  const set = (patch: Partial<TwitchConfig>) => onChange({ config: { ...config, ...patch } });
  return (
    <div className="space-y-5">
      <Section title="Channel">
        <TextField label="Name" value={name} onChange={(v) => onChange({ name: v })} />
        <TextField
          label="Twitch channel"
          value={config.channel}
          onChange={(v) => set({ channel: v.trim() })}
        />
        <Check
          label="Use profile picture as widget icon"
          checked={!!config.profileIcon}
          onChange={(v) => set({ profileIcon: v })}
        />
        <Check
          label="Show live stream thumbnail"
          checked={config.showPreview !== false}
          onChange={(v) => set({ showPreview: v })}
        />
        <Check
          label="Notify when channel goes live"
          checked={!!config.liveNotifications}
          onChange={(v) => set({ liveNotifications: v })}
        />
        <button
          className="snow-button"
          onClick={async () => {
            setNotice("");
            try {
              await api.notifyTwitch(config.channel, null, true);
              setNotice("Notification sent to Windows. Check notification settings if you do not see it.");
            } catch (e) {
              setNotice(String(e));
            }
          }}
        >
          Test Windows notification
        </button>
        {notice && (
          <p role="status" className="text-xs opacity-75">
            {notice}
          </p>
        )}
        <Check
          label="Show follower count"
          checked={config.showFollowers}
          onChange={(v) => set({ showFollowers: v })}
        />
        <TwitchAccountField />
        <p className="snow-hint">
          Checked every minute. With a connected Twitch account the official Twitch API is used; otherwise the
          free decapi.me service, whose caching may delay updates. Titles and categories appear in the popup.
        </p>
      </Section>
      <LookFields config={config} set={(patch) => set(patch)} />
    </div>
  );
}
