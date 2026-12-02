import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../../lib/api";
import type { Settings } from "../../lib/types";
import { PageCard, Row, Toggle } from "../ui";

/** The "start with Windows" switch reads Windows' own setting (and follows the tray menu). */
function useAutostart() {
  const [autostart, setAutostart] = useState(false);
  useEffect(() => {
    const read = () =>
      void api
        .getAutostart()
        .then(setAutostart)
        .catch(() => {});
    read();
    const sub = listen("state-changed", read);
    return () => void sub.then((u) => u());
  }, []);
  return [autostart, setAutostart] as const;
}

/** Settings › Startup & behavior: how Snow starts and what closing it does. */
export default function StartupSection({ settings }: { settings: Settings }) {
  const set = (patch: Partial<Settings>) => api.setSettings({ ...settings, ...patch });
  const [autostart, setAutostart] = useAutostart();
  return (
    <PageCard id="settings-startup" title="Startup & behavior">
      <Row title="Launch at Windows startup" hint="Start Snow's Widgets and your widgets when you sign in.">
        <Toggle
          label="Launch at Windows startup"
          checked={autostart}
          onChange={(v) => void api.setAutostart(v).then(setAutostart)}
        />
      </Row>
      <Row title="Start minimized" hint="Open with only the widgets and the tray icon, not this window.">
        <Toggle
          label="Start minimized"
          checked={settings.startMinimized ?? true}
          onChange={(v) => void set({ startMinimized: v })}
        />
      </Row>
      <Row
        title="When I close Snow's Widgets"
        hint="Stay in tray keeps your widgets and clipping running. Exit closes everything."
      >
        <select
          aria-label="When I close Snow's Widgets"
          value={settings.closeBehavior ?? "tray"}
          onChange={(e) => void set({ closeBehavior: e.target.value as typeof settings.closeBehavior })}
          className="snow-select"
        >
          <option value="tray">Stay in tray</option>
          <option value="exit">Exit</option>
        </select>
      </Row>
    </PageCard>
  );
}
