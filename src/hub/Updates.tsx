import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/api";
import type { UpdateInfo } from "../lib/types";

/** Set when the background check (20 s after start) finds a newer version. */
export function useUpdateAvailable(): UpdateInfo | null {
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  useEffect(() => {
    const off = listen<UpdateInfo>("update-available", (e) => setUpdate(e.payload));
    return () => void off.then((u) => u());
  }, []);
  return update;
}

/** "Check for updates" card for the About page. */
export function UpdateCard({ found }: { found: UpdateInfo | null }) {
  const [update, setUpdate] = useState<UpdateInfo | null>(found);
  const [status, setStatus] = useState("");
  const [busy, setBusy] = useState(false);
  const [progress, setProgress] = useState<number | null>(null);

  useEffect(() => setUpdate((u) => u ?? found), [found]);
  useEffect(() => {
    const off = listen<number>("update-progress", (e) => setProgress(e.payload));
    return () => void off.then((u) => u());
  }, []);

  const check = async () => {
    setBusy(true);
    setStatus("Checking…");
    try {
      const next = await api.checkUpdate();
      setUpdate(next);
      setStatus(next ? "" : "You have the latest version.");
    } catch (e) {
      setStatus(`Could not check for updates: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  };
  const install = async () => {
    setBusy(true);
    setStatus("Downloading the update. Snow's Widgets restarts when it is done.");
    try {
      await api.installUpdate();
    } catch (e) {
      setStatus(`Update failed: ${String(e)}`);
      setBusy(false);
      setProgress(null);
    }
  };

  return (
    <div className="flex w-full max-w-sm flex-col items-center gap-2 text-sm">
      {update ? (
        <>
          <p>
            Version <b>{update.version}</b> is available.
          </p>
          {update.notes && <p className="snow-hint whitespace-pre-line text-center">{update.notes}</p>}
          <button className="snow-action" disabled={busy} onClick={() => void install()}>
            {progress != null ? `Updating… ${progress}%` : "Update and restart"}
          </button>
        </>
      ) : (
        <button className="snow-button" disabled={busy} onClick={() => void check()}>
          Check for updates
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
