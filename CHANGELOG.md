# Changelog

## 1.0.0

### New
- **Glass bar**: a frosted glass bar that takes the Windows taskbar's place, with Start, your pinned and open apps, widgets, hidden icons, sound, network and the clock. Pins and open apps stay in sync with Windows, right-click shows each app's real jump list, and hovering an app shows live previews. Auto-hide, glass darkness and icon size are in Settings › More settings › Bar.
- **OBS popup**: pause and resume a recording, turn the replay buffer on or off, and choose which scenes and audio sources show (OBS widget › settings). "Start / stop replay buffer" can also get a shortcut.
- **Remote control** (Settings › More settings › Connections): Stream Deck buttons and scripts on this PC can trigger Snow's Widgets actions.

### Changed
- **A simpler app.** Settings shows the basics first (Look, Bar style, Startup), and everything else is one click away under **More settings**. Widget pages put the live widget and its main options on top, with the rest under **More options**. Clipping Studio keeps format, encoder and codec under **Advanced**.
- Home is calmer: the "Configured widgets" and "Capture backend" boxes are gone, and "+ Add New Widget" shows only on Home and Widgets.
- On the Widgets page, Delete moved into each widget's **⋯** menu. In My Clips, Delete stays quiet until you point at it.
- If Snow's Widgets closes unexpectedly, the Windows taskbar comes back by itself, and a crashed window reloads on its own.
- More of the app is in Arabic, including the bar styles and the taskbar tooltips.

### Removed
- **Streamer.bot** support. Its local listener lives on as Remote control; your on/off setting, port and key carry over.

## 0.9.0

### New
- **Widgets live inside your Windows taskbar**, in its free space left and right of your apps. Open more apps and they step aside; when there's no room left they fold into a **"+N"** button that lists the rest.
- **Hover a widget to peek** at its live numbers (for example CPU, GPU and RAM with temperatures) without opening a popup.
- **Game mode**: in a fullscreen game the taskbar widgets hide and live numbers pause. Clipping keeps running.
- **Drag to reorder** widgets on each side; right-click › Move to left / right side.
- If the taskbar has had no room for a while, Snow's Widgets offers once to switch to the Snow bar ("Not now" / "Don't ask again").
- **One new Snow look**, dark or light with Windows, or Match background. New buttons, switches, cards and a snowflake loader across the app, popups and the Start Companion.

### Changed
- **Taskbar is the new default** for every install. Want the old bar? Settings › Bar › **Snow bar** (or Floating bar).
- The taskbar is followed with Windows events instead of a fast poll, so the widgets cost less CPU.
- The Start Companion works with widgets in the taskbar too, not only with the Snow bar.
- The old pixel style and the Windows / Match Windows themes are replaced by the Snow look.

## 0.8.0

### New
- **A dashboard for every widget**: open it from the sidebar or the Easy access cards on the Home page.
- **Snow Engine clipping**: 720p to Native, 15 to 120 FPS, quality, encoder, H.264 / HEVC / AV1, MP4 or MKV, and a one-click Performance mode.
- **Mute any audio source in your clips** from the popup, the Home page or its own shortcut; Wave Link users can add Stream Mix in one click.
- **Clips are named after your game**, and you can trim a clip in the Clips library before sharing it.
- **Clip saved card**: a small card above the bar (or a Windows notification, or nothing) with the clip's name; click it to open My Clips. Settings › Appearance › "When a clip is saved".
- **Snow's Chat**: a full Twitch chat window for any streamer: badges, mod tools, replies, mentions, sub and raid cards, recent messages, viewers, BetterTTV / 7TV / FFZ emotes and themes.
- **OBS and Streamer.bot** links (Settings › Connections), an OBS audio mixer in the OBS popup and Start Companion.
- **Shortcuts page** for every Snow's Widgets action (works with Stream Deck).
- **Start Companion**: drag panels anywhere; widgets of the same type share one tabbed panel.
- **Update reminder** with a Later button, **Report a bug** in one click, and a **What's new** screen after updates.
- **Arabic**: Settings › Appearance › Language.
- Metrics: CPU and GPU temperatures turn green, yellow or red, with a tip that explains what is normal.
- Ctrl + / Ctrl − / Ctrl 0 resize the app.

### Changed
- Settings has a cleaner look; your Twitch account lives there now.
- Floating Bar: choose its length, smoother rounded edges, smoother widget dragging on the bar.
- The "Clip saved" sound is on for new installs.

### Under the hood (lighter, nothing removed)
- Metrics only scans every running app while a Metrics popup, Home or the Start Companion is open (the bar only needs CPU / GPU / RAM totals).
- The Start Companion checks for the Start menu 4 times a second when idle instead of 33, and goes fast only while Start is open.
- Hidden windows (Home, popup, Floating Bar, chat, Start Companion panels) ask WebView2 to use less memory.
- The Floating Bar window is only created when you use it.
- Windows theme changes are pushed by one listener instead of timers in every window.
- The Clipping tile checks its status every 3 s while clipping is off (instantly on any change).
- Each window loads only its own part of the app; Home settings stop refreshing while Home is closed.
- A Content-Security-Policy now limits what the app's pages may load.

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
- Clipping is lighter on the GPU: it never upscales (1440p on a 1080p monitor records at 1080p), NVIDIA NVENC uses a balanced preset without multipass or lookahead.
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
