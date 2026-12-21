// v1.0 test: the Glass bar's pieces: frosted pills, Start, pinned + open apps, clock, menus.
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Menu } from "@tauri-apps/api/menu";
import { api } from "../../lib/api";
import type { AppWindow } from "../../lib/types";

type Backdrop = { url: string; pad: number; bar: [number, number, number, number] };

// One picture of the desktop behind the bar, shared by every pill. Refreshed every 15 s, so a
// new wallpaper shows within seconds (an unchanged desktop keeps the same file and URL).
let backdrop: Backdrop | null = null;
const listeners = new Set<() => void>();
let timer: number | undefined;
let unlisten: Promise<() => void> | undefined;
async function loadBackdrop() {
  try {
    await applyBackdrop(await api.glassBackdrop());
  } catch {
    /* keep the last picture, or the plain tint */
  }
}
/** Show a new picture once it has loaded (so the glass never flashes empty). */
async function applyBackdrop(b: Awaited<ReturnType<typeof api.glassBackdrop>>) {
  try {
    if (!b) {
      if (backdrop) {
        backdrop = null;
        listeners.forEach((f) => f());
      }
      return;
    }
    const url = convertFileSrc(b.path);
    if (backdrop?.url === url && backdrop.bar.join() === b.bar.join()) return;
    const img = new Image();
    img.src = url;
    await img.decode();
    backdrop = { url, pad: b.pad, bar: b.bar };
    listeners.forEach((f) => f());
  } catch {
    /* keep the last picture, or the plain tint */
  }
}
function useBackdrop() {
  const [, bump] = useState(0);
  useEffect(() => {
    const f = () => bump((n) => n + 1);
    listeners.add(f);
    if (listeners.size === 1) {
      void loadBackdrop();
      timer = window.setInterval(() => void loadBackdrop(), 15_000);
      // Auto-hide: the app sends a fresh picture of what's behind while the dock is hidden.
      unlisten = listen<NonNullable<Awaited<ReturnType<typeof api.glassBackdrop>>>>("glass-backdrop", (e) =>
        void applyBackdrop(e.payload),
      );
    }
    return () => {
      listeners.delete(f);
      if (!listeners.size) {
        window.clearInterval(timer);
        void unlisten?.then((off) => off());
        unlisten = undefined;
      }
    };
  }, []);
  return backdrop;
}

/**
 * The bar's whole strip shows the desktop that's behind it (sharp, not blurred), so it looks
 * see-through while it covers the real Windows taskbar underneath.
 */
export function GlassStrip() {
  const wall = useBackdrop();
  if (!wall) return <div className="snow-glass-strip" />;
  const dpr = window.devicePixelRatio || 1;
  const pad = wall.pad / dpr;
  return (
    <div
      className="snow-glass-strip"
      data-wall="yes"
      style={{
        left: -pad,
        top: -pad,
        width: (wall.bar[2] - wall.bar[0]) / dpr + pad * 2,
        height: (wall.bar[3] - wall.bar[1]) / dpr + pad * 2,
        backgroundImage: `url("${wall.url}")`,
        backgroundSize: "100% 100%",
      }}
    />
  );
}

/** A frosted-glass pill: the desktop that's behind it, blurred, under a light tint. */
export function GlassPill({ children, className = "", side }: { children: ReactNode; className?: string; side?: string }) {
  const wall = useBackdrop();
  const ref = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState({ x: 0, y: 0 });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => {
      const r = el.getBoundingClientRect();
      setAt((old) => (old.x === r.left && old.y === r.top ? old : { x: r.left, y: r.top }));
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    ro.observe(document.body);
    return () => ro.disconnect();
  }, []);
  let layer: ReactNode = null;
  if (wall) {
    // The picture covers the bar window grown by `pad` screen pixels on every side.
    const dpr = window.devicePixelRatio || 1;
    const pad = wall.pad / dpr;
    layer = (
      <div
        className="snow-glass-wall"
        style={{
          left: -pad - at.x,
          top: -pad - at.y,
          width: (wall.bar[2] - wall.bar[0]) / dpr + pad * 2,
          height: (wall.bar[3] - wall.bar[1]) / dpr + pad * 2,
          backgroundImage: `url("${wall.url}")`,
          backgroundSize: "100% 100%",
        }}
      />
    );
  }
  return (
    <div ref={ref} className={`snow-glass-pill ${className}`} data-wall={wall ? "yes" : undefined} data-snow-side={side}>
      {layer}
      <div className="snow-glass-content">{children}</div>
    </div>
  );
}

