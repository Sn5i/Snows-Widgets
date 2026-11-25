//! PowerShell-backed helpers: icon extraction, installed-app scan, Start-button lookup.
//!
//! The scripts in ../scripts are embedded in the binary and written to
//! %APPDATA%\<identifier>\ at startup so they can be run with `powershell -File`.

use serde::{Deserialize, Serialize};
use std::{fs, path::Path, process::Command};
use tauri::{AppHandle, Manager};

const APPS_PS1: &str = include_str!("../scripts/apps.ps1");
const TASKBAR_PS1: &str = include_str!("../scripts/taskbar.ps1");

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inspected {
    pub name: String,
    pub kind: String, // "file" | "url"
    pub icon_path: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedApp {
    pub name: String,
    pub target: String,
    pub kind: String,
    pub icon_path: Option<String>,
}

/// Write the embedded scripts (with a UTF-8 BOM so Windows PowerShell 5.1 reads them right).
pub fn install_scripts(dir: &Path) {
    let _ = fs::write(dir.join("apps.ps1"), format!("\u{feff}{APPS_PS1}"));
    let _ = fs::write(dir.join("taskbar.ps1"), format!("\u{feff}{TASKBAR_PS1}"));
}

/// Keep child processes from flashing a console window.
pub fn quiet(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

fn run_script(dir: &Path, script: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
    ])
    .arg(dir.join(script))
    .args(args);
    quiet(&mut cmd);
    let out = cmd.output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

pub fn inspect(app: &AppHandle, target: &str) -> Inspected {
    let t = target.trim();

    if t.contains("://") {
        let host = t
            .split("://")
            .nth(1)
            .unwrap_or(t)
            .split('/')
            .next()
            .unwrap_or(t)
            .trim_start_matches("www.")
            .to_string();
        return Inspected {
            name: host,
            kind: "url".into(),
            icon_path: None,
        };
    }

    let name = Path::new(t)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| t.to_string());

    Inspected {
        name,
        kind: "file".into(),
        icon_path: extract_icon(app, t),
    }
}

fn extract_icon(app: &AppHandle, path: &str) -> Option<String> {
    let dir = app.path().app_data_dir().ok()?;
    let icons = dir.join("icons");
    fs::create_dir_all(&icons).ok()?;
    let out = run_script(
        &dir,
        "apps.ps1",
        &[
            "-Mode",
            "icon",
            "-Target",
            path,
            "-OutDir",
            &icons.to_string_lossy(),
        ],
    )?;
    let p = out.lines().last()?.trim().to_string();
    if !p.is_empty() && Path::new(&p).exists() {
        Some(p)
    } else {
        None
    }
}

/// Scan Start Menu shortcuts + Microsoft Store apps and extract their icons (cached).
pub fn scan(app: &AppHandle) -> Vec<ScannedApp> {
    let Ok(dir) = app.path().app_data_dir() else {
        return vec![];
    };
    let icons = dir.join("icons");
    let _ = fs::create_dir_all(&icons);
    let Some(out) = run_script(
        &dir,
        "apps.ps1",
        &["-Mode", "scan", "-OutDir", &icons.to_string_lossy()],
    ) else {
        return vec![];
    };
    // Be tolerant of any stray output before the JSON array.
    let json = out
        .find('[')
        .map(|i| out[i..].trim().to_string())
        .unwrap_or_default();
    serde_json::from_str(&json).unwrap_or_default()
}
