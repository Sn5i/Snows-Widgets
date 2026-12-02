import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../../lib/api";
import type { OptimizeResult } from "../../lib/types";
import { useMetrics } from "../../lib/useMetrics";
import { Check, LookFields, TextField } from "../common/Fields";
import { defaultLook, type LookConfig } from "../common/look";
import Panel from "../common/Panel";
import PixelIcon from "../common/PixelIcon";
import StdMenu from "../common/StdMenu";
import Tile from "../common/Tile";
import type { EditorProps, PopupProps, WidgetDefinition, WidgetProps } from "../types";
import { RamCard } from "../common/Cards";

interface RamConfig extends LookConfig {
  /** RAM use (%) at which memory pressure shows as "Elevated". */
  warnAt: number;
  /** Optimize automatically when RAM use passes `autoOptimizeAt`. */
  autoOptimize?: boolean;
  autoOptimizeAt?: number;
  /** Also clear the standby cache (only works when the app runs as administrator). */
  deepClean?: boolean;
}

const POPUP_SIZE = { w: 360, h: 430 };
const defaultConfig = (): RamConfig => ({
  ...defaultLook(),
  warnAt: 85,
  autoOptimize: false,
  autoOptimizeAt: 85,
  deepClean: false,
});
const gib = (bytes: number) => `${Math.max(0, bytes).toFixed(1)} GiB`;
const freedText = (bytes: number) =>
  bytes >= 1024 ** 3 ? `${(bytes / 1024 ** 3).toFixed(2)} GB` : `${Math.round(bytes / 1024 ** 2)} MB`;
const clampPercent = (value: number) => Math.min(100, Math.max(0, value));
const warning = (config: RamConfig) => config.warnAt ?? 85;

function RamTile(props: WidgetProps<RamConfig>) {
  const metrics = useMetrics();
  const used = clampPercent(metrics?.ramPct ?? 0);
  return (
    <Tile {...props} popup={POPUP_SIZE} width={116} title={props.instance.name}>
      <span className="snow-ram-readout">
        <span className="snow-ram-icon">
          <PixelIcon name="metrics" size={16} />
        </span>
        <span>RAM</span>
        <strong>{metrics ? `${Math.round(used)}%` : "–"}</strong>
        <span className="snow-ram-mini" aria-hidden="true">
          <span style={{ width: `${used}%` }} />
        </span>
      </span>
    </Tile>
  );
}

/** Optimize buttons + the result of the last run (manual or automatic). */
function OptimizeControls({ config }: { config: RamConfig }) {
  const [busy, setBusy] = useState(false);
  const [elevated, setElevated] = useState(false);
  const [result, setResult] = useState<OptimizeResult | null>(null);
  const [error, setError] = useState("");

  useEffect(() => {
    void api
      .isElevated()
      .then(setElevated)
      .catch(() => setElevated(false));
    const unlisten = listen<OptimizeResult>("ram-optimized", (event) => setResult(event.payload));
    return () => void unlisten.then((stop) => stop());
  }, []);

  const run = async (deep: boolean) => {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      setResult(await api.optimizeRam(deep));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-2">
      <div className="flex gap-2">
        <button className="snow-action flex-1" disabled={busy} onClick={() => void run(!!config.deepClean)}>
          {busy ? "Optimizing…" : "Optimize now"}
        </button>
        <button
          className="snow-action"
          disabled={busy || !elevated}
          title={
            elevated
              ? "Also clear the standby cache"
              : "Run Snow's Widgets as administrator to use Deep clean"
          }
          onClick={() => void run(true)}
        >
          Deep clean
        </button>
      </div>
      {result && (
        <p role="status">
          Freed <strong>{freedText(result.freedBytes)}</strong> · {Math.round(result.usedBefore)}% →{" "}
          {Math.round(result.usedAfter)}% in use
          {result.deepCleaned ? " · standby cache cleared" : ""}
        </p>
      )}
      {!elevated && (
        <p className="opacity-60">Deep clean needs Snow&apos;s Widgets to run as administrator.</p>
      )}
      {error && (
        <p role="alert" className="text-red-400">
          {error}
        </p>
      )}
    </div>
  );
}

