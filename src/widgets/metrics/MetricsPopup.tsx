import PixelIcon from "../common/PixelIcon";
import { useEffect, useRef, useState } from "react";
import { api } from "../../lib/api";
import { glassStyle, widgetAccent, widgetText } from "../../lib/glass";
import { useMetrics } from "../../lib/useMetrics";
import type { MetricsSnapshot, TopApp } from "../../lib/types";
import type { PopupProps } from "../types";
import { valueText } from "./Strip";
import type { MetricId, MetricsConfig } from "./types";
import { METRIC_INFO } from "./types";

const GB = 1024 * 1024 * 1024;

function TopList({ apps, unit }: { apps: TopApp[]; unit: "pct" | "mem" }) {
  if (apps.length === 0) {
    return <div className="py-6 text-center text-xs opacity-60">Nothing using it right now.</div>;
  }
  const max = unit === "pct" ? Math.max(100, apps[0].value) : apps[0].value;
  return (
    <ul className="space-y-1.5">
      {apps.map((a) => (
        <li key={a.name}>
          <div className="flex items-baseline justify-between gap-2 text-[12px]">
            <span className="min-w-0 flex-1 truncate">{a.name}</span>
            <span className="tabular-nums opacity-80">
              {unit === "pct" ? `${a.value.toFixed(1)}%` : `${(a.value / GB).toFixed(2)} GB`}
            </span>
          </div>
          <div className="mt-0.5 h-1 overflow-hidden rounded-full bg-snow-ink/10">
            <div
              className="h-full rounded-full bg-current opacity-70"
              style={{ width: `${Math.max(2, Math.min(100, (a.value / max) * 100))}%` }}
            />
          </div>
        </li>
      ))}
    </ul>
  );
}

