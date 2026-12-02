import { widgetAccent } from "../../lib/glass";
import type { MetricsSnapshot } from "../../lib/types";
import { METRIC_INFO, type MetricId, type MetricsConfig } from "./types";

export const CELL_W = 58;

/** Width (logical px) the widget wants on the taskbar for `n` metrics. */
export const dockWidthFor = (n: number) => Math.max(1, n) * CELL_W + 8;

function temp(v: number | null | undefined, unit: "C" | "F"): string {
  if (v == null) return "—";
  return `${Math.round(unit === "F" ? (v * 9) / 5 + 32 : v)}°`;
}

function pct(v: number | null | undefined): string {
  return v == null ? "—" : `${Math.round(v)}%`;
}

export function valueText(id: MetricId, m: MetricsSnapshot | null, cfg: MetricsConfig): string {
  if (!m) return "…";
  switch (id) {
    case "cpu":
      return pct(m.cpu);
    case "gpu":
      return pct(m.gpu);
    case "gpu3d":
      return pct(m.gpu3d);
    case "gpuCodec":
      return pct(m.gpuCodec);
    case "ram":
      return pct(m.ramPct);
    case "cpuTemp":
      return temp(m.cpuTemp, cfg.tempUnit);
    case "gpuTemp":
      return temp(m.gpuTemp, cfg.tempUnit);
  }
}

/** Raw number used for the amber / red thresholds (temperatures are always in °C here). */
export function level(id: MetricId, m: MetricsSnapshot | null): number | null {
  if (!m) return null;
  switch (id) {
    case "cpu":
      return m.cpu;
    case "gpu":
      return m.gpu;
    case "gpu3d":
      return m.gpu3d ?? null;
    case "gpuCodec":
      return m.gpuCodec ?? null;
    case "ram":
      return m.ramPct;
    case "cpuTemp":
      return m.cpuTemp == null ? null : m.cpuTemp + 20; // 80 °C reads like 100 %
    case "gpuTemp":
      return m.gpuTemp == null ? null : m.gpuTemp + 20;
  }
}

/** Temperature colours (°C): green = normal, yellow = warm, red = hot. */
const TEMP_LIMITS: Record<"cpuTemp" | "gpuTemp", [number, number]> = {
  cpuTemp: [80, 90],
  gpuTemp: [75, 85],
};

/** Tooltip for the temperature cells. */
export const TEMP_HINT: Record<"cpuTemp" | "gpuTemp", string> = {
  cpuTemp: "CPU temperature. Under 80 °C is normal while gaming, 80–89 °C is warm, 90 °C or more is hot.",
  gpuTemp:
    "GPU temperature. Under 75 °C is normal while gaming, 75–84 °C is warm, 85 °C or more is hot. NVIDIA and AMD cards are both fine below 85 °C; AMD's hot spot can read higher.",
};

function colorFor(id: MetricId, m: MetricsSnapshot | null, cfg: MetricsConfig): string {
  if (!cfg.colorize) return widgetAccent(cfg.accent);
  if (id === "cpuTemp" || id === "gpuTemp") {
    const t = id === "cpuTemp" ? m?.cpuTemp : m?.gpuTemp;
    if (t == null) return widgetAccent(cfg.accent);
    const [warm, hot] = TEMP_LIMITS[id];
    if (t >= hot) return "var(--snow-status-bad, #f87171)";
    if (t >= warm) return "var(--snow-status-warn, #fbbf24)";
    return "var(--snow-status-good, #4ade80)";
  }
  const v = level(id, m);
  if (v == null) return widgetAccent(cfg.accent);
  if (v >= 90) return "var(--snow-status-bad, #f87171)";
  if (v >= 75) return "var(--snow-status-warn, #fbbf24)";
  return widgetAccent(cfg.accent);
}

/** The row of metric cells. Used by the taskbar widget and by the editor preview. */
function Spark({ data, color }: { data: number[]; color: string }) {
  if (data.length < 2) return null;
  const max = Math.max(100, ...data);
  const pts = data
    .map((v, i) => `${((i / (data.length - 1)) * 100).toFixed(1)},${(100 - (v / max) * 100).toFixed(1)}`)
    .join(" ");
  return (
    <svg
      viewBox="0 0 100 100"
      preserveAspectRatio="none"
      className="pointer-events-none absolute inset-x-1 bottom-0.5 h-[40%] w-[calc(100%-8px)] opacity-40"
    >
      <polyline points={pts} fill="none" stroke={color} strokeWidth="6" vectorEffect="non-scaling-stroke" />
    </svg>
  );
}

export default function Strip({
  config,
  m,
  history,
  onCellEnter,
  onCellLeave,
}: {
  config: MetricsConfig;
  m: MetricsSnapshot | null;
  /** recent samples per metric (0..100 scale) for the optional graphs */
  history?: Partial<Record<MetricId, number[]>>;

  onCellEnter?: (id: MetricId) => void;
  onCellLeave?: () => void;
}) {
  return (
    <div className="snow-metric-strip flex h-full items-center justify-center">
      {config.items.map((id) => (
        <div
          key={id}
          className="snow-metric-cell relative flex flex-col items-center justify-center leading-none"
          style={{ width: CELL_W }}
          title={id === "cpuTemp" || id === "gpuTemp" ? TEMP_HINT[id] : undefined}
          onMouseEnter={() => onCellEnter?.(id)}
          onMouseLeave={() => onCellLeave?.()}
        >
          {config.graphs !== false && history?.[id] && (
            <Spark data={history[id]!} color={colorFor(id, m, config)} />
          )}
          {config.showLabels && (
            <span className="mb-[3px] text-[9px] font-medium uppercase tracking-wide opacity-70">
              {METRIC_INFO[id].label}
            </span>
          )}
          <span className="text-[14px] font-semibold tabular-nums" style={{ color: colorFor(id, m, config) }}>
            {valueText(id, m, config)}
          </span>
        </div>
      ))}
    </div>
  );
}
