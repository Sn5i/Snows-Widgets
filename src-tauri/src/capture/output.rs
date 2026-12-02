//! Clip output choices for the Snow Engine: size, bitrate, encoder/codec and file names.
//! Pure functions, so every rule here is unit-tested.

/// The engine's encoder ids per brand and codec: (zero-copy "texture" id, copy/fallback id).
const AMD: [(&str, &str, &str); 3] = [
    ("h264", "h264_texture_amf", "h264_fallback_amf"),
    ("hevc", "h265_texture_amf", "h265_fallback_amf"),
    ("av1", "av1_texture_amf", "av1_fallback_amf"),
];
const NVIDIA: [(&str, &str, &str); 3] = [
    ("h264", "obs_nvenc_h264_tex", "obs_nvenc_h264_cuda"),
    ("hevc", "obs_nvenc_hevc_tex", "obs_nvenc_hevc_cuda"),
    ("av1", "obs_nvenc_av1_tex", "obs_nvenc_av1_cuda"),
];
const INTEL: [(&str, &str, &str); 3] = [
    ("h264", "obs_qsv11_v2", "obs_qsv11"),
    ("hevc", "obs_qsv11_hevc", "obs_qsv11_hevc"),
    ("av1", "obs_qsv11_av1", "obs_qsv11_av1"),
];
pub const VENDOR_AMD: u32 = 0x1002;
pub const VENDOR_NVIDIA: u32 = 0x10DE;
pub const VENDOR_INTEL: u32 = 0x8086;

/// Output size for a resolution choice (720, 1080, 1440, or 0 = the monitor's own size).
/// Never upscales: a choice taller than the monitor steps down to the largest that fits.
pub fn output_size(resolution: u32, monitor_w: u32, monitor_h: u32) -> (u32, u32) {
    let even = |v: u32| (v.max(2)) & !1;
    if resolution == 0 {
        return (even(monitor_w), even(monitor_h));
    }
    for (h, w) in [(1440u32, 2560u32), (1080, 1920), (720, 1280)] {
        if h <= resolution && h <= monitor_h {
            return (w, h);
        }
    }
    (even(monitor_w), even(monitor_h))
}

/// Video bitrate in kbps. "medium" keeps 0.7's bitrates (20 Mbps at 1080p, 30 Mbps at 1440p).
pub fn bitrate_kbps(quality: &str, width: u32, height: u32, fps: u32, custom_mbps: u32) -> u32 {
    if quality == "custom" {
        return custom_mbps.clamp(2, 80) * 1000;
    }
    let pixels = width as u64 * height as u64;
    let medium = match height {
        720 if width == 1280 => 10_000.0,
        1080 if width == 1920 => 20_000.0,
        1440 if width == 2560 => 30_000.0,
        _ => 20_000.0 * pixels as f64 / (1920.0 * 1080.0),
    };
    let fps_factor = match fps {
        0..=15 => 0.6,
        16..=60 => 1.0,
        _ => 1.5,
    };
    let level = match quality {
        "low" => 0.5,
        "high" => 1.5,
        _ => 1.0,
    };
    ((medium * fps_factor * level / 500.0).round() * 500.0).clamp(2_000.0, 80_000.0) as u32
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncoderPick {
    pub id: String,
    /// short reason shown to the user, e.g. "AMD · AV1"
    pub reason: String,
    pub codec: String,
}

fn brand_table(brand: &str) -> Option<&'static [(&'static str, &'static str, &'static str); 3]> {
    match brand {
        "amd" => Some(&AMD),
        "nvidia" => Some(&NVIDIA),
        "intel" => Some(&INTEL),
        _ => None,
    }
}

fn brand_name(brand: &str) -> &'static str {
    match brand {
        "amd" => "AMD",
        "nvidia" => "NVIDIA",
        "intel" => "Intel",
        _ => "CPU",
    }
}

