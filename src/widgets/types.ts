import type { ComponentType } from "react";
import type { Settings, WidgetInstance } from "../lib/types";

/** Props handed to a widget's runtime component (rendered inside its own transparent window). */
export interface WidgetProps<C> {
  instance: WidgetInstance<C>;
  settings: Settings;
}

/** Props handed to a widget's popup (rendered in the shared popup window next to the widget). */
export interface PopupProps<C> {
  instance: WidgetInstance<C>;
  settings: Settings;
  /** which popup the widget asked for, e.g. "drawer" | "menu" */
  kind: string;
  /** true when the popup opened above the widget */
  up: boolean;
  /** widget asked for the popup in "rename" mode */
  rename: boolean;
  /** plays the closing animation, then hides the popup */
  close: () => void;
}

/** Props handed to a widget's settings editor (rendered on the widget's dashboard page). */
export interface EditorProps<C> {
  name: string;
  config: C;
  onChange: (patch: { name?: string; config?: C }) => void;
  /** optional hint from the widget, e.g. "picker" to open the app picker straight away */
  intent?: string;
  /** the widget being edited */
  id?: string;
  /** app-wide settings, for editors that depend on them */
  settings?: Settings;
  /** opens the app Settings page (for app-wide options such as the Twitch account) */
  openSettings?: () => void;
}

/** Props handed to a widget's Easy access card on the Home page (and the top of its dashboard). */
export interface CardProps<C> {
  instance: WidgetInstance<C>;
  settings: Settings;
}

/**
 * A widget type. To add a new widget: create src/widgets/<yours>/index.ts(x) exporting one of
 * these and register it in registry.ts. No Rust changes are needed.
 */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export interface WidgetDefinition<C = any> {
  type: string;
  label: string;
  description: string;
  icon: string;
  /** Free-floating window size in logical px (include room for glow/shadow). */
  defaultSize: { w: number; h: number };
  /** Where it docks on the taskbar: "apps" = right after your apps (default), "left" = far left. */
  dock?: { zone: "apps" | "left" };
  defaultName: string;
  defaultConfig: () => C;
  Component: ComponentType<WidgetProps<C>>;
  /** Optional popup content (hover drawer / context menu). */
  Popup?: ComponentType<PopupProps<C>>;
  Editor: ComponentType<EditorProps<C>>;
  /** Optional Easy access card: live status and one or two quick actions. */
  Card?: ComponentType<CardProps<C>>;
}
