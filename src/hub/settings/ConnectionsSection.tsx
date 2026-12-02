import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import type { SbStatus, Settings } from "../../lib/types";
import { useObsStatus } from "../../widgets/obs";
import { PageCard, Row, Toggle } from "../ui";

const input =
  "rounded-lg border border-snow-ink/10 bg-zinc-800 px-3 py-1.5 text-sm outline-none focus:border-indigo-400";

/** A text/number field that saves when you leave it (not on every key). */
function Field({
  value,
  onSave,
  type = "text",
  label,
  width = "w-40",
}: {
  value: string;
  onSave: (v: string) => void;
  type?: "text" | "password" | "number";
  label: string;
  width?: string;
}) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  return (
    <input
      aria-label={label}
      type={type}
      className={`${input} ${width}`}
      value={draft}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => draft !== value && onSave(draft)}
      onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
    />
  );
}

/** Settings › Connections: OBS and Streamer.bot. Everything is off until turned on. */
export default function ConnectionsSection({ settings }: { settings: Settings }) {
  const obs = settings.obs ?? { enabled: false, port: 4455, password: "" };
  const setObs = (patch: Partial<typeof obs>) =>
    void api.setSettings({ ...settings, obs: { ...obs, ...patch } });
  const status = useObsStatus(1500);
  const [obsNote, setObsNote] = useState("");

  return (
    <PageCard
      id="settings-connections"
      title="Connections"
      hint="Link Snow's Widgets to your streaming tools. Only on this PC, nothing goes online."
    >
      <Row
        title="OBS"
        hint={
          obs.enabled
            ? status?.connected
              ? `Connected${status.scene ? ` · scene ${status.scene}` : ""}`
              : (status?.error ?? "Connecting…")
            : "Show OBS status and control it from Snow's Widgets (OBS 28 or newer)."
        }
      >
        <Toggle label="OBS link" checked={obs.enabled} onChange={(v) => setObs({ enabled: v })} />
      </Row>
      {obs.enabled && (
        <div className="space-y-2 py-3 text-sm">
          <p className="text-xs text-zinc-400">
            In OBS: Tools › WebSocket Server Settings › Enable WebSocket server. Copy the port and password
            from there (Show Connect Info).
          </p>
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-xs text-zinc-400">Port</span>
            <Field
              label="OBS port"
              type="number"
              width="w-24"
              value={String(obs.port)}
              onSave={(v) => setObs({ port: Math.max(1, Math.min(65535, Number(v) || 4455)) })}
            />
            <span className="text-xs text-zinc-400">Password</span>
            <Field
              label="OBS WebSocket password"
              type="password"
              value={obs.password}
              onSave={(v) => setObs({ password: v })}
            />
            <button
              className="snow-button"
              onClick={() =>
                void api
                  .obsTest(obs.port, obs.password)
                  .then(setObsNote)
                  .catch((e) => setObsNote(String(e)))
              }
            >
              Test connection
            </button>
          </div>
          {obsNote && (
            <p className="text-xs text-zinc-400" role="status">
              {obsNote}
            </p>
          )}
          <p className="text-xs text-zinc-500">
            Add the OBS widget from Widgets, and give OBS actions keys in Shortcuts.
          </p>
        </div>
      )}
      <StreamerbotRows settings={settings} />
    </PageCard>
  );
}

/** Poll the Streamer.bot link status while Settings is open. */
function useSbStatus() {
  const [s, setS] = useState<SbStatus | null>(null);
  useEffect(() => {
    let alive = true;
    const tick = () =>
      void api
        .sbStatus()
        .then((v) => alive && setS(v))
        .catch(() => undefined);
    tick();
    // Only while Home is on screen; check at once when it comes back.
    const t = window.setInterval(() => !document.hidden && tick(), 2000);
    const onShow = () => !document.hidden && tick();
    document.addEventListener("visibilitychange", onShow);
    return () => {
      alive = false;
      window.clearInterval(t);
      document.removeEventListener("visibilitychange", onShow);
    };
  }, []);
  return s;
}

