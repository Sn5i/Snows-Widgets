import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import type { SbStatus } from "../../lib/types";
import { Check, LookFields, Section, TextField } from "../common/Fields";
import { defaultLook, type LookConfig } from "../common/look";
import Panel from "../common/Panel";
import PixelIcon from "../common/PixelIcon";
import StdMenu from "../common/StdMenu";
import Tile from "../common/Tile";
import type { CardProps, EditorProps, PopupProps, WidgetDefinition, WidgetProps } from "../types";

/** Streamer.bot widget: buttons for the actions you picked (by Streamer.bot action id). */
interface SbConfig extends LookConfig {
  actions: string[];
}

const POPUP_SIZE = { w: 320, h: 360 };

/** Streamer.bot link status, polled while something shows it (Rust answers from memory). */
function useSbStatus(everyMs = 2000) {
  const [status, setStatus] = useState<SbStatus | null>(null);
  useEffect(() => {
    let alive = true;
    const tick = () =>
      void api
        .sbStatus()
        .then((s) => alive && setStatus(s))
        .catch(() => undefined);
    tick();
    const t = window.setInterval(tick, everyMs);
    return () => {
      alive = false;
      window.clearInterval(t);
    };
  }, [everyMs]);
  return status;
}

function SbTile(props: WidgetProps<SbConfig>) {
  const s = useSbStatus(3000);
  return (
    <Tile
      {...props}
      popup={POPUP_SIZE}
      width={96}
      title={`Streamer.bot · ${s?.connected ? "connected" : "not connected"}`}
    >
      <span className="snow-obs-readout">
        <span className={`snow-obs-dot ${s?.connected ? "on" : ""}`} />
        <PixelIcon name="streamerbot" size={14} />
        <strong>SB</strong>
      </span>
    </Tile>
  );
}

/** The picked actions as buttons. Shared by the popup, the Companion and the Home card. */
export function SbButtons({ config, compact = false }: { config: SbConfig; compact?: boolean }) {
  const s = useSbStatus(2000);
  const [busy, setBusy] = useState("");
  const [note, setNote] = useState("");
  if (!s?.connected)
    return (
      <p className="text-xs opacity-75">
        {s?.error ??
          "Turn on \"Snow's Widgets can run Streamer.bot actions\" in Settings › Connections, with Streamer.bot's WebSocket Server started."}
      </p>
    );
  const picked = (config.actions ?? [])
    .map((id) => s.actions.find((a) => a.id === id))
    .filter((a): a is SbStatus["actions"][number] => !!a);
  if (picked.length === 0)
    return <p className="text-xs opacity-75">No actions picked yet. Right-click › Edit to choose them.</p>;
  const run = async (id: string, name: string) => {
    setBusy(id);
    setNote("");
    try {
      await api.runAction(`sb.action:${id}`);
      setNote(`Ran ${name}`);
    } catch (e) {
      setNote(String(e));
    } finally {
      setBusy("");
    }
  };
  return (
    <div className="space-y-2 text-xs">
      <div className={`grid gap-1.5 ${compact ? "grid-cols-2" : "grid-cols-2"}`}>
        {picked.map((a) => (
          <button
            key={a.id}
            className="snow-action min-h-9 truncate px-2"
            title={a.group ? `${a.group} › ${a.name}` : a.name}
            disabled={!!busy}
            onClick={() => void run(a.id, a.name)}
          >
            <span data-no-translate>{busy === a.id ? "…" : a.name}</span>
          </button>
        ))}
      </div>
      {note && (
        <p className="truncate opacity-75" role="status" title={note}>
          {note}
        </p>
      )}
    </div>
  );
}

function SbPopup({ instance, kind, close }: PopupProps<SbConfig>) {
  const s = useSbStatus(3000);
  if (kind === "menu")
    return <StdMenu instance={instance} close={close} editLabel="Choose actions…" />;
  return (
    <Panel config={instance.config} className={kind === "companion" ? "!p-2" : ""}>
      <div className="mb-2 flex shrink-0 items-center justify-between gap-2">
        <strong className="snow-display">Streamer.bot</strong>
        <span className="text-xs opacity-80">{s?.connected ? "Connected" : "Not connected"}</span>
      </div>
      <div className="hub-scroll min-h-0 flex-1 overflow-y-auto">
        <SbButtons config={instance.config} compact={kind === "companion"} />
      </div>
    </Panel>
  );
}

function SbCard({ instance }: CardProps<SbConfig>) {
  return <SbButtons config={instance.config} />;
}

function SbEditor({ name, config, onChange, openSettings }: EditorProps<SbConfig>) {
  const s = useSbStatus(5000);
  const set = (patch: Partial<SbConfig>) => onChange({ config: { ...config, ...patch } });
  const chosen = config.actions ?? [];
  const toggle = (id: string, on: boolean) =>
    set({ actions: on ? [...chosen.filter((x) => x !== id), id] : chosen.filter((x) => x !== id) });
  const groups = Array.from(new Set((s?.actions ?? []).map((a) => a.group || "No group")));
  const missing = chosen.filter((id) => s?.connected && !s.actions.some((a) => a.id === id));
  return (
    <section className="space-y-4">
      <TextField label="Widget name" value={name} onChange={(value) => onChange({ name: value })} wide />
      <Section title="Buttons">
        <p className="text-xs text-zinc-500">
          Tick the Streamer.bot actions you want as buttons. They show in the popup, the Start Companion
          and on Home, in the order you tick them.
        </p>
        {!s?.connected && (
          <p className="text-sm">
            Connect Streamer.bot first (Settings › Connections).{" "}
            {openSettings && (
              <button className="snow-button" onClick={openSettings}>
                Open Settings
              </button>
            )}
          </p>
        )}
        {groups.map((g) => (
          <div key={g} className="space-y-1">
            <div className="text-xs font-semibold text-zinc-400" data-no-translate>
              {g}
            </div>
            {s!.actions
              .filter((a) => (a.group || "No group") === g)
              .map((a) => (
                <Check
                  key={a.id}
                  label={a.name}
                  checked={chosen.includes(a.id)}
                  onChange={(on) => toggle(a.id, on)}
                />
              ))}
          </div>
        ))}
        {missing.length > 0 && (
          <p className="text-xs text-amber-400">
            {missing.length} picked action(s) no longer exist in Streamer.bot.{" "}
            <button className="snow-button" onClick={() => set({ actions: chosen.filter((id) => !missing.includes(id)) })}>
              Remove them
            </button>
          </p>
        )}
      </Section>
      <LookFields config={config} set={set} />
    </section>
  );
}

export const streamerbotWidget: WidgetDefinition<SbConfig> = {
  type: "streamerbot",
  label: "Streamer.bot",
  description: "Buttons for your Streamer.bot actions: pick the ones you want and run them with one click.",
  icon: "SB",
  defaultSize: { w: 110, h: 62 },
  defaultName: "Streamer.bot",
  defaultConfig: () => ({ ...defaultLook(), actions: [] }),
  Component: SbTile,
  Popup: SbPopup,
  Editor: SbEditor,
  Card: SbCard,
};
