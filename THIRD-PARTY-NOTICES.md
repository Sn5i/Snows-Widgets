# Third-party components

Snow's Widgets is free software under the **GNU General Public License v3.0 or later**
(see `LICENSE`). Source code: https://github.com/Sn5i/snows-widgets

The installer includes these third-party components. Their license texts are installed in
`runtime\licenses\` next to the app.

| Component | Version | License | Source |
|---|---|---|---|
| OBS Studio / libobs, with its FFmpeg, x264 and encoder plugins (only the modules clipping needs) | 33.0.1 | GPL-2.0-or-later | https://github.com/obsproject/obs-studio/tree/33.0.1 |
| Snow's clipping helpers (`native/obs_host`, `native/obs_mixer`) | 0.7.0 | GPL-3.0-or-later | this repository, `native/` |
| Pixelify Sans font (via @fontsource/pixelify-sans) | 5.x | SIL Open Font License 1.1 | https://github.com/eifetx/Pixelify-Sans |
| Microsoft Visual C++ Redistributable (x64) | 14.x | Microsoft redistributable terms | https://learn.microsoft.com/cpp/windows/latest-supported-vc-redist |
| Tauri, React and other Rust / npm libraries | see `Cargo.lock`, `package-lock.json` | MIT / Apache-2.0 and similar permissive licenses | their registries |

Not bundled: **LibreHardwareMonitor** (MPL-2.0) is optional; the Metrics widget only reads
temperatures from it when you run it yourself. **WebView2** comes from Windows or Microsoft's
official bootstrapper.

The OBS runtime in `src-tauri\runtime` is not stored in git. `tools\stage-runtime.ps1` builds it
from an official OBS Studio 33.0.1 download (see README).