/** Opens the real Windows Start menu. */
export function GlassStart() {
  return (
    <button
      className="snow-glass-btn"
      title="Start"
      aria-label="Start"
      onClick={() => void api.openStartMenu().catch(() => {})}
    >
      <svg width="20" height="20" viewBox="0 0 18 18" aria-hidden="true">
        <defs>
          <linearGradient id="snow-start-g" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stopColor="#bfe3ff" />
            <stop offset="1" stopColor="#5aa9ff" />
          </linearGradient>
        </defs>
        <rect x="0" y="0" width="8.4" height="8.4" rx="1.6" fill="url(#snow-start-g)" />
        <rect x="9.6" y="0" width="8.4" height="8.4" rx="1.6" fill="url(#snow-start-g)" />
        <rect x="0" y="9.6" width="8.4" height="8.4" rx="1.6" fill="url(#snow-start-g)" />
        <rect x="9.6" y="9.6" width="8.4" height="8.4" rx="1.6" fill="url(#snow-start-g)" />
      </svg>
    </button>
  );
}

// Pinned apps are the Windows taskbar's own pins, read again every few seconds, so pinning or
// unpinning an app anywhere (Start, its right-click menu, the old taskbar) shows here too.
type Pin = { launch: string; match: string; name: string; icon: string | null };
const ORDER_KEY = "snow-glass-order";
function readJson<T>(key: string): T[] | null {
  try {
    const raw = localStorage.getItem(key);
    if (raw === null) return null;
    const v = JSON.parse(raw);
    return Array.isArray(v) ? v : [];
  } catch {
    return [];
  }
}

type AppGroup = {
  key: string;
  launch: string;
  name: string;
  icon: string | null;
  windows: AppWindow[];
  pin: Pin | null;
};
/** An element's box in physical pixels inside the bar window. */
function boxOf(el: Element): [number, number, number, number] {
  const r = el.getBoundingClientRect();
  const d = window.devicePixelRatio || 1;
  return [r.left, r.top, r.right, r.bottom].map((v) => Math.round(v * d)) as [number, number, number, number];
}
const keyOf = (path: string) => path.toLowerCase();
const stem = (path: string) => (path.split("\\").pop() ?? "").replace(/\.[^.]+$/, "").toLowerCase();

