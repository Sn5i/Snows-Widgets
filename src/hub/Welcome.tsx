import { useEffect, useRef, useState } from "react";
import packageInfo from "../../package.json";
import { api } from "../lib/api";
import type { Settings } from "../lib/types";
import TwitchAccountField from "../widgets/twitch/TwitchAccountField";

/**
 * First-run setup: look, behavior, optional Twitch account. Shown until it is finished once
 * (`settings.animationChoiceMade`, the flag older versions set after their animation question,
 * so people upgrading from 0.6 never see it).
 */
export default function Welcome({ settings }: { settings: Settings }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [step, setStep] = useState(0);
  const [animations, setAnimations] = useState(true);
  const [dock, setDock] = useState(settings.dock);
  const [autostart, setAutostart] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    const element = dialog.current;
    element?.showModal();
    return () => element?.close();
  }, []);

  const finish = async () => {
    setSaving(true);
    setError("");
    try {
      await api.setAutostart(autostart).catch(() => {});
      // A fresh install doesn't need "What's new" for the version it just installed.
      await api.setSettings({
        ...settings,
        theme: "snow",
        animations,
        barMode: dock ? "taskbar" : "floating",
        animationChoiceMade: true,
        lastSeenVersion: packageInfo.version,
      });
    } catch {
      setError("Could not save. Try again.");
      setSaving(false);
    }
  };

  const steps = [
    <>
      <h2 id="snow-welcome-title" className="snow-display text-xl">
        Welcome to Snow&apos;s Widgets
      </h2>
      <p>Widgets live right inside your Windows taskbar: folders, clipping, Twitch, RAM and more.</p>
      <p className="snow-hint">The Snow look is dark or light, the same as Windows.</p>
    </>,
    <>
      <h2 id="snow-welcome-title" className="snow-display text-xl">
        How should it behave?
      </h2>
      <div className="grid gap-3 py-2 text-sm">
        <label className="flex items-start gap-2">
          <input type="checkbox" checked={dock} onChange={(e) => setDock(e.target.checked)} />
          <span>
            Put widgets in the Windows taskbar
            <span className="snow-hint block">Off: they float in a bar at the edge of the screen.</span>
          </span>
        </label>
        <label className="flex items-start gap-2">
          <input type="checkbox" checked={autostart} onChange={(e) => setAutostart(e.target.checked)} />
          <span>Start with Windows</span>
        </label>
        <label className="flex items-start gap-2">
          <input type="checkbox" checked={animations} onChange={(e) => setAnimations(e.target.checked)} />
          <span>
            Animations
            <span className="snow-hint block">Falling pixel snow and stepped effects.</span>
          </span>
        </label>
      </div>
    </>,
    <>
      <h2 id="snow-welcome-title" className="snow-display text-xl">
        Twitch (optional)
      </h2>
      <p>
        Connect your Twitch account so Twitch widgets use the official API. You can skip this and do it later
        in a Twitch widget&apos;s settings.
      </p>
      <TwitchAccountField />
      <p className="snow-hint">Everything here can be changed later in Settings.</p>
    </>,
  ];

  const last = step === steps.length - 1;
  return (
    <dialog
      ref={dialog}
      className="snow-card snow-motion-dialog"
      aria-labelledby="snow-welcome-title"
      onCancel={(event) => event.preventDefault()}
    >
      {steps[step]}
      {error && <p role="alert">{error}</p>}
      <div className="mt-3 flex items-center gap-2">
        <span className="snow-hint flex-1">
          Step {step + 1} of {steps.length}
        </span>
        {step > 0 && (
          <button className="snow-button" disabled={saving} onClick={() => setStep(step - 1)}>
            Back
          </button>
        )}
        <button
          className="snow-action"
          disabled={saving}
          onClick={() => (last ? void finish() : setStep(step + 1))}
        >
          {last ? "Finish" : "Next"}
        </button>
      </div>
    </dialog>
  );
}