function StreamerbotRows({ settings }: { settings: Settings }) {
  const sb = settings.streamerbot ?? {
    listen: false,
    listenPort: 8787,
    key: "",
    connect: false,
    port: 8080,
    password: "",
  };
  const set = (patch: Partial<typeof sb>) =>
    void api.setSettings({ ...settings, streamerbot: { ...sb, ...patch } });
  const status = useSbStatus();
  const [note, setNote] = useState("");
  const [copied, setCopied] = useState(false);
  const example = `http://127.0.0.1:${sb.listenPort}/action?id=clip.save&key=${sb.key}`;

  return (
    <>
      <Row
        title="Streamer.bot can control Snow's Widgets"
        hint={
          sb.listen
            ? status?.listening
              ? `Listening on this PC, port ${sb.listenPort}`
              : (status?.listenError ?? "Starting…")
            : "Save clips, mute sources and more from Streamer.bot actions."
        }
      >
        <Toggle
          label="Streamer.bot can control Snow's Widgets"
          checked={sb.listen}
          onChange={(v) => set({ listen: v })}
        />
      </Row>
      {sb.listen && (
        <div className="space-y-2 py-3 text-sm">
          <p className="text-xs text-zinc-400">
            In Streamer.bot add a <b>Fetch URL</b> sub-action with this address. Change <code>clip.save</code>{" "}
            to any action id from the list below (or from Shortcuts › Try).
          </p>
          <div className="flex flex-wrap items-center gap-2">
            <code className="min-w-0 flex-1 truncate rounded bg-zinc-900 px-2 py-1.5 text-xs" title={example}>
              {sb.key ? example : "Creating a key…"}
            </code>
            <button
              className="snow-button"
              disabled={!sb.key}
              onClick={() =>
                void navigator.clipboard.writeText(example).then(() => {
                  setCopied(true);
                  window.setTimeout(() => setCopied(false), 1500);
                })
              }
            >
              {copied ? "Copied" : "Copy"}
            </button>
            <button
              className="snow-button"
              title="Make a new key (old Fetch URLs stop working)"
              onClick={() => void api.sbNewKey().then((key) => set({ key }))}
            >
              New key
            </button>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-xs text-zinc-400">Port</span>
            <Field
              label="Snow's Widgets listener port"
              type="number"
              width="w-24"
              value={String(sb.listenPort)}
              onSave={(v) => set({ listenPort: Math.max(1024, Math.min(65535, Number(v) || 8787)) })}
            />
          </div>
          <details className="text-xs text-zinc-400">
            <summary className="cursor-pointer">Action ids</summary>
            <ul className="mt-1 space-y-0.5">
              <li>
                <code>clip.save</code> · <code>clip.toggle</code> · <code>clip.mute:1</code> (1st audio
                source)
              </li>
              <li>
                <code>ram.optimize</code> · <code>app.home</code> · <code>chat.toggle</code>
              </li>
              <li>
                <code>obs.stream</code> · <code>obs.record</code> · <code>obs.replay</code> ·{" "}
                <code>obs.scene:Scene name</code>
              </li>
              <li>
                <code>folder.openall:Folder name</code> · <code>folder.open:Folder name</code>
              </li>
            </ul>
          </details>
        </div>
      )}
      <Row
        title="Snow's Widgets can run Streamer.bot actions"
        hint={
          sb.connect
            ? status?.connected
              ? `Connected · ${status.actions.length} actions (give them keys in Shortcuts)`
              : (status?.error ?? "Connecting…")
            : "Run your Streamer.bot actions from Snow's Widgets shortcuts."
        }
      >
        <Toggle
          label="Snow's Widgets can run Streamer.bot actions"
          checked={sb.connect}
          onChange={(v) => set({ connect: v })}
        />
      </Row>
      {sb.connect && (
        <div className="space-y-2 py-3 text-sm">
          <p className="text-xs text-zinc-400">
            In Streamer.bot: Servers/Clients › WebSocket Server › turn on <b>Auto Start</b> and start it.
          </p>
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-xs text-zinc-400">Port</span>
            <Field
              label="Streamer.bot port"
              type="number"
              width="w-24"
              value={String(sb.port)}
              onSave={(v) => set({ port: Math.max(1, Math.min(65535, Number(v) || 8080)) })}
            />
            <span className="text-xs text-zinc-400">Password</span>
            <Field
              label="Streamer.bot WebSocket password"
              type="password"
              value={sb.password}
              onSave={(v) => set({ password: v })}
            />
            <button
              className="snow-button"
              onClick={() =>
                void api
                  .sbTest(sb.port, sb.password)
                  .then(setNote)
                  .catch((e) => setNote(String(e)))
              }
            >
              Test connection
            </button>
          </div>
          {note && (
            <p className="text-xs text-zinc-400" role="status">
              {note}
            </p>
          )}
        </div>
      )}
    </>
  );
}
