import { useEffect, useRef, type ReactNode } from "react";
import { api } from "../../lib/api";
import { glassStyle } from "../../lib/glass";
import type { LookConfig } from "./look";

/** Glass panel used as the body of hover popups; closes when the cursor leaves it. */
export default function Panel({
  config,
  children,
  className = "",
}: {
  config: LookConfig;
  children: ReactNode;
  className?: string;
}) {
  const t = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(t.current), []);
  return (
    <div
      className={`flex h-full w-full flex-col snow-popup rounded-md p-3 ${className}`}
      style={glassStyle({ ...config, glowEnabled: false, noBorder: false }, 0.94, true)}
      onMouseEnter={() => window.clearTimeout(t.current)}
      onMouseLeave={() => {
        window.clearTimeout(t.current);
        if (new URLSearchParams(window.location.search).get("view") === "companion") return;
        t.current = window.setTimeout(() => void api.popupCloseIfAway().catch(() => {}), 300);
      }}
    >
      {children}
    </div>
  );
}
