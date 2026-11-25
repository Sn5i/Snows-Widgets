# Snow's Widgets

A free, lightweight widget bar for Windows 11: app folders, live PC metrics, a RAM optimizer,
running apps, native instant-replay clipping and Twitch live status — docked as a real AppBar,
floating, or around the Start menu.

Built with **Tauri 2** (Rust) + **React 19** + **TypeScript** + **Tailwind CSS 4**. Clipping uses a
small native helper built on **libobs** (OBS Studio 33).

## Widgets

| Widget | What it does |
|---|---|
| **App Folders** | Groups of apps (Gaming, Streaming, AI…). Open one, or **Open All** with a stagger delay. Optional shortcuts for the drawer and for Open All. |
| **Metrics** | CPU, GPU (busiest / 3D / codec), RAM and temperatures (via LibreHardwareMonitor) with mini graphs and per-app details. |
| **RAM Optimizer** | Memory pressure and top apps, **Optimize now**, **Deep clean** (as administrator) and optional automatic optimizing. |
| **Running Apps** | Every open window: switch, minimize, close, live previews. |
| **Clipping** | Instant replay (30 s – 9 min) at 1080p/1440p, 30/60 FPS, multi-track audio, shortcuts to save a clip and to turn clipping on/off. |
| **Twitch** | Live status, viewers, uptime and a Windows notification when a channel goes live. |

The **Hub** (main window) has Home, Widgets, Clips (library with play, rename, favorites) and
Settings, with seven themes: Snow System/Dark/Light, **Match Windows** (light/dark, accent color,
Mica transparency), **Windows Dark/Light** and **Match background**.

## Project layout

```
src/                  React frontend (one bundle, several window kinds: hub, appbar, popup, companion…)
  hub/                Main window pages
  widgets/<name>/     One folder per widget: tile, popup, editor, config types
  lib/                api.ts (all Rust commands), store.ts (shared state), theme.ts
  preview/            Design preview mock (not part of the app build)
src-tauri/src/        Rust backend
  lib.rs              App startup, tray, windows
  commands/           Everything the frontend can invoke, grouped by area
  capture/            Clipping options and the native replay supervisor
  appbar.rs, companion.rs, layout.rs, popup.rs, hotkeys.rs, memory.rs, appearance.rs, …
native/obs_host/      libobs replay helper (C++)
native/obs_mixer/     libobs helper with the experimental audio mixer (C++)
```

## Develop

Requirements (Windows 10/11): Visual Studio 2022 Build Tools (C++), Rust, Node.js LTS, CMake.

```powershell
npm install
npm run tauri dev          # run the app
npm run preview:design     # Hub design preview in a browser: http://localhost:1430/preview.html?theme=windows
```

Checks:

```powershell
npx tsc --noEmit
cd src-tauri; cargo test --lib; cargo clippy
```

The clipping runtime (OBS binaries in `src-tauri/runtime`) is not stored in git; copy it from a
release build before running clipping in development.

## Twitch API (Client ID)

Twitch widgets use the official Twitch API once the user presses **Connect Twitch** in a Twitch
widget's settings (device-code sign-in: the app shows a code, the user approves it on
twitch.tv/activate; tokens are stored encrypted with Windows DPAPI). Without a connected account,
or in a build with no Client ID, they use the public decapi.me service.

To enable sign-in, register the app once:

1. Go to https://dev.twitch.tv/console/apps and sign in (two-factor authentication must be on).
2. **Register Your Application**: Name `Snow's Widgets`, OAuth Redirect URL `http://localhost`,
   Category `Application Integration`, Client Type **Public**.
3. Copy the **Client ID** into `CLIENT_ID` in `src-tauri/src/twitch.rs` (or set the
   `SNOW_TWITCH_CLIENT_ID` environment variable when building). A Client ID is not a secret.

## Build an installer

```powershell
npm run tauri build -- --bundles nsis
```

The installer appears in `src-tauri\target\release\bundle\nsis\`. Read
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) before publishing an installer.

## Settings and data

Settings and widgets: `%APPDATA%\com.localhub.widgets\config.json` (a corrupt file is kept as
`config.json.bak`). Clips: `Videos\Snow's Widgets` unless a Clipping widget chooses another folder.

Created by Snow · Discord: Sn5i · X: @xSnow55
