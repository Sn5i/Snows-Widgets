// Best-effort prefetch: use a small shared WebView storage cache when CDN CORS permits it.
// Otherwise the normal HTTP image cache is still warmed, and popups load directly from the CDN.
import { previewUrl } from "./useTwitch";
type Cached = { url: string; data: string; at: number };
const KEY = "snow-twitch-preview-cache-v1";
const inflight = new Set<string>();
const images = new Map<string, HTMLImageElement>();
function rememberImage(key: string, image: HTMLImageElement) {
  images.delete(key);
  if (images.size >= 24) {
    const oldest = images.keys().next().value;
    if (oldest !== undefined) images.delete(oldest);
  }
  images.set(key, image);
}
function read(): Record<string, Cached> {
  try {
    return JSON.parse(localStorage.getItem(KEY) || "{}");
  } catch {
    return {};
  }
}
export function cachedPreview(channel: string): string | null {
  const c = read()[channel.trim().toLowerCase()];
  return c &&
    Date.now() - c.at < 240000 &&
    typeof c.data === "string" &&
    c.data.startsWith("data:image/jpeg;base64,")
    ? c.data
    : null;
}
export function prefetchPreview(channel: string) {
  const k = channel.trim().toLowerCase();
  const url = previewUrl(k);
  if (!url || inflight.has(k)) return;
  const prior = read()[k];
  if (prior?.url === url || images.get(k)?.src === url) return;
  inflight.add(k);
  const image = new Image();
  image.crossOrigin = "anonymous";
  const done = () => inflight.delete(k);
  image.onload = () => {
    try {
      const canvas = document.createElement("canvas");
      canvas.width = 320;
      canvas.height = 180;
      const ctx = canvas.getContext("2d");
      if (ctx) {
        ctx.drawImage(image, 0, 0, 320, 180);
        const data = canvas.toDataURL("image/jpeg", 0.74);
        const all = read();
        all[k] = { url, data, at: Date.now() };
        const entries = Object.entries(all)
          .sort((a, b) => a[1].at - b[1].at)
          .slice(-24);
        localStorage.setItem(KEY, JSON.stringify(Object.fromEntries(entries)));
      }
    } catch {
      /* direct image remains available */
    }
    done();
  };
  image.onerror = () => {
    const fallback = new Image();
    fallback.src = url;
    rememberImage(k, fallback);
    done();
  };
  image.src = url;
  rememberImage(k, image);
}
