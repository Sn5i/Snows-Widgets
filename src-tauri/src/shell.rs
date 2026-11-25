//! Small helpers for talking to the Windows shell.

use std::process::Command;

/// Open a folder in File Explorer.
pub fn open_folder(path: &str) {
    let _ = Command::new("explorer.exe").arg(path).spawn();
}
