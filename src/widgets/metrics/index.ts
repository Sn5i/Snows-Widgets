import type { WidgetDefinition } from "../types";
import { defaultMetricsConfig, type MetricsConfig } from "./types";
import MetricsWidget from "./MetricsWidget";
import MetricsPopup from "./MetricsPopup";
import MetricsEditor from "./MetricsEditor";
import { MetricsCard } from "../common/Cards";

export const metricsWidget: WidgetDefinition<MetricsConfig> = {
  type: "metrics",
  label: "Metrics",
  description:
    "Live CPU, GPU, RAM and temperatures on the far left of your taskbar. Hover one to see which apps use the most.",
  icon: "📊",
  // free-floating size; docked width is reported by the widget itself
  defaultSize: { w: 260, h: 64 },
  dock: { zone: "left" },
  defaultName: "Metrics",
  defaultConfig: defaultMetricsConfig,
  Component: MetricsWidget,
  Popup: MetricsPopup,
  Editor: MetricsEditor,
  Card: MetricsCard,
};
