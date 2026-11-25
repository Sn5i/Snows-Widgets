//! Opt-in local UI tones. No microphone, capture or device volume modifications.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
static MASK: AtomicU32 = AtomicU32::new(0);
static VOL: AtomicU32 = AtomicU32::new(25);
static BUSY: AtomicBool = AtomicBool::new(false);
const EVENTS: [&str; 7] = ["popup", "button", "start", "stop", "saved", "error", "live"];
pub fn configure(s: &crate::state::Settings) {
    VOL.store(s.sound_volume.min(100) as u32, Ordering::Relaxed);
    let mask = if s.sounds_enabled {
        EVENTS.iter().enumerate().fold(0, |m, (i, e)| {
            if s.sound_events.iter().any(|v| v.as_str() == *e) {
                m | (1 << i)
            } else {
                m
            }
        })
    } else {
        0
    };
    MASK.store(mask, Ordering::Relaxed);
}
pub fn enabled(event: &str) -> bool {
    EVENTS
        .iter()
        .position(|e| *e == event)
        .map(|i| VOL.load(Ordering::Relaxed) > 0 && MASK.load(Ordering::Relaxed) & (1 << i) != 0)
        .unwrap_or(false)
}
pub fn play(event: &str) {
    let Some(i) = EVENTS.iter().position(|e| *e == event) else {
        return;
    };
    let v = VOL.load(Ordering::Relaxed);
    if v == 0 || MASK.load(Ordering::Relaxed) & (1 << i) == 0 || BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(move || {
        #[cfg(windows)]
        tones(i, v);
        BUSY.store(false, Ordering::Release);
    });
}
#[cfg(windows)]
fn tones(i: usize, v: u32) {
    #[link(name = "winmm")]
    extern "system" {
        fn PlaySoundW(sound: *const u16, module: isize, flags: u32) -> i32;
    }
    let notes: &[f64] = match i {
        0 => &[660.0],
        1 => &[440.0],
        2 => &[523.25, 783.99],
        3 => &[783.99, 523.25],
        4 => &[659.25, 880.0, 1046.5],
        5 => &[330.0, 220.0],
        _ => &[523.25, 659.25, 783.99],
    };
    let rate = 24000u32;
    let n = if i < 2 { 1200 } else { 1500 };
    let len = (notes.len() * n * 2) as u32;
    let mut wav = Vec::with_capacity(len as usize + 44);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&(rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&len.to_le_bytes());
    for f in notes {
        for k in 0..n {
            let t = k as f64 / rate as f64;
            let env = (k as f64 / 100.0).min(1.0) * ((n - k) as f64 / 240.0).min(1.0);
            let phase = 2.0 * std::f64::consts::PI * f * t;
            let sample = ((phase.sin() + 0.2 * (phase * 3.0).sin()) * env * 5500.0 * v as f64
                / 100.0) as i16;
            wav.extend_from_slice(&sample.to_le_bytes());
        }
    }
    // SND_MEMORY | SND_SYNC | SND_NODEFAULT; retain the buffer until playback is done.
    unsafe {
        PlaySoundW(wav.as_ptr().cast(), 0, 0x0004 | 0x0002);
    }
}
#[tauri::command]
pub fn play_ui_sound(event: String) {
    if matches!(event.as_str(), "button" | "popup") {
        play(&event);
    }
}
