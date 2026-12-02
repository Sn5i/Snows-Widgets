import { api } from "../../lib/api";
import type { WidgetInstance } from "../../lib/types";
import TwitchAccountField from "../../widgets/twitch/TwitchAccountField";
import { PageCard, Row, Toggle } from "../ui";

/** The Twitch account (app-wide) and a quick list of the followed channels. */
export default function TwitchSection({
  widgets,
  onAddChannel,
  onOpen,
  onDelete,
}: {
  widgets: WidgetInstance[];
  onAddChannel: () => void;
  onOpen: (id: string) => void;
  onDelete: (w: WidgetInstance) => void;
}) {
  const channels = widgets.filter((w) => w.type === "twitch");
  return (
    <PageCard
      id="settings-channels"
      title="Twitch"
      hint="Your Twitch account is used by every Twitch widget."
      action={
        <button className="snow-button" onClick={onAddChannel}>
          + Add channel
        </button>
      }
    >
      <div className="py-3">
        <TwitchAccountField />
      </div>
      {channels.length === 0 && (
        <p className="py-3 text-xs opacity-65">
          No channels configured. Add a channel to follow its live status.
        </p>
      )}
      {channels.map((w) => (
        <Row key={w.id} title={w.name} hint={`twitch.tv/${w.config.channel || "…"}`}>
          <div className="flex items-center gap-2">
            <span className="text-xs">Notify</span>
            <Toggle
              label={`Live notifications for ${w.name}`}
              checked={!!w.config.liveNotifications}
              onChange={(v) => api.updateWidget(w.id, undefined, { ...w.config, liveNotifications: v })}
            />
            <button className="snow-button" onClick={() => onOpen(w.id)}>
              Open
            </button>
            <button className="snow-button snow-button-danger" onClick={() => onDelete(w)}>
              Delete
            </button>
          </div>
        </Row>
      ))}
    </PageCard>
  );
}
