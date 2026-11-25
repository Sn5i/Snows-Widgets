import type { WidgetDefinition } from "./types";
import { folderWidget } from "./folder";
import { metricsWidget } from "./metrics";
import { runningWidget } from "./running";
import { recorderWidget } from "./recorder";
import { twitchWidget } from "./twitch";
import { ramWidget } from "./ram";

/**
 * Widget registry - the plugin point of the app.
 *
 * Future widgets (quick notes, media controls, macros...) are added by creating a module like
 * ./folder or ./metrics and registering it here.
 */
export const registry: Record<string, WidgetDefinition> = {
  [folderWidget.type]: folderWidget,
  [metricsWidget.type]: metricsWidget,
  [ramWidget.type]: ramWidget,
  [runningWidget.type]: runningWidget,
  [recorderWidget.type]: recorderWidget,
  [twitchWidget.type]: twitchWidget,
};

export const widgetTypes = Object.values(registry);
