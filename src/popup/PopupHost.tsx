import { widgetLook } from "../lib/glass";
import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/api";
import { useAppState } from "../lib/store";
import { registry } from "../widgets/registry";

interface Req {
  id: string;
  kind: string;
  up: boolean;
  rename: boolean;
  nonce: number;
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/**
 * Content of the single shared popup window. Rust positions and shows the window; this
 * component renders whichever widget asked for it and handles the in/out animation.
 * Content stays invisible until Rust reports the window is actually on screen.
 */
export default function PopupHost() {
  const state = useAppState();
  const [req, setReq] = useState<Req | null>(null);
  const [phase, setPhase] = useState<"hidden" | "in" | "out">("hidden");
  const closing = useRef(false);

  const close = useCallback(async () => {
    if (closing.current) return;
    closing.current = true;
    setPhase("out");
    if (
      document.documentElement.dataset.motion === "on" &&
      !window.matchMedia("(prefers-reduced-motion: reduce)").matches
    )
      await sleep(100);
    await api.closePopup();
    closing.current = false;
  }, []);

  useEffect(() => {
    const subs = [
      listen<Omit<Req, "nonce">>("popup-content", (e) => {
        closing.current = false;
        setPhase("hidden");
        setReq({ ...e.payload, nonce: Date.now() });
      }),
      listen("popup-shown", () => setPhase("in")),
      listen("popup-request-close", () => void close()),
      listen("popup-closed", () => {
        closing.current = false;
        setPhase("hidden");
        setReq(null);
      }),
    ];
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") void close();
    };
    window.addEventListener("keydown", onKey);
    return () => {
      subs.forEach((p) => p.then((u) => u()));
      window.removeEventListener("keydown", onKey);
    };
  }, [close]);

  if (!state || !req) return null;
  const instance = state.widgets.find((w) => w.id === req.id && w.enabled !== false);
  const def = instance ? registry[instance.type] : undefined;
  if (!instance || !def?.Popup) return null;
  const P = def.Popup;

  return (
    <div
      data-custom-look={instance.config.customLook ? "on" : undefined}
      className={phase === "in" ? "pop-in" : phase === "out" ? "pop-out" : ""}
      style={{
        ...widgetLook(instance.config),
        width: "100%",
        height: "100%",
        opacity: phase === "hidden" ? 0 : undefined,
        transformOrigin: `${req.up ? "bottom" : "top"} left`,
        ["--ty" as string]: req.up ? "8px" : "-8px",
      }}
    >
      <P
        key={req.nonce}
        instance={instance}
        settings={state.settings}
        kind={req.kind}
        up={req.up}
        rename={req.rename}
        close={() => void close()}
      />
    </div>
  );
}
