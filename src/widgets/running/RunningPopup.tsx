import { useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { api } from "../../lib/api";
import type { AppWindow } from "../../lib/types";
import type { PopupProps } from "../types";
import type { RunningConfig } from "./types";
import Panel from "../common/Panel";
import StdMenu from "../common/StdMenu";

let previewSequence = 0;
const nextSequence = () => (previewSequence = Math.max(previewSequence + 1, Date.now() * 1000));
export default function RunningPopup({ instance, kind, close }: PopupProps<RunningConfig>) {
  const [rows, setRows] = useState<AppWindow[] | null>(null);
  const [query, setQuery] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [selected, setSelected] = useState<{ hwnd: string; pid: number; title: string } | null>(null);
  const [previewError, setPreviewError] = useState("");
  const previewBox = useRef<HTMLDivElement>(null);
  const previewRow =
    selected && rows?.find((r) => r.hwnd === selected.hwnd && r.pid === selected.pid && !r.minimized);
  const previewKey = previewRow ? `${previewRow.hwnd}:${previewRow.pid}` : "";
  useEffect(() => {
    if (!previewKey || !selected || kind === "menu" || instance.config.showPreviews === false) return;
    let dead = false;
    let observer: ResizeObserver | undefined;
    let frame = 0;
    let lastRect = "";
    const update = () => {
      const box = previewBox.current;
      if (!box) return;
      const q = box.getBoundingClientRect();
      if (q.width < 32 || q.height < 32) return;
      const key = [q.x, q.y, q.width, q.height].map((v) => v.toFixed(1)).join(",");
      if (key === lastRect) return;
      lastRect = key;
      setPreviewError("");
      void api
        .windowPreview(
          { hwnd: selected.hwnd, pid: selected.pid, rect: [q.x, q.y, q.width, q.height] },
          nextSequence(),
        )
        .catch((e) => {
          if (!dead) setPreviewError(String(e));
        });
    };
    frame = requestAnimationFrame(() => {
      if (dead) return;
      update();
      if (previewBox.current) {
        observer = new ResizeObserver(update);
        observer.observe(previewBox.current);
      }
    });
    return () => {
      dead = true;
      cancelAnimationFrame(frame);
      observer?.disconnect();
      void api.windowPreview(null, nextSequence()).catch(() => {});
    };
  }, [previewKey, selected, kind, instance.config.showPreviews]);
  useEffect(() => {
    if (kind === "menu") return;
    let alive = true,
      pending = false;
    const load = async () => {
      if (pending) return;
      pending = true;
      try {
        const v = await api.runningWindows();
        if (alive) setRows(v);
      } catch (e) {
        if (alive) setError(String(e));
      } finally {
        pending = false;
      }
    };
    void load();
    const timer = window.setInterval(load, 2500);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, [kind]);
  if (kind === "menu") return <StdMenu instance={instance} close={close} editLabel="Appearance…" />;
  const groups = new Map<string, AppWindow[]>();
  for (const r of rows ?? []) {
    if (!`${r.name} ${r.title}`.toLowerCase().includes(query.trim().toLowerCase())) continue;
    const k = r.path ? r.path.toLowerCase() : `pid:${r.pid}`;
    groups.set(k, [...(groups.get(k) ?? []), r]);
  }
  const act = async (r: AppWindow, action: "activate" | "minimize" | "close") => {
    if (busy) return;
    setSelected(null);
    setBusy(true);
    setError("");
    try {
      await api.windowAction(r.hwnd, r.pid, action);
      if (action === "activate") close();
      else setRows(await api.runningWindows());
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Panel config={instance.config}>
      <div className="mb-2 flex items-center justify-between">
        <span className="snow-display text-sm">Running apps</span>
        <span className="text-xs opacity-60">{rows?.length ?? "…"} windows</span>
      </div>
      {kind !== "companion" && (
        <input
          className="snow-search mb-2"
          placeholder="Search apps or windows…"
          aria-label="Search running windows"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      )}
      {error && (
        <div role="status" className="mb-1 break-words text-xs text-amber-400">
          {error}
        </div>
      )}
      <div className="hub-scroll min-h-0 flex-1 space-y-2 overflow-y-auto">
        {rows === null && <div className="p-3 text-xs opacity-60">Looking for windows…</div>}
        {rows !== null && groups.size === 0 && (
          <div className="p-3 text-xs opacity-60">No matching windows.</div>
        )}
        {Array.from(groups.entries()).map(([key, items]) => (
          <section key={key} className="rounded-md border border-snow-ink/10 p-1.5">
            <div className="flex items-center gap-2 px-1 py-1">
              <span className="flex h-6 w-6 items-center justify-center">
                {items[0].iconPath ? (
                  <img src={convertFileSrc(items[0].iconPath)} width={24} height={24} alt="" />
                ) : (
                  "▣"
                )}
              </span>
              <span className="min-w-0 flex-1 truncate text-sm font-semibold" title={items[0].path}>
                {items[0].name}
              </span>
              <span className="text-xs opacity-60">{items.length}</span>
            </div>
            {items.map((r) => (
              <div key={r.hwnd} className="flex items-center gap-1 rounded-md hover:bg-snow-ink/10">
                <button
                  disabled={busy}
                  onClick={() => void act(r, "activate")}
                  title={r.title}
                  className="snow-widget-row flex min-w-0 flex-1 items-center gap-2 px-2 py-2 text-left text-xs"
                >
                  <span
                    className={`h-2 w-2 shrink-0 rounded-full ${r.active ? "snow-active-dot bg-emerald-400" : "bg-snow-ink/20"}`}
                  />
                  <span className="min-w-0 flex-1 truncate">{r.title}</span>
                  <span className="opacity-65 shrink-0">
                    {r.minimized ? "Minimized" : r.active ? "Active" : "Open"}
                  </span>
                </button>
                {instance.config.showPreviews !== false && (
                  <button
                    disabled={busy || r.minimized}
                    aria-pressed={selected?.hwnd === r.hwnd}
                    title={r.minimized ? "Preview unavailable while minimized" : "Toggle live window preview"}
                    aria-label={`Preview ${r.title}`}
                    onClick={() =>
                      setSelected((old) =>
                        old?.hwnd === r.hwnd ? null : { hwnd: r.hwnd, pid: r.pid, title: r.title },
                      )
                    }
                    className="snow-widget-row h-7 w-7 shrink-0 rounded-md disabled:opacity-30"
                  >
                    ▧
                  </button>
                )}
                <button
                  disabled={busy}
                  title={r.minimized ? "Restore window" : "Minimize window"}
                  aria-label={r.minimized ? "Restore window" : "Minimize window"}
                  onClick={() => void act(r, r.minimized ? "activate" : "minimize")}
                  className="snow-widget-row h-7 w-7 shrink-0 rounded-md"
                >
                  {r.minimized ? "▣" : "−"}
                </button>
                <button
                  disabled={busy}
                  title={`Close ${r.title}`}
                  aria-label={`Close ${r.title}`}
                  onClick={() => void act(r, "close")}
                  className="snow-widget-row h-7 w-7 rounded-md hover:bg-red-500/70"
                >
                  ×
                </button>
              </div>
            ))}
          </section>
        ))}
      </div>
      {selected && instance.config.showPreviews !== false && (
        <section className="mt-2 flex shrink-0 flex-col rounded border border-snow-ink/15 p-1.5">
          <div className="flex items-center justify-between gap-2 text-xs">
            <span className="min-w-0 truncate" title={selected.title}>
              {selected.title}
            </span>
            <button
              className="h-6 w-6 rounded hover:bg-snow-ink/15"
              aria-label="Close preview"
              onClick={() => setSelected(null)}
            >
              ×
            </button>
          </div>
          <div
            ref={previewBox}
            className="flex h-[112px] w-full items-center justify-center overflow-hidden rounded bg-snow-ink/5 text-center text-xs opacity-80"
          >
            {!previewRow
              ? "Preview unavailable"
              : previewError || "Windows live preview (unavailable if protected)"}
          </div>
        </section>
      )}
    </Panel>
  );
}
