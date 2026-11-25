export interface FolderApp {
  id: string;
  name: string;
  /** exe / lnk path, "shell:AppsFolder\..." for Store apps, or a URL */
  target: string;
  kind: "file" | "url";
  /** absolute path of the cached PNG icon (served via the asset protocol) */
  iconPath?: string | null;
  /** launch elevated (shows the Windows UAC prompt) */
  admin?: boolean;
  /** epoch ms of the last launch from the drawer */
  lastUsed?: number;
}

export interface FolderConfig {
  customLook?: boolean;
  accent?: string;
  emoji: string;
  showOpenAll?: boolean;
  /** optional custom image (absolute path inside the app data folder); replaces the emoji */
  image?: string | null;
  /** optional global shortcut that toggles this folder's drawer, e.g. "Ctrl+Alt+1" */
  /** optional global shortcut that launches every app in this folder ("Open All") */
  openAllHotkey?: string;
  hotkey?: string;
  bg: string;
  border: string;
  text: string;
  /** background opacity 0..1 (glass effect) */
  opacity: number;
  /** border glow radius in px */
  glow: number;
  /** master switch for the glow (undefined = on) */
  glowEnabled?: boolean;
  /** no outline (flush with the taskbar) */
  noBorder?: boolean;
  /** drawer lists the most recently launched apps first */
  recentFirst?: boolean;
  apps: FolderApp[];
}

export const defaultFolderConfig = (): FolderConfig => ({
  emoji: "📁",
  image: null,
  hotkey: "",
  openAllHotkey: "",
  bg: "#1e1b2e",
  border: "#8b5cf6",
  text: "#ffffff",
  opacity: 0.6,
  glow: 12,
  glowEnabled: true,
  apps: [],
});
