export type MetricId = "cpu" | "cpuTemp" | "gpu" | "gpu3d" | "gpuCodec" | "gpuTemp" | "ram";

export const ALL_METRICS: MetricId[] = ["cpu", "cpuTemp", "gpu", "gpu3d", "gpuCodec", "gpuTemp", "ram"];

export const METRIC_INFO: Record<MetricId, { label: string; name: string; needsLhm: boolean }> = {
  cpu: { label: "CPU", name: "CPU usage", needsLhm: false },
  cpuTemp: { label: "CPU °", name: "CPU temperature", needsLhm: true },
  gpu: { label: "GPU", name: "GPU busiest engine", needsLhm: false },
  gpu3d: { label: "3D", name: "GPU 3D rendering", needsLhm: false },
  gpuCodec: { label: "CODEC", name: "GPU video codec", needsLhm: false },
  gpuTemp: { label: "GPU °", name: "GPU temperature", needsLhm: true },
  ram: { label: "RAM", name: "RAM usage", needsLhm: false },
};

export interface MetricsConfig {
  customLook?: boolean;
  /** metrics shown on the taskbar, in order */
  items: MetricId[];
  showLabels: boolean;
  /** turn values amber / red when they get high */
  colorize: boolean;
  tempUnit: "C" | "F";
  /** port of LibreHardwareMonitor's remote web server */
  lhmPort: number;
  bg: string;
  border: string;
  text: string;
  /** colour of the values */
  accent: string;
  opacity: number;
  glowEnabled: boolean;
  glow: number;
  /** no outline (flush with the taskbar) */
  noBorder?: boolean;
  /** tiny live graph behind each value */
  graphs?: boolean;
}

export const defaultMetricsConfig = (): MetricsConfig => ({
  items: ["cpu", "gpu", "ram"],
  showLabels: true,
  colorize: true,
  tempUnit: "C",
  lhmPort: 8085,
  bg: "#0f172a",
  border: "#38bdf8",
  text: "#e2e8f0",
  accent: "#7dd3fc",
  opacity: 0.55,
  glowEnabled: false,
  glow: 10,
  noBorder: false,
  graphs: true,
});
