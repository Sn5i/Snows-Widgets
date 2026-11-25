import { open } from "@tauri-apps/plugin-dialog";
import { api } from "../../lib/api";
import { glassStyle } from "../../lib/glass";
import type { FolderApp } from "./types";

export const newId = () => crypto.randomUUID();

/** Glass style for the folder tile / drawer (shared implementation, see lib/glass.ts). */
export const folderStyle = glassStyle;

/** Resolve names + native icons for dropped/picked paths. */
export async function appsFromPaths(paths: string[]): Promise<FolderApp[]> {
  const out: FolderApp[] = [];
  for (const p of paths) {
    try {
      const i = await api.inspectPath(p);
      out.push({
        id: newId(),
        name: i.name,
        target: p,
        kind: i.kind,
        iconPath: i.iconPath,
        admin: false,
      });
    } catch {
      /* skip unreadable path */
    }
  }
  return out;
}

export function appFromUrl(raw: string): FolderApp | null {
  const t = raw.trim();
  if (!t) return null;
  const url = /^[a-z][a-z0-9+.-]*:\/\//i.test(t) ? t : `https://${t}`;
  const host = url
    .split("://")[1]
    .split("/")[0]
    .replace(/^www\./, "");
  return { id: newId(), name: host, target: url, kind: "url", iconPath: null };
}

export function mergeApps(existing: FolderApp[], added: FolderApp[]): FolderApp[] {
  const seen = new Set(existing.map((a) => a.target.toLowerCase()));
  return [...existing, ...added.filter((a) => !seen.has(a.target.toLowerCase()))];
}

export async function pickFiles(): Promise<string[]> {
  const sel = await open({
    multiple: true,
    filters: [
      { name: "Programs & shortcuts", extensions: ["exe", "lnk", "bat", "cmd", "url", "msi"] },
      { name: "All files", extensions: ["*"] },
    ],
  });
  return Array.isArray(sel) ? sel : sel ? [sel] : [];
}

export async function pickImage(): Promise<string | null> {
  const sel = await open({
    multiple: false,
    filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp", "gif", "ico", "svg"] }],
  });
  return typeof sel === "string" ? sel : null;
}

/** Can this target be launched elevated? (not URLs, not Store apps) */
export function canRunAsAdmin(app: FolderApp): boolean {
  return app.kind === "file" && !app.target.toLowerCase().startsWith("shell:");
}
