import type { WidgetInstance } from "../lib/types";
import PixelIcon from "../widgets/common/PixelIcon";
import { widgetPage, type Go, type Page } from "./nav";

const MAIN = [
  ["home", "Home", "snow"],
  ["widgets", "Widgets", "folder"],
  ["clips", "Clips", "recorder"],
  ["settings", "Settings", "running"],
  ["about", "About", "snow"],
] as const;

/** Main navigation. Under "Widgets", one entry per widget opens that widget's dashboard. */
export default function Sidebar({
  page,
  go,
  widgets,
  collapsed,
  setCollapsed,
  version,
}: {
  page: Page;
  go: Go;
  widgets: WidgetInstance[];
  collapsed: boolean;
  setCollapsed: (v: boolean) => void;
  version: string;
}) {
  return (
    <aside
      className={`snow-sidebar ${collapsed ? "snow-sidebar-collapsed" : ""}`}
      aria-label="Main navigation"
    >
      <button
        className="snow-action mb-3 self-end !p-2"
        title={collapsed ? "Expand sidebar" : "Collapse sidebar"}
        aria-label={collapsed ? "Expand sidebar" : "Collapse sidebar"}
        onClick={() => setCollapsed(!collapsed)}
        aria-expanded={!collapsed}
      >
        <svg
          width="16"
          height="16"
          viewBox="0 0 16 16"
          aria-hidden="true"
          style={{ display: "block", margin: "auto", transform: collapsed ? "rotate(180deg)" : undefined }}
        >
          <path
            fill="currentColor"
            shapeRendering="crispEdges"
            d="M10 1h3v3h-3z M7 4h3v3H7z M4 7h3v3H4z M7 10h3v3H7z M10 13h3v3h-3z"
          />
        </svg>
      </button>
      <div className="snow-sidebar-brand mb-5 flex items-center gap-3">
        <span style={{ color: "#A8DCFF" }}>
          <PixelIcon name="snow" size={32} />
        </span>
        <div className="snow-display">SNOW</div>
      </div>
      <nav className="snow-sidebar-nav hub-scroll" aria-label="Pages">
        {MAIN.map(([id, label, icon]) => (
          <div key={id} className="contents">
            <button
              className="snow-nav"
              title={label}
              aria-label={label}
              aria-current={page.kind === id ? "page" : undefined}
              onClick={() => go({ kind: id })}
            >
              <PixelIcon name={icon} size={16} />
              <span>{label}</span>
            </button>
            {id === "widgets" &&
              widgets.map((w) => (
                <button
                  key={w.id}
                  className={`snow-nav snow-nav-sub ${w.enabled === false ? "snow-nav-off" : ""}`}
                  title={w.enabled === false ? `${w.name} (disabled)` : w.name}
                  aria-label={w.name}
                  aria-current={page.kind === "widget" && page.id === w.id ? "page" : undefined}
                  onClick={() => go(widgetPage(w.id))}
                >
                  <PixelIcon name={w.type === "ram" ? "metrics" : w.type} size={14} />
                  <span>{w.name}</span>
                </button>
              ))}
          </div>
        ))}
      </nav>
      <div className="snow-sidebar-footer mt-auto text-xs opacity-80">
        CREATED BY SNOW
        <br />
        {version}
      </div>
    </aside>
  );
}
