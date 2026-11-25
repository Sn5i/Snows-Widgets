import { useState } from "react";
import { api } from "../lib/api";
import type { WidgetInstance } from "../lib/types";

interface Theme {
  name: string;
  bg: string;
  border: string;
  text: string;
  accent: string;
  opacity: number;
  glowEnabled: boolean;
  noBorder: boolean;
}

const BUILTIN: Theme[] = [
  {
    name: "Dark glass",
    bg: "#0f172a",
    border: "#38bdf8",
    text: "#e2e8f0",
    accent: "#7dd3fc",
    opacity: 0.55,
    glowEnabled: false,
    noBorder: false,
  },
  {
    name: "Flush dark",
    bg: "#202020",
    border: "#202020",
    text: "#f5f5f5",
    accent: "#93c5fd",
    opacity: 0.85,
    glowEnabled: false,
    noBorder: true,
  },
  {
    name: "Frosted light",
    bg: "#f1f5f9",
    border: "#94a3b8",
    text: "#0f172a",
    accent: "#2563eb",
    opacity: 0.7,
    glowEnabled: false,
    noBorder: false,
  },
  {
    name: "Neon violet",
    bg: "#1e1b2e",
    border: "#8b5cf6",
    text: "#ffffff",
    accent: "#c4b5fd",
    opacity: 0.6,
    glowEnabled: true,
    noBorder: false,
  },
  {
    name: "Neon green",
    bg: "#06201a",
    border: "#34d399",
    text: "#d1fae5",
    accent: "#6ee7b7",
    opacity: 0.6,
    glowEnabled: true,
    noBorder: false,
  },
  {
    name: "Sunset",
    bg: "#2a1215",
    border: "#fb923c",
    text: "#fff7ed",
    accent: "#fdba74",
    opacity: 0.6,
    glowEnabled: false,
    noBorder: false,
  },
];

const KEY = "snow-widgets-themes";

function loadCustom(): Theme[] {
  try {
    return JSON.parse(localStorage.getItem(KEY) || "[]");
  } catch {
    return [];
  }
}

export default function Themes({ widgets }: { widgets: WidgetInstance[] }) {
  const [custom, setCustom] = useState<Theme[]>(loadCustom);
  const [name, setName] = useState("");
  const [from, setFrom] = useState("");
  const selected = widgets.find((w) => w.id === from) ?? widgets[0];
  const [applying, setApplying] = useState(false);
  const [status, setStatus] = useState("");

  const apply = async (t: Theme) => {
    if (applying || !widgets.length) return;
    setApplying(true);
    setStatus("");
    try {
      const { name: themeName, ...look } = t;
      for (const w of widgets) {
        await api.updateWidget(w.id, undefined, { ...w.config, ...look, customLook: true });
      }
      setStatus(`Applied ${themeName} to all widgets.`);
    } catch (error) {
      setStatus(`Could not finish applying the theme. ${String(error)}`);
    } finally {
      setApplying(false);
    }
  };

  const saveCurrent = () => {
    const w = selected;
    if (!w || !name.trim()) return;
    const c = w.config ?? {};
    const t: Theme = {
      name: name.trim(),
      bg: c.bg,
      border: c.border,
      text: c.text,
      accent: c.accent ?? c.border,
      opacity: c.opacity,
      glowEnabled: c.glowEnabled !== false,
      noBorder: !!c.noBorder,
    };
    const next = [...custom.filter((x) => x.name !== t.name), t];
    setCustom(next);
    try {
      localStorage.setItem(KEY, JSON.stringify(next));
    } catch {
      /* ignore */
    }
    setName("");
  };

  const remove = (n: string) => {
    const next = custom.filter((x) => x.name !== n);
    setCustom(next);
    try {
      localStorage.setItem(KEY, JSON.stringify(next));
    } catch {
      /* ignore */
    }
  };

  const Chip = ({ t, del }: { t: Theme; del?: boolean }) => (
    <span className="flex items-stretch overflow-hidden rounded-lg border border-zinc-700">
      <button
        onClick={() => void apply(t)}
        disabled={applying || !widgets.length}
        className="flex items-center gap-2 px-3 py-2 text-sm hover:bg-zinc-800"
        title="Apply to all widgets"
      >
        <span
          className="h-4 w-4 rounded"
          style={{ background: t.bg, outline: t.noBorder ? "none" : `2px solid ${t.border}` }}
        />
        {t.name}
      </button>
      {del && (
        <button
          onClick={() => remove(t.name)}
          aria-label={`Delete theme ${t.name}`}
          className="px-2 text-zinc-500 hover:text-red-400"
        >
          ✕
        </button>
      )}
    </span>
  );

  return (
    <section id="settings-themes" className="space-y-3 scroll-mt-16">
      <h2 className="text-sm font-semibold uppercase tracking-wide text-zinc-500">Themes</h2>
      <div className="space-y-3 rounded-2xl border border-zinc-800 bg-zinc-900/60 p-5">
        <p className="text-xs text-zinc-500">
          One click restyles every widget at once (colors, glass, glow and border).
        </p>
        <div className="flex flex-wrap gap-2">
          {BUILTIN.map((t) => (
            <Chip key={t.name} t={t} />
          ))}
          {custom.map((t) => (
            <Chip key={t.name} t={t} del />
          ))}
        </div>
        {status && (
          <p role="status" className="text-sm">
            {status}
          </p>
        )}
        {widgets.length > 0 && (
          <div className="flex flex-wrap items-center gap-2 border-t border-zinc-800 pt-3">
            <span className="text-xs text-zinc-500">Save the look of</span>
            <select
              aria-label="Widget to save as a theme"
              value={selected?.id ?? ""}
              onChange={(e) => setFrom(e.target.value)}
              className="rounded-md bg-zinc-800 px-2 py-1.5 text-sm outline-none"
            >
              {widgets.map((w) => (
                <option key={w.id} value={w.id}>
                  {w.name}
                </option>
              ))}
            </select>
            <input
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="Theme name"
              aria-label="Theme name"
              className="w-40 rounded-md bg-zinc-800 px-3 py-1.5 text-sm outline-none"
            />
            <button onClick={saveCurrent} disabled={!name.trim() || applying} className="snow-action">
              Save theme
            </button>
          </div>
        )}
      </div>
    </section>
  );
}