fn vendor_brand(vendor: u32) -> &'static str {
    match vendor {
        VENDOR_AMD => "amd",
        VENDOR_NVIDIA => "nvidia",
        VENDOR_INTEL => "intel",
        _ => "",
    }
}

/// The encoder id for one brand and codec, preferring the zero-copy id on the display GPU's brand.
fn brand_encoder(
    brand: &str,
    codec: &str,
    display_brand: &str,
    has: &dyn Fn(&str) -> bool,
) -> Option<String> {
    if brand == "cpu" {
        return (codec == "h264" && has("obs_x264")).then(|| "obs_x264".to_string());
    }
    let (_, texture, copy) = brand_table(brand)?.iter().find(|(c, _, _)| *c == codec)?;
    if brand == display_brand && has(texture) {
        return Some(texture.to_string());
    }
    has(copy).then(|| copy.to_string())
}

/// Choose the encoder for `preference` (auto | amd | nvidia | intel | cpu) and `codec`
/// (h264 | hevc | av1) from what this PC registered. Falls back to Auto, then to H.264.
pub fn pick_encoder(
    preference: &str,
    codec: &str,
    display_vendor: u32,
    registered: &[String],
) -> Option<EncoderPick> {
    let has = |id: &str| registered.iter().any(|r| r == id);
    let display = vendor_brand(display_vendor);
    let auto_order: Vec<&str> = [display, "nvidia", "amd", "intel", "cpu"]
        .into_iter()
        .filter(|b| !b.is_empty())
        .fold(Vec::new(), |mut v, b| {
            if !v.contains(&b) {
                v.push(b);
            }
            v
        });
    let try_codec = |codec: &str| -> Option<(String, &str)> {
        if preference != "auto" {
            if let Some(id) = brand_encoder(preference, codec, display, &has) {
                return Some((id, preference));
            }
        }
        auto_order
            .iter()
            .find_map(|b| brand_encoder(b, codec, display, &has).map(|id| (id, *b)))
    };
    let codec_name = |c: &str| match c {
        "hevc" => "HEVC",
        "av1" => "AV1",
        _ => "H.264",
    };
    if let Some((id, brand)) = try_codec(codec) {
        let mut reason = format!("{} · {}", brand_name(brand), codec_name(codec));
        if preference != "auto" && brand != preference {
            reason.push_str(&format!(" ({} not available here)", brand_name(preference)));
        }
        return Some(EncoderPick {
            id,
            reason,
            codec: codec.to_string(),
        });
    }
    let (id, brand) = try_codec("h264")?;
    Some(EncoderPick {
        id,
        reason: format!(
            "{} · H.264 ({} not available here)",
            brand_name(brand),
            codec_name(codec)
        ),
        codec: "h264".into(),
    })
}

/// Which brands and codecs this PC can record with (for greying out choices in the UI).
pub fn available(registered: &[String]) -> (Vec<&'static str>, Vec<&'static str>) {
    let has = |id: &str| registered.iter().any(|r| r == id);
    let mut brands = Vec::new();
    let mut codecs = Vec::new();
    for (brand, table) in [("amd", &AMD), ("nvidia", &NVIDIA), ("intel", &INTEL)] {
        for (codec, texture, copy) in table.iter() {
            if has(texture) || has(copy) {
                if !brands.contains(&brand) {
                    brands.push(brand);
                }
                if !codecs.contains(codec) {
                    codecs.push(*codec);
                }
            }
        }
    }
    if has("obs_x264") {
        brands.push("cpu");
        if !codecs.contains(&"h264") {
            codecs.insert(0, "h264");
        }
    }
    (brands, codecs)
}

/// Windows that are not a game or app worth naming a clip after.
const NOT_A_GAME: [&str; 8] = [
    "explorer",
    "snows-widgets",
    "searchhost",
    "startmenuexperiencehost",
    "shellexperiencehost",
    "applicationframehost",
    "lockapp",
    "textinputhost",
];

