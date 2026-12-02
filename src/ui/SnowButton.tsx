import type { ButtonHTMLAttributes } from "react";

/** Chunky 3D button: light top/left bevel, dark bottom/right, sinks 4 px when pressed. */
export function SnowButton({
  variant = "plain",
  className = "",
  type = "button",
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: "primary" | "plain" | "danger" }) {
  return <button type={type} className={`snow-btn snow-btn-${variant} ${className}`} {...rest} />;
}