/** Pinned apps (also when closed), then other open apps; one button per app; drag to reorder. */
export function GlassApps() {
  const [rows, setRows] = useState<AppWindow[]>([]);
  const [pins, setPins] = useState<Pin[]>([]);
  const [order, setOrder] = useState<string[]>(() => readJson<string>(ORDER_KEY) ?? []);
  // Open windows: the app tells us the moment a window opens, closes, minimizes or comes to the
  // front ("glass-apps-changed"); a slow timer is only a backup. One request at a time, plus
  // one more if something changed while it ran.
  const busy = useRef(false);
  const again = useRef(false);
  // Our dock never takes the keyboard, so Windows leaves its own panels (an app's right-click
  // menu, the hidden icons) open when the dock is clicked: close them on any left-click on the
  // bar (except the ^ button itself, which opens and closes the hidden icons).
  const jumpOpen = useRef(false);
  useEffect(() => {
    const down = (e: PointerEvent) => {
      if (e.button !== 0) return;
      if ((e.target as Element | null)?.closest?.("[data-overflow-btn]")) return;
      jumpOpen.current = false;
      void api.glassCloseJump().catch(() => {});
    };
    window.addEventListener("pointerdown", down, true);
    return () => window.removeEventListener("pointerdown", down, true);
  }, []);
  const refresh = useCallback(() => {
    if (busy.current) {
      again.current = true;
      return;
    }
    busy.current = true;
    void api
      .runningWindows()
      .then(setRows)
      .catch(() => {})
      .finally(() => {
        busy.current = false;
        if (again.current) {
          again.current = false;
          refresh();
        }
      });
  }, []);
  useEffect(() => {
    refresh();
    const t = window.setInterval(refresh, 4000);
    const off = listen("glass-apps-changed", () => refresh());
    return () => {
      window.clearInterval(t);
      void off.then((f) => f());
    };
  }, [refresh]);
  // The Windows taskbar's pins, kept in step with it (the app says when Windows changes them).
  useEffect(() => {
    let last = "";
    const load = () =>
      void api
        .glassTaskbarPins()
        .then((list) => {
          const next = list.map((p) => ({
            launch: p.lnk,
            match: p.aumid || p.target || p.lnk,
            name: p.name,
            icon: p.iconPath,
          }));
          const key = JSON.stringify(next);
          if (key === last) return;
          last = key;
          setPins(next);
        })
        .catch(() => {});
    load();
    const t = window.setInterval(load, 10_000);
    const off = listen("glass-pins-changed", () => {
      load();
      // Explorer may write the shortcut a moment later.
      window.setTimeout(load, 1500);
    });
    return () => {
      window.clearInterval(t);
      void off.then((f) => f());
    };
  }, []);

  // Build the buttons: pins first, then open windows joined to their pin or to each other.
  const groups: AppGroup[] = [];
  const byKey = new Map<string, AppGroup>();
  for (const p of pins) {
    const g: AppGroup = { key: keyOf(p.match), launch: p.launch, name: p.name, icon: p.icon, windows: [], pin: p };
    if (byKey.has(g.key)) g.key = keyOf(p.launch);
    byKey.set(g.key, g);
    groups.push(g);
  }
  for (const r of rows) {
    // Store apps (Settings, WhatsApp...) are known by their app id, not their program.
    const store = r.aumid?.includes("!") ? r.aumid : "";
    const exact = (store ? byKey.get(keyOf(store)) : undefined) ?? (r.path ? byKey.get(keyOf(r.path)) : undefined);
    // Shortcuts that start a launcher (Discord's Update.exe...) don't point at the real exe:
    // join the window to a pin whose name contains the program's name.
    const s = stem(r.path);
    const byName =
      exact ??
      (s.length >= 3 ? groups.find((g) => g.pin && !g.windows.length && g.name.toLowerCase().includes(s)) : undefined);
    let g = byName;
    if (!g) {
      const key = store ? keyOf(store) : r.path ? keyOf(r.path) : `hwnd:${r.hwnd}`;
      const launch = store ? `shell:AppsFolder\\${store}` : r.path;
      g = { key, launch, name: r.name || r.title, icon: r.iconPath, windows: [], pin: null };
      byKey.set(key, g);
      groups.push(g);
    }
    g.windows.push(r);
    if (!g.icon && r.iconPath) g.icon = r.iconPath;
  }
  const rank = (k: string) => {
    const i = order.indexOf(k);
    return i < 0 ? Number.MAX_SAFE_INTEGER : i;
  };
  const sorted = groups
    .map((g, i) => ({ g, i }))
    .sort((a, b) => rank(a.g.key) - rank(b.g.key) || a.i - b.i)
    .map((x) => x.g);
  const keys = sorted.map((g) => g.key);

  // ---- Drag to reorder (like the Windows taskbar) ----
  const els = useRef(new Map<string, HTMLButtonElement>());
  const drag = useRef<{ key: string; startX: number; x: number; moved: boolean; left: number } | null>(null);
  const [dragKey, setDragKey] = useState<string | null>(null);
  const dragKeyRef = useRef<string | null>(null);
  dragKeyRef.current = dragKey;
  const [dx, setDx] = useState(0);
  const suppressClick = useRef(false);
  const naturalLeft = (el: HTMLElement) => el.getBoundingClientRect().left - (drag.current?.moved ? dx : 0);
  useLayoutEffect(() => {
    // After a live reorder the dragged button moved to a new slot: keep it under the pointer.
    const d = drag.current;
    if (!d?.moved) return;
    const el = els.current.get(d.key);
    if (!el) return;
    const left = el.getBoundingClientRect().left - dx;
    if (left !== d.left) {
      d.startX += left - d.left;
      d.left = left;
      setDx(d.x - d.startX);
    }
  });
  const onDown = (e: React.PointerEvent<HTMLButtonElement>, key: string) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { key, startX: e.clientX, x: e.clientX, moved: false, left: naturalLeft(e.currentTarget) };
  };
  const onMove = (e: React.PointerEvent<HTMLButtonElement>) => {
    const d = drag.current;
    if (!d) return;
    d.x = e.clientX;
    if (!d.moved && Math.abs(e.clientX - d.startX) < 6) return;
    if (!d.moved) {
      d.moved = true;
      setDragKey(d.key);
    }
    setDx(e.clientX - d.startX);
    // The slot under the pointer: how many other buttons' centres are left of it.
    let idx = 0;
    for (const k of keys) {
      if (k === d.key) continue;
      const el = els.current.get(k);
      if (!el) continue;
      const r = el.getBoundingClientRect();
      if (r.left + r.width / 2 < e.clientX) idx++;
    }
    const cur = keys.indexOf(d.key);
    if (idx !== cur) {
      const next = keys.filter((k) => k !== d.key);
      next.splice(idx, 0, d.key);
      setOrder(next);
    }
  };
  const onUp = () => {
    const d = drag.current;
    drag.current = null;
    if (d?.moved) {
      suppressClick.current = true;
      localStorage.setItem(ORDER_KEY, JSON.stringify(keys));
      setOrder(keys);
    }
    setDragKey(null);
    setDx(0);
  };

  const click = async (g: AppGroup) => {
    if (suppressClick.current) {
      suppressClick.current = false;
      return;
    }
    if (!g.windows.length) {
      if (g.launch) void api.launch(g.launch).catch(() => {});
      return;
    }
    const front = g.windows.find((w) => w.active && !w.minimized);
    try {
      if (front && g.windows.length === 1) {
        // Click the app that's already in front: minimize it, like the Windows taskbar.
        await api.windowAction(front.hwnd, front.pid, "minimize");
      } else {
        // Several windows: bring the next one forward each click.
        const i = front ? (g.windows.indexOf(front) + 1) % g.windows.length : 0;
        const w = g.windows[i];
        await api.windowAction(w.hwnd, w.pid, "activate");
      }
    } catch {
      /* window closed meanwhile */
    }
    refresh();
  };

  // Rest the mouse on an open app: live previews of its windows (drawn by Windows).
  const hoverTimer = useRef<number | undefined>(undefined);
  const hoverIn = (g: AppGroup, el: HTMLElement) => {
    window.clearTimeout(hoverTimer.current);
    if (!g.windows.length) return;
    hoverTimer.current = window.setTimeout(() => {
      if (dragKeyRef.current) return;
      const r = el.getBoundingClientRect();
      const d = window.devicePixelRatio || 1;
      const box = [r.left, r.top, r.right, r.bottom].map((v) => Math.round(v * d)) as [number, number, number, number];
      void api.glassPreview(g.windows.map((w) => w.hwnd), box).catch(() => {});
    }, 450);
  };
  const hoverOff = (now: boolean) => {
    window.clearTimeout(hoverTimer.current);
    if (now) void api.glassPreview([], null).catch(() => {});
  };

  // Right-click: Windows' own taskbar menu for the app (recent files, tasks, pin/unpin...),
  // opened above our icon. If Windows has no button for it, our menu laid out the same way.
  const menu = async (g: AppGroup, el: HTMLElement) => {
    const names = [g.name, g.pin?.name ?? "", ...g.windows.map((w) => w.name), ...g.windows.map((w) => w.title)];
    const paths = [
      g.launch,
      g.pin?.match ?? "",
      g.pin?.launch ?? "",
      ...g.windows.map((w) => w.path),
      ...g.windows.map((w) => w.aumid ?? ""),
    ];
    const shown = await api.glassJumpList(names, paths, boxOf(el)).catch(() => false);
    if (shown) {
      jumpOpen.current = true;
      return;
    }
    const n = g.windows.length;
    const items = [
      ...(g.launch ? [{ id: "open", text: g.name, action: () => void api.launch(g.launch).catch(() => {}) }] : []),
      ...(n
        ? [
            { item: "Separator" as const },
            ...(g.windows[0]?.path
              ? [
                  {
                    id: "folder",
                    text: "Open file location",
                    action: () => {
                      const p = g.windows[0].path;
                      void api.openFolder(p.slice(0, Math.max(p.lastIndexOf("\\"), 0)) || p).catch(() => {});
                    },
                  },
                ]
              : []),
            {
              id: "endtask",
              text: "End task",
              action: () => {
                void api.endTask([...new Set(g.windows.map((w) => w.pid))]).catch(() => {});
                window.setTimeout(refresh, 600);
              },
            },
            {
              id: "close",
              text: n > 1 ? "Close all windows" : "Close window",
              action: () => {
                for (const w of g.windows) void api.windowAction(w.hwnd, w.pid, "close").catch(() => {});
                window.setTimeout(refresh, 400);
              },
            },
          ]
        : []),
    ];
    if (!items.length) return;
    const m = await Menu.new({ items });
    await m.popup();
  };

  return (
    <>
      {sorted.map((g) => {
        const active = g.windows.some((w) => w.active && !w.minimized);
        const open = g.windows.length > 0;
        const dragging = dragKey === g.key;
        return (
          <button
            key={g.key}
            ref={(el) => {
              if (el) els.current.set(g.key, el);
              else els.current.delete(g.key);
            }}
            className="snow-glass-btn snow-glass-app"
            data-active={active ? "yes" : undefined}
            data-open={open ? "yes" : undefined}
            data-dragging={dragging ? "yes" : undefined}
            style={dragging ? { transform: `translateX(${dx}px)` } : undefined}
            // Open apps show a live preview on hover; a tooltip would sit on top of it.
            title={g.windows.length ? undefined : g.name}
            aria-label={g.name}
            onPointerDown={(e) => {
              hoverOff(true);
              onDown(e, g.key);
            }}
            onPointerEnter={(e) => hoverIn(g, e.currentTarget)}
            onPointerLeave={() => hoverOff(false)}
            onPointerMove={onMove}
            onPointerUp={onUp}
            onPointerCancel={onUp}
            onClick={() => void click(g)}
            onContextMenu={(e) => {
              e.preventDefault();
              e.stopPropagation();
              void menu(g, e.currentTarget).catch(() => {});
            }}
          >
            {g.icon ? (
              <img src={convertFileSrc(g.icon)} className="snow-glass-icon" alt="" draggable={false} />
            ) : (
              <span className="snow-glass-letter">{g.name.slice(0, 1).toUpperCase()}</span>
            )}
          </button>
        );
      })}
    </>
  );
}

