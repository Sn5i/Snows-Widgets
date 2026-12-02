//! "Report a bug": zips the three logs plus a short info.txt on the Desktop, with the Windows user
//! name removed everywhere, so the user can attach it to a GitHub issue. Never includes
//! config.json or the Twitch token.

use std::io::Write;
use tauri::{AppHandle, Manager};

const LOGS: [&str; 3] = [
    "native-replay.log",
    "native-replay-events.log",
    "appbar.log",
];
const YOU: &str = "<you>";

/// Replace the user's profile folder (any letter case, `\` or `/`) and, when it is long enough to
/// be unambiguous (4+ characters), the bare user name with `<you>`.
pub fn anonymize(text: &str, user_profile: &str, user_name: &str) -> String {
    let mut out = replace_profile(text, user_profile);
    if user_name.chars().count() >= 4 {
        out = replace_word(&out, user_name);
    }
    out
}

/// `C:\Users\Name` → `C:\Users\<you>`, matching `/` or `\` and any ASCII letter case.
fn replace_profile(text: &str, profile: &str) -> String {
    let profile = profile.trim_end_matches(['\\', '/']);
    if profile.is_empty() || !profile.is_ascii() {
        return text.to_string();
    }
    let canonical = match profile.rfind(['\\', '/']) {
        Some(i) => format!("{}\\{YOU}", &profile[..i]),
        None => YOU.to_string(),
    };
    let fold = |b: u8| {
        if b == b'/' {
            b'\\'
        } else {
            b.to_ascii_lowercase()
        }
    };
    let needle: Vec<u8> = profile.bytes().map(fold).collect();
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut copied = 0;
    while i + needle.len() <= bytes.len() {
        let hit = bytes[i..i + needle.len()]
            .iter()
            .zip(&needle)
            .all(|(a, b)| fold(*a) == *b);
        // The name must end there (not "C:\Users\Snow123x").
        let ends = bytes
            .get(i + needle.len())
            .is_none_or(|c| !c.is_ascii_alphanumeric() && *c != b'_');
        if hit && ends {
            out.push_str(&text[copied..i]);
            out.push_str(&canonical);
            i += needle.len();
            copied = i;
        } else {
            i += 1;
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// Whole-word, ASCII-case-insensitive replacement of `word` with `<you>`.
fn replace_word(text: &str, word: &str) -> String {
    if !word.is_ascii() {
        return text.replace(word, YOU);
    }
    let w = word.as_bytes();
    let b = text.as_bytes();
    let is_word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut out = String::with_capacity(text.len());
    let (mut i, mut copied) = (0, 0);
    while i + w.len() <= b.len() {
        let hit = b[i..i + w.len()].eq_ignore_ascii_case(w)
            && (i == 0 || !is_word(b[i - 1]))
            && b.get(i + w.len()).is_none_or(|c| !is_word(*c));
        if hit {
            out.push_str(&text[copied..i]);
            out.push_str(YOU);
            i += w.len();
            copied = i;
        } else {
            i += 1;
        }
    }
    out.push_str(&text[copied..]);
    out
}

#[cfg(windows)]
fn reg_string(key: &str, value: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (k, v) = (wide(key), wide(value));
    let mut buf = vec![0u16; 512];
    let mut size = (buf.len() * 2) as u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            k.as_ptr(),
            v.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut _,
            &mut size,
        )
    } == 0;
    ok.then(|| String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]))
}
#[cfg(not(windows))]
fn reg_string(_: &str, _: &str) -> Option<String> {
    None
}

fn windows_version() -> String {
    const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let build = reg_string(KEY, "CurrentBuild").unwrap_or_default();
    let mut name = reg_string(KEY, "ProductName").unwrap_or_else(|| "Windows".into());
    // Windows 11 still reports "Windows 10" here; the build number tells them apart.
    if build.parse::<u32>().unwrap_or(0) >= 22000 {
        name = name.replace("Windows 10", "Windows 11");
    }
    let display = reg_string(KEY, "DisplayVersion").unwrap_or_default();
    format!("{name} {display} (build {build})")
}