export default function MetricsPopup({ instance, kind, close }: PopupProps<MetricsConfig>) {
  const { id, config } = instance;
  const m = useMetrics();
  const [history, setHistory] = useState<MetricsSnapshot[]>([]);
  useEffect(() => {
    if (kind === "menu") return;
    let alive = true,
      busy = false;
    const load = async () => {
      if (busy) return;
      busy = true;
      try {
        const rows = await api.metricsHistory();
        if (alive) setHistory(rows);
      } catch {
      } finally {
        busy = false;
      }
    };
    void load();
    const timer = window.setInterval(load, 2000);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [kind]);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [pick, setPick] = useState<MetricId>(config.items[0] ?? "cpu");
  const leaveTimer = useRef<number | undefined>(undefined);

  // ───────── right-click menu ─────────
  if (kind === "menu") {
    if (confirmDelete) {
      return (
        <div
          className="flex h-full w-full flex-col justify-between rounded-xl border border-snow-ink/10 p-3 shadow-2xl"
          style={{ background: "var(--snow-panel)" }}
        >
          <div className="text-sm font-semibold text-zinc-100">Delete “{instance.name}”?</div>
          <div className="flex gap-2">
            <button
              onClick={() => setConfirmDelete(false)}
              className="h-8 flex-1 rounded-lg bg-snow-ink/10 text-sm text-zinc-100 hover:bg-snow-ink/15"
            >
              Cancel
            </button>
            <button
              onClick={() => api.deleteWidget(id)}
              className="h-8 flex-1 rounded-lg bg-red-600 text-sm font-medium text-white hover:bg-red-500"
            >
              Delete
            </button>
          </div>
        </div>
      );
    }
    const Item = ({
      icon,
      label,
      danger,
      onClick,
    }: {
      icon: string;
      label: string;
      danger?: boolean;
      onClick: () => void;
    }) => (
      <button
        onClick={onClick}
        className={`flex h-8 w-full items-center gap-2.5 rounded-md px-3 text-left text-[13px] transition hover:bg-snow-ink/10 ${
          danger ? "text-red-400" : "text-zinc-100"
        }`}
      >
        <span className="w-4 text-center">
          <PixelIcon name={icon} size={16} />
        </span>
        {label}
      </button>
    );
    return (
      <div
        className="h-full w-full rounded-xl border border-snow-ink/10 p-1.5 shadow-2xl"
        style={{ background: "var(--snow-panel)" }}
      >
        <Item
          icon="metrics"
          label="Choose metrics…"
          onClick={() => {
            api.editWidget(id);
            close();
          }}
        />
        <Item
          icon="pin"
          label="Re-align on Taskbar"
          onClick={() => {
            api.dockNow();
            close();
          }}
        />
        <div className="my-1 h-px bg-snow-ink/10" />
        <Item icon="trash" label="Delete Metrics" danger onClick={() => setConfirmDelete(true)} />
      </div>
    );
  }

  // ───────── hover popup: which apps use the most? ─────────
  // Companion: every chosen metric as a chip; click one to see its graph and top apps.
  const companion = kind === "companion";
  const metric = (companion ? (config.items.includes(pick) ? pick : config.items[0] ?? "cpu") : kind) as MetricId;
  const isGpu = metric === "gpu" || metric === "gpuTemp" || metric === "gpu3d" || metric === "gpuCodec";
  const isRam = metric === "ram";
  const apps = !m ? [] : isRam ? m.topMem : isGpu ? m.topGpu : m.topCpu;
  const heading = isRam ? "Top apps by memory" : isGpu ? "Top apps by GPU (all engines)" : "Top apps by CPU";
  const info = METRIC_INFO[metric];
  const isTemp = metric === "cpuTemp" || metric === "gpuTemp";
  const raw = (s: MetricsSnapshot): number | null | undefined => (metric === "ram" ? s.ramPct : s[metric]);
  const values = history.map((s) => {
    const v = raw(s);
    return v == null ? null : isTemp && config.tempUnit === "F" ? (v * 9) / 5 + 32 : v;
  });
  const max = isTemp && config.tempUnit === "F" ? 240 : 100;
  const lhmMissing = isTemp && m != null && !m.lhm;

  const onEnter = () => window.clearTimeout(leaveTimer.current);
  const onLeave = () => {
    window.clearTimeout(leaveTimer.current);
    if (companion) return;
    leaveTimer.current = window.setTimeout(() => api.popupCloseIfAway(), 300);
  };

  return (
    <div
      className="flex h-full w-full flex-col rounded-2xl p-3"
      style={glassStyle({ ...config, glowEnabled: false }, 0.94, true)}
      onMouseEnter={onEnter}
      onMouseLeave={onLeave}
    >
      {companion && config.items.length > 1 && (
        <div className="mb-2 grid grid-cols-3 gap-1">
          {config.items.map((id) => (
            <button
              key={id}
              type="button"
              aria-pressed={id === metric}
              onClick={() => setPick(id)}
              className={`flex flex-col items-center rounded-md px-1 py-1 text-[10px] transition ${
                id === metric ? "bg-snow-ink/15" : "bg-snow-ink/5 hover:bg-snow-ink/10"
              }`}
            >
              <span className="opacity-70">{METRIC_INFO[id]?.label ?? id}</span>
              <span className="text-[13px] font-semibold tabular-nums" style={{ color: widgetAccent(config.accent) }}>
                {valueText(id, m, config)}
              </span>
            </button>
          ))}
        </div>
      )}
      <div className="mb-2 flex items-baseline justify-between">
        <span className="text-[13px] font-semibold">{info ? info.name : "Metrics"}</span>
        <span className="text-lg font-semibold tabular-nums" style={{ color: widgetAccent(config.accent) }}>
          {valueText(metric, m, config)}
        </span>
      </div>
      {isGpu && m && (
        <div className="mb-2 grid grid-cols-2 gap-1 text-xs">
          <span>3D: {valueText("gpu3d", m, config)}</span>
          <span>Codec: {valueText("gpuCodec", m, config)}</span>
        </div>
      )}
      <div className="mb-2 rounded-md border border-snow-ink/10 p-2">
        <div className="flex justify-between text-[10px] opacity-70">
          <span>Recent samples ({values.length}/60)</span>
          <span>
            {max}
            {isTemp ? "°" : "%"}
          </span>
        </div>
        <svg
          viewBox="0 0 120 32"
          preserveAspectRatio="none"
          className="h-10 w-full"
          aria-label="Recent metric history"
        >
          <path d="M0 8H120M0 16H120M0 24H120" stroke="currentColor" opacity=".12" strokeWidth=".5" />
          {values.map((v, i) =>
            v === null ? null : (
              <rect
                key={i}
                x={(60 - values.length + i) * 2}
                y={32 - Math.max(1, Math.min(32, (v / max) * 32))}
                width="1.5"
                height={Math.max(1, Math.min(32, (v / max) * 32))}
                fill={widgetAccent(config.accent)}
              />
            ),
          )}
        </svg>
        {!values.some((v) => v !== null) && (
          <span className="text-[10px] opacity-60">No samples available</span>
        )}
      </div>
      {isRam && m && (
        <div className="mb-2 text-xs opacity-80">
          {m.ramUsedGb.toFixed(1)} / {m.ramTotalGb.toFixed(1)} GB used
        </div>
      )}
      <div className="mb-1.5 text-[10px] font-medium uppercase tracking-wide opacity-60">{heading}</div>
      <div
        className="hub-scroll min-h-0 flex-1 overflow-y-auto"
        style={{ color: widgetAccent(config.accent) }}
      >
        <div style={{ color: widgetText(config.text) }}>
          <TopList apps={apps} unit={isRam ? "mem" : "pct"} />
        </div>
      </div>
      {lhmMissing && (
        <div className="mt-2 rounded-md bg-amber-500/15 px-2 py-1 text-[10.5px] leading-snug text-amber-300">
          No temperature source. Start LibreHardwareMonitor (as admin) and turn on its Remote Web Server.
        </div>
      )}
    </div>
  );
}