/** Right-click on empty bar space. */
export async function showBarMenu(backToTaskbar: () => void) {
  const m = await Menu.new({
    items: [
      { id: "taskmgr", text: "Task Manager", action: () => void api.launch("taskmgr.exe").catch(() => {}) },
      { id: "hub", text: "Snow's Widgets settings", action: () => void api.showHub() },
      { item: "Separator" },
      { id: "back", text: "Use the normal Windows taskbar", action: backToTaskbar },
    ],
  });
  await m.popup();
}

/** Hidden tray icons (^) and sound, like the right end of the Windows taskbar. */
export function GlassTray() {
  const net = useNetwork();
  return (
    <>
      <button
        className="snow-glass-btn snow-glass-small"
        data-overflow-btn
        title="Show hidden icons"
        aria-label="Show hidden icons"
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          const d = window.devicePixelRatio || 1;
          const box = [r.left, r.top, r.right, r.bottom].map((v) => Math.round(v * d)) as [number, number, number, number];
          void api.glassOverflow(box).catch(() => {});
        }}
      >
        <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
          <path d="M2 8l4-4 4 4" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      </button>
      <button
        className="snow-glass-btn snow-glass-quick"
        title={`${netLabel(net)} · Sound (scroll to change the volume)`}
        aria-label="Network and sound"
        onClick={(e) => void api.glassQuick(boxOf(e.currentTarget)).catch(() => {})}
        onWheel={(e) => void api.shellKey(e.deltaY < 0 ? "volup" : "voldown").catch(() => {})}
      >
        <NetIcon net={net} />
        <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
          <path d="M2 6h2.5L8 3v10L4.5 10H2z" fill="currentColor" />
          <path d="M10.5 5.5a3.5 3.5 0 010 5M12.3 3.7a6 6 0 010 8.6" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
        </svg>
      </button>
    </>
  );
}

