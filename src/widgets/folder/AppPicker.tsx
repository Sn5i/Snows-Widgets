import { useCallback, useEffect, useMemo, useState } from "react";
import { api } from "../../lib/api";
import type { ScannedApp } from "../../lib/types";
import type { FolderApp } from "./types";
import AppIcon from "./AppIcon";
import { newId } from "./utils";

// Remember the last scan so re-opening the picker is instant.
let cache: ScannedApp[] | null = null;

const toApp = (s: ScannedApp): FolderApp => ({
  id: newId(),
  name: s.name,
  target: s.target,
  kind: "file",
  iconPath: s.iconPath,
  admin: false,
});

/** Browse every app installed on this PC (Start Menu + Store apps) and tick the ones to add. */
export default function AppPicker({
  existing,
  onAdd,
  onClose,
}: {
  existing: FolderApp[];
  onAdd: (apps: FolderApp[]) => void;
  onClose: () => void;
}) {
  const [apps, setApps] = useState<ScannedApp[] | null>(cache);
  const [error, setError] = useState("");
  const [q, setQ] = useState("");
  const [sel, setSel] = useState<Set<string>>(new Set());

  const scan = useCallback(() => {
    setApps(null);
    setError("");
    api
      .scanApps()
      .then((a) => {
        cache = a;
        setApps(a);
      })
      .catch((e) => {
        setError(String(e));
        setApps([]);
      });
  }, []);

  useEffect(() => {
    if (!cache) scan();
  }, [scan]);

  const have = useMemo(() => new Set(existing.map((a) => a.target.toLowerCase())), [existing]);
  const list = useMemo(() => {
    const term = q.trim().toLowerCase();
    return (apps ?? []).filter((a) => !term || a.name.toLowerCase().includes(term));
  }, [apps, q]);

  const toggle = (t: string) =>
    setSel((s) => {
      const n = new Set(s);
      if (n.has(t)) n.delete(t);
      else n.add(t);
      return n;
    });

  const add = () => {
    const chosen = (apps ?? []).filter((a) => sel.has(a.target)).map(toApp);
    if (chosen.length) onAdd(chosen);
    onClose();
  };

  return (
    <div className="fixed inset-0 z-[60] flex items-center justify-center bg-black/70 p-6">
      <div className="flex max-h-full w-full max-w-3xl flex-col rounded-2xl border border-zinc-800 bg-zinc-900 shadow-2xl">
        <div className="flex items-center gap-3 border-b border-zinc-800 p-4">
          <h2 className="text-base font-semibold">Add installed apps</h2>
          <input
            autoFocus
            value={q}
            onChange={(e) => setQ(e.target.value)}
            placeholder="Search apps…"
            className="ml-2 flex-1 rounded-lg bg-zinc-800 px-3 py-2 text-sm outline-none ring-violet-500 focus:ring-1"
          />
          <button
            onClick={scan}
            className="rounded-lg bg-zinc-800 px-3 py-2 text-xs text-zinc-300 hover:bg-zinc-700"
          >
            Rescan
          </button>
        </div>

        <div className="hub-scroll min-h-[320px] flex-1 overflow-y-auto p-3">
          {apps === null ? (
            <div className="flex h-72 flex-col items-center justify-center gap-2 text-sm text-zinc-400">
              <div className="h-6 w-6 animate-spin rounded-full border-2 border-zinc-600 border-t-violet-500" />
              Scanning your PC for apps…
              <span className="text-xs text-zinc-500">The first scan can take 10–30 seconds.</span>
            </div>
          ) : list.length === 0 ? (
            <div className="flex h-72 items-center justify-center text-sm text-zinc-500">
              {error || "No apps found."}
            </div>
          ) : (
            <ul className="grid grid-cols-2 gap-1.5 sm:grid-cols-3">
              {list.map((a) => {
                const added = have.has(a.target.toLowerCase());
                const on = sel.has(a.target);
                return (
                  <li key={a.target}>
                    <button
                      disabled={added}
                      onClick={() => toggle(a.target)}
                      className={`flex w-full items-center gap-2.5 rounded-lg p-2 text-left transition ${
                        added
                          ? "opacity-40"
                          : on
                            ? "bg-violet-600/30 ring-1 ring-violet-400"
                            : "bg-zinc-800/60 hover:bg-zinc-800"
                      }`}
                    >
                      <span className="flex h-9 w-9 shrink-0 items-center justify-center">
                        <AppIcon
                          app={{
                            id: a.target,
                            name: a.name,
                            target: a.target,
                            kind: "file",
                            iconPath: a.iconPath,
                          }}
                          size={30}
                        />
                      </span>
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-[13px]">{a.name}</span>
                        {added && <span className="text-[10px] text-zinc-500">Already in folder</span>}
                      </span>
                      {on && <span className="text-violet-300">✓</span>}
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </div>

        <div className="flex items-center justify-between border-t border-zinc-800 p-4">
          <span className="text-xs text-zinc-500">
            {apps ? `${apps.length} apps found` : ""}
            {sel.size > 0 ? ` · ${sel.size} selected` : ""}
          </span>
          <div className="flex gap-2">
            <button onClick={onClose} className="rounded-lg bg-zinc-800 px-4 py-2 text-sm hover:bg-zinc-700">
              Cancel
            </button>
            <button
              onClick={add}
              disabled={sel.size === 0}
              className="rounded-lg bg-violet-600 px-4 py-2 text-sm font-medium hover:bg-violet-500 disabled:opacity-40"
            >
              Add selected{sel.size ? ` (${sel.size})` : ""}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
