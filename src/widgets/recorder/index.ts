import type { WidgetDefinition } from "../types";
import { defaultRecorderConfig, type RecorderConfig } from "./types";
import RecorderWidget from "./RecorderWidget";
import RecorderPopup from "./RecorderPopup";
import RecorderEditor from "./RecorderEditor";

/** Keep the historical type ID so existing taskbar placement and settings migrate automatically. */
export const recorderWidget: WidgetDefinition<RecorderConfig> = {
  type: "recorder",
  label: "Clipping",
  description: "Save the last moments of gameplay. No manual recorder or screenshots.",
  icon: "🎞️",
  defaultSize: { w: 64, h: 64 },
  defaultName: "Clipping",
  defaultConfig: defaultRecorderConfig,
  Component: RecorderWidget,
  Popup: RecorderPopup,
  Editor: RecorderEditor,
};
