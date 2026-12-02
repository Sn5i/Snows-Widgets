import { Snowflake } from "./Snowflake";

/** Loading: a spinning snowflake (still, with its label, when animations are off). */
export function SnowSpinner({ size = 20, label = "Loading…" }: { size?: number; label?: string }) {
  return (
    <span className="snow-spinner" role="status" aria-label={label}>
      <Snowflake size={size} />
    </span>
  );
}
