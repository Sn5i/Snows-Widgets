# Third-party components and distribution checklist
Read before publishing an installer. The source ZIP does not contain OBS or LHM binaries. The build script stages copies from the operator's own installation. Do not distribute the resulting installer publicly until license obligations have been reviewed and fulfilled.

- OBS Studio 33.0.1: https://github.com/obsproject/obs-studio ; GPL-2.0-or-later, confirm exact release and bundled component notices. Provide complete corresponding source and notices for redistributed GPL binaries and review the licensing implications of the libobs-linked helper; source ZIP alone is not sufficient. Review FFmpeg, codec, driver and other bundled component terms. Do not assume that dynamically loading libobs removes GPL obligations.
- LibreHardwareMonitor (optional local staging): https://github.com/LibreHardwareMonitor/LibreHardwareMonitor ; MPL-2.0 and third-party notices. Record exact version and source availability; do not bundle a user's configuration.
- Tauri / React / Rust / npm dependencies: audit exact locked dependency versions and include applicable notices before public release.
- Fonts and icons: review rights and notices before public release.
- Visual C++ runtime and WebView2: use Microsoft's official redistributables under their terms. Do not redistribute arbitrary system DLLs.
- No signing certificate is included. Local unsigned installer is not a trusted public release.
- Pixelify Sans font (bundled via @fontsource/pixelify-sans): SIL Open Font License 1.1; include the license text with releases.
