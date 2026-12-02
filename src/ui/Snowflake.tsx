/** A six-armed snowflake, drawn smooth (used by the spinner and the switch knob). */
export function Snowflake({ size = 18, className }: { size?: number; className?: string }) {
  const arm = "M12 2v20M12 5l-2.5-2.5M12 5l2.5-2.5M12 19l-2.5 2.5M12 19l2.5 2.5";
  return (
    <svg
      className={className}
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.9}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {[0, 60, 120].map((r) => (
        <path key={r} d={arm} transform={`rotate(${r} 12 12)`} />
      ))}
    </svg>
  );
}