/// "VALORANT" from the window in front (its title, else its program name). None for the desktop,
/// Explorer and Snow's Widgets itself, so those clips keep the "Snow-…" name.
pub fn game_name(window_title: &str, exe_stem: &str) -> Option<String> {
    let exe = exe_stem.trim().to_ascii_lowercase();
    if exe.is_empty() || NOT_A_GAME.contains(&exe.as_str()) {
        return None;
    }
    let clean = |s: &str| {
        let kept: String = s
            .chars()
            .map(|c| {
                if c.is_control() || "<>:\"/\\|?*".contains(c) {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        let joined = kept.split_whitespace().collect::<Vec<_>>().join(" ");
        let trimmed = joined
            .trim_matches(|c: char| c == '.' || c == ' ')
            .to_string();
        trimmed
            .chars()
            .take(60)
            .collect::<String>()
            .trim()
            .to_string()
    };
    // Apps put what you're looking at before " - " ("#general - Discord", "Video - Google Chrome");
    // keep only the app part so a clip name never shows a chat channel or page title.
    let app_part = window_title
        .rsplit_once(" - ")
        .or_else(|| window_title.rsplit_once(" — "))
        .or_else(|| window_title.rsplit_once(" | "))
        .map(|(_, app)| app)
        .unwrap_or(window_title);
    let title = clean(app_part);
    let name = if title.is_empty() {
        clean(exe_stem)
    } else {
        title
    };
    (!name.is_empty()).then_some(name)
}

/// "Snow-2026-11-28-21-49-07.mp4" + "VALORANT" -> "VALORANT 2026-11-28 21-49-07.mp4".
pub fn renamed_clip(file_name: &str, game: &str) -> Option<String> {
    let stem = file_name.strip_prefix("Snow-")?;
    let (stamp, ext) = stem.rsplit_once('.')?;
    let parts: Vec<&str> = stamp.split('-').collect();
    if parts.len() != 6 {
        return None;
    }
    Some(format!(
        "{game} {}-{}-{} {}-{}-{}.{ext}",
        parts[0], parts[1], parts[2], parts[3], parts[4], parts[5]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }
    const AMD_PC: [&str; 7] = [
        "h264_texture_amf",
        "h264_fallback_amf",
        "h265_texture_amf",
        "h265_fallback_amf",
        "av1_texture_amf",
        "av1_fallback_amf",
        "obs_x264",
    ];

    #[test]
    fn output_size_presets_and_native() {
        assert_eq!(output_size(720, 2560, 1440), (1280, 720));
        assert_eq!(output_size(1080, 2560, 1440), (1920, 1080));
        assert_eq!(output_size(1440, 2560, 1440), (2560, 1440));
        assert_eq!(output_size(0, 3440, 1440), (3440, 1440));
    }

    #[test]
    fn output_size_never_upscales() {
        assert_eq!(output_size(1440, 1920, 1080), (1920, 1080));
        assert_eq!(output_size(1080, 1366, 768), (1280, 720));
        assert_eq!(output_size(720, 1024, 600), (1024, 600));
    }

    #[test]
    fn medium_keeps_07_bitrates() {
        assert_eq!(bitrate_kbps("medium", 1920, 1080, 30, 0), 20_000);
        assert_eq!(bitrate_kbps("medium", 1920, 1080, 60, 0), 20_000);
        assert_eq!(bitrate_kbps("medium", 2560, 1440, 60, 0), 30_000);
    }

    #[test]
    fn low_high_custom_and_fps() {
        assert_eq!(bitrate_kbps("low", 1280, 720, 30, 0), 5_000);
        assert_eq!(bitrate_kbps("high", 1920, 1080, 30, 0), 30_000);
        assert_eq!(bitrate_kbps("low", 1280, 720, 15, 0), 3_000);
        assert_eq!(bitrate_kbps("medium", 1920, 1080, 120, 0), 30_000);
        assert_eq!(bitrate_kbps("custom", 1920, 1080, 60, 12), 12_000);
        assert_eq!(bitrate_kbps("custom", 1920, 1080, 60, 500), 80_000);
    }

    #[test]
    fn auto_uses_display_gpu_zero_copy() {
        let p = pick_encoder("auto", "h264", VENDOR_AMD, &ids(&AMD_PC)).unwrap();
        assert_eq!(p.id, "h264_texture_amf");
        let p = pick_encoder("auto", "av1", VENDOR_AMD, &ids(&AMD_PC)).unwrap();
        assert_eq!(
            (p.id.as_str(), p.codec.as_str()),
            ("av1_texture_amf", "av1")
        );
    }

    #[test]
    fn missing_brand_falls_back_to_auto() {
        let p = pick_encoder("nvidia", "h264", VENDOR_AMD, &ids(&AMD_PC)).unwrap();
        assert_eq!(p.id, "h264_texture_amf");
        assert!(p.reason.contains("NVIDIA not available"));
    }

    #[test]
    fn missing_codec_falls_back_to_h264() {
        let pc = ids(&["obs_nvenc_h264_tex", "obs_x264"]);
        let p = pick_encoder("auto", "av1", VENDOR_NVIDIA, &pc).unwrap();
        assert_eq!(
            (p.id.as_str(), p.codec.as_str()),
            ("obs_nvenc_h264_tex", "h264")
        );
        assert!(p.reason.contains("AV1 not available"));
    }

    #[test]
    fn laptop_intel_display_with_nvidia_uses_cuda_copy() {
        let pc = ids(&[
            "obs_qsv11_v2",
            "obs_nvenc_h264_tex",
            "obs_nvenc_h264_cuda",
            "obs_x264",
        ]);
        assert_eq!(
            pick_encoder("nvidia", "h264", VENDOR_INTEL, &pc)
                .unwrap()
                .id,
            "obs_nvenc_h264_cuda"
        );
        assert_eq!(
            pick_encoder("auto", "h264", VENDOR_INTEL, &pc).unwrap().id,
            "obs_qsv11_v2"
        );
    }

    #[test]
    fn cpu_and_nothing() {
        assert_eq!(
            pick_encoder("cpu", "h264", VENDOR_AMD, &ids(&AMD_PC))
                .unwrap()
                .id,
            "obs_x264"
        );
        assert_eq!(pick_encoder("auto", "h264", 0, &[]), None);
    }

    #[test]
    fn available_lists_brands_and_codecs() {
        let (brands, codecs) = available(&ids(&AMD_PC));
        assert_eq!(brands, vec!["amd", "cpu"]);
        assert_eq!(codecs, vec!["h264", "hevc", "av1"]);
    }

    #[test]
    fn game_names() {
        assert_eq!(
            game_name("VALORANT  ", "VALORANT-Win64-Shipping").as_deref(),
            Some("VALORANT")
        );
        assert_eq!(game_name("", "cs2").as_deref(), Some("cs2"));
        assert_eq!(game_name("Program Manager", "explorer"), None);
        assert_eq!(game_name("Snow's Widgets", "snows-widgets"), None);
        assert_eq!(
            game_name("Fortnite: <Season> 3", "FortniteClient").as_deref(),
            Some("Fortnite Season 3")
        );
        assert_eq!(
            game_name("#chat Winter - Discord", "Discord").as_deref(),
            Some("Discord")
        );
        assert_eq!(
            game_name("Counter-Strike 2", "cs2").as_deref(),
            Some("Counter-Strike 2")
        );
    }

    #[test]
    fn renaming() {
        assert_eq!(
            renamed_clip("Snow-2026-11-28-21-49-07.mp4", "VALORANT").as_deref(),
            Some("VALORANT 2026-11-28 21-49-07.mp4")
        );
        assert_eq!(renamed_clip("Other.mp4", "X"), None);
    }
}
