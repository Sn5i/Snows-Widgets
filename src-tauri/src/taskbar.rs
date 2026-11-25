//! Watches the Windows taskbar (a small PowerShell UI-Automation loop) so docked widgets can
//! follow the Start button and the app icons as they move.

use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tauri::{AppHandle, Manager};

/// Everything in physical pixels.
#[derive(Clone, Copy, Debug)]
pub struct TaskbarInfo {
    /// Start button rectangle
    pub sx: i32,
    pub sy: i32,
    pub sw: i32,
    pub sh: i32,
    /// Right edge of the last app button on the taskbar
    pub apps_right: i32,
}

impl TaskbarInfo {
    pub fn close_to(&self, o: &TaskbarInfo) -> bool {
        (self.sx - o.sx).abs() <= 2
            && (self.sy - o.sy).abs() <= 2
            && (self.sw - o.sw).abs() <= 2
            && (self.sh - o.sh).abs() <= 2
            && (self.apps_right - o.apps_right).abs() <= 2
    }
}

fn parse(line: &str) -> Option<TaskbarInfo> {
    let p: Vec<i32> = line
        .trim()
        .split(',')
        .filter_map(|s| s.trim().parse().ok())
        .collect();
    if p.len() == 5 && p[2] > 0 && p[3] > 0 {
        Some(TaskbarInfo {
            sx: p[0],
            sy: p[1],
            sw: p[2],
            sh: p[3],
            apps_right: p[4],
        })
    } else {
        None
    }
}

static STARTED: AtomicBool = AtomicBool::new(false);

/// Starts the watcher once. It restarts itself if the script ever exits (e.g. Explorer restarts).
pub fn ensure_watcher(app: &AppHandle) {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        let dir = match app.path().app_data_dir() {
            Ok(d) => d,
            Err(_) => return,
        };
        let mut cmd = Command::new("powershell");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(dir.join("taskbar.ps1"))
        .arg("-ParentPid")
        .arg(std::process::id().to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
        crate::icons::quiet(&mut cmd);

        if let Ok(mut child) = cmd.spawn() {
            if let Some(out) = child.stdout.take() {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if let Some(info) = parse(&line) {
                        crate::on_taskbar_info(&app, info);
                    }
                }
            }
            let _ = child.wait();
        }
        std::thread::sleep(Duration::from_secs(5));
    });
}
