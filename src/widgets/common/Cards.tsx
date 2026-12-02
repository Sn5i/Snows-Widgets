// Easy access cards: each widget's live status and one or two quick actions, shown on the Home
// page and at the top of the widget's dashboard. They only run while that page is on screen.
import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import type { AppWindow } from "../../lib/types";
import { useMetrics } from "../../lib/useMetrics";
import AppIcon from "../folder/AppIcon";
import type { FolderConfig } from "../folder/types";
import type { TwitchConfig } from "../twitch/types";
import { useTwitch } from "../twitch/useTwitch";
import type { CardProps } from "../types";

const pct = (v: number | null | undefined) => (v == null ? "—" : `${Math.round(v)}%`);

function Meter({ label, value }: { label: string; value: number | null | undefined }) {
  const width = Math.min(100, Math.max(0, value ?? 0));
  return (
    <div className="snow-card-meter">
      <div className="flex justify-between text-xs">
        <span className="text-zinc-500">{label}</span>
        <span className="font-semibold">{pct(value)}</span>
      </div>
      <div className="snow-card-meter-track">
        <div style={{ width: `${width}%` }} />
      </div>
    </div>
  );
}

export function FolderCard({ instance, settings }: CardProps<FolderConfig>) {
  const apps = instance.config.apps ?? [];
  const shown = apps.slice(0, 6);
  const canOpenAll = apps.length > 0 && instance.config.showOpenAll !== false;
  return (
    <div className="space-y-3">
      <div className="flex min-h-7 flex-wrap items-center gap-1.5">
        {apps.length === 0 && <span className="text-xs text-zinc-500">No apps yet.</span>}
        {shown.map((a) => (
          <span key={a.id} title={a.name}>
            <AppIcon app={a} size={24} />
          </span>
        ))}
        {apps.length > shown.length && (
          <span className="text-xs text-zinc-500">+{apps.length - shown.length}</span>
        )}
      </div>
      <button
        className="snow-action w-full"
        disabled={!canOpenAll}
        onClick={() =>
          void api.launchMany(
            apps.map((a) => ({ target: a.target, admin: !!a.admin })),
            settings.openAllDelayMs,
          )
        }
      >
        Open All
      </button>
    </div>
  );
}

export function MetricsCard() {
  const m = useMetrics();
  return (
    <div className="space-y-2">
      <Meter label="CPU" value={m?.cpu} />
      <Meter label="GPU" value={m?.gpu} />
      <Meter label="RAM" value={m?.ramPct} />
    </div>
  );
}

export function RamCard() {
  const m = useMetrics();
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);
  return (
    <div className="space-y-3">
      <Meter label="RAM in use" value={m?.ramPct} />
      <button
        className="snow-action w-full"
        disabled={busy}
        onClick={async () => {
          setBusy(true);
          setStatus("");
          try {
            const r = await api.optimizeRam(false);
            const freed = r.freedBytes / 1024 ** 3;
            setStatus(
              freed >= 1
                ? `Freed ${freed.toFixed(2)} GB`
                : `Freed ${Math.round(r.freedBytes / 1024 ** 2)} MB`,
            );
          } catch (e) {
            setStatus(String(e));
          } finally {
            setBusy(false);
          }
        }}
      >
        {busy ? "Optimizing…" : "Optimize now"}
      </button>
      {status && (
        <p role="status" className="text-xs text-zinc-500">
          {status}
        </p>
      )}
    </div>
  );
}

export function RunningCard() {
  const [windows, setWindows] = useState<AppWindow[] | null>(null);
  useEffect(() => {
    let dead = false;
    const load = () =>
      api
        .runningWindows()
        .then((w) => {
          if (!dead) setWindows(w);
        })
        .catch(() => {});
    void load();
    // Only while the window is on screen; load at once when it comes back.
    const timer = window.setInterval(() => !document.hidden && void load(), 3000);
    const onShow = () => !document.hidden && void load();
    document.addEventListener("visibilitychange", onShow);
    return () => {
      dead = true;
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", onShow);
    };
  }, []);
  const names = [...new Set((windows ?? []).map((w) => w.name))];
  return (
    <div className="space-y-1">
      <p className="text-2xl font-semibold">{windows ? windows.length : "—"}</p>
      <p className="text-xs text-zinc-500">
        {windows
          ? `open windows${names.length ? ` · ${names.slice(0, 3).join(", ")}${names.length > 3 ? "…" : ""}` : ""}`
          : "Loading…"}
      </p>
    </div>
  );
}

export function TwitchCard({ instance }: CardProps<TwitchConfig>) {
  const channel = instance.config.channel ?? "";
  const s = useTwitch(channel, false, true, false);
  const status = !s.loaded ? "Checking…" : s.unavailable ? "Unavailable" : s.live ? "Live" : "Offline";
  return (
    <div className="space-y-3">
      <div className="flex items-center gap-2 text-sm">
        <span className={`snow-live-dot ${s.live ? "on" : ""}`} aria-hidden="true" />
        <b>{status}</b>
        {s.live && s.viewers != null && (
          <span className="text-zinc-500">· {s.viewers.toLocaleString()} viewers</span>
        )}
      </div>
      {s.live && s.category && <p className="truncate text-xs text-zinc-500">{s.category}</p>}
      <button
        className="snow-action w-full"
        disabled={!/^[a-z0-9_]{1,25}$/i.test(channel.trim())}
        onClick={() => void api.launch(`https://www.twitch.tv/${channel.trim()}`)}
      >
        Open channel
      </button>
    </div>
  );
}
