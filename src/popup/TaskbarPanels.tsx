import { useEffect, useState, type CSSProperties } from "react";
import { api } from "../lib/api";
import type { AppState, Settings } from "../lib/types";
import { registry } from "../widgets/registry";
import { SnowButton, SnowCard } from "../ui";

/** The "+N" chip's popup: the widgets that didn't fit in the taskbar, as cards. */
export function MorePanel({
  state,
  className,
  style,
  close,
}: {
  state: AppState;
  className: string;
  style: CSSProperties;
  close: () => void;
}) {
  const [ids, setIds] = useState<string[]>([]);
  useEffect(() => {
    void Promise.all([api.taskbarFit("left"), api.taskbarFit("right")])
      .then(([l, r]) => setIds([...l[1], ...r[1]]))
      .catch(() => {});
  }, []);
  const hidden = ids
    .map((id) => state.widgets.find((w) => w.id === id))
    .filter((w): w is NonNullable<typeof w> => !!w);
  return (
    <div
      className={`snow-popup-frame flex h-full w-full flex-col gap-2 overflow-y-auto p-3 ${className}`}
      style={style}
    >
      <div className="flex items-center justify-between">
        <strong className="text-sm">More widgets</strong>
        <span className="text-xs opacity-70">No room for these in the taskbar</span>
      </div>
      {hidden.map((w) => {
        const Card = registry[w.type]?.Card;
        return (
          <SnowCard key={w.id} interactive className="p-3">
            <div className="mb-1 flex items-center justify-between gap-2">
              <span className="truncate text-sm font-semibold" data-no-translate>
                {w.name}
              </span>
              <SnowButton
                variant="plain"
                className="text-xs"
                onClick={() => {
                  void api.editWidget(w.id);
                  close();
                }}
              >
                Settings
              </SnowButton>
            </div>
            {Card && <Card instance={w} settings={state.settings} />}
          </SnowCard>
        );
      })}
      {hidden.length === 0 && <p className="text-xs opacity-70">Everything fits right now.</p>}
    </div>
  );
}

/** v0.9 auto-fallback: the taskbar has had no room for a while; offer the Snow bar once. */
export function CrowdedCard({
  settings,
  className,
  style,
  close,
}: {
  settings: Settings;
  className: string;
  style: CSSProperties;
  close: () => void;
}) {
  return (
    <SnowCard className={`flex h-full w-full flex-col justify-between p-4 ${className}`} style={style}>
      <div>
        <strong className="block text-sm">Your taskbar is full</strong>
        <p className="mt-1 text-xs opacity-80">
          Some widgets are hidden under +N. Move them to the Snow bar above the taskbar?
        </p>
      </div>
      <div className="flex flex-wrap gap-2">
        <SnowButton
          variant="primary"
          onClick={() => {
            void api.setSettings({ ...settings, barMode: "snowbar" });
            close();
          }}
        >
          Switch to Snow bar
        </SnowButton>
        <SnowButton variant="plain" onClick={close}>
          Not now
        </SnowButton>
        <SnowButton
          variant="plain"
          onClick={() => {
            void api.setSettings({ ...settings, crowdedNeverAsk: true });
            close();
          }}
        >
          Don't ask again
        </SnowButton>
      </div>
    </SnowCard>
  );
}
