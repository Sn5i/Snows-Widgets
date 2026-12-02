import type { HTMLAttributes } from "react";

/**
 * Dark grey card with a thin lighter rim and a soft glow from the top-left. `interactive`:
 * on hover two opposite corners round out and it grows a little, slowly.
 */
export function SnowCard({
  interactive,
  className = "",
  ...rest
}: HTMLAttributes<HTMLDivElement> & { interactive?: boolean }) {
  return <div className={`snow-card ${interactive ? "snow-card-hover" : ""} ${className}`} {...rest} />;
}
