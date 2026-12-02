# Snow's Widgets

Free, lightweight widgets that live **right inside your Windows 11 taskbar**: app folders, live PC
metrics, a RAM optimizer, running apps, instant-replay clipping, OBS, Streamer.bot, Twitch and a
full Twitch chat. They sit in the taskbar's free space beside your apps, step aside as you open
more, and fold into a "+N" button when there's no room left. Hover a widget to peek at its
numbers; click it for the full popup.

Prefer a bar of its own? Pick the **Snow bar** (docked above the taskbar) or a **Floating bar** in
Settings › Bar. Widgets can also open as panels around the Start menu (**Start Companion**).

**Download:** https://github.com/Sn5i/snows-widgets/releases/latest (free, Windows 10/11 x64).
Windows SmartScreen may warn the first time because the installer is not code-signed:
choose **More info → Run anyway**.

Built with **Tauri 2** (Rust) + **React 19** + **TypeScript** + **Tailwind CSS 4**. Clipping uses a
small native helper built on **libobs** (OBS Studio 33).

## Widgets

| Widget | What it does |
|---|---|
| **App Folders** | Groups of apps (Gaming, Streaming, AI…). Open one, or **Open All** with a stagger delay. Optional shortcuts for the drawer and for Open All. |
| **Metrics** | CPU, GPU (busiest / 3D / codec), RAM, and temperatures when LibreHardwareMonitor is running, with mini graphs and per-app details. |
| **RAM Optimizer** | Memory pressure and top apps, **Optimize now**, **Deep clean** (as administrator) and optional automatic optimizing. |
| **Running Apps** | Every open window: switch, minimize, close, live previews. |
| **Clipping** | Instant replay (30 s to 9 min) on the Snow Engine: 720p to Native, 15 to 120 FPS, H.264 / HEVC / AV1, MP4 or MKV, multi-track audio with per-source mute, clips named after your game. |
| **OBS** | Go live, record, switch scenes, save the OBS replay, and an OBS audio mixer (mute + volume). |
| **Streamer.bot** | Your chosen Streamer.bot actions as one-click buttons. |
| **Twitch** | Live status, viewers, uptime and a Windows notification when a channel goes live. |
| **Snow's Chat** | A full Twitch chat window for any streamer: badges, mod tools, replies, mentions, BetterTTV / 7TV / FFZ emotes. |

**Where they live** (Settings › Bar):

- **Taskbar** (default): inside the Windows taskbar's free space, left and right of your apps.
  In a fullscreen game the widgets hide and live numbers pause; clipping keeps running.
- **Snow bar**: a bar of its own, docked above the taskbar.
- **Floating bar**: a small bar on any screen edge.
- **Start Companion** (Taskbar or Snow bar): widgets open as panels around the Start menu.

The **Hub** (main window) has Home, Widgets (a page for every widget), Clips (library with play,
trim, rename, favorites) and Settings. One **Snow** look, dark or light with Windows, or
**Match background** (colours from your own background photo). English and Arabic.

## Project layout

