import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { api } from "../../lib/api";
import type { CompanionPreview, CompanionShape, Settings, WidgetInstance } from "../../lib/types";
import { registry } from "../../widgets/registry";
import { PageCard, Row, Toggle } from "../ui";

/** Most panels around Start (matches COMPANION_MAX in Rust). Same-type widgets share a panel. */
export const COMPANION_MAX = 8;
/** With the Phone Link panel beside Start there's room for 4 (companion.rs PHONE_LINK_PANELS). */
export const PHONE_LINK_MAX = 4;
export const companionMax = (s: Settings) => (s.companionPhoneLink ? PHONE_LINK_MAX : COMPANION_MAX);
/** Grid cell in screen pixels (the sketch grid lines up with the Start menu's corner). */
const CELL = 64;
const DEFAULT_SIZE: [number, number] = [360, 300];

type Box = { x: number; y: number; w: number; h: number }; // screen pixels

/** The Start menu shapes a panel can take (names match companion.rs SHAPES). */
export const SHAPE_NAMES: Record<CompanionShape, string> = {
  "long-left": "Long left",
  "short-left-top": "Short left, top",
  "short-left-bottom": "Short left, bottom",
  "long-right": "Long right",
  "short-right-top": "Short right, top",
  "short-right-bottom": "Short right, bottom",
  above: "Above Start",
};

/** The widgets in the Companion (Rust fills this from older settings on first start). */
export const companionList = (settings: Settings) => settings.companionWidgets ?? [];

/**
 * The Companion's panels: widgets grouped by type in the order their type first appears (all App
 * Folders in one tabbed panel, all Twitch channels in another…). Mirrors state.rs companion_panels.
 */
export function companionPanels(list: string[], widgets: WidgetInstance[], max = COMPANION_MAX) {
  const panels: { kind: string; widgets: WidgetInstance[] }[] = [];
  for (const id of list) {
    const w = widgets.find((x) => x.id === id);
    if (!w) continue;
    const p = panels.find((x) => x.kind === w.type);
    if (p) p.widgets.push(w);
    else if (panels.length < max) panels.push({ kind: w.type, widgets: [w] });
  }
  return panels;
}

/** Add or remove a widget from the Companion. */
export function setInCompanion(settings: Settings, id: string, on: boolean) {
  const list = companionList(settings).filter((x) => x !== id);
  if (on) list.push(id);
  return api.setSettings({ ...settings, companionWidgets: list });
}

/**
 * Settings › Start Companion: which widgets open around Windows Start, and where. The sketch
 * uses this PC's real screen, taskbar and Start menu; drag a panel to place it anywhere.
 */
