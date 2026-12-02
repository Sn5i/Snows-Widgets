import HotkeyField from "../common/HotkeyField";
import { useEffect, useState } from "react";
import type { ReplayStatus } from "../../lib/types";
import { api } from "../../lib/api";
import type { EditorProps } from "../types";
import { LookFields, TextField } from "../common/Fields";
import MonitorChips, { useMonitors } from "./MonitorChips";
import VideoOutput from "./VideoOutput";
import { CLIP_DURATIONS, audioLabel, isOutput, norm, type RecorderConfig } from "./types";

type Tab = "capture" | "audio" | "clips" | "look";
const inputClass =
  "rounded-lg border border-snow-ink/10 bg-zinc-800 px-3 py-2 text-sm outline-none focus:border-indigo-400";
const card = "rounded-xl border border-zinc-700/80 bg-zinc-800/40 p-4";
const tabs: { id: Tab; title: string }[] = [
  { id: "capture", title: "Video" },
  { id: "audio", title: "Audio" },
  { id: "clips", title: "Clips" },
  { id: "look", title: "Appearance" },
];
export default function RecorderEditor({ name, config, onChange }: EditorProps<RecorderConfig>) {
  const cfg = norm(config);
  const set = (patch: Partial<RecorderConfig>) =>
    onChange({ config: { ...cfg, ...patch, replayEnabled: false } });
  const [tab, setTab] = useState<Tab>("capture");
  const [scanMessage, setScanMessage] = useState("");
  const [audioStatus, setAudioStatus] = useState<ReplayStatus | null>(null);
  useEffect(() => {
    if (tab !== "audio") return;
    let alive = true,
      pending = false;
    const tick = async () => {
      if (!alive || pending) return;
      pending = true;
      try {
        const v = await api.replayStatus();
        if (alive) setAudioStatus(v);
      } catch {
        /* preserve last status */
      } finally {
        pending = false;
      }
    };
    void tick();
    const t = window.setInterval(tick, 1000);
    return () => {
      alive = false;
      window.clearInterval(t);
    };
  }, [tab]);
  const trackNames =
    cfg.audioDevices.length === 0
      ? []
      : !cfg.separateTracks
        ? ["Mixed audio"]
        : [...(cfg.mixedTrack ? ["Mixed audio"] : []), ...cfg.audioDevices.map(audioLabel)];
  const help = (text: string) => (
    <span
      className="snow-audio-help"
      tabIndex={0}
      onClick={(e) => {
        e.preventDefault();
        e.stopPropagation();
      }}
      aria-label={text}
    >
      ?<span role="tooltip">{text}</span>
    </span>
  );
  const monitors = useMonitors();
  const devices = Array.from(new Set([...cfg.knownAudio, ...cfg.audioDevices]));
  const outputs = devices.filter(isOutput);
  const inputs = devices.filter((n) => !isOutput(n));
  const selected = (device: string) => cfg.audioDevices.includes(device);
  const toggle = (device: string) => {
    if (!selected(device) && cfg.audioDevices.length >= (cfg.separateTracks && cfg.mixedTrack ? 5 : 6)) {
      setScanMessage("Audio track limit reached. Remove a device or disable the mixed track.");
      return;
    }
    set({
      audioDevices: selected(device)
        ? cfg.audioDevices.filter((x) => x !== device)
        : [...cfg.audioDevices, device],
    });
  };
  const isMuted = (device: string) => (cfg.mutedDevices ?? []).includes(device);
  const toggleMute = (device: string, index: number) => {
    const on = !isMuted(device);
    const list = cfg.mutedDevices ?? [];
    set({ mutedDevices: on ? [...list, device] : list.filter((d) => d !== device) });
    if (audioStatus?.running) void api.replaySetMuted(index, on).catch(() => undefined);
  };
  // Wave Link mutes and volumes happen inside its mixes, after the channels Snow records.
  // Recording the Stream Mix (or Personal Mix) instead follows them automatically.
  const waveMix =
    devices.find((d) => /stream mix|wave link stream/i.test(audioLabel(d))) ??
    devices.find((d) => /personal mix|monitor mix/i.test(audioLabel(d)));
  const usesWaveChannels = cfg.audioDevices.some((d) =>
    /elgato virtual audio|wave link/i.test(audioLabel(d)),
  );
  const scan = async () => {
    setScanMessage("Scanning audio devices…");
    try {
      const result = await api.listAudio();
      set({ knownAudio: result, audioDevices: cfg.audioDevices.filter((d) => result.includes(d)) });
      setScanMessage(`${result.length} devices found.`);
    } catch (e) {
      setScanMessage(String(e));
    }
  };
  const deviceSection = (title: string, names: string[], tip: string) => (
    <div className={card}>
      <h3 className="text-sm font-semibold">{title}</h3>
      <p className="mt-1 text-xs text-zinc-400">{tip}</p>
      <div className="mt-3 space-y-1.5">
        {names.length === 0 && (
          <div className="text-xs text-zinc-500">No devices yet. Use Scan audio devices.</div>
        )}
        {names.map((n) => (
          <label
            key={n}
            className="flex cursor-pointer items-center gap-3 rounded-lg bg-zinc-900/60 p-2.5 hover:bg-zinc-700/60"
          >
            <input
              type="checkbox"
              checked={selected(n)}
              onChange={() => toggle(n)}
              className="h-4 w-4 accent-indigo-400"
            />
            <span className="min-w-0 flex-1 truncate text-sm" title={n}>
              {audioLabel(n)}
            </span>
            <span className="text-[10px] text-zinc-500">{isOutput(n) ? "OUTPUT" : "INPUT"}</span>
          </label>
        ))}
      </div>
    </div>
  );
  return (
    <div className="space-y-5 text-zinc-100">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-xl font-semibold">Clipping Studio</h2>
          <p className="mt-1 text-xs text-zinc-400">
            One purpose: save the moments before you press your clip shortcut.
          </p>
        </div>
      </div>
      <div className="flex flex-wrap gap-2 border-b border-snow-ink/10 pb-3">
        {tabs.map((t) => (
          <button
            key={t.id}
            onClick={() => setTab(t.id)}
            className={`rounded-lg px-3 py-2 text-sm transition ${tab === t.id ? "bg-indigo-500 text-white" : "bg-zinc-800 text-zinc-300 hover:bg-zinc-700"}`}
          >
            {t.title}
          </button>
        ))}
      </div>
      {tab === "capture" && (
        <div className="space-y-4">
          <div className={card}>
            <h3 className="mb-3 text-sm font-semibold">Capture monitor</h3>
            <MonitorChips
              monitors={monitors}
              selected={cfg.recMonitors}
              onChange={(v) => set({ recMonitors: v })}
              emptyMeansAll={false}
              single
            />
            <p className="mt-2 text-xs text-zinc-400">
              The star marks your Windows primary monitor. Numbering follows what the current capture backend
              reports.
            </p>
          </div>
          <VideoOutput cfg={cfg} set={set} monitors={monitors} />
        </div>
      )}
      {tab === "audio" && (
        <div className="space-y-4">
          <div className={`${card} flex flex-wrap items-center gap-3`}>
            <button
              className="rounded-lg bg-indigo-500 px-4 py-2 text-sm font-medium hover:bg-indigo-400"
              onClick={scan}
            >
              Scan audio devices
            </button>
            <span className="text-xs text-zinc-400">
              {scanMessage || "Select output and input sources independently."}
            </span>
          </div>
          {waveMix && !selected(waveMix) && usesWaveChannels && (
            <div className={`${card} flex flex-wrap items-center gap-3 border-indigo-400/40`}>
              <div className="min-w-0 flex-1">
                <h3 className="text-sm font-semibold">Using Wave Link?</h3>
                <p className="mt-1 text-xs text-zinc-400">
                  Add <b>{audioLabel(waveMix)}</b> so your Wave Link mutes and volumes are respected in clips.
                  You can then unselect the single Wave Link channels.
                </p>
              </div>
              <button
                className="rounded-lg bg-indigo-500 px-4 py-2 text-sm font-medium hover:bg-indigo-400"
                onClick={() => toggle(waveMix)}
              >
                Add
              </button>
            </div>
          )}
          {deviceSection(
            "Output sources",
            outputs,
            "Capture what is played through a device. Select your headset or virtual playback endpoint.",
          )}
          {deviceSection(
            "Input sources",
            inputs,
            "Capture a microphone or virtual input only if you want it in clips. No brand-specific routing required.",
          )}
          <div className={card}>
            <h3 className="mb-2 text-sm font-semibold">Selected sources &amp; live levels</h3>
            <p className="text-xs opacity-75">
              Volume in clips: 100% keeps it as it is, 0% is silent. Windows and Wave Link volumes don&apos;t
              change. Stop clipping to change it.
            </p>
            {cfg.audioDevices.map((n) => (
              <div key={n} className="border border-snow-ink/15 rounded-md px-2 py-2">
                <div className="flex justify-between gap-2 text-xs">
                  <span className="truncate">{audioLabel(n)}</span>
                  <span>{cfg.audioGains?.[n] ?? 100}%</span>
                </div>
                <div className="flex gap-2 items-center">
                  <input
                    aria-label={audioLabel(n) + " clip gain"}
                    className="flex-1"
                    type="range"
                    min={0}
                    max={150}
                    value={cfg.audioGains?.[n] ?? 100}
                    disabled={audioStatus?.running !== false}
                    onChange={(e) => set({ audioGains: { ...cfg.audioGains, [n]: Number(e.target.value) } })}
                  />
                  <button
                    className="snow-action"
                    disabled={audioStatus?.running !== false}
                    onClick={() => set({ audioGains: { ...cfg.audioGains, [n]: 100 } })}
                  >
                    Reset
                  </button>
                </div>
              </div>
            ))}
            {cfg.audioDevices.length === 0 && (
              <p className="text-xs opacity-60">No audio sources selected.</p>
            )}
            {cfg.audioDevices.length > 0 && (
              <p className="mt-2 text-xs text-zinc-400">
                Mute keeps a source out of your clips right away, even while clipping. The shortcut mutes or
                unmutes it from anywhere (e.g. your music while streaming).
              </p>
            )}
            {cfg.audioDevices.map((n, i) => (
              <div key={n} className="flex flex-wrap items-center gap-2 py-1">
                <span
                  className={`min-w-0 flex-1 truncate text-sm ${isMuted(n) ? "line-through opacity-50" : ""}`}
                >
                  {audioLabel(n)}
                </span>
                <button
                  className={`rounded-md px-2.5 py-1 text-xs font-medium ${isMuted(n) ? "bg-rose-500/20 text-rose-300 ring-1 ring-rose-400/40" : "bg-zinc-700 text-zinc-200 hover:bg-zinc-600"}`}
                  aria-pressed={isMuted(n)}
                  title={isMuted(n) ? "Muted in clips. Click to unmute." : "Leave this source out of clips"}
                  onClick={() => toggleMute(n, i)}
                >
                  {isMuted(n) ? "Muted" : "Mute"}
                </button>
                <HotkeyField
                  label={`${audioLabel(n)} mute shortcut`}
                  value={cfg.muteHotkeys?.[n] ?? ""}
                  placeholder="Mute shortcut"
                  onChange={(v) => set({ muteHotkeys: { ...cfg.muteHotkeys, [n]: v } })}
                />
                <button
                  disabled={i === 0 || audioStatus?.running !== false}
                  title="Move track earlier"
                  onClick={() => {
                    const a = [...cfg.audioDevices];
                    [a[i - 1], a[i]] = [a[i], a[i - 1]];
                    set({ audioDevices: a });
                  }}
                >
                  ↑
                </button>
                <button
                  disabled={i === cfg.audioDevices.length - 1 || audioStatus?.running !== false}
                  title="Move track later"
                  onClick={() => {
                    const a = [...cfg.audioDevices];
                    [a[i + 1], a[i]] = [a[i], a[i + 1]];
                    set({ audioDevices: a });
                  }}
                >
                  ↓
                </button>
              </div>
            ))}
            {audioStatus?.meters?.map((m, i) => (
              <div key={i} className="mt-2">
                <div className="flex justify-between text-xs">
                  <span>{m.name}</span>
                  <span>{m.db.toFixed(0)} dB</span>
                </div>
                <div className="snow-meter">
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
            {!audioStatus?.meters?.length && (
              <p className="text-xs opacity-60">Live meters appear when clipping is enabled.</p>
            )}
          </div>
          <div className={card}>
            <h3 className="mb-2 text-sm font-semibold">Audio track layout</h3>
            <label className="flex items-center gap-3 py-2 text-sm">
              <input
                type="checkbox"
                className="h-4 w-4 accent-indigo-400"
                checked={cfg.separateTracks}
                onChange={(e) => set({ separateTracks: e.target.checked })}
              />
              Save each selected source as a separate editable track
              {help(
                "Creates one audio track per source for independent editing in compatible video editors.",
              )}
            </label>
            <label
              className={`flex items-center gap-3 py-2 text-sm ${!cfg.separateTracks ? "opacity-50" : ""}`}
            >
              <input
                type="checkbox"
                className="h-4 w-4 accent-indigo-400"
                disabled={!cfg.separateTracks}
                checked={cfg.separateTracks ? cfg.mixedTrack : true}
                onChange={(e) => set({ mixedTrack: e.target.checked })}
              />
              Also create a mixed track for normal playback
              {help(
                "Adds a combined first track for ordinary video players. When separate tracks are off, audio is mixed automatically.",
              )}
            </label>
            <div className="mt-3 border-t border-snow-ink/10 pt-3">
              <h4 className="text-sm font-semibold">Output track preview</h4>
              {trackNames.map((name, i) => (
                <div key={i} className="py-1 text-xs">
                  Track {i + 1} — {name}
                </div>
              ))}
              {!trackNames.length && <p className="text-xs opacity-60">No audio sources selected.</p>}
            </div>
            <p className="mt-2 text-xs text-zinc-400">
              Without separate tracks, all selected sources are mixed automatically. Some video players only
              play one audio track; use a multitrack-aware editor to inspect all tracks.
            </p>
          </div>
        </div>
      )}
      {tab === "clips" && (
        <div className="space-y-4">
          <div className={card}>
            <h3 className="mb-2 text-sm font-semibold">Instant replay</h3>
            <p className="mb-4 text-xs text-zinc-400">
              Clipping is OFF whenever the app starts. Enable it from the taskbar widget when you want it.
            </p>
            <label className="flex items-center justify-between gap-4 text-sm">
              Clip duration
              <select
                className={inputClass}
                value={cfg.replaySeconds}
                onChange={(e) => set({ replaySeconds: +e.target.value })}
              >
                {CLIP_DURATIONS.map((s) => (
                  <option key={s} value={s}>
                    {s < 60 ? `${s} seconds` : `${s / 60} minutes`}
                  </option>
                ))}
              </select>
            </label>
            <p className="mt-2 text-xs text-amber-200/80">
              Longer durations use more RAM while clipping is active (about 1.35 GB at 1080p or 2.03 GB at
              1440p for nine minutes of video, plus audio and engine overhead).
            </p>
          </div>
          <div className={card}>
            <div className="space-y-3">
              <label className="flex items-center justify-between gap-3 text-sm">
                <span>
                  Save clip shortcut
                  <span className="block text-xs opacity-60">Saves the last moments · Backspace clears</span>
                </span>
                <HotkeyField
                  label="Save clip shortcut"
                  value={cfg.clipHotkey}
                  placeholder="Click, then press e.g. Ctrl+F7"
                  onChange={(v) => set({ clipHotkey: v })}
                />
              </label>
              <label className="flex items-center justify-between gap-3 text-sm">
                <span>
                  Enable / disable clipping shortcut
                  <span className="block text-xs opacity-60">
                    Turns clipping on or off from anywhere · Backspace clears
                  </span>
                </span>
                <HotkeyField
                  label="Enable or disable clipping shortcut"
                  value={cfg.toggleHotkey ?? ""}
                  placeholder="Click, then press e.g. Ctrl+F8"
                  onChange={(v) => set({ toggleHotkey: v })}
                />
              </label>
            </div>
          </div>
          <div className={card}>
            <TextField
              label="Clips folder"
              value={cfg.videoDir}
              onChange={(v) => set({ videoDir: v })}
              placeholder="empty = Videos\Snow's Widgets"
              wide
            />
            <label className="mt-3 flex items-center gap-3 text-sm">
              <input
                type="checkbox"
                className="h-4 w-4 accent-indigo-400"
                checked={cfg.nameAfterGame !== false}
                onChange={(e) => set({ nameAfterGame: e.target.checked })}
              />
              <span>
                Name clips after the game
                <span className="block text-xs opacity-60">
                  e.g. &quot;VALORANT 2026-11-28 21-49-07.mp4&quot;. On the desktop clips keep the
                  &quot;Snow-…&quot; name.
                </span>
              </span>
            </label>
          </div>
        </div>
      )}
      {tab === "look" && (
        <>
          <TextField label="Widget name" value={name} onChange={(v) => onChange({ name: v })} wide />
          <LookFields config={cfg} set={set} />
          <label className="flex items-center gap-3 text-sm">
            <input
              type="checkbox"
              checked={cfg.showMeters}
              onChange={(e) => set({ showMeters: e.target.checked })}
            />{" "}
            Show compact audio meters on clipping tile
          </label>
        </>
      )}
    </div>
  );
}