```
src/                  React frontend (one bundle, several window kinds: hub, taskbar, appbar, popup, companion, chat…)
  hub/                Main window pages
  taskbar/            The widget zones drawn inside the Windows taskbar ("+N", tooltips)
  ui/                 Snow UI kit: buttons, switches, cards, loader
  widgets/<name>/     One folder per widget: tile, popup, editor, config types
  chat/               Snow's Chat
  lib/                api.ts (all Rust commands), store.ts (shared state), theme.ts
  preview/            Design preview mock (not part of the app build)
src-tauri/src/        Rust backend
  lib.rs              App startup, tray, windows
  commands/           Everything the frontend can invoke, grouped by area
  capture/            Clipping options and the native replay supervisor
  taskbar_host.rs     Finds the taskbar's free space and places the widget zones there
  taskbar_fit.rs, taskbar_scan.rs   Fitting widgets into each side; reading the taskbar's buttons
  appbar.rs, companion.rs, layout.rs, popup.rs, hotkeys.rs, memory.rs, appearance.rs, …
native/engine/        Snow Engine: libobs replay helper (C++), built by native/obs_host and native/obs_mixer
native/common/        Encoder choice shared by the helpers (with a test)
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

### Clipping runtime (OBS)

The OBS files in `src-tauri/runtime` are not stored in git. To build them:

1. Download the official **OBS Studio 33.0.1** Windows zip from
   https://github.com/obsproject/obs-studio/releases/tag/33.0.1 and extract it.
2. Build the helpers: `cmake -S native\obs_host -B native\obs_host\build -G "Visual Studio 17 2022" -A x64`
   then `cmake --build native\obs_host\build --config Release` (same for `native\obs_mixer`).
3. `powershell -ExecutionPolicy Bypass -File tools\stage-runtime.ps1 -ObsDir <extracted OBS folder>`
   copies only the modules clipping uses (about 75 MB) plus the license texts.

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

## Release

**GitHub Actions (recommended):** push a tag that matches the version in
`src-tauri/tauri.conf.json`, e.g. `git tag v0.9.0` then `git push origin v0.9.0`. The
"Build release" workflow builds the helpers, stages the OBS runtime from the official OBS 33.0.1
zip, builds the installer and opens a **draft** release with the installer and `latest.json`.
It needs the repository secret `TAURI_SIGNING_PRIVATE_KEY`. Code signing: see
[docs/SIGNING.md](docs/SIGNING.md).

**Locally:**

```powershell
powershell -ExecutionPolicy Bypass -File tools\release.ps1 -Notes "What changed"
```

This builds the installer and `latest.json` into `release\<version>\`. Upload both to a GitHub
release tagged `v<version>`; installed copies then offer the update. The updater signing key lives
outside the repo in `%USERPROFILE%\.tauri\snows-widgets-updater.key`. Keep a backup: without it,
existing installs cannot accept future updates.

## Settings and data

Settings and widgets: `%APPDATA%\com.sn5i.snowswidgets\config.json` (a corrupt file is kept as
`config.json.bak`). Clips: `Videos\Snow's Widgets` unless a Clipping widget chooses another folder.

## Code signing policy

Free code signing provided by [SignPath.io](https://signpath.io), certificate by
[SignPath Foundation](https://signpath.org).

- Committers and reviewers: [Sn5i](https://github.com/Sn5i)
- Approvers: [Sn5i](https://github.com/Sn5i)

Only installers built by this repository's GitHub Actions workflow
(`.github/workflows/release.yml`) from the public source are signed, and every release is approved
by hand before signing.

## Privacy

This program will not transfer any information to other networked systems unless specifically
requested by the user or the person installing or operating it. In detail:

- **Updates:** about 20 seconds after start (and from About) it downloads `latest.json` from this
  repository's GitHub releases to see whether a new version exists. Nothing about you is sent.
- **Twitch widgets** (only if you add one): ask the Twitch API, or decapi.me when Twitch is not
  connected, for the channels you entered, and load avatars/thumbnails from Twitch's CDN.
  "Connect Twitch" signs in on twitch.tv; the token stays on your PC, encrypted with Windows DPAPI.
- **Snow's Chat** (only if you open it): connects to Twitch chat for the channel you pick, loads
  emotes from BetterTTV, 7TV and FrankerFaceZ, and recent messages from recent-messages.robotty.de.
- **OBS and Streamer.bot** (only if you turn them on in Settings › Connections): talk to OBS and
  Streamer.bot on your own PC (localhost).
- **Temperatures** (optional): read from LibreHardwareMonitor on your own PC (localhost).
- Clips, settings and logs stay on your PC. There is no telemetry, analytics or account.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE) and [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Created by Snow · Discord: Sn5i · X: @xSnow55
