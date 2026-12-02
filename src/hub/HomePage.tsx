import type { Settings, WidgetInstance } from "../lib/types";
import PixelIcon from "../widgets/common/PixelIcon";
import { registry } from "../widgets/registry";
import CaptureControls from "./CaptureControls";
import { widgetPage, type Go } from "./nav";

/** One Easy access tile: the widget's name and icon, then its own live card. Click opens its dashboard. */
function AccessTile({ w, settings, go }: { w: WidgetInstance; settings: Settings; go: Go }) {
  const def = registry[w.type];
  const Card = def?.Card;
  if (!Card) return null;
  const open = () => go(widgetPage(w.id));
  return (
    <div
      role="button"
      tabIndex={0}
      className={`snow-card snow-access-tile ${w.enabled === false ? "snow-access-off" : ""}`}
      onClick={open}
      onKeyDown={(e) => {
        if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) {
          e.preventDefault();
          open();
        }
      }}
      aria-label={`${w.name}: open dashboard`}
    >
      <div className="mb-3 flex items-center gap-2">
        <PixelIcon name={w.type === "ram" ? "metrics" : w.type} size={20} />
        <span className="snow-display min-w-0 flex-1 truncate">{w.name}</span>
        {w.enabled === false && <span className="text-xs text-zinc-500">Off</span>}
      </div>
      {/* Buttons inside a card act on the widget without opening the dashboard. */}
      <div
        onClick={(e) => (e.target as HTMLElement).closest("button, a, input, select") && e.stopPropagation()}
      >
        <Card instance={w} settings={settings} />
      </div>
    </div>
  );
}

export default function HomePage({
  settings,
  widgets,
  go,
  onAdd,
}: {
  settings: Settings;
  widgets: WidgetInstance[];
  go: Go;
  onAdd: () => void;
}) {
  const withCards = widgets.filter((w) => registry[w.type]?.Card);
  return (
    <>
      <div className="snow-card flex items-center gap-4">
        <span style={{ color: "var(--snow-accent)" }}>
          <PixelIcon name="snow" size={72} />
        </span>
        <div>
          <h2 className="snow-display text-2xl">Your desktop. Your game. Your space.</h2>
          <p className="mt-2 text-sm text-zinc-500">Native clipping · Desktop widgets</p>
        </div>
      </div>
      <CaptureControls widgets={widgets} />
      <section aria-labelledby="easy-access-title" className="space-y-3">
        <h2 id="easy-access-title" className="snow-section-title">
          Easy access
        </h2>
        {withCards.length === 0 ? (
          <div className="snow-card flex flex-wrap items-center justify-between gap-3 text-sm">
            <span>Add a widget to see it here.</span>
            <button className="snow-action" onClick={onAdd}>
              + Add New Widget
            </button>
          </div>
        ) : (
          <div className="snow-access-grid">
            {withCards.map((w) => (
              <AccessTile key={w.id} w={w} settings={settings} go={go} />
            ))}
          </div>
        )}
      </section>
      <div className="grid grid-cols-2 gap-3 sm:max-w-md">
        <div className="snow-card snow-mini-stat">
          <p className="text-xs text-zinc-500">Configured widgets</p>
          <p className="text-lg font-semibold">{widgets.length}</p>
        </div>
        <div className="snow-card snow-mini-stat">
          <p className="text-xs text-zinc-500">Capture backend</p>
          <p className="text-sm font-semibold">Native libobs</p>
        </div>
      </div>
    </>
  );
}
