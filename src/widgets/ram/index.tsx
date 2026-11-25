import { api } from "../../lib/api";
import { useMetrics } from "../../lib/useMetrics";
import { LookFields, TextField } from "../common/Fields";
import { defaultLook, type LookConfig } from "../common/look";
import Panel from "../common/Panel";
import PixelIcon from "../common/PixelIcon";
import StdMenu from "../common/StdMenu";
import Tile from "../common/Tile";
import type { EditorProps, PopupProps, WidgetDefinition, WidgetProps } from "../types";

interface RamConfig extends LookConfig {
  warnAt: number;
}

const defaultConfig = (): RamConfig => ({ ...defaultLook(), warnAt: 85 });
const gb = (value: number) => `${Math.max(0, value).toFixed(1)} GiB`;
const percent = (value: number) => Math.min(100, Math.max(0, value));
const warning = (config: RamConfig) => config.warnAt ?? 85;

function RamTile(props: WidgetProps<RamConfig>) {
  const metrics = useMetrics();
  const used = percent(metrics?.ramPct ?? 0);
  return (
    <Tile {...props} popup={{ w: 360, h: 340 }} width={116} title={props.instance.name}>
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

function RamReadings({ instance, kind, close }: PopupProps<RamConfig>) {
  const metrics = useMetrics();
  const used = percent(metrics?.ramPct ?? 0);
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
                  <dd className="font-semibold">{gb(Number(value))}</dd>
                </div>
              ))}
            </dl>
            <h3 className="font-semibold">Top memory users</h3>
            {apps.length ? (
              apps.map((app) => (
                <div className="flex justify-between gap-2" key={app.name}>
                  <span className="truncate" title={app.name}>
                    {app.name}
                  </span>
                  <span className="shrink-0">{gb(app.value / 1024 ** 3)}</span>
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
          RAM settings
        </button>
      )}
    </Panel>
  );
}

function RamPopup(props: PopupProps<RamConfig>) {
  return props.kind === "menu" ? (
    <StdMenu instance={props.instance} close={props.close} editLabel="RAM settings" />
  ) : (
    <RamReadings {...props} />
  );
}

function RamEditor({ name, config, onChange }: EditorProps<RamConfig>) {
  const set = (patch: Partial<RamConfig>) => onChange({ config: { ...config, ...patch } });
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
      <LookFields config={config} set={set} />
    </section>
  );
}

export const ramWidget: WidgetDefinition<RamConfig> = {
  type: "ram",
  label: "RAM Tune Up",
  description: "View memory pressure, available RAM, and the apps using the most memory.",
  icon: "RAM",
  defaultSize: { w: 176, h: 62 },
  dock: { zone: "left" },
  defaultName: "RAM Tune Up",
  defaultConfig,
  Component: RamTile,
  Popup: RamPopup,
  Editor: RamEditor,
};
