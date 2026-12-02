import PixelIcon from "../widgets/common/PixelIcon";
import { WHATS_NEW } from "./releaseNotes";

/** Shown once after an update (and from About). `version` is the app version, e.g. "0.8.0". */
export default function WhatsNew({ version, onClose }: { version: string; onClose: () => void }) {
  const release = WHATS_NEW.find((r) => r.version === version) ?? WHATS_NEW[0];
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-6"
      role="dialog"
      aria-modal="true"
      aria-labelledby="whats-new-title"
      onKeyDown={(e) => e.key === "Escape" && onClose()}
    >
      <div className="snow-card snow-whats-new w-full max-w-lg space-y-4 shadow-2xl">
        <div className="flex items-center gap-3">
          <span style={{ color: "var(--snow-accent)" }}>
            <PixelIcon name="snow" size={40} />
          </span>
          <div>
            <h2 id="whats-new-title" className="snow-display text-xl">
              What&apos;s new in {release.version}
            </h2>
            <p className="text-xs text-zinc-500">Snow&apos;s Widgets just updated.</p>
          </div>
        </div>
        <ul className="space-y-2 text-sm">
          {release.items.map((item) => (
            <li key={item} className="flex gap-2">
              <span aria-hidden="true" className="snow-whats-new-dot" />
              <span>{item}</span>
            </li>
          ))}
        </ul>
        <div className="flex justify-end">
          <button className="snow-action" autoFocus onClick={onClose}>
            Got it
          </button>
        </div>
      </div>
    </div>
  );
}