type Net = { kind: "wifi" | "ethernet" | "none"; signal: number };
const netLabel = (n: Net | null) =>
  !n ? "Network" : n.kind === "wifi" ? `Wi-Fi (${n.signal}%)` : n.kind === "ethernet" ? "Ethernet" : "Not connected";

/** The connection Windows is using, checked every few seconds. */
function useNetwork() {
  const [net, setNet] = useState<Net | null>(null);
  useEffect(() => {
    const load = () =>
      void api
        .glassNetwork()
        .then((n) => setNet((old) => (old?.kind === n.kind && old.signal === n.signal ? old : n)))
        .catch(() => {});
    load();
    const t = window.setInterval(load, 5000);
    return () => window.clearInterval(t);
  }, []);
  return net;
}

/** Wi-Fi bars (by signal), an Ethernet screen, or a crossed-out globe when offline. */
function NetIcon({ net }: { net: Net | null }) {
  if (net?.kind === "ethernet") {
    return (
      <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
        <rect x="1.5" y="2.5" width="13" height="8.5" rx="1.3" fill="none" stroke="currentColor" strokeWidth="1.3" />
        <path d="M5.5 14h5M8 11v3" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
      </svg>
    );
  }
  if (net?.kind === "none") {
    return (
      <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
        <circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" strokeWidth="1.3" />
        <path d="M2 8h12M8 2c-2.2 2.4-2.2 9.6 0 12M8 2c2.2 2.4 2.2 9.6 0 12" fill="none" stroke="currentColor" strokeWidth="1.1" />
        <path d="M3 13L13 3" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
      </svg>
    );
  }
  // Wi-Fi (also while the first check runs): arcs light up with the signal.
  const s = net?.signal ?? 100;
  const lit = s >= 75 ? 3 : s >= 50 ? 2 : s >= 25 ? 1 : 0;
  const arc = (i: number) => ({ opacity: i <= lit ? 1 : 0.32 });
  return (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <circle cx="8" cy="13" r="1.4" fill="currentColor" />
      <path d="M5.3 10.4a3.8 3.8 0 015.4 0" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" style={arc(1)} />
      <path d="M3.2 8.2a6.8 6.8 0 019.6 0" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" style={arc(2)} />
      <path d="M1.2 6a9.7 9.7 0 0113.6 0" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" style={arc(3)} />
    </svg>
  );
}

