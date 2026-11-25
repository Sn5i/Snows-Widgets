//! Small helpers for talking to the Windows shell.

use crate::icons;
use std::process::Command;

/// Run a PowerShell snippet without a console window and return its standard output.
pub fn powershell(script: &str) -> Option<String> {
    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-STA",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        script,
    ]);
    icons::quiet(&mut cmd);
    let out = cmd.output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Open a folder in File Explorer.
pub fn open_folder(path: &str) {
    let _ = Command::new("explorer.exe").arg(path).spawn();
}