function RamReadings({ instance, kind, close }: PopupProps<RamConfig>) {
  const metrics = useMetrics();
  const used = clampPercent(metrics?.ramPct ?? 0);
  const level = used >= 90 ? "High" : used >= warning(instance.config) ? "Elevated" : "Normal";
  const apps = metrics?.topMem.slice(0, 5) ?? [];
  return (
    <Panel config={instance.config}>
      <div className="mb-2 flex shrink-0 items-center justify-between gap-2">
        <strong className="snow-display min-w-0 truncate" title={instance.name}>
          {instance.name}
        </strong>
        {kind !== "companion" && (
          <button className="snow-action" aria-label="Close RAM panel" onClick={close}>
            ×
          </button>
        )}
      </div>
      <div className="hub-scroll min-h-0 flex-1 space-y-2 overflow-y-auto text-xs">
        {metrics ? (
          <>
            <p>
              Memory pressure <strong>{level}</strong> · {Math.round(used)}% in use
            </p>
            <div
              className="snow-progress"
              role="progressbar"
              aria-label="RAM in use"
              aria-valuenow={used}
              aria-valuemin={0}
              aria-valuemax={100}
            >
              <span style={{ width: `${used}%` }} />
            </div>
            <dl className="snow-ram-numbers">
              {[
                ["Used", metrics.ramUsedGb],
                ["Available", metrics.ramTotalGb - metrics.ramUsedGb],
                ["Total", metrics.ramTotalGb],
              ].map(([label, value]) => (
                <div key={label}>
                  <dt>{label}</dt>
                  <dd className="font-semibold">{gib(Number(value))}</dd>
                </div>
              ))}
            </dl>
            <OptimizeControls config={instance.config} />
            <h3 className="font-semibold">Top memory users</h3>
            {apps.length ? (
              apps.map((app) => (
                <div className="flex justify-between gap-2" key={app.name}>
                  <span className="truncate" title={app.name}>
                    {app.name}
                  </span>
                  <span className="shrink-0">{gib(app.value / 1024 ** 3)}</span>
                </div>
              ))
            ) : (
              <p className="opacity-70">No process data available.</p>
            )}
          </>
        ) : (
          <p role="status">Waiting for Windows memory readings.</p>
        )}
      </div>
      {kind !== "companion" && (
        <button
          className="snow-action mt-2 shrink-0"
          onClick={() => {
            void api.editWidget(instance.id);
            close();
          }}
        >
          RAM Optimizer settings
        </button>
      )}
    </Panel>
  );
}

function RamPopup(props: PopupProps<RamConfig>) {
  return props.kind === "menu" ? (
    <StdMenu instance={props.instance} close={props.close} editLabel="RAM Optimizer settings" />
  ) : (
    <RamReadings {...props} />
  );
}

function RamEditor({ name, config, onChange }: EditorProps<RamConfig>) {
  const set = (patch: Partial<RamConfig>) => onChange({ config: { ...config, ...patch } });
  const autoAt = config.autoOptimizeAt ?? 85;
  return (
    <section className="space-y-4">
      <TextField label="Widget name" value={name} onChange={(value) => onChange({ name: value })} wide />
      <label className="block text-sm">
        Elevated memory threshold ({warning(config)}%)
        <input
          className="mt-2 block w-full"
          type="range"
          min={60}
          max={90}
          step={5}
          value={warning(config)}
          onChange={(event) => set({ warnAt: Number(event.target.value) })}
        />
      </label>
      <Check
        label="Optimize automatically"
        hint="When RAM use passes the threshold below. Runs at most every 10 minutes."
        checked={!!config.autoOptimize}
        onChange={(v) => set({ autoOptimize: v })}
      />
      {config.autoOptimize && (
        <label className="block text-sm">
          Optimize when RAM use is above {autoAt}%
          <input
            className="mt-2 block w-full"
            type="range"
            min={60}
            max={95}
            step={5}
            value={autoAt}
            onChange={(event) => set({ autoOptimizeAt: Number(event.target.value) })}
          />
        </label>
      )}
      <Check
        label="Deep clean (clear standby cache)"
        hint="Frees the most memory. Only works when Snow's Widgets runs as administrator."
        checked={!!config.deepClean}
        onChange={(v) => set({ deepClean: v })}
      />
      <LookFields config={config} set={set} />
    </section>
  );
}

export const ramWidget: WidgetDefinition<RamConfig> = {
  type: "ram",
  label: "RAM Optimizer",
  description: "Free up memory in one click, see memory pressure and the apps using the most RAM.",
  icon: "RAM",
  defaultSize: { w: 176, h: 62 },
  dock: { zone: "left" },
  defaultName: "RAM Optimizer",
  defaultConfig,
  Component: RamTile,
  Popup: RamPopup,
  Editor: RamEditor,
  Card: RamCard,
};
