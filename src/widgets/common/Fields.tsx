import type { ReactNode } from "react";
import { glassStyle, widgetLook } from "../../lib/glass";
import type { LookConfig } from "./look";

export function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="space-y-3">
      <h3 className="text-xs font-semibold uppercase tracking-wide text-zinc-500">{title}</h3>
      {children}
    </section>
  );
}

export function Check({
  label,
  hint,
  checked,
  onChange,
}: {
  label: string;
  /** Optional explanation shown under the label. */
  hint?: string;
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <label className="flex items-center justify-between gap-3 text-sm text-zinc-300">
      <span>
        {label}
        {hint && <span className="block text-xs text-zinc-500">{hint}</span>}
      </span>
      <input
        type="checkbox"
        checked={checked}
        onChange={(e) => onChange(e.target.checked)}
        className="h-4 w-4 accent-violet-500"
      />
    </label>
  );
}

export function TextField({
  label,
  value,
  onChange,
  placeholder,
  wide,
}: {
  label: string;
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  wide?: boolean;
}) {
  return (
    <label className="flex items-center justify-between gap-3 text-sm text-zinc-300">
      {label}
      <input
        value={value}
        placeholder={placeholder}
        onChange={(e) => onChange(e.target.value)}
        className={`${wide ? "w-72" : "w-56"} rounded-md bg-zinc-800 px-3 py-1.5 text-sm outline-none ring-violet-500 focus:ring-1`}
      />
    </label>
  );
}

function ColorField({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string;
  onChange: (v: string) => void;
}) {
  return (
    <label className="flex items-center justify-between gap-3 text-sm text-zinc-300">
      {label}
      <span className="flex items-center gap-2">
        <input
          type="text"
          value={value}
          onChange={(e) => onChange(e.target.value)}
          className="w-24 rounded-md bg-zinc-800 px-2 py-1 text-xs text-zinc-200 outline-none"
        />
        <input
          type="color"
          value={/^#[0-9a-f]{6}$/i.test(value) ? value : "#000000"}
          onChange={(e) => onChange(e.target.value)}
          className="h-8 w-10 cursor-pointer rounded bg-transparent"
        />
      </span>
    </label>
  );
}

/** Colour / glass / glow / outline controls for any LookConfig-based widget. */
export function LookFields({
  config,
  set,
}: {
  config: LookConfig;
  set: (patch: Partial<LookConfig>) => void;
}) {
  // Folded away: most people keep the theme's look.
  return (
    <details className="snow-more" open={config.customLook === true}>
      <summary>Look</summary>
      <div className="snow-more-body space-y-3">
      <Check
        label="Customize this widget"
        checked={config.customLook === true}
        onChange={(v) => set({ customLook: v })}
      />
      {config.customLook && (
        <button type="button" className="snow-action" onClick={() => set({ customLook: false })}>
          Restore to theme
        </button>
      )}
      {!config.customLook && (
        <p className="text-xs opacity-70">
          Following the current theme. Enable customization to edit this widget only.
        </p>
      )}
      {config.customLook && (
        <>
          <ColorField label="Background" value={config.bg} onChange={(v) => set({ bg: v })} />
          <ColorField label="Border" value={config.border} onChange={(v) => set({ border: v })} />
          <ColorField label="Text" value={config.text} onChange={(v) => set({ text: v })} />
          <ColorField
            label="Accent"
            value={config.accent || config.border}
            onChange={(v) => set({ accent: v })}
          />
          <label className="flex items-center justify-between gap-3 text-sm text-zinc-300">
            Glass opacity
            <span className="flex items-center gap-2">
              <input
                type="range"
                min={0.05}
                max={1}
                step={0.05}
                value={config.opacity}
                onChange={(e) => set({ opacity: Number(e.target.value) })}
                className="w-40 accent-violet-500"
              />
              <span className="w-10 text-right text-xs text-zinc-400">
                {Math.round(config.opacity * 100)}%
              </span>
            </span>
          </label>
          <Check
            label="No border (flush with the taskbar)"
            checked={!!config.noBorder}
            onChange={(v) => set({ noBorder: v })}
          />
          <Check label="Glow" checked={!!config.glowEnabled} onChange={(v) => set({ glowEnabled: v })} />
          {config.glowEnabled && (
            <label className="flex items-center justify-between gap-3 text-sm">
              Glow strength
              <input
                type="range"
                min={1}
                max={28}
                value={config.glow || 10}
                onChange={(e) => set({ glow: Number(e.target.value) })}
              />
            </label>
          )}
        </>
      )}
      <div
        style={{ ...widgetLook(config), ...glassStyle(config, 0, true) }}
        className="rounded-md p-3 text-sm"
      >
        <span>Widget appearance preview</span>
        <span style={{ color: "var(--snow-widget-accent)" }} className="ml-3 font-semibold">
          ❄ 12%
        </span>
      </div>
      </div>
    </details>
  );
}