/** Time and date, like the Windows clock; click for the calendar and notifications. */
export function GlassClock() {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const t = window.setInterval(() => setNow(new Date()), 10_000);
    return () => window.clearInterval(t);
  }, []);
  return (
    <button
      className="snow-glass-btn snow-glass-clock"
      title={now.toLocaleDateString(undefined, { dateStyle: "full" })}
      onClick={() => void api.shellKey("notify").catch(() => {})}
    >
      <span>{now.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}</span>
      <span>{now.toLocaleDateString(undefined, { year: "numeric", month: "2-digit", day: "2-digit" })}</span>
    </button>
  );
}

/**
 * Tells the app where the dock's pills are, so auto-hide can show only them (the rest of the
 * strip is cut away and clicks there reach the window below).
 */
export function GlassRegion() {
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const bar = ref.current?.parentElement;
    if (!bar) return;
    let last = "";
    const pills = () => [...bar.querySelectorAll<HTMLElement>(":scope > .snow-glass-pill")];
    const send = () => {
      const dpr = window.devicePixelRatio || 1;
      const rects = pills().map((p) => {
        const r = p.getBoundingClientRect();
        return [
          Math.floor(r.left * dpr),
          Math.floor(r.top * dpr),
          Math.ceil(r.right * dpr),
          Math.ceil(r.bottom * dpr),
        ] as [number, number, number, number];
      });
      const key = JSON.stringify(rects);
      if (key === last) return;
      last = key;
      void api.glassRegion(rects).catch(() => {});
    };
    const ro = new ResizeObserver(send);
    const watch = () => {
      ro.disconnect();
      ro.observe(bar);
      pills().forEach((p) => ro.observe(p));
      send();
    };
    const mo = new MutationObserver(watch);
    mo.observe(bar, { childList: true });
    watch();
    // Widgets change width as their text changes; a slow check catches anything missed.
    const t = window.setInterval(send, 2000);
    return () => {
      ro.disconnect();
      mo.disconnect();
      window.clearInterval(t);
    };
  }, []);
  return <span ref={ref} hidden />;
}
