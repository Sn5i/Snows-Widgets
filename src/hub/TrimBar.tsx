import { useEffect, useState } from "react";
import { api } from "../lib/api";

const time = (s: number) => {
  const m = Math.floor(s / 60);
  const rest = s - m * 60;
  return `${m}:${rest.toFixed(1).padStart(4, "0")}`;
};

/**
 * Trim the clip in the player: set Start and End from the video's current time, then save a
 * copy "<name> (trim).mp4". Lossless, so the start moves back to the nearest keyframe (≤ 2 s).
 */
export default function TrimBar({
  path,
  video,
  onSaved,
}: {
  path: string;
  video: HTMLVideoElement | null;
  onSaved: () => void;
}) {
  const [start, setStart] = useState<number | null>(null);
  const [end, setEnd] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  useEffect(() => {
    setStart(null);
    setEnd(null);
    setMessage("");
  }, [path]);

  if (!/\.mp4$/i.test(path))
    return <p className="snow-hint">Trim works on MP4 / H.264 clips (Clipping settings › Video).</p>;

  const now = () => (video && Number.isFinite(video.currentTime) ? video.currentTime : 0);
  const from = start ?? 0;
  const to = end ?? (video && Number.isFinite(video.duration) ? video.duration : 0);
  const valid = to - from >= 0.5;
  const save = async () => {
    setBusy(true);
    setMessage("");
    try {
      const [, realStart] = await api.trimClip(path, from, to);
      setMessage(
        realStart < from - 0.05
          ? `Saved a trimmed copy. It starts at ${time(realStart)}, the nearest keyframe.`
          : "Saved a trimmed copy next to the original.",
      );
      onSaved();
    } catch (e) {
      setMessage(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex flex-wrap items-center gap-2" aria-label="Trim clip">
      <span className="snow-display text-sm">Trim</span>
      <button
        className="snow-button"
        onClick={() => setStart(now())}
        title="Start the copy at the current time"
      >
        Start {start === null ? "" : time(start)}
      </button>
      <button className="snow-button" onClick={() => setEnd(now())} title="End the copy at the current time">
        End {end === null ? "" : time(end)}
      </button>
      {(start !== null || end !== null) && (
        <span className="text-xs opacity-70">
          {valid ? `${(to - from).toFixed(1)} s` : "End must be after Start"}
        </span>
      )}
      <button
        className="snow-action"
        disabled={busy || !valid || (start === null && end === null)}
        onClick={() => void save()}
      >
        {busy ? "Saving…" : "Save trimmed copy"}
      </button>
      {(start !== null || end !== null) && (
        <button
          className="snow-button"
          onClick={() => {
            setStart(null);
            setEnd(null);
          }}
        >
          Reset
        </button>
      )}
      {message && (
        <span className="w-full text-xs opacity-80" role="status">
          {message}
        </span>
      )}
    </div>
  );
}
