import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import type { ObsStatus } from "../../lib/types";
import { LookFields, TextField } from "../common/Fields";
import { defaultLook, type LookConfig } from "../common/look";
import Panel from "../common/Panel";
import PixelIcon from "../common/PixelIcon";
import StdMenu from "../common/StdMenu";
import Tile from "../common/Tile";
import ObsMixer from "./ObsMixer";
import type { CardProps, EditorProps, PopupProps, WidgetDefinition, WidgetProps } from "../types";

type ObsConfig = LookConfig;

const POPUP_SIZE = { w: 340, h: 420 };

/** "1:02:03" / "4:05" */
export const clock = (secs: number) => {
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  const s = secs % 60;
  return h
    ? `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`
    : `${m}:${String(s).padStart(2, "0")}`;
};

/** OBS status, polled while something shows it (cheap: Rust answers from memory). */
export function useObsStatus(everyMs = 1000) {
  const [status, setStatus] = useState<ObsStatus | null>(null);
  useEffect(() => {
    let alive = true;
    const tick = () =>
      void api
        .obsStatus()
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

function stateText(s: ObsStatus | null) {
  if (!s) return "…";
  if (!s.enabled) return "Off";
  if (!s.connected) return "Not running";
  if (s.streaming) return `LIVE ${clock(s.streamSecs)}`;
  if (s.recording) return `${s.recordPaused ? "PAUSED" : "REC"} ${clock(s.recordSecs)}`;
  return "Ready";
}

function ObsTile(props: WidgetProps<ObsConfig>) {
  const s = useObsStatus(1000);
  const hot = !!(s?.streaming || s?.recording);
  return (
    <Tile {...props} popup={POPUP_SIZE} width={hot ? 128 : 96} title={`OBS · ${stateText(s)}`}>
      <span className="snow-obs-readout">
        <span
          className={`snow-obs-dot ${s?.streaming ? "live" : s?.recording ? "rec" : s?.connected ? "on" : ""}`}
        />
        <PixelIcon name="obs" size={14} />
        <strong>{hot ? stateText(s) : "OBS"}</strong>
      </span>
    </Tile>
  );
}

/** Stream / Record / Replay buttons + scenes. Shared by the popup, Companion and the Home card. */
export function ObsControls({ compact = false }: { compact?: boolean }) {
  const s = useObsStatus(1000);
  const [busy, setBusy] = useState("");
  const [note, setNote] = useState("");
  const run = async (action: string) => {
    setBusy(action);
    setNote("");
    try {
      setNote(await api.runAction(action));
    } catch (e) {
      setNote(String(e));
    } finally {
      setBusy("");
    }
  };
  if (!s?.enabled)
    return (
      <p className="text-xs opacity-75">
        Turn on OBS in Settings › Connections. OBS needs its WebSocket server on (OBS › Tools › WebSocket
        Server Settings).
      </p>
    );
  if (!s.connected) return <p className="text-xs opacity-75">{s.error ?? "Waiting for OBS…"}</p>;
  const btn = (action: string, label: string, active: boolean, activeLabel: string) => (
    <button
      className={`snow-action flex-1 ${active ? "!bg-rose-500/30" : ""}`}
      disabled={!!busy}
      onClick={() => void run(action)}
    >
      {busy === action ? "…" : active ? activeLabel : label}
    </button>
  );
  return (
    <div className="space-y-2 text-xs">
      <div className="flex gap-1.5">
        {btn("obs.stream", "Go live", s.streaming, `Stop · ${clock(s.streamSecs)}`)}
        {btn("obs.record", "Record", s.recording, `Stop · ${clock(s.recordSecs)}`)}
      </div>
      <button
        className="snow-action w-full"
        disabled={!!busy || !s.replayActive}
        title={s.replayActive ? "Save OBS's replay buffer" : "Start the Replay Buffer in OBS first"}
        onClick={() => void run("obs.replay")}
      >
        {s.replayActive ? "Save OBS replay" : "OBS replay buffer is off"}
      </button>
      {s.scenes.length > 0 && (
        <div className="space-y-1">
          {!compact && <div className="opacity-70">Scenes</div>}
          <div className="flex flex-wrap gap-1">
            {s.scenes.map((scene) => (
              <button
                key={scene}
                className={`rounded-md px-2 py-1 ${scene === s.scene ? "bg-indigo-500/40 font-semibold" : "bg-snow-ink/10 hover:bg-snow-ink/20"}`}
                aria-pressed={scene === s.scene}
                onClick={() => void run(`obs.scene:${scene}`)}
              >
                {scene}
              </button>
            ))}
          </div>
        </div>
      )}
      {s.audio?.length > 0 && (
        <div className="space-y-1">
          {!compact && <div className="opacity-70">OBS audio</div>}
          <ObsMixer audio={s.audio} compact={compact} />
        </div>
      )}
      {note && (
        <p className="truncate opacity-75" role="status" title={note}>
          {note}
        </p>
      )}
    </div>
  );
}

function ObsPopup({ instance, kind, close }: PopupProps<ObsConfig>) {
  const s = useObsStatus(1000);
  if (kind === "menu") return <StdMenu instance={instance} close={close} editLabel="OBS settings…" />;
  return (
    <Panel config={instance.config} className={kind === "companion" ? "!p-2" : ""}>
      <div className="mb-2 flex shrink-0 items-center justify-between gap-2">
        <strong className="snow-display">OBS</strong>
        <span className="text-xs opacity-80">
          {stateText(s)}
          {s?.connected && s.scene ? ` · ${s.scene}` : ""}
        </span>
      </div>
      <div className="hub-scroll min-h-0 flex-1 overflow-y-auto">
        <ObsControls compact={kind === "companion"} />
      </div>
    </Panel>
  );
}

function ObsCard(_: CardProps<ObsConfig>) {
  return <ObsControls />;
}

function ObsEditor({ name, config, onChange, openSettings }: EditorProps<ObsConfig>) {
  const set = (patch: Partial<ObsConfig>) => onChange({ config: { ...config, ...patch } });
  return (
    <section className="space-y-4">
      <TextField label="Widget name" value={name} onChange={(value) => onChange({ name: value })} wide />
      <p className="text-sm">
        Connection (port and password) and OBS shortcuts are in Settings.{" "}
        {openSettings && (
          <button className="snow-button" onClick={openSettings}>
            Open Settings
          </button>
        )}
      </p>
      <LookFields config={config} set={set} />
    </section>
  );
}

export const obsWidget: WidgetDefinition<ObsConfig> = {
  type: "obs",
  label: "OBS",
  description: "See if you're live or recording, go live, record, save OBS replays and switch scenes.",
  icon: "OBS",
  defaultSize: { w: 120, h: 62 },
  defaultName: "OBS",
  defaultConfig: () => defaultLook(),
  Component: ObsTile,
  Popup: ObsPopup,
  Editor: ObsEditor,
  Card: ObsCard,
};