fn gpu_names() -> Vec<String> {
    const CLASS: &str =
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    (0..8)
        .filter_map(|i| reg_string(&format!("{CLASS}\\{i:04}"), "DriverDesc"))
        .collect()
}

fn last_encoder_line(log: &str) -> Option<String> {
    log.lines()
        .rev()
        .find(|l| l.contains("[ENCODER]") || l.to_ascii_lowercase().contains("encoder:"))
        .map(|l| l.trim().to_string())
}

/// Builds the zip on the Desktop, opens Explorer with it selected and returns its path.
#[tauri::command]
pub(crate) fn create_bug_report(app: AppHandle) -> Result<String, String> {
    let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let desktop = app.path().desktop_dir().map_err(|e| e.to_string())?;
    let profile = std::env::var("USERPROFILE").unwrap_or_default();
    let user = std::env::var("USERNAME").unwrap_or_default();
    let clean = |s: &str| anonymize(s, &profile, &user);

    let stamp = chrono_like_stamp();
    let path = desktop.join(format!("Snow's Widgets bug report {stamp}.zip"));
    let file = std::fs::File::create(&path).map_err(|e| format!("Couldn't create the zip: {e}"))?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    let mut encoder = None;
    for name in LOGS {
        let Ok(bytes) = std::fs::read(data.join(name)) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        if name == "native-replay.log" {
            encoder = last_encoder_line(&text);
        }
        zip.start_file(name, opts).map_err(|e| e.to_string())?;
        zip.write_all(clean(&text).as_bytes())
            .map_err(|e| e.to_string())?;
    }
    let gpus = gpu_names();
    let info =
        format!(
        "Snow's Widgets {}\nWindows: {}\nGraphics: {}\nLast encoder line: {}\nCreated: {stamp}\n",
        app.package_info().version,
        windows_version(),
        if gpus.is_empty() { "unknown".into() } else { gpus.join(" | ") },
        encoder.unwrap_or_else(|| "none (clipping not used yet)".into()),
    );
    zip.start_file("info.txt", opts)
        .map_err(|e| e.to_string())?;
    zip.write_all(clean(&info).as_bytes())
        .map_err(|e| e.to_string())?;
    zip.finish().map_err(|e| e.to_string())?;

    let _ = std::process::Command::new("explorer.exe")
        .arg(format!("/select,{}", path.display()))
        .spawn();
    Ok(path.to_string_lossy().into_owned())
}

/// "2026-11-28 14-05-09" from the local clock, without extra crates.
fn chrono_like_stamp() -> String {
    #[cfg(windows)]
    unsafe {
        let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t);
        format!(
            "{:04}-{:02}-{:02} {:02}-{:02}-{:02}",
            t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
        )
    }
    #[cfg(not(windows))]
    {
        "now".into()
    }
}

#[cfg(test)]
mod tests {
    use super::anonymize;

    #[test]
    fn replaces_profile_path_any_case_and_slash() {
        let t = "C:\\Users\\Snow123\\AppData\\x c:/users/snow123/Videos";
        assert_eq!(
            anonymize(t, "C:\\Users\\Snow123", "Snow123"),
            "C:\\Users\\<you>\\AppData\\x C:\\Users\\<you>/Videos"
        );
    }

    #[test]
    fn replaces_bare_user_name() {
        assert_eq!(
            anonymize("user=Snow123 ok", "C:\\Users\\Snow123", "Snow123"),
            "user=<you> ok"
        );
    }

    #[test]
    fn short_names_only_replaced_in_paths() {
        assert_eq!(
            anonymize("Alpha C:\\Users\\Al\\x", "C:\\Users\\Al", "Al"),
            "Alpha C:\\Users\\<you>\\x"
        );
    }

    #[test]
    fn longer_folder_names_are_not_mistaken_for_the_profile() {
        assert_eq!(
            anonymize("C:\\Users\\Snow1234\\x", "C:\\Users\\Snow123", "Snow123"),
            "C:\\Users\\Snow1234\\x"
        );
    }
}
