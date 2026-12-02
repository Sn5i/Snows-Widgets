//! Short pixel-style UI tones, synthesized in memory and played on the default output device.
//! No microphone, capture or device-volume changes.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Every event that can play a tone, in bit order for [`ENABLED_MASK`].
const EVENTS: [&str; 7] = ["popup", "button", "start", "stop", "saved", "error", "live"];

/// Bit `i` set = `EVENTS[i]` is enabled.
static ENABLED_MASK: AtomicU32 = AtomicU32::new(0);
/// Volume 0..=100.
static VOLUME: AtomicU32 = AtomicU32::new(25);
/// Only one tone plays at a time; extra requests are dropped.
static PLAYING: AtomicBool = AtomicBool::new(false);

/// Events that are on for a fresh install: clipping on/off, clip saved, clip errors and Twitch
/// going live. Popup and button tones stay off until the user enables them.
pub fn default_events() -> Vec<String> {
    ["start", "stop", "saved", "error", "live"]
        .into_iter()
        .map(String::from)
        .collect()
}

/// Apply the user's sound settings.
pub fn configure(settings: &crate::state::Settings) {
    VOLUME.store(settings.sound_volume.min(100) as u32, Ordering::Relaxed);
    let mask = if settings.sounds_enabled {
        EVENTS.iter().enumerate().fold(0, |mask, (bit, event)| {
            if settings.sound_events.iter().any(|e| e == event) {
                mask | (1 << bit)
            } else {
                mask
            }
        })
    } else {
        0
    };
    ENABLED_MASK.store(mask, Ordering::Relaxed);
}

/// Whether `event` would currently make a sound.
pub fn enabled(event: &str) -> bool {
    EVENTS
        .iter()
        .position(|e| *e == event)
        .map(|bit| {
            VOLUME.load(Ordering::Relaxed) > 0
                && ENABLED_MASK.load(Ordering::Relaxed) & (1 << bit) != 0
        })
        .unwrap_or(false)
}

/// Play the tone for `event` in the background, if it is enabled.
pub fn play(event: &str) {
    let Some(index) = EVENTS.iter().position(|e| *e == event) else {
        return;
    };
    let volume = VOLUME.load(Ordering::Relaxed);
    if volume == 0
        || ENABLED_MASK.load(Ordering::Relaxed) & (1 << index) == 0
        || PLAYING.swap(true, Ordering::AcqRel)
    {
        return;
    }
    std::thread::spawn(move || {
        #[cfg(windows)]
        play_tones(index, volume);
        PLAYING.store(false, Ordering::Release);
    });
}

/// Build a small 16-bit mono WAV for the event's notes and play it synchronously.
#[cfg(windows)]
fn play_tones(event_index: usize, volume: u32) {
    #[link(name = "winmm")]
    extern "system" {
        fn PlaySoundW(sound: *const u16, module: isize, flags: u32) -> i32;
    }
    const SND_SYNC: u32 = 0x0000;
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_MEMORY: u32 = 0x0004;
    const SAMPLE_RATE: u32 = 24_000;

    // Note frequencies (Hz) per event, in EVENTS order.
    let notes: &[f64] = match event_index {
        0 => &[660.0],                  // popup
        1 => &[440.0],                  // button
        2 => &[523.25, 783.99],         // clipping on: rising
        3 => &[783.99, 523.25],         // clipping off: falling
        4 => &[659.25, 880.0, 1046.5],  // clip saved: arpeggio
        5 => &[330.0, 220.0],           // error: low
        _ => &[523.25, 659.25, 783.99], // Twitch live: chord up
    };
    let samples_per_note = if event_index < 2 { 1200 } else { 1500 };
    let data_len = (notes.len() * samples_per_note * 2) as u32;

    let mut wav = Vec::with_capacity(data_len as usize + 44);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for frequency in notes {
        for k in 0..samples_per_note {
            let t = k as f64 / SAMPLE_RATE as f64;
            // Quick fade in/out so notes don't click.
            let envelope =
                (k as f64 / 100.0).min(1.0) * ((samples_per_note - k) as f64 / 240.0).min(1.0);
            let phase = 2.0 * std::f64::consts::PI * frequency * t;
            let sample =
                ((phase.sin() + 0.2 * (phase * 3.0).sin()) * envelope * 5500.0 * volume as f64
                    / 100.0) as i16;
            wav.extend_from_slice(&sample.to_le_bytes());
        }
    }
    // Synchronous so the buffer stays alive until playback finishes.
    unsafe {
        PlaySoundW(
            wav.as_ptr().cast(),
            0,
            SND_MEMORY | SND_SYNC | SND_NODEFAULT,
        );
    }
}

/// Frontend-triggered tones (only the UI events; capture events are played by Rust).
#[tauri::command]
pub fn play_ui_sound(event: String) {
    if matches!(event.as_str(), "button" | "popup") {
        play(&event);
    }
}
