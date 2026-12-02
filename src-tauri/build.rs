fn main() {
    let mut windows = tauri_build::WindowsAttributes::new();
    // tauri-winres writes the icon path into a .rc file and escapes an apostrophe as \' , which the
    // Windows resource compiler can't read (the project lives under "Snow's Widgets"). Build from a
    // copy of the icon in a folder without one.
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    if manifest_dir.contains('\'') {
        let copy = std::env::temp_dir().join("snows-widgets-build-icon.ico");
        std::fs::copy("icons/icon.ico", &copy)
            .expect("copy icons/icon.ico for the resource compiler");
        windows = windows.window_icon_path(copy);
    }
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("tauri build step");
}
