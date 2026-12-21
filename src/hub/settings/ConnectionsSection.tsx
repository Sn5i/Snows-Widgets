import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import type { RemoteStatus, Settings } from "../../lib/types";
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

/** Settings › Connections: OBS and Remote control. Everything is off until turned on. */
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
      <RemoteRows settings={settings} />
    </PageCard>
  );
}

/** Poll the Remote control listener status while Settings is open. */
function useRemoteStatus() {
  const [s, setS] = useState<RemoteStatus | null>(null);
  useEffect(() => {
    let alive = true;
    const tick = () =>
      void api
        .remoteStatus()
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

/** Remote control: Stream Deck "Website" buttons and scripts on this PC call a local address. */
function RemoteRows({ settings }: { settings: Settings }) {
  const remote = settings.remote ?? { enabled: false, port: 8787, key: "" };
  const set = (patch: Partial<typeof remote>) =>
    void api.setSettings({ ...settings, remote: { ...remote, ...patch } });
  const status = useRemoteStatus();
  const [copied, setCopied] = useState(false);
  const example = `http://127.0.0.1:${remote.port}/action?id=clip.save&key=${remote.key}`;

  return (
    <>
      <Row
        title="Remote control"
        hint={
          remote.enabled
            ? status?.listening
              ? `Listening on this PC, port ${status.port ?? remote.port}`
              : (status?.error ?? "Starting…")
            : "Let Stream Deck buttons and scripts on this PC trigger Snow's Widgets actions."
        }
      >
        <Toggle label="Remote control" checked={remote.enabled} onChange={(v) => set({ enabled: v })} />
      </Row>
      {remote.enabled && (
        <div className="space-y-2 py-3 text-sm">
          <p className="text-xs text-zinc-400">
            Put this address in a Stream Deck Website button or a script. Change clip.save to any action id below.
          </p>
          <div className="flex flex-wrap items-center gap-2">
            <code className="min-w-0 flex-1 truncate rounded bg-zinc-900 px-2 py-1.5 text-xs" title={example}>
              {remote.key ? example : "Creating a key…"}
            </code>
            <button
              className="snow-button"
              disabled={!remote.key}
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
              title="Make a new key (old addresses stop working)"
              onClick={() => void api.remoteNewKey().then((key) => set({ key }))}
            >
              New key
            </button>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-xs text-zinc-400">Port</span>
            <Field
              label="Remote control port"
              type="number"
              width="w-24"
              value={String(remote.port)}
              onSave={(v) => set({ port: Math.max(1024, Math.min(65535, Number(v) || 8787)) })}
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
    </>
  );
}
