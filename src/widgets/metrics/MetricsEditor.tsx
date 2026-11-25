import { LookFields } from "../common/Fields";
import { widgetLook } from "../../lib/glass";
import { glassStyle } from "../../lib/glass";
import { useMetrics } from "../../lib/useMetrics";
import type { EditorProps } from "../types";
import Strip from "./Strip";
import { ALL_METRICS, METRIC_INFO, type MetricId, type MetricsConfig } from "./types";

function Check({
  label,
  checked,
  onChange,
}: {
  label: string;
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <label className="flex items-center justify-between gap-3 text-sm text-zinc-300">
      {label}
      <input
        type="checkbox"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
        className="h-4 w-4 accent-violet-500"
      />
    </label>
  );
}

export default function MetricsEditor({ name, config, onChange }: EditorProps<MetricsConfig>) {
  const m = useMetrics();
  const set = (patch: Partial<MetricsConfig>) => onChange({ config: { ...config, ...patch } });

  const toggle = (id: MetricId, on: boolean) =>
    set({ items: on ? [...config.items, id] : config.items.filter((x) => x !== id) });

  const move = (id: MetricId, d: -1 | 1) => {
    const items = [...config.items];
    const i = items.indexOf(id);
    const j = i + d;
    if (i < 0 || j < 0 || j >= items.length) return;
    [items[i], items[j]] = [items[j], items[i]];
    set({ items });
  };

  const rows = [...config.items, ...ALL_METRICS.filter((x) => !config.items.includes(x))];

  return (
    <div className="grid grid-cols-[1fr_260px] gap-6">
      <div className="space-y-5">
        <section className="space-y-3">
          <h3 className="text-xs font-semibold uppercase tracking-wide text-zinc-500">Identity</h3>
          <label className="flex items-center justify-between gap-3 text-sm text-zinc-300">
            Name
            <input
              value={name}
              onChange={(e) => onChange({ name: e.target.value })}
              className="w-56 rounded-md bg-zinc-800 px-3 py-1.5 text-sm outline-none ring-violet-500 focus:ring-1"
            />
          </label>
        </section>

        <section className="space-y-2">
          <h3 className="text-xs font-semibold uppercase tracking-wide text-zinc-500">
            What to show on the taskbar
          </h3>
          <ul className="space-y-1">
            {rows.map((id) => {
              const on = config.items.includes(id);
              const info = METRIC_INFO[id];
              return (
                <li key={id} className="flex items-center gap-3 rounded-lg bg-zinc-800/70 px-3 py-2">
                  <input
                    type="checkbox"
                    checked={on}
                    onChange={(e) => toggle(id, e.target.checked)}
                    className="h-4 w-4 accent-violet-500"
                  />
                  <span className={`flex-1 text-sm ${on ? "text-zinc-100" : "text-zinc-500"}`}>
                    {info.name}
                    {info.needsLhm && (
                      <span className="ml-2 text-[11px] text-zinc-500">needs LibreHardwareMonitor</span>
                    )}
                  </span>
                  {on && (
                    <>
                      <button onClick={() => move(id, -1)} className="px-1.5 text-zinc-400 hover:text-white">
                        ◀
                      </button>
                      <button onClick={() => move(id, 1)} className="px-1.5 text-zinc-400 hover:text-white">
                        ▶
                      </button>
                    </>
                  )}
                </li>
              );
            })}
          </ul>
          <p className="text-xs text-zinc-500">
            FPS is not included yet. Hover any metric on the taskbar to see which apps use the most.
          </p>
        </section>

        <section className="space-y-3">
          <h3 className="text-xs font-semibold uppercase tracking-wide text-zinc-500">Look</h3>
          <Check
            label="Show labels (CPU, GPU, RAM)"
            checked={config.showLabels}
            onChange={(v) => set({ showLabels: v })}
          />
          <Check
            label="Turn amber / red when high"
            checked={config.colorize}
            onChange={(v) => set({ colorize: v })}
          />
          <label className="flex items-center justify-between gap-3 text-sm text-zinc-300">
            Temperature unit
            <select
              value={config.tempUnit}
              onChange={(e) => set({ tempUnit: e.target.value as "C" | "F" })}
              className="rounded-md bg-zinc-800 px-3 py-1.5 text-sm outline-none"
            >
              <option value="C">Celsius (°C)</option>
              <option value="F">Fahrenheit (°F)</option>
            </select>
          </label>
          <LookFields config={config} set={set} />
          <Check label="Live graphs" checked={config.graphs !== false} onChange={(v) => set({ graphs: v })} />
        </section>

        <section className="space-y-3">
          <h3 className="text-xs font-semibold uppercase tracking-wide text-zinc-500">
            Temperatures (LibreHardwareMonitor)
          </h3>
          <div
            className={`rounded-lg px-3 py-2 text-sm ${
              m?.lhm ? "bg-emerald-500/15 text-emerald-300" : "bg-zinc-800 text-zinc-300"
            }`}
          >
            {m == null
              ? "Waiting for the first reading…"
              : m.lhm
                ? "✅ Connected: temperatures are available."
                : "Not detected. Usage and RAM still work without it."}
          </div>
          <ol className="list-decimal space-y-1 pl-5 text-xs text-zinc-400">
            <li>
              Install LibreHardwareMonitor from its official GitHub releases and run it as administrator if
              needed for sensors.
            </li>
            <li>In its menu choose Options → Remote Web Server → Run.</li>
            <li>
              Set the server port to match below. Keep access local to this PC; do not expose the server to
              the internet. Leave it running.
            </li>
          </ol>
          <label className="flex items-center justify-between gap-3 text-sm text-zinc-300">
            Web server port
            <input
              type="number"
              min={1}
              max={65535}
              value={config.lhmPort}
              onChange={(e) =>
                set({ lhmPort: Math.min(65535, Math.max(1, Math.round(Number(e.target.value) || 8085))) })
              }
              className="w-24 rounded-md bg-zinc-800 px-3 py-1.5 text-right text-sm outline-none"
            />
          </label>
        </section>
      </div>

      {/* live preview */}
      <div>
        <h3 className="mb-3 text-xs font-semibold uppercase tracking-wide text-zinc-500">Live preview</h3>
        <div
          className="flex h-56 items-end justify-start rounded-xl p-3"
          style={{ background: "linear-gradient(135deg,#0f172a,#312e81 50%,#831843)" }}
        >
          <div className="flex h-12 w-full items-center bg-black/50 px-2 backdrop-blur">
            <div
              className="h-10"
              style={{
                width: config.items.length * 58 + 8,
                borderRadius: 10,
                ...widgetLook(config),
                ...glassStyle(config, 0, true),
              }}
            >
              <Strip config={config} m={m} />
            </div>
          </div>
        </div>
        <p className="mt-2 text-xs text-zinc-500">Sits at the far left of the taskbar.</p>
      </div>
    </div>
  );
}
