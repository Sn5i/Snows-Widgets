import { useEffect, useRef, useState } from "react";
export default function MicTest() {
  const [devices, setDevices] = useState<MediaDeviceInfo[]>([]),
    [selected, setSelected] = useState(""),
    [busy, setBusy] = useState(false),
    [url, setUrl] = useState(""),
    [error, setError] = useState("");
  const stream = useRef<MediaStream | null>(null),
    rec = useRef<MediaRecorder | null>(null),
    timer = useRef<number | undefined>(undefined),
    alive = useRef(false),
    objectUrl = useRef("");
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
      clearTimeout(timer.current);
      if (rec.current?.state === "recording") rec.current.stop();
      stream.current?.getTracks().forEach((t) => t.stop());
      if (objectUrl.current) URL.revokeObjectURL(objectUrl.current);
    };
  }, []);
  const stop = () => {
    clearTimeout(timer.current);
    if (rec.current?.state === "recording") rec.current.stop();
  };
  const start = async () => {
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      if (!navigator.mediaDevices?.getUserMedia || typeof MediaRecorder === "undefined")
        throw Error("Microphone preview is unavailable in this WebView");
      const s = await navigator.mediaDevices.getUserMedia({
        audio: selected
          ? {
              deviceId: { exact: selected },
              echoCancellation: false,
              noiseSuppression: false,
              autoGainControl: false,
            }
          : { echoCancellation: false, noiseSuppression: false, autoGainControl: false },
        video: false,
      });
      if (!alive.current) {
        s.getTracks().forEach((t) => t.stop());
        return;
      }
      stream.current = s;
      const found = await navigator.mediaDevices.enumerateDevices();
      if (!alive.current) {
        s.getTracks().forEach((t) => t.stop());
        return;
      }
      setDevices(found.filter((d) => d.kind === "audioinput"));
      const chunks: Blob[] = [];
      const r = new MediaRecorder(s);
      rec.current = r;
      r.ondataavailable = (e) => {
        if (e.data.size) chunks.push(e.data);
      };
      r.onstop = () => {
        s.getTracks().forEach((t) => t.stop());
        if (!alive.current) return;
        if (objectUrl.current) URL.revokeObjectURL(objectUrl.current);
        objectUrl.current = URL.createObjectURL(new Blob(chunks, { type: r.mimeType }));
        setUrl(objectUrl.current);
        setBusy(false);
      };
      r.onerror = () => {
        s.getTracks().forEach((t) => t.stop());
        if (alive.current) {
          setError("Microphone test failed");
          setBusy(false);
        }
      };
      r.start();
      timer.current = window.setTimeout(stop, 5000);
    } catch (e) {
      stream.current?.getTracks().forEach((t) => t.stop());
      if (alive.current) {
        setError(String(e));
        setBusy(false);
      }
    }
  };
  return (
    <div className="border border-snow-ink/15 p-3 rounded-md space-y-2">
      <h4 className="text-sm font-semibold">Microphone playback test</h4>
      <p className="text-xs opacity-70">
        Records up to five seconds locally in memory. Select the Windows input exposed by the WebView; this is
        an independent microphone check, not proof of the native clip mix. Use headphones to avoid feedback.
      </p>
      <select
        aria-label="Microphone preview input"
        className="w-full bg-zinc-800 p-2 text-sm"
        disabled={busy}
        value={selected}
        onChange={(e) => setSelected(e.target.value)}
      >
        <option value="">Default Windows microphone</option>
        {devices.map((d) => (
          <option key={d.deviceId} value={d.deviceId}>
            {d.label || "Microphone"}
          </option>
        ))}
      </select>
      <button className="snow-action" onClick={() => (busy ? stop() : void start())}>
        {busy ? "Stop test" : "Record 5-second test"}
      </button>
      {url && <audio className="w-full" controls src={url} />}{" "}
      {error && (
        <p role="alert" className="text-xs text-red-400">
          {error}
        </p>
      )}
    </div>
  );
}
