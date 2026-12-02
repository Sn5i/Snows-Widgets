import { useState } from "react";
import { api } from "../lib/api";
import type { UpdateInfo } from "../lib/types";
import PixelIcon from "../widgets/common/PixelIcon";
import { UpdateCard } from "./Updates";

const ISSUES_URL = "https://github.com/Sn5i/Snows-Widgets/issues/new";

/** Packs the logs into a private zip on the Desktop, then points to GitHub Issues. */
function BugReport() {
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
  const [made, setMade] = useState(false);
  return (
    <div className="flex w-full max-w-sm flex-col items-center gap-2 text-sm">
      <button
        className="snow-button"
        disabled={busy}
        onClick={async () => {
          setBusy(true);
          setStatus("Collecting the logs…");
          try {
            const path = await api.createBugReport();
            setMade(true);
            setStatus(
              `Saved on your Desktop: ${path.split(/[\\/]/).pop()}. Attach it to a new issue on GitHub and describe what happened.`,
            );
          } catch (e) {
            setStatus(`Could not create the report: ${String(e)}`);
          } finally {
            setBusy(false);
          }
        }}
      >
        Report a bug
      </button>
      {made && (
        <button className="snow-action" onClick={() => void api.launch(ISSUES_URL)}>
          Report on GitHub
        </button>
      )}
      {status && (
        <p role="status" className="snow-hint text-center">
          {status}
        </p>
      )}
    </div>
  );
}

export default function About({
  version,
  update,
  onWhatsNew,
}: {
  version: string;
  update: UpdateInfo | null;
  onWhatsNew: () => void;
}) {
  return (
    <div className="snow-card flex flex-col items-center gap-4">
      <span style={{ color: "var(--snow-accent)" }}>
        <PixelIcon name="snow" size={96} />
      </span>
      <h2 className="snow-display text-2xl">Snow's Widgets</h2>
      <p>Created by Snow · {version}</p>
      <UpdateCard found={update} />
      <button className="snow-button" onClick={onWhatsNew}>
        What&apos;s new
      </button>
      <BugReport />
      <div className="space-y-2 text-center text-sm">
        <p>Discord: Sn5i</p>
        <p>X: @xSnow55</p>
      </div>
    </div>
  );
}