export default function CompanionSection({
  settings,
  widgets,
}: {
  settings: Settings;
  widgets: WidgetInstance[];
}) {
  const set = (patch: Partial<Settings>) => api.setSettings({ ...settings, ...patch });
  const on = settings.startCompanion !== false;
  const list = companionList(settings);
  const added = list.map((id) => widgets.find((w) => w.id === id)).filter((w): w is WidgetInstance => !!w);
  const max = companionMax(settings);
  const panels = companionPanels(list, widgets, max);
  // A new type needs a free panel; more of a type already shown just adds a tab.
  const others = widgets.filter(
    (w) =>
      !list.includes(w.id) &&
      registry[w.type] &&
      (panels.length < max || panels.some((p) => p.kind === w.type)),
  );
  const saved = settings.companionPositions ?? {};
  const shapes = settings.companionShapes ?? {};
  const [geo, setGeo] = useState<CompanionPreview | null>(null);
  const [hoverZone, setHoverZone] = useState<CompanionShape | null>(null);
  const [dragPos, setDragPos] = useState<Record<string, [number, number]>>({});
  const [pick, setPick] = useState("");
  const area = useRef<HTMLDivElement>(null);
  const drag = useRef<{ id: string; dx: number; dy: number; w: number; h: number } | null>(null);

  // Rust places the panels (shapes, automatic spots, dragged spots): ask again after changes.
  const placeKey = JSON.stringify([
    list,
    shapes,
    saved,
    settings.companionPhoneLink,
    widgets.map((w) => w.id + w.type),
  ]);
  useEffect(() => {
    void api
      .companionPreview()
      .then((g) => {
        setGeo(g);
        setDragPos({});
      })
      .catch(() => setGeo(null));
  }, [placeKey]);
  // Keep a dropped panel where it was dropped until the saved settings come back.
  const savedKey = JSON.stringify(saved);
  useEffect(() => {
    const now = JSON.parse(savedKey) as Record<string, [number, number]>;
    setDragPos((p) => {
      const n = { ...p };
      for (const k of Object.keys(n)) if (now[k]?.[0] === n[k][0] && now[k]?.[1] === n[k][1]) delete n[k];
      return Object.keys(n).length === Object.keys(p).length ? p : n;
    });
  }, [savedKey]);

  const W = geo?.screen[0] ?? 1920;
  const H = geo?.screen[1] ?? 1080;
  const barTop = geo?.barTop ?? H - 48;
  const boxOf = (id: string, i: number): Box => {
    const spot = geo?.panels[i];
    const [w, h] = spot ? [spot[2] - spot[0], spot[3] - spot[1]] : DEFAULT_SIZE;
    const p = dragPos[id];
    if (p) return { x: (p[0] / 1000) * W, y: (p[1] / 1000) * H, w, h };
    if (spot) return { x: spot[0], y: spot[1], w, h };
    // No room next to Start: park it top-left; the user can drag it.
    return { x: 16 + i * 24, y: 16 + i * 24, w, h };
  };
  const toScreen = (e: { clientX: number; clientY: number }) => {
    const r = area.current!.getBoundingClientRect();
    return [((e.clientX - r.left) / r.width) * W, ((e.clientY - r.top) / r.height) * H] as const;
  };
  const onDown = (id: string, i: number) => (e: ReactPointerEvent) => {
    const [sx, sy] = toScreen(e);
    const b = boxOf(id, i);
    drag.current = { id, dx: sx - b.x, dy: sy - b.y, w: b.w, h: b.h };
    (e.currentTarget as Element).setPointerCapture(e.pointerId);
  };
  /**
   * The Start shape under the mouse. Beside Start the long and short shapes overlap, so the
   * height decides: top third = short top, bottom third = short bottom, middle = long.
   */
  const zoneAt = (sx: number, sy: number): CompanionShape | null => {
    const hits = (geo?.zones ?? []).filter(([, r]) => sx >= r[0] && sx <= r[2] && sy >= r[1] && sy <= r[3]);
    if (!hits.length) return null;
    const side = hits.find(([s]) => s.startsWith("long-"));
    if (!side) return hits[0][0];
    const [name, r] = side;
    const at = (sy - r[1]) / (r[3] - r[1]);
    const dir = name === "long-left" ? "left" : "right";
    const want: CompanionShape = at < 1 / 3 ? `short-${dir}-top` : at > 2 / 3 ? `short-${dir}-bottom` : name;
    return hits.some(([s]) => s === want) ? want : name;
  };
  const onMove = (e: ReactPointerEvent) => {
    const d = drag.current;
    if (!d) return;
    const [sx, sy] = toScreen(e);
    setHoverZone(zoneAt(sx, sy));
    const x = Math.max(8, Math.min(W - 8 - d.w, sx - d.dx));
    const y = Math.max(8, Math.min(barTop - 8 - d.h, sy - d.dy));
    setDragPos((p) => ({ ...p, [d.id]: [Math.round((x / W) * 1000), Math.round((y / H) * 1000)] }));
  };
  /** Snap a panel to a Start shape (null = automatic), forgetting any dragged spot. */
  const setShape = (kind: string, shape: CompanionShape | null) => {
    const nextShapes = { ...shapes };
    const nextPos = { ...saved };
    delete nextShapes[kind];
    delete nextPos[kind];
    if (shape) nextShapes[kind] = shape;
    void set({ companionShapes: nextShapes, companionPositions: nextPos });
  };
  const onUp = (e: ReactPointerEvent) => {
    const d = drag.current;
    drag.current = null;
    setHoverZone(null);
    if (!d || !dragPos[d.id]) return;
    // Dropped on a Start shape: snap to it. Anywhere else: stay exactly there.
    const [sx, sy] = toScreen(e);
    const zone = zoneAt(sx, sy);
    if (zone) return setShape(d.id, zone);
    const nextShapes = { ...shapes };
    delete nextShapes[d.id];
    void set({ companionShapes: nextShapes, companionPositions: { ...saved, [d.id]: dragPos[d.id] } });
  };
  const pct = (v: number, of: number) => `${(v / of) * 100}%`;
  const move = (i: number, dir: -1 | 1) => {
    const next = [...list];
    const j = i + dir;
    if (j < 0 || j >= next.length) return;
    [next[i], next[j]] = [next[j], next[i]];
    void set({ companionWidgets: next });
  };
  const menu = geo?.menu ?? [W * 0.37, H * 0.3, W * 0.63, barTop - 12];
  // Start itself is the biggest piece; the others (the phone panel of Phone Link) sit beside it.
  const parts = geo?.parts?.length ? geo.parts : [menu];
  const size = (r: number[]) => (r[2] - r[0]) * (r[3] - r[1]);
  const startBox = parts.reduce((a, b) => (size(b) > size(a) ? b : a));
  const extras = parts.filter((p) => p !== startBox);

  return (
    <PageCard
      id="settings-companion"
      title="Start Companion"
      hint="Widgets you add open around Windows Start. Works when widgets show on the taskbar."
    >
      <Row title="Show panels when Start opens">
        <Toggle label="Start Companion" checked={on} onChange={(v) => void set({ startCompanion: v })} />
      </Row>
      {on && (
        <Row
          title="Phone Link panel next to Start"
          hint="Turn on if Windows shows your phone beside the Start menu (Windows Settings › Personalization › Start › Show mobile device). Panels then keep clear of it."
        >
          <Toggle
            label="Phone Link panel next to Start"
            checked={!!settings.companionPhoneLink}
            onChange={(v) => void set({ companionPhoneLink: v })}
          />
        </Row>
      )}
      {on && (
        <>
          <div className="space-y-1 py-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="text-sm font-semibold">
                In the Companion · {panels.length} / {max} panels
              </span>
              <span className="flex gap-2">
                <select
                  aria-label="Widget to add"
                  className="snow-select"
                  value={pick}
                  disabled={others.length === 0}
                  onChange={(e) => setPick(e.target.value)}
                >
                  <option value="">Add a widget…</option>
                  {others.map((w) => (
                    <option key={w.id} value={w.id}>
                      {w.name} ({registry[w.type]?.label})
                    </option>
                  ))}
                </select>
                <button
                  className="snow-action"
                  disabled={!pick}
                  onClick={() => {
                    void setInCompanion(settings, pick, true);
                    setPick("");
                  }}
                >
                  Add
                </button>
              </span>
            </div>
            <p className="text-xs text-zinc-500">
              Widgets of the same type share one panel with tabs (all App Folders together…).
            </p>
            {added.length === 0 && (
              <p className="text-xs text-zinc-500">
                Nothing yet. Add widgets here, or use &quot;In Companion&quot; on a widget&apos;s page.
              </p>
            )}
            {added.map((w, i) => (
              <div key={w.id} className="flex items-center gap-2 py-1 text-sm">
                <span className="w-5 text-xs text-zinc-500">{i + 1}</span>
                <span className="min-w-0 flex-1 truncate">
                  {w.name} <span className="text-xs text-zinc-500">· {registry[w.type]?.label}</span>
                  {w.enabled === false && <span className="text-xs text-amber-400"> · turned off</span>}
                  {!panels.some((p) => p.kind === w.type) && (
                    <span className="text-xs text-amber-400">
                      {" "}
                      · hidden while Phone Link is on (4 panels max)
                    </span>
                  )}
                </span>
                <button
                  className="snow-button"
                  disabled={i === 0}
                  title="Earlier"
                  onClick={() => move(i, -1)}
                >
                  ↑
                </button>
                <button
                  className="snow-button"
                  disabled={i === added.length - 1}
                  title="Later"
                  onClick={() => move(i, 1)}
                >
                  ↓
                </button>
                <button className="snow-button" onClick={() => void setInCompanion(settings, w.id, false)}>
                  Remove
                </button>
              </div>
            ))}
          </div>
          {added.length > 0 && (
            <div className="py-3">
              <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                <span className="text-xs text-zinc-400">
                  Drag a panel next to Start to snap it: the middle makes it long, the top or bottom makes it
                  short. Or drop it anywhere else on your screen.
                  {geo && !geo.measured && " Open Start once so the sketch uses your real Start menu."}
                </span>
                <button
                  className="snow-button"
                  disabled={
                    Object.keys(saved).length === 0 &&
                    Object.keys(shapes).length === 0 &&
                    Object.keys(dragPos).length === 0
                  }
                  onClick={() => {
                    setDragPos({});
                    void set({ companionPositions: {}, companionShapes: {} });
                  }}
                >
                  Reset to default
                </button>
              </div>
              <div
                ref={area}
                className="snow-companion-sketch"
                style={{ aspectRatio: `${W} / ${H}` }}
                onPointerMove={onMove}
                onPointerUp={onUp}
                onPointerCancel={onUp}
                aria-label="Screen sketch"
              >
                <svg
                  className="snow-companion-grid"
                  viewBox={`0 0 ${W} ${H}`}
                  preserveAspectRatio="none"
                  aria-hidden
                >
                  <defs>
                    <pattern
                      id="snow-cgrid"
                      x={menu[0] % CELL}
                      y={menu[1] % CELL}
                      width={CELL}
                      height={CELL}
                      patternUnits="userSpaceOnUse"
                    >
                      <path
                        d={`M ${CELL} 0 L 0 0 0 ${CELL}`}
                        fill="none"
                        strokeWidth={1}
                        vectorEffect="non-scaling-stroke"
                      />
                    </pattern>
                  </defs>
                  <rect width={W} height={H} fill="url(#snow-cgrid)" />
                </svg>
                {extras.map((r, i) => (
                  <div
                    key={i}
                    className="snow-companion-start snow-companion-phone"
                    title="Phone Link panel"
                    style={{
                      left: pct(r[0], W),
                      top: pct(r[1], H),
                      width: pct(r[2] - r[0], W),
                      height: pct(r[3] - r[1], H),
                    }}
                  >
                    <span className="snow-companion-phone-icon" />
                  </div>
                ))}
                <div
                  className="snow-companion-start"
                  style={{
                    left: pct(startBox[0], W),
                    top: pct(startBox[1], H),
                    width: pct(startBox[2] - startBox[0], W),
                    height: pct(startBox[3] - startBox[1], H),
                  }}
                >
                  <span className="snow-companion-search" />
                  <span className="snow-companion-apps">
                    {Array.from({ length: 18 }, (_, i) => (
                      <i key={i} />
                    ))}
                  </span>
                </div>
                {drag.current &&
                  geo?.zones
                    .filter(([shape]) => shape === hoverZone || !shape.startsWith("long-"))
                    .map(([shape, r]) => (
                      <div
                        key={shape}
                        className={`snow-companion-zone ${hoverZone === shape ? "hot" : ""}`}
                        style={{
                          left: pct(r[0], W),
                          top: pct(r[1], H),
                          width: pct(r[2] - r[0], W),
                          height: pct(r[3] - r[1], H),
                        }}
                      >
                        {hoverZone === shape && <span>{SHAPE_NAMES[shape]}</span>}
                      </div>
                    ))}
                <div className="snow-companion-taskbar" style={{ top: pct(barTop, H) }}>
                  {Array.from({ length: 6 }, (_, i) => (
                    <i key={i} className={i === 0 ? "start" : ""} />
                  ))}
                </div>
                {panels.map((p, i) => {
                  const b = boxOf(p.kind, i);
                  const moved = !!(dragPos[p.kind] ?? saved[p.kind] ?? shapes[p.kind]);
                  // No room next to Start for this one (it won't open until you drag it somewhere).
                  const noRoom = !!geo && !geo.panels[i] && !dragPos[p.kind];
                  const off = noRoom || p.widgets.every((w) => w.enabled === false);
                  const name =
                    p.widgets.length > 1
                      ? `${registry[p.kind]?.label ?? p.kind} (${p.widgets.length} tabs)`
                      : p.widgets[0].name;
                  const label = noRoom ? `${name}: no room, drag it somewhere` : name;
                  return (
                    <div
                      key={p.kind}
                      role="button"
                      tabIndex={0}
                      aria-label={`${label} panel. Drag to move.`}
                      className={`snow-companion-panel ${moved ? "moved" : ""} ${off ? "off" : ""}`}
                      style={{ left: pct(b.x, W), top: pct(b.y, H), width: pct(b.w, W), height: pct(b.h, H) }}
                      onPointerDown={onDown(p.kind, i)}
                    >
                      <span>{label}</span>
                    </div>
                  );
                })}
              </div>
              <div className="mt-3 space-y-1">
                {panels.map((p) => {
                  const label =
                    p.widgets.length > 1
                      ? `${registry[p.kind]?.label ?? p.kind} (${p.widgets.length} tabs)`
                      : p.widgets[0].name;
                  const value: string = shapes[p.kind] ?? (saved[p.kind] ? "free" : "");
                  return (
                    <div key={p.kind} className="flex items-center gap-2 text-sm">
                      <span className="min-w-0 flex-1 truncate">{label}</span>
                      <select
                        aria-label={`Where ${label} goes`}
                        className="snow-select"
                        value={value}
                        onChange={(e) => {
                          const v = e.target.value;
                          if (v !== "free") setShape(p.kind, (v || null) as CompanionShape | null);
                        }}
                      >
                        <option value="">Automatic</option>
                        {(Object.keys(SHAPE_NAMES) as CompanionShape[]).map((s) => (
                          <option key={s} value={s}>
                            {SHAPE_NAMES[s]}
                          </option>
                        ))}
                        {value === "free" && <option value="free">Where I dragged it</option>}
                      </select>
                    </div>
                  );
                })}
              </div>
            </div>
          )}
        </>
      )}
    </PageCard>
  );
}
