import type { WidgetDefinition } from "../types";
import { defaultLook } from "../common/look";
import type { RunningConfig } from "./types";
import RunningWidget from "./RunningWidget";
import RunningPopup from "./RunningPopup";
import RunningEditor from "./RunningEditor";
import { RunningCard } from "../common/Cards";

export const runningWidget: WidgetDefinition<RunningConfig> = {
  type: "running",
  label: "Running Apps",
  description: "A taskbar button; hover it to see every app running right now. Click one to switch to it.",
  icon: "🖥️",
  defaultSize: { w: 64, h: 64 },
  defaultName: "Running Apps",
  defaultConfig: () => ({
    ...defaultLook({ bg: "#1e1b2e", border: "#34d399", accent: "#6ee7b7", text: "#ffffff", opacity: 0.6 }),
    showPreviews: true,
  }),
  Component: RunningWidget,
  Popup: RunningPopup,
  Editor: RunningEditor,
  Card: RunningCard,
};
