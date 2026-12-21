import { widgetLook } from "../lib/glass";
import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { convertFileSrc } from "@tauri-apps/api/core";
import { api } from "../lib/api";
import { useAppState } from "../lib/store";
import { registry } from "../widgets/registry";
import { CrowdedCard, MorePanel } from "./TaskbarPanels";

interface Req {
  id: string;
  kind: string;
  up: boolean;
  rename: boolean;
  nonce: number;
  /** "Clip saved" card only: the clip's name. */
  title?: string;
  /** Glass bar: a blurred picture of what's behind the popup, for its frosted background. */
  glass?: string | null;
}

/** Matches popup::TOAST_ID in Rust. */
const TOAST_ID = "__clip-saved";

/** The "Clip saved" card: shown by Rust above the bar for ~3 s; click opens My Clips. */
function ClipSavedCard({ name, phase, up }: { name: string; phase: string; up: boolean }) {
  return (
    <button
      className={`snow-popup-surface flex h-full w-full items-center gap-3 px-4 text-left ${phase === "in" ? "pop-in" : phase === "out" ? "pop-out" : ""}`}
      style={{
        opacity: phase === "hidden" ? 0 : undefined,
        transformOrigin: `${up ? "bottom" : "top"} right`,
        ["--ty" as string]: up ? "8px" : "-8px",
        cursor: "pointer",
      }}
      onClick={() => void api.openClipsPage()}
    >
      <span
        aria-hidden
        className="grid h-9 w-9 shrink-0 place-items-center rounded-md"
        style={{ background: "var(--theme-accent, #8fb8ff)", color: "var(--theme-accent-text, #0b1220)" }}
      >
        ✓
      </span>
      <span className="min-w-0">
        <span className="block text-sm font-semibold">Clip saved</span>
        <span className="block truncate text-xs opacity-75" data-no-translate>
          {name}
        </span>
      </span>
    </button>
  );
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** Glass bar: frost the popup with the picture of what's behind it (or go back to normal). */
function applyGlass(path: string | null | undefined) {
  const root = document.documentElement;
  if (path) {
    root.style.setProperty("--snow-glass-photo", `url("${convertFileSrc(path)}")`);
    root.dataset.glassPopup = "yes";
  } else {
    root.style.removeProperty("--snow-glass-photo");
    delete root.dataset.glassPopup;
  }
}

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
  // Glass bar darkness setting: the popups use the same tint as the dock.
  const tint = state?.settings.glassDarkness ?? "normal";
  useEffect(() => {
    document.documentElement.dataset.glassTint = tint;
  }, [tint]);

  const close = useCallback(async () => {
    if (closing.current) return;
    closing.current = true;
    setPhase("out");
    if (
      document.documentElement.dataset.motion === "on" &&
      !window.matchMedia("(prefers-reduced-motion: reduce)").matches
    )
      await sleep(120);
    await api.closePopup();
    closing.current = false;
  }, []);

  useEffect(() => {
    const subs = [
      listen<Omit<Req, "nonce">>("popup-content", (e) => {
        closing.current = false;
        setPhase("hidden");
        applyGlass(e.payload.glass);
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
    // Unsent text (Snow's Chat, a rename box...) keeps the popup open when the mouse moves away.
    let held = false;
    const onInput = () => {
      const typed = Array.from(
        document.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>(
          "input[type=text], input:not([type]), textarea",
        ),
      ).some((el) => el.value.trim().length > 0);
      if (typed !== held) {
        held = typed;
        void api.popupHold(typed).catch(() => {});
      }
    };
    const unhold = listen("popup-content", () => {
      held = false;
      void api.popupHold(false).catch(() => {});
    });
    window.addEventListener("keydown", onKey);
    document.addEventListener("input", onInput, true);
    return () => {
      subs.forEach((p) => p.then((u) => u()));
      void unhold.then((u) => u());
      window.removeEventListener("keydown", onKey);
      document.removeEventListener("input", onInput, true);
    };
  }, [close]);

  if (!state || !req) return null;
  if (req.id === TOAST_ID) return <ClipSavedCard name={req.title ?? ""} phase={phase} up={req.up} />;
  const frame = phase === "in" ? "pop-in" : phase === "out" ? "pop-out" : "";
  const frameStyle = {
    opacity: phase === "hidden" ? 0 : undefined,
    transformOrigin: `${req.up ? "bottom" : "top"} center`,
    ["--ty" as string]: req.up ? "8px" : "-8px",
  };
  if (req.kind === "more")
    return (
      <MorePanel
        key={req.nonce}
        state={state}
        className={frame}
        style={frameStyle}
        close={() => void close()}
      />
    );
  if (req.kind === "crowded")
    return (
      <CrowdedCard
        key={req.nonce}
        settings={state.settings}
        className={frame}
        style={frameStyle}
        close={() => void close()}
      />
    );
  const instance = state.widgets.find((w) => w.id === req.id && w.enabled !== false);
  const def = instance ? registry[instance.type] : undefined;
  if (!instance || !def?.Popup) return null;
  const P = def.Popup;

  return (
    <div
      data-custom-look={instance.config.customLook ? "on" : undefined}
      className={`snow-glass-root ${phase === "in" ? "pop-in" : phase === "out" ? "pop-out" : ""}`}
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
