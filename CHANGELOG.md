# Changelog

## 0.7.0

### New
- **Welcome setup** on first start: pick a look, docking, start with Windows, animations and (optionally) connect Twitch.
- **Auto-updates**: the app checks for a new version after start and from About; "Update and restart" installs it. Updates are signature-checked.
- New app identity (`com.sn5i.snowswidgets`). Settings, icons and images move over automatically from 0.6.
- **Connect Twitch**: sign in once (code approved on twitch.tv, no password in the app) and Twitch widgets use the official Twitch API: faster live status, viewers, title, category and followers. Without it they keep using decapi.me.
- **Themes:** Match Windows (follows Windows light/dark mode, accent color and transparency
  effects, with Mica behind the Hub), Windows Dark, Windows Light and Match background (colors
  taken from your background photo). The Snow themes are unchanged.
- **RAM Optimizer** replaces RAM Tune Up: Optimize now, Deep clean (as administrator) and optional
  automatic optimizing above a threshold. Existing "RAM Tune Up" widgets are renamed.
- **Shortcuts:** turn clipping on/off from anywhere, and launch a folder's Open All. All shortcut
  fields use a click-and-press key recorder.
- **Clips:** rename right on the clip's card.

### Changed
- Every Hub page shares one look: page subtitles, section titles, primary/secondary/danger buttons.
- Sounds are on by default for clipping on/off, clip errors and Twitch live; other sounds are opt-in.
- The pixel font (Pixelify Sans) is bundled, so it shows on every PC.

### Removed
- Legacy FFmpeg recorder, screenshot tools, audio taps and the old taskbar watcher (unused since
  native clipping), including their PowerShell scripts and the `cpal` dependency.

### Under the hood
- Clipping is lighter on the GPU: it never upscales (1440p on a 1080p monitor records at 1080p), NVIDIA NVENC uses a balanced preset without multipass or lookahead, and the screen is captured with DXGI Desktop Duplication when possible instead of always using Windows Graphics Capture (which copies every refresh of high-refresh monitors).
- Fixed the OBS module cache folder path; removed unused legacy encoder/capture settings from new Clipping widgets.
- Much smaller installer: the clipping runtime now contains only the OBS modules it uses (about 75 MB instead of 590 MB), with the license texts included.
- Open source under GPL-3.0-or-later.
- Lighter on memory: the Hub and popup windows tell WebView2 to trim their memory while hidden.
- Fewer PowerShell windows behind the scenes: the monitor list, "Run as administrator" launches and Twitch requests now use Windows directly (EnumDisplayMonitors, ShellExecute, built-in HTTPS). Only the app scan and icon extraction still use a script.
- Code formatted (Prettier, rustfmt), `lib.rs` split into focused modules, dead code removed,
  readable names and comments; unit tests for clip options, layout and palettes.

## 0.6.1

- RAM Tune Up uses the same hover panel, context menu and appearance controls as the other
  widgets. Its Start Companion slot starts hidden and can be assigned under Settings.
- Clipping supports 1920 × 1080 and 2560 × 1440. Switching to 1440p selects 30 FPS; 60 FPS can be
  chosen manually. Restart clipping after changing video settings.
- Diagnostics and its optional performance recorder were removed. Configuration backup and the
  taskbar re-align control are in Settings.
- Widget themes apply immediately when custom widget styles are enabled.

## 0.6 RC3

- The AppBar log resets on launch and restarts when it would exceed 1 MiB.
- Replay GPU compatibility: AMD AMF tested; NVIDIA NVENC untested. The replay helpers chose the
  encoder from graphics adapter 0 with no software fallback (fixed in 0.7).
