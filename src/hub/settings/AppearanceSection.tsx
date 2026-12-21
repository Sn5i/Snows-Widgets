import { open, message } from "@tauri-apps/plugin-dialog";
import { api } from "../../lib/api";
import type { Settings } from "../../lib/types";
import { PageCard, Row, Toggle } from "../ui";
import { ZOOM_STEPS } from "../useAppZoom";
import { THEME_OPTIONS } from "../../lib/theme";

/** Sounds that are on for a fresh install (matches sounds::default_events in Rust). */
const DEFAULT_SOUND_EVENTS = ["start", "stop", "saved", "error", "live"];

const SOUND_EVENTS = [
  ["popup", "Widget popup"],
  ["button", "Button interaction"],
  ["start", "Clipping enabled"],
  ["stop", "Clipping disabled"],
  ["saved", "Clip saved"],
  ["error", "Clip error"],
  ["live", "Twitch live"],
] as const;

/** Settings › Look (theme, language) on the main page; the rest of Appearance in More settings. */
export default function AppearanceSection({ settings, part }: { settings: Settings; part: "basic" | "more" }) {
  const set = (patch: Partial<Settings>) => api.setSettings({ ...settings, ...patch });
  if (part === "more") return <MoreAppearance settings={settings} set={set} />;
  return (
    <PageCard id="settings-look" title="Look">
      <Row
        title="Theme"
        hint={
          settings.theme === "background" && !settings.backgroundImage
            ? "Match background needs a background photo (More settings › Appearance). Until then it looks like Snow."
            : (THEME_OPTIONS.find((t) => t.value === settings.theme)?.hint ?? "")
        }
      >
        <select
          aria-label="Theme"
          className="snow-select"
          value={settings.theme}
          onChange={(e) => set({ theme: e.target.value as Settings["theme"] })}
        >
          {THEME_OPTIONS.map((t) => (
            <option key={t.value} value={t.value}>
              {t.label}
            </option>
          ))}
        </select>
      </Row>
      <Row
        title="Language"
        hint="Arabic flips the app right to left. The words come from the Translations list."
      >
        <select
          aria-label="Language"
          className="snow-select"
          value={settings.language ?? "en"}
          onChange={(e) => set({ language: e.target.value as "en" | "ar" })}
        >
          <option value="en">English</option>
          <option value="ar">العربية</option>
        </select>
      </Row>
    </PageCard>
  );
}

function MoreAppearance({
  settings,
  set,
}: {
  settings: Settings;
  set: (patch: Partial<Settings>) => Promise<void>;
}) {
  return (
    <PageCard id="settings-appearance" title="Appearance">
      <Row title="App size" hint="Bigger or smaller text in this window. Shortcut: Ctrl + / Ctrl − / Ctrl 0.">
        <select
          aria-label="App size"
          className="snow-select"
          value={settings.appZoom ?? 100}
          onChange={(e) => set({ appZoom: Number(e.target.value) })}
        >
          {ZOOM_STEPS.map((z) => (
            <option key={z} value={z}>
              {z}%{z === 100 ? " (normal)" : ""}
            </option>
          ))}
        </select>
      </Row>
      <Row title="Background photo" hint="Choose a local JPG, PNG or WebP. A copy is stored in app data.">
        <div className="flex gap-2">
          <button
            className="snow-button"
            onClick={async () => {
              try {
                const src = await open({
                  multiple: false,
                  filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp"] }],
                });
                if (typeof src === "string") {
                  const file = await api.importImage(src);
                  await set({ backgroundImage: file });
                }
              } catch (e) {
                await message(String(e), { title: "Background import failed", kind: "error" });
              }
            }}
          >
            Choose photo
          </button>
          {settings.backgroundImage && (
            <button className="snow-button" onClick={() => set({ backgroundImage: null })}>
              Remove
            </button>
          )}
        </div>
      </Row>
      {settings.backgroundImage && (
        <>
          <Row title="Background dimming">
            <input
              aria-label="Background dimming"
              type="range"
              min={0}
              max={90}
              value={settings.backgroundDim ?? 65}
              onChange={(e) => set({ backgroundDim: Number(e.target.value) })}
            />
            <span>{settings.backgroundDim ?? 65}%</span>
          </Row>
          <Row title="Photo blur">
            <input
              aria-label="Photo blur"
              type="range"
              min={0}
              max={20}
              value={settings.backgroundBlur ?? 0}
              onChange={(e) => set({ backgroundBlur: Number(e.target.value) })}
            />
            <span>{settings.backgroundBlur ?? 0}px</span>
          </Row>
        </>
      )}
      <Row
        title="When a clip is saved"
        hint="A short message with the clip's name. Click it to open My Clips. Windows notifications can be hidden while you play (Do not disturb)."
      >
        <select
          aria-label="When a clip is saved"
          className="snow-select"
          value={settings.clipNotify ?? "card"}
          onChange={(e) => set({ clipNotify: e.target.value as Settings["clipNotify"] })}
        >
          <option value="card">Show a Snow card</option>
          <option value="windows">Windows notification</option>
          <option value="off">Nothing</option>
        </select>
      </Row>
      <Row
        title="Application sounds"
        hint="Optional short local pixel-style tones. Uses the Windows default playback device."
      >
        <Toggle checked={settings.soundsEnabled !== false} onChange={(v) => set({ soundsEnabled: v })} />
      </Row>
      {settings.soundsEnabled !== false && (
        <>
          <Row title="Sound volume">
            <input
              type="range"
              aria-label="Sound volume"
              min={0}
              max={100}
              value={settings.soundVolume ?? 25}
              onChange={(e) => set({ soundVolume: Number(e.target.value) })}
            />
            <span>{settings.soundVolume ?? 25}%</span>
          </Row>
          <div className="grid grid-cols-2 gap-2 py-3">
            {SOUND_EVENTS.map(([id, label]) => {
              const events = settings.soundEvents ?? DEFAULT_SOUND_EVENTS;
              return (
                <label key={id} className="flex items-center gap-2 text-xs">
                  <input
                    type="checkbox"
                    checked={events.includes(id)}
                    onChange={(e) =>
                      set({
                        soundEvents: e.target.checked ? [...events, id] : events.filter((x) => x !== id),
                      })
                    }
                  />
                  {label}
                </label>
              );
            })}
          </div>
        </>
      )}
      <Row
        title="Enable animations"
        hint="Controls decorative effects across the app. With Windows animation effects off, snow stays still."
      >
        <Toggle
          checked={settings.animationChoiceMade && settings.animations}
          onChange={(animations) => set({ animations, animationChoiceMade: true })}
        />
      </Row>
      <Row
        title="Own colors for each widget"
        hint="Use each widget's own colors, glass and glow instead of the app theme."
      >
        <Toggle
          checked={settings.customWidgetStyles ?? false}
          onChange={(v) => set({ customWidgetStyles: v })}
        />
      </Row>
    </PageCard>
  );
}
