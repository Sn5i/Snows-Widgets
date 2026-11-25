import PixelIcon from "../common/PixelIcon";
import { useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { FolderApp } from "./types";

export default function AppIcon({ app, size = 40 }: { app: FolderApp; size?: number }) {
  const [failed, setFailed] = useState(false);
  if (app.iconPath && !failed) {
    return (
      <img
        src={convertFileSrc(app.iconPath)}
        width={size}
        height={size}
        draggable={false}
        onError={() => setFailed(true)}
        style={{ width: size, height: size, objectFit: "contain" }}
      />
    );
  }
  return <PixelIcon name={app.kind === "url" ? "globe" : "folder"} size={size} />;
}

/** The folder's own icon: custom image if set, otherwise the emoji. */
export function FolderGlyph({ image, emoji, size }: { image?: string | null; emoji: string; size: number }) {
  const [failed, setFailed] = useState(false);
  if (image && !failed) {
    return (
      <img
        src={convertFileSrc(image)}
        draggable={false}
        onError={() => setFailed(true)}
        style={{ width: size, height: size, objectFit: "contain" }}
      />
    );
  }
  const legacy: Record<string, string> = {
    "📁": "folder",
    "🎮": "game",
    "💼": "folder",
    "🎵": "music",
    "🎬": "recorder",
    "🛠️": "settings",
    "🌐": "globe",
    "📝": "edit",
    "💬": "twitch",
    "🧪": "metrics",
    "📷": "camera",
    "⭐": "star",
    "🚀": "launch",
    "🔥": "star",
  };
  return <PixelIcon name={legacy[emoji] ?? (/^[a-z]+$/.test(emoji) ? emoji : "folder")} size={size} />;
}
