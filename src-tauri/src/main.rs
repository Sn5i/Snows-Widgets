// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // The Glass-mode taskbar guard: a tiny copy of the app that only waits (see appbar.rs).
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--taskbar-guard-launch" {
        // Start the real guard and leave at once, so the guard isn't part of the app's process
        // tree: Task Manager's "End task" (and "End process tree") would end it with the app.
        snows_widgets_lib::spawn_detached(&["--taskbar-guard", &args[2]]);
        return;
    }
    if args.len() >= 3 && args[1] == "--taskbar-guard" {
        snows_widgets_lib::taskbar_guard(args[2].parse().unwrap_or(0));
        return;
    }
    snows_widgets_lib::run()
}
