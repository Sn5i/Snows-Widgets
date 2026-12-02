import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import type { Monitor } from "../../lib/types";

export function useMonitors(): Monitor[] {
  const [m, setM] = useState<Monitor[]>([]);
  useEffect(() => {
    let dead = false;
    api
      .listMonitors()
      .then((v) => !dead && setM(Array.isArray(v) ? v : []))
      .catch(() => {});
    return () => {
      dead = true;
    };
  }, []);
  return m;
}

/** Toggle buttons, one per screen. `emptyMeansAll` shows "nothing selected" as everything selected. */
export default function MonitorChips({
  monitors,
  selected,
  onChange,
  emptyMeansAll,
  single,
}: {
  monitors: Monitor[];
  selected: number[];
  onChange: (v: number[]) => void;
  emptyMeansAll: boolean;
  single?: boolean;
}) {
  if (monitors.length === 0) return <span className="text-[11px] opacity-60">Looking for screens…</span>;
  const primary = monitors.find((m) => m.primary)?.index ?? 0;
  const effective = selected.length ? selected : emptyMeansAll ? monitors.map((m) => m.index) : [primary];

  const toggle = (i: number) => {
    if (single) return onChange([i]);
    const has = effective.includes(i);
    const next = has ? effective.filter((x) => x !== i) : [...effective, i];
    if (next.length === 0) return; // keep at least one
    onChange(next.length === monitors.length && emptyMeansAll ? [] : next);
  };

  return (
    <div className="flex flex-wrap gap-1.5">
      {monitors.map((m) => {
        const on = effective.includes(m.index);
        return (
          <button
            key={m.index}
            onClick={() => toggle(m.index)}
            title={`Screen ${m.number || m.index + 1}: ${m.w}×${m.h}${m.primary ? " · main" : ""}`}
            className={`rounded-md px-2.5 py-1 text-[12px] transition ${
              on ? "bg-snow-ink/30 font-semibold" : "bg-snow-ink/10 opacity-70 hover:opacity-100"
            }`}
          >
            {m.number || m.index + 1}
            {m.primary ? "★" : ""}
          </button>
        );
      })}
      {!single && monitors.length > 1 && (
        <button
          onClick={() => onChange([])}
          className="rounded-md bg-snow-ink/10 px-2 py-1 text-[11px] opacity-70 hover:opacity-100"
        >
          {emptyMeansAll ? "All" : "Main"}
        </button>
      )}
    </div>
  );
}
