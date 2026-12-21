/** Which page the Home page shows. A widget page is that widget's own dashboard. */
export type Page =
  | { kind: "home" }
  | { kind: "widgets" }
  | { kind: "clips" }
  | { kind: "settings"; section?: string; nonce?: number }
  | { kind: "about" }
  | { kind: "widget"; id: string; intent?: string; nonce: number };

export type Go = (page: Page) => void;

/** Open a widget's dashboard. `intent` lets a widget jump straight to a tool, e.g. "picker". */
export const widgetPage = (id: string, intent?: string): Page => ({
  kind: "widget",
  id,
  intent,
  nonce: Date.now(),
});
