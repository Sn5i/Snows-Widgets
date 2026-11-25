import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/api";
import { useAppState } from "../lib/store";
import { widgetLook } from "../lib/glass";
import { registry } from "../widgets/registry";
import { getAvatar } from "../widgets/twitch/useTwitch";
import PixelIcon from "../widgets/common/PixelIcon";
function TabIcon({ channel, visible }: { channel: string; visible: boolean }) {
  const [avatar, setAvatar] = useState<string | null>(null);
  const [bad, setBad] = useState(false);
  useEffect(() => {
    let dead = false;
    setBad(false);
    setAvatar(null);
    if (visible && /^[a-z0-9_]{1,25}$/i.test(channel.trim()))
      void getAvatar(channel.trim()).then((v) => {
        if (!dead) setAvatar(v);
      });
    return () => {
      dead = true;
    };
  }, [channel, visible]);
  return avatar && !bad ? (
    <img
      className="rounded-sm shrink-0"
      src={avatar}
      alt=""
      width={18}
      height={18}
      onError={() => setBad(true)}
    />
  ) : (
    <PixelIcon name="twitch" size={16} />
  );
}

const slots = ["upper-left", "lower-left", "right", "above"];
export const defaultCompanionSlots: Record<string, string> = {
  folder: "upper-left",
  twitch: "lower-left",
  running: "right",
  recorder: "above",
  ram: "hidden",
};

/** One persistent WebView per placement slot. Mount live widgets only while Windows shows it. */
export default function CompanionHost({ slot }: { slot: number }) {
  const state = useAppState();
  const [visible, setVisible] = useState(false);
  const [chosen, setChosen] = useState<string>("");
  useEffect(() => {
    let dead = false,
      stamp = 0,
      unlisten: (() => void) | undefined;
    void listen<boolean>("companion-visible", (e) => {
      stamp++;
      if (!dead) setVisible(e.payload);
    })
      .then(async (u) => {
        if (dead) {
          u();
          return;
        }
        unlisten = u;
        const at = stamp;
        const v = await api.companionVisible(slot);
        if (!dead && stamp === at) setVisible(v);
      })
      .catch(() => {});
    return () => {
      dead = true;
      unlisten?.();
    };
  }, [slot]);
  const map = { ...defaultCompanionSlots, ...state?.settings.companionSlots };
  const kind = Object.keys(defaultCompanionSlots).find((k) => map[k] === slots[slot]);
  const widgets =
    state?.widgets.filter((w) => w.type === kind && w.enabled !== false && !w.config?.companionHidden) ?? [];
  const current = widgets.find((w) => w.id === chosen) ?? widgets[0];
  const Popup = current ? registry[current.type]?.Popup : undefined;
  if (!state || !current || !Popup) return null;
  return (
    <div
      data-tabbed={widgets.length > 1 ? "yes" : undefined}
      className="snow-companion-host flex h-full w-full flex-col overflow-hidden"
      data-custom-look={current.config.customLook ? "on" : undefined}
      style={widgetLook(current.config)}
      onContextMenu={(e) => e.preventDefault()}
      onMouseDown={(e) => {
        if ((e.target as HTMLElement).closest("button,a")) e.preventDefault();
      }}
    >
      {widgets.length > 1 && (
        <div
          className="snow-companion-tabs flex shrink-0 overflow-x-auto"
          style={{
            background: "var(--snow-widget-panel,var(--snow-panel))",
            color: "var(--snow-widget-text,var(--snow-ink))",
          }}
        >
          {widgets.map((w) => (
            <button
              key={w.id}
              type="button"
              title={w.name}
              aria-pressed={w.id === current.id}
              className={`snow-companion-tab flex min-w-0 max-w-full items-center justify-center gap-1.5 shrink-0 px-3 py-2 text-xs ${w.id === current.id ? "active" : ""}`}
              onClick={() => setChosen(w.id)}
            >
              {w.type === "twitch" && w.config.profileIcon ? (
                <TabIcon channel={w.config.channel} visible={visible} />
              ) : null}
              <span className="min-w-0 truncate">{w.name}</span>
            </button>
          ))}
        </div>
      )}
      <div className="min-h-0 flex-1 overflow-hidden" style={{ position: "relative" }}>
        {visible ? (
          <div className={`h-full w-full ${state.settings.animations === false ? "" : "snow-companion-in"}`}>
            <Popup
              key={current.id}
              instance={current}
              settings={state.settings}
              kind="companion"
              up={true}
              rename={false}
              close={() => {}}
            />
          </div>
        ) : (
          <div
            className="snow-popup flex h-full items-center justify-center rounded-md"
            style={{
              background: "var(--snow-widget-panel,var(--snow-panel))",
              color: "var(--snow-widget-text,var(--snow-ink))",
            }}
          >
            <span className="snow-display">{current.name}</span>
          </div>
        )}
      </div>
    </div>
  );
}
