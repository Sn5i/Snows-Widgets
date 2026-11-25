# Beta 7 — Performance & Stability Edition

Start with `BETA7-RELEASE.md` for installation and release notes. This source beta extends the user-tested Beta 6, with no new acceptance-test checklist. Native OBS setup stays unchanged. The new Windows source has not been compiled or runtime-tested.

# Snow's Widgets (Tauri v2 + React + TypeScript + Tailwind + Rust)

A free, lightweight, modular desktop widget hub for Windows. Widget #1 is **App Folders**,
docked on the taskbar. Widget #2 is **Metrics** (CPU / GPU / RAM / temps).

## Updating an existing project (v0.4)

1. Stop the running app (`Ctrl+C` in PowerShell).
2. Extract the zip and copy its contents over your `widget-hub` folder, **replacing files**.
3. Optional cleanup: delete `src-tauri\scripts\extract_icon.ps1` and `startpos.ps1` (no longer used).
4. Run `npm run tauri dev`. The first run downloads two new Rust crates, so it takes a few minutes.

Your folders, colors and apps are kept: the data folder is unchanged
(`%APPDATA%\com.localhub.widgets\config.json`).

## First-time setup (Windows 10/11)

```powershell
winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install Rustlang.Rustup
winget install OpenJS.NodeJS.LTS
# reopen PowerShell, then (once) allow npm scripts:
Set-ExecutionPolicy -Scope CurrentUser -ExecutionPolicy RemoteSigned

npm create tauri-app@latest widget-hub -- --template react-ts --manager npm --identifier com.localhub.widgets
cd widget-hub
npm install
npm install tailwindcss @tailwindcss/vite @tauri-apps/plugin-dialog
```

Copy the overlay files over the generated project (replace everything), delete
`src\App.tsx` / `src\App.css`, then `npm run tauri dev`.

## Build the installer

```powershell
npm run tauri build
```

Installers appear in `src-tauri\target\release\bundle\` (`nsis\...-setup.exe` and `msi\...msi`).
If the MSI step complains about the apostrophe in the name, build just the exe installer:
`npm run tauri build -- --bundles nsis`

## What's new in v0.5

- **Screenshot fix.** The capture now runs in the background app (the popup used to pause it), with a beep on success.
- **Record what you hear.** Sound sources now include playback devices (🔊): your headset (HyperX) or any Wave Link
  output (Game, Chat, Music). Mix them with your mic, or keep a separate audio track per source.
- **Replay buffer + clips (like Medal).** Turn it on in the recorder settings, set a length and a shortcut
  (default Ctrl+Alt+C); the shortcut saves the last moments as an mp4. New Rust crate: `cpal` (downloads on first build).

## What's new in v0.4.1

- **Recorder rewrite.**
  - Choose which screens to screenshot (1, 2 or all) and which screen to record, right from the widget's hover panel.
  - Record several sound sources at once (mic + Wave Link streams / game / voice chat), mixed into one track or as a
    separate track per source. Scan devices in the recorder settings, then tick them in the hover panel.
  - **Download FFmpeg** button (no manual install). GPU encoders (AMD AMF / NVIDIA / Intel) and a fast GPU capture mode.
  - If ffmpeg fails, the widget now shows the reason instead of silently producing a file without sound.

## What's new in v0.4

- **Running Apps** widget: hover to list every app with a window open (icon + name). Click to switch to it, ✕ to close it.
- **Screenshot & Recorder** widget: full-screen screenshot (saved + copied to clipboard), *Snip a region* (Windows snipping tool),
  and screen recording with FFmpeg (`winget install Gyan.FFmpeg`, then restart the app). Optional audio device name.
- **Twitch Stats** widget: live/offline, viewers, uptime, followers for your channel (public data via decapi.me, no login).
- **No border** checkbox on every widget, so tiles sit flush against the taskbar.
- **Themes** in the Hub: one click restyles all widgets; save your own.
- **Folder:** "Recently used apps first" option.
- **Metrics:** tiny live graphs behind each value (toggle in the editor).

## What's new in v0.3

- **Folders behave like taskbar apps.** Tiles sit right after your taskbar apps (Windows 11 centered layout),
  follow them as you open/pin apps, and you can **drag a folder left/right to reorder** it among the others.
  Note: Windows doesn't let third-party apps insert real taskbar buttons, so these are overlay tiles.
- **Glow is optional** (Edit Folder -> Glow checkbox + strength).
- **Flicker / vanishing fixes.** Tiles re-assert their topmost position every 120 ms (clicking the taskbar no
  longer hides them), the transition that caused flicker is gone, and taskbar position is cached.
- **New widget: Metrics**, far left of the taskbar. Pick CPU %, CPU temp, GPU %, GPU temp, RAM %; reorder them.
  Hover a metric to see the top apps by CPU / GPU / RAM. Right-click for the menu.
  FPS is not included yet.
- **Temperatures** need LibreHardwareMonitor: run it as administrator, Options -> Remote Web Server -> Run
  (port 8085). Usage and RAM work without it.
- Hub setting *Metrics start offset* if the Windows 11 Widgets button overlaps the Metrics strip.

## What's new in v0.2

- **Taskbar docking.** Folders sit on the taskbar, left of the Start button, same height as it, icon-only.
  Position is read from the real Start button, so it follows it if your taskbar icons change
  (re-checked every minute, or press **Re-align now** / tray -> *Re-dock to taskbar*).
- **Smoother drawer.** The tile never resizes any more. The drawer and menu open in one shared popup window.
- **List drawer.** Hover a folder for a list of its apps; click an app to launch it. Open All / Add at the bottom.
- **Browse installed apps.** The editor's *Browse installed apps* button scans the Start Menu and Store apps
  (with icons), with search and multi-select. First scan takes 10-30 s, then it is cached.
- **Custom icon image** instead of the emoji (png, jpg, webp, gif, ico, svg).
- **Run as administrator**, per app (shows the Windows UAC prompt). Not available for URLs / Store apps.
- **Keyboard shortcut per folder** (e.g. `Ctrl+Alt+1`) opens that folder's list from anywhere.
- Widgets hide automatically while a full-screen game/video is running.
- Renamed to **Snow's Widgets**.

## Using it

- Tray icon -> **Open Widget Hub** -> **+ Add New Widget** -> App Folder.
- Hover a folder for the list; right-click for Open All, Edit, Rename, Add App, Re-align, Delete.
- Drag `.exe` / `.lnk` files onto a folder tile to add them.
- Turn off *Dock folders on the taskbar* in the hub to float folders on the desktop instead.

## Adding a new widget type later

1. Create `src/widgets/<name>/` with a `Component` (tile), optional `Popup`, and an `Editor`.
2. Export a `WidgetDefinition` (see `src/widgets/types.ts`, example: `src/widgets/folder/index.ts`).
3. Register it in `src/widgets/registry.ts`. No Rust changes needed.

## Known limitations

- Docking assumes the taskbar is at the **bottom** of the primary monitor (Windows 11 default).
- A window can only float over the taskbar, so if your pinned apps sit where a folder is, it covers them.
  Increase *Gap from the Start button* or move your taskbar icons.
- Glass effect is background transparency only; WebView2 can't blur what is behind the window.
- Dropping URLs onto a tile isn't possible (Tauri only delivers files); add URLs in the editor.
