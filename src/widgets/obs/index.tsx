import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import type { ObsStatus } from "../../lib/types";
import { Check, LookFields, Section, TextField } from "../common/Fields";
import { defaultLook, type LookConfig } from "../common/look";
import Panel from "../common/Panel";
import PixelIcon from "../common/PixelIcon";
import StdMenu from "../common/StdMenu";
import Tile from "../common/Tile";
import ObsMixer from "./ObsMixer";
import type { CardProps, EditorProps, PopupProps, WidgetDefinition, WidgetProps } from "../types";

/** Scenes / audio sources listed here stay out of the popup, Companion and Home card (empty = all show). */
interface ObsConfig extends LookConfig {
  hiddenScenes?: string[];
  hiddenSources?: string[];
}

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
  if (s.recording) return `${s.recordPaused ? "REC paused" : "REC"} ${clock(s.recordSecs)}`;
  return "Ready";
}

function ObsTile(props: WidgetProps<ObsConfig>) {
  const s = useObsStatus(1000);
  const hot = !!(s?.streaming || s?.recording);
  return (
    <Tile
      {...props}
      popup={POPUP_SIZE}
      width={hot ? (s?.recordPaused && !s.streaming ? 150 : 128) : 96}
      title={`OBS · ${stateText(s)}`}>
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
export function ObsControls({ config, compact = false }: { config?: ObsConfig; compact?: boolean }) {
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
      className={`flex-1 ${active ? "snow-button snow-button-danger" : "snow-action"}`}
      disabled={!!busy}
      onClick={() => void run(action)}
    >
      {busy === action ? "…" : active ? activeLabel : label}
    </button>
  );
  const hiddenScenes = config?.hiddenScenes ?? [];
  const hiddenSources = config?.hiddenSources ?? [];
  const scenes = s.scenes.filter((scene) => !hiddenScenes.includes(scene));
  const audio = (s.audio ?? []).filter((a) => !hiddenSources.includes(a.name));
  return (
    <div className="space-y-2 text-xs">
      <div className="flex gap-1.5">
        {btn("obs.stream", "Go live", s.streaming, `Stop · ${clock(s.streamSecs)}`)}
        {btn("obs.record", "Record", s.recording, `Stop · ${clock(s.recordSecs)}`)}
        <button
          className="snow-button flex-1"
          aria-pressed={s.recording && s.recordPaused}
          disabled={!!busy || !s.recording}
          title={s.recording ? undefined : "Start recording first"}
          onClick={() => void run("obs.pause")}
        >
          {busy === "obs.pause" ? "…" : s.recording && s.recordPaused ? "Resume" : "Pause"}
        </button>
      </div>
      <div className="flex gap-1.5">
        <button
          className="snow-action flex-1"
          disabled={!!busy || !s.replayActive}
          title={s.replayActive ? "Save OBS's replay buffer" : "Turn the replay buffer on first"}
          onClick={() => void run("obs.replay")}
        >
          {busy === "obs.replay" ? "…" : "Save OBS replay"}
        </button>
        <button
          className="snow-button shrink-0"
          aria-pressed={s.replayActive}
          disabled={!!busy}
          title="Turn OBS's replay buffer on or off"
          onClick={() => void run("obs.replaytoggle")}
        >
          {busy === "obs.replaytoggle" ? "…" : s.replayActive ? "Buffer on" : "Buffer off"}
        </button>
      </div>
      {scenes.length > 0 && (
        <div className="space-y-1">
          {!compact && <div className="opacity-70">Scenes</div>}
          <div className="flex flex-wrap gap-1">
            {scenes.map((scene) => (
              <button
                key={scene}
                className="snow-button snow-button-sm"
                aria-pressed={scene === s.scene}
                onClick={() => void run(`obs.scene:${scene}`)}
              >
                {scene}
              </button>
            ))}
          </div>
        </div>
      )}
      {audio.length > 0 && (
        <div className="space-y-1">
          {!compact && <div className="opacity-70">OBS audio</div>}
          <ObsMixer audio={audio} compact={compact} />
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
        <ObsControls config={instance.config} compact={kind === "companion"} />
      </div>
    </Panel>
  );
}

function ObsCard({ instance }: CardProps<ObsConfig>) {
  return <ObsControls config={instance.config} />;
}

/** Tick list: everything ticked shows; unticked names go into the hidden list. */
function ShowList({
  names,
  hidden,
  onChange,
}: {
  names: string[];
  hidden: string[];
  onChange: (hidden: string[]) => void;
}) {
  return (
    <div className="space-y-1">
      {names.map((n) => (
        <Check
          key={n}
          label={n}
          checked={!hidden.includes(n)}
          onChange={(on) => onChange(on ? hidden.filter((x) => x !== n) : [...hidden.filter((x) => x !== n), n])}
        />
      ))}
    </div>
  );
}

function ObsEditor({ name, config, onChange, openSettings }: EditorProps<ObsConfig>) {
  const s = useObsStatus(3000);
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
      {!s?.enabled || !s.connected ? (
        <p className="text-xs text-zinc-500">Connect OBS to choose which scenes and audio sources show.</p>
      ) : (
        <>
          <Section title="Scenes to show">
            {s.scenes.length > 0 ? (
              <ShowList
                names={s.scenes}
                hidden={config.hiddenScenes ?? []}
                onChange={(hiddenScenes) => set({ hiddenScenes })}
              />
            ) : (
              <p className="text-xs text-zinc-500">No scenes in OBS.</p>
            )}
          </Section>
          <Section title="Audio sources to show">
            {(s.audio ?? []).length > 0 ? (
              <ShowList
                names={s.audio.map((a) => a.name)}
                hidden={config.hiddenSources ?? []}
                onChange={(hiddenSources) => set({ hiddenSources })}
              />
            ) : (
              <p className="text-xs text-zinc-500">No OBS audio sources.</p>
            )}
          </Section>
        </>
      )}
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
