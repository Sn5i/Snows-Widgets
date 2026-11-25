//! Appearance helpers for the app themes:
//!
//! * read the Windows appearance (app light/dark mode, accent color, transparency effects),
//! * give the Hub window the Windows 11 Mica material,
//! * derive a color palette from the user's background photo ("Match background").

use serde::Serialize;
use std::{collections::HashMap, sync::Mutex};

/// The parts of the Windows personalization settings the themes follow.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WindowsAppearance {
    /// Settings > Personalization > Colors > "Choose your default app mode" is Light.
    pub apps_light: bool,
    /// The Windows (taskbar/Start) mode is Light.
    pub system_light: bool,
    /// Accent color as `#rrggbb`, if Windows reports one.
    pub accent: Option<String>,
    /// Settings > Personalization > Colors > "Transparency effects" is on.
    pub transparency: bool,
}

#[cfg(windows)]
pub fn windows_appearance() -> WindowsAppearance {
    use crate::appbar::registry_dword;
    let personalize = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    // AccentColor is stored as ABGR.
    let accent = registry_dword(r"Software\Microsoft\Windows\DWM", "AccentColor").map(|abgr| {
        format!(
            "#{:02x}{:02x}{:02x}",
            abgr & 255,
            (abgr >> 8) & 255,
            (abgr >> 16) & 255
        )
    });
    WindowsAppearance {
        apps_light: registry_dword(personalize, "AppsUseLightTheme").unwrap_or(0) != 0,
        system_light: registry_dword(personalize, "SystemUsesLightTheme").unwrap_or(0) != 0,
        accent,
        transparency: registry_dword(personalize, "EnableTransparency").unwrap_or(1) != 0,
    }
}

#[cfg(not(windows))]
pub fn windows_appearance() -> WindowsAppearance {
    WindowsAppearance {
        apps_light: false,
        system_light: false,
        accent: None,
        transparency: false,
    }
}

/// Colors picked from a background photo.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Palette {
    /// Average color of the photo (used for surfaces).
    pub base: String,
    /// The most vivid common color (used as the accent).
    pub accent: String,
    /// Whether the photo is mostly light (pick a light theme).
    pub light: bool,
}

fn hex((r, g, b): (u8, u8, u8)) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Relative luminance 0..1 (sRGB approximation).
fn luminance((r, g, b): (u8, u8, u8)) -> f64 {
    (0.2126 * r as f64 + 0.7152 * g as f64 + 0.0722 * b as f64) / 255.0
}

/// HSV saturation 0..1.
fn saturation((r, g, b): (u8, u8, u8)) -> f64 {
    let max = r.max(g).max(b) as f64;
    let min = r.min(g).min(b) as f64;
    if max == 0.0 {
        0.0
    } else {
        (max - min) / max
    }
}

/// Build a palette from the photo's pixels: the average color plus the most vivid of the
/// common colors (pixels are bucketed into a coarse 4-bit-per-channel grid).
pub fn palette_from_pixels(pixels: impl Iterator<Item = (u8, u8, u8)>) -> Option<Palette> {
    let (mut sum_r, mut sum_g, mut sum_b, mut count) = (0u64, 0u64, 0u64, 0u64);
    let mut buckets: HashMap<(u8, u8, u8), (u64, u64, u64, u64)> = HashMap::new();
    for (r, g, b) in pixels {
        sum_r += r as u64;
        sum_g += g as u64;
        sum_b += b as u64;
        count += 1;
        let bucket = buckets.entry((r >> 4, g >> 4, b >> 4)).or_default();
        bucket.0 += r as u64;
        bucket.1 += g as u64;
        bucket.2 += b as u64;
        bucket.3 += 1;
    }
    if count == 0 {
        return None;
    }
    let base = (
        (sum_r / count) as u8,
        (sum_g / count) as u8,
        (sum_b / count) as u8,
    );
    // Among buckets holding at least 0.5% of the photo, prefer vivid, mid-bright colors.
    let accent = buckets
        .values()
        .filter(|b| b.3 * 200 >= count)
        .map(|b| ((b.0 / b.3) as u8, (b.1 / b.3) as u8, (b.2 / b.3) as u8, b.3))
        .max_by(|a, b| {
            let score = |c: &(u8, u8, u8, u64)| {
                let rgb = (c.0, c.1, c.2);
                let brightness_fit = 1.0 - (luminance(rgb) - 0.55).abs();
                saturation(rgb) * 2.0 + brightness_fit + (c.3 as f64 / count as f64)
            };
            score(a).total_cmp(&score(b))
        })
        .map(|c| (c.0, c.1, c.2))
        .unwrap_or(base);
    Some(Palette {
        base: hex(base),
        accent: hex(accent),
        light: luminance(base) > 0.55,
    })
}

/// Palettes already computed this session, by image path.
static PALETTE_CACHE: Mutex<Option<HashMap<String, Palette>>> = Mutex::new(None);

/// Decode a (small copy of the) photo and derive its palette. Cached per path.
pub fn background_palette(path: &str) -> Result<Palette, String> {
    if let Some(found) = PALETTE_CACHE
        .lock()
        .unwrap()
        .as_ref()
        .and_then(|c| c.get(path).cloned())
    {
        return Ok(found);
    }
    let image = image::open(path).map_err(|e| format!("Cannot read the background photo: {e}"))?;
    let small = image.thumbnail(96, 96).to_rgb8();
    let palette = palette_from_pixels(small.pixels().map(|p| (p[0], p[1], p[2])))
        .ok_or("The background photo is empty")?;
    PALETTE_CACHE
        .lock()
        .unwrap()
        .get_or_insert_with(HashMap::new)
        .insert(path.to_string(), palette.clone());
    Ok(palette)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_blue_photo_gives_dark_palette_with_blue_accent() {
        let mut pixels = vec![(20u8, 24u8, 40u8); 900];
        pixels.extend(vec![(60u8, 140u8, 240u8); 100]);
        let palette = palette_from_pixels(pixels.into_iter()).unwrap();
        assert!(!palette.light);
        assert_eq!(palette.accent, "#3c8cf0");
    }

    #[test]
    fn bright_photo_is_light() {
        let palette = palette_from_pixels(vec![(240u8, 236u8, 228u8); 50].into_iter()).unwrap();
        assert!(palette.light);
    }

    /// Prints this PC's Windows appearance: `cargo test --lib appearance -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn read_this_pc() {
        println!("{:?}", windows_appearance());
    }

    #[test]
    fn empty_photo_has_no_palette() {
        assert!(palette_from_pixels(std::iter::empty()).is_none());
    }
}
