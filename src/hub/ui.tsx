// Small building blocks shared by every Home page screen, so all pages look the same.
import type { ReactNode } from "react";
import { SnowSwitch } from "../ui";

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
  // v0.9: the Snow switch (snowflake knob, blue when on).
  return <SnowSwitch checked={checked} onChange={onChange} disabled={disabled} label={label ?? ""} />;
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
