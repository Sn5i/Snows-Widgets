// Small building blocks shared by every Home page screen, so all pages look the same.
import type { ReactNode } from "react";

export function Toggle({
  checked,
  onChange,
  disabled = false,
  label,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  disabled?: boolean;
  label?: string;
}) {
  return (
    <button
      role="switch"
      disabled={disabled}
      type="button"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
      className={`relative h-6 w-11 shrink-0 rounded-full transition ${checked ? "bg-violet-600" : "bg-zinc-700"}`}
    >
      <span
        className={`absolute top-0.5 h-5 w-5 rounded-full bg-white transition-all ${
          checked ? "left-[22px]" : "left-0.5"
        }`}
      />
    </button>
  );
}

/** One setting: title and hint on the left, the control on the right. */
export function Row({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <div className="snow-setting-row py-3">
      <div>
        <div className="text-sm text-zinc-100">{title}</div>
        {hint && <div className="text-xs text-zinc-500">{hint}</div>}
      </div>
      {children}
    </div>
  );
}

/** A titled card holding a group of settings rows. Every page section uses this. */
export function PageCard({
  id,
  title,
  hint,
  action,
  children,
}: {
  id?: string;
  title: string;
  hint?: string;
  action?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section id={id} className="snow-card scroll-mt-16 space-y-1">
      <div className="flex items-start justify-between gap-3">
        <div>
          <h2 className="snow-display text-lg">{title}</h2>
          {hint && <p className="text-xs text-zinc-500">{hint}</p>}
        </div>
        {action}
      </div>
      <div className="divide-y divide-zinc-800">{children}</div>
    </section>
  );
}
