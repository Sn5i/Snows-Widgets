import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import type { ReplayStatus } from "../../lib/types";
import type { PopupProps } from "../types";
import Panel from "../common/Panel";
import StdMenu from "../common/StdMenu";
import AudioMixer from "./AudioMixer";
import { clipQuality, norm, recOpts, type RecorderConfig } from "./types";

// v0.9: same kit as the RAM card (bevel buttons, bordered boxes, Snow blue).
const button = "w-full justify-between text-left";
export default function RecorderPopup({ instance, kind, close }: PopupProps<RecorderConfig>) {
  const cfg = norm(instance.config);
  const [status, setStatus] = useState<ReplayStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  useEffect(() => {
    if (kind === "menu") return;
    let active = true,
      pending = false;
    const poll = async () => {
      if (!active || pending) return;
      pending = true;
      try {
        const s = await api.replayStatus();
        if (active) setStatus(s);
      } catch (e) {
        if (active) setMessage(String(e));
      } finally {
        pending = false;
      }
    };
    poll();
    const timer = window.setInterval(poll, 300);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [kind]);
  if (kind === "menu") return <StdMenu instance={instance} close={close} editLabel="Clipping settings…" />;
  const running = !!status?.running;
  const quality = status?.running
    ? clipQuality(status.resolution, status.fps)
    : clipQuality(cfg.resolution, cfg.fps);
  const act = async (fn: () => Promise<unknown>, success: string) => {
    if (busy) return;
    setBusy(true);
    setMessage("");
    try {
      await fn();
      setMessage(success);
      setStatus(await api.replayStatus());
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
    }
  };
  const folder = async () => {
    try {
      const dir = cfg.videoDir || (await api.defaultDir("video"));
      await api.openFolder(dir);
      close();
    } catch (e) {
      setMessage(String(e));
    }
  };
  if (kind === "companion")
    return (
      <Panel config={instance.config} className="!p-2">
        <div className="hub-scroll flex min-h-0 flex-1 flex-col gap-2 overflow-auto">
          <div className="flex items-center justify-between gap-2">
            <span className="snow-display text-sm">Clipping</span>
            <span className="text-xs tabular-nums opacity-80">
              {running
                ? `● ${Math.min(status?.elapsed ?? 0, status?.seconds ?? 0)} / ${status?.seconds ?? 0}s buffered`
                : "OFF"}{" "}
              · {quality}
            </span>
          </div>
          <div
            className="snow-progress"
            role="progressbar"
            aria-label="Replay buffer"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={Math.min(100, (100 * (status?.elapsed ?? 0)) / Math.max(1, status?.seconds ?? 1))}
          >
            <span
              style={{
                width: `${Math.min(100, (100 * (status?.elapsed ?? 0)) / Math.max(1, status?.seconds ?? 1))}%`,
              }}
            />
          </div>
          <div className="flex flex-wrap gap-1">
            <button
              className={`flex-1 text-xs ${running ? "snow-button" : "snow-action"}`}
              disabled={busy || status === null}
              onClick={() =>
                void act(
                  running ? () => api.replayStop() : () => api.replayStart(recOpts(cfg), cfg.replaySeconds),
                  running ? "Clipping stopped" : "Clipping started",
                )
              }
            >
              {running ? "Stop" : "Enable"}
            </button>
            <button
              className="snow-action flex-1 text-xs"
              disabled={busy || !running || status?.saving || (status?.elapsed ?? 0) < 3}
              onClick={() => void act(() => api.saveClip(), "Clip saved")}
            >
              {status?.saving ? "Saving…" : "Save clip"}
            </button>
            <button className="snow-button flex-1 text-xs" onClick={() => void folder()}>
              Clips folder
            </button>
          </div>
          <AudioMixer widgetId={instance.id} config={cfg} compact />
          {(message || status?.error) && (
            <span className="truncate text-xs opacity-80" title={message || status?.error || ""}>
              {message || status?.error}
            </span>
          )}
        </div>
      </Panel>
    );
  return (
    <Panel config={instance.config}>
      <div className="hub-scroll min-h-0 flex-1 space-y-3 overflow-y-auto pr-1">
        <div className="flex items-start justify-between gap-3">
          <div>
            <div className="snow-display text-base">Clipping</div>
            <div className="text-xs opacity-65">Save the last {cfg.replaySeconds} seconds</div>
          </div>
          <div className={`snow-status ${running ? "snow-status-on" : ""}`}>
            {running ? "● ACTIVE" : "OFF"}
          </div>
        </div>
        <button
          className={`${button} ${running ? "snow-button" : "snow-action"}`}
          disabled={busy}
          onClick={() =>
            act(
              running ? () => api.replayStop() : () => api.replayStart(recOpts(cfg), cfg.replaySeconds),
              running ? "Clipping stopped." : "Clipping started. Buffer is filling.",
            )
          }
        >
          {busy ? "Working…" : running ? "Stop clipping" : "Enable clipping"}
        </button>
        <button
          className={`${button} snow-action`}
          disabled={busy || !running || status?.saving || (status?.elapsed ?? 0) < 3}
          onClick={() => act(() => api.saveClip(), "Clip saved.")}
        >
          Save a clip <span className="float-right text-[11px] opacity-60">{cfg.clipHotkey}</span>
        </button>
        <div className="snow-box text-xs leading-relaxed">
          <div>Quality: {quality}</div>
          <div>
            Audio sources: {cfg.audioDevices.length} ·{" "}
            {cfg.separateTracks ? (cfg.mixedTrack ? "Mixed + separate" : "Separate tracks") : "Mixed track"}
          </div>
          <div className="mt-1 opacity-70">Settings changes apply when clipping is restarted.</div>
        </div>
        <div className="snow-box space-y-1.5 text-xs">
          <div className="opacity-70">Audio in clips · works right away</div>
          <AudioMixer widgetId={instance.id} config={cfg} />
        </div>
        {running && (
          <div className="snow-box space-y-2 text-xs">
            <div>
              Buffer: {Math.min(status?.elapsed ?? 0, status?.seconds ?? 0)} / {status?.seconds} s
            </div>
            {status?.encoder && (
              <div title={status.encoder}>Encoder: {status.encoderReason ?? status.encoder}</div>
            )}
            <div
              className="snow-progress"
              role="progressbar"
              aria-label="Replay buffer"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={Math.min(
                100,
                (100 * (status?.elapsed ?? 0)) / Math.max(1, status?.seconds ?? 1),
              )}
            >
              <span
                style={{
                  width: `${Math.min(100, (100 * (status?.elapsed ?? 0)) / Math.max(1, status?.seconds ?? 1))}%`,
                }}
              />
            </div>
            <div>
              Engine CPU: {status?.cpu?.toFixed(1) ?? "0"}% · RAM: {status?.ram?.toFixed(0) ?? "0"} MiB
            </div>
            <div>
              Frames: {status?.frames ?? 0} · Render lag: {status?.lagged ?? 0} · Encoder skips:{" "}
              {status?.skipped ?? 0}
            </div>
            {status?.meters?.map((m, i) => (
              <div key={i}>
                <div className="flex justify-between gap-2">
                  <span className="truncate" title={m.name}>
                    {m.name}
                  </span>
                  <span>{m.db.toFixed(0)} dB</span>
                </div>
                <div className="snow-meter" aria-hidden="true">
                  {Array.from({ length: 24 }, (_, j) => (
                    <span
                      key={j}
                      style={{
                        background:
                          j < Math.max(0, Math.min(24, ((m.db + 60) / 60) * 24))
                            ? j < 16
                              ? "#81C995"
                              : j < 21
                                ? "#E8B86D"
                                : "#E47D7D"
                            : "var(--snow-700)",
                      }}
                    />
                  ))}
                </div>
              </div>
            ))}
          </div>
        )}
        <button className={`${button} snow-button`} onClick={folder}>
          Open clips folder
        </button>
        {status?.error && !running && <p className="break-words text-xs text-amber-300">{status.error}</p>}
        {message && (
          <p className="break-words text-xs text-amber-200" role="status">
            {message}
          </p>
        )}
      </div>
    </Panel>
  );
}
