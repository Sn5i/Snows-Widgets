import { Snowflake } from "./Snowflake";

/** On/off switch: a snowflake knob slides across; blue track when on, grey when off. */
export function SnowSwitch({
  checked,
  onChange,
  label,
  disabled,
  className = "",
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: string;
  disabled?: boolean;
  className?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      className={`snow-switch ${className}`}
      data-on={checked ? "yes" : undefined}
      onClick={() => onChange(!checked)}
    >
      <span className="snow-switch-knob">
        <Snowflake size={14} />
      </span>
    </button>
  );
}
