//! Trim a clip without re-encoding: copy the samples between Start and End into
//! "<name> (trim).mp4" next to the original. The original file is never touched.
//!
//! Works for MP4 clips with H.264 video and AAC audio (Snow's default). The start moves back to
//! the nearest keyframe (Snow records one every 2 seconds), so nothing is decoded or re-encoded.

use mp4::{
    AacConfig, AvcConfig, MediaConfig, MediaType, Mp4Config, Mp4Reader, Mp4Sample, Mp4Writer,
    TrackConfig, TrackType,
};
use std::{
    fs::File,
    io::{BufReader, BufWriter},
    path::{Path, PathBuf},
};

pub const UNSUPPORTED: &str = "Trim works on MP4 / H.264 clips";

/// Start time (in the track's timescale) of each sample, from the sample-to-time table.
fn sample_times(stts: impl Iterator<Item = (u32, u32)>, count: u32) -> Vec<u64> {
    let mut times = Vec::with_capacity(count as usize);
    let mut t = 0u64;
    for (sample_count, sample_delta) in stts {
        for _ in 0..sample_count {
            times.push(t);
            t += sample_delta as u64;
        }
    }
    times.truncate(count as usize);
    times
}

/// The last keyframe at or before `target` (both in the same timescale). Sample ids are 1-based.
pub fn keyframe_at_or_before(times: &[u64], sync: Option<&[u32]>, target: u64) -> (u32, u64) {
    let is_sync = |id: u32| sync.is_none_or(|s| s.binary_search(&id).is_ok());
    let mut best = (1, 0);
    for (i, &t) in times.iter().enumerate() {
        let id = i as u32 + 1;
        if t > target {
            break;
        }
        if is_sync(id) {
            best = (id, t);
        }
    }
    best
}

/// "C:/Clips/VALORANT 2026-11-28 21-49-07.mp4" -> ".../VALORANT 2026-11-28 21-49-07 (trim).mp4",
/// or "(trim 2)", "(trim 3)"... when that name is taken.
pub fn trimmed_path(src: &Path) -> PathBuf {
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let dir = src.parent().unwrap_or(Path::new("."));
    let mut n = 1;
    loop {
        let name = if n == 1 {
            format!("{stem} (trim).mp4")
        } else {
            format!("{stem} (trim {n}).mp4")
        };
        let p = dir.join(name);
        if !p.exists() {
            return p;
        }
        n += 1;
    }
}

/// Copy `start..end` seconds of `src` into a new file. Returns the new file's path and the
/// real start (snapped to a keyframe).
pub fn trim(src: &Path, start: f64, end: f64) -> Result<(PathBuf, f64), String> {
    if !(start.is_finite() && end.is_finite()) || start < 0.0 || end <= start + 0.5 {
        return Err("Choose an end at least half a second after the start".into());
    }
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext != "mp4" {
        return Err(UNSUPPORTED.into());
    }
    let file = File::open(src).map_err(|e| e.to_string())?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    let mut reader = Mp4Reader::read_header(BufReader::new(file), size).map_err(|_| UNSUPPORTED)?;
    if reader.is_fragmented() {
        return Err(UNSUPPORTED.into());
    }

    // Tracks in file order; video must be H.264, audio AAC.
    let mut ids: Vec<u32> = reader.tracks().keys().copied().collect();
    ids.sort_unstable();
    let mut configs = Vec::new();
    let mut video: Option<(u32, u32)> = None; // (track id, timescale)
    for id in &ids {
        let t = &reader.tracks()[id];
        let media = match (t.track_type(), t.media_type()) {
            (Ok(TrackType::Video), Ok(MediaType::H264)) => {
                video.get_or_insert((*id, t.timescale()));
                MediaConfig::AvcConfig(AvcConfig {
                    width: t.width(),
                    height: t.height(),
                    seq_param_set: t
                        .sequence_parameter_set()
                        .map_err(|_| UNSUPPORTED)?
                        .to_vec(),
                    pic_param_set: t.picture_parameter_set().map_err(|_| UNSUPPORTED)?.to_vec(),
                })
            }
            (Ok(TrackType::Audio), Ok(MediaType::AAC)) => MediaConfig::AacConfig(AacConfig {
                bitrate: t.bitrate(),
                profile: t.audio_profile().map_err(|_| UNSUPPORTED)?,
                freq_index: t.sample_freq_index().map_err(|_| UNSUPPORTED)?,
                chan_conf: t.channel_config().map_err(|_| UNSUPPORTED)?,
            }),
            _ => return Err(UNSUPPORTED.into()),
        };
        configs.push((
            *id,
            TrackConfig {
                track_type: t.track_type().map_err(|_| UNSUPPORTED)?,
                timescale: t.timescale(),
                language: t.language().to_string(),
                media_conf: media,
            },
        ));
    }
    let (video_id, video_ts) = video.ok_or(UNSUPPORTED)?;

    // Snap the start back to a keyframe so the copy starts with a full picture.
    let vt = &reader.tracks()[&video_id];
    let stbl = &vt.trak.mdia.minf.stbl;
    let stts = stbl
        .stts
        .entries
        .iter()
        .map(|e| (e.sample_count, e.sample_delta));
    let times = sample_times(stts, vt.sample_count());
    let sync = stbl.stss.as_ref().map(|s| s.entries.as_slice());
    let (_, key_time) = keyframe_at_or_before(&times, sync, (start * video_ts as f64) as u64);
    let cut_start = key_time as f64 / video_ts as f64;
    let cut_end = end;

    let out_path = trimmed_path(src);
    let tmp = out_path.with_extension("mp4.part");
    let result = (|| -> Result<(), String> {
        let out = BufWriter::new(File::create(&tmp).map_err(|e| e.to_string())?);
        let mut writer = Mp4Writer::write_start(
            out,
            &Mp4Config {
                major_brand: str::parse("isom").unwrap(),
                minor_version: 512,
                compatible_brands: vec![
                    str::parse("isom").unwrap(),
                    str::parse("iso2").unwrap(),
                    str::parse("avc1").unwrap(),
                    str::parse("mp41").unwrap(),
                ],
                timescale: 1000,
            },
        )
        .map_err(|e| e.to_string())?;
        for (_, cfg) in &configs {
            writer.add_track(cfg).map_err(|e| e.to_string())?;
        }
        for (out_id, (id, cfg)) in configs.iter().enumerate() {
            let ts = cfg.timescale as f64;
            let (from, to) = (
                (cut_start * ts).round() as u64,
                (cut_end * ts).round() as u64,
            );
            let count = reader.sample_count(*id).map_err(|e| e.to_string())?;
            let mut offset: Option<u64> = None;
            for sample_id in 1..=count {
                let Some(s) = reader
                    .read_sample(*id, sample_id)
                    .map_err(|e| e.to_string())?
                else {
                    continue;
                };
                if s.start_time < from {
                    continue;
                }
                if s.start_time >= to {
                    break;
                }
                let base = *offset.get_or_insert(from.min(s.start_time));
                writer
                    .write_sample(
                        out_id as u32 + 1,
                        &Mp4Sample {
                            start_time: s.start_time - base,
                            ..s
                        },
                    )
                    .map_err(|e| e.to_string())?;
            }
        }
        writer.write_end().map_err(|e| e.to_string())?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Could not trim: {e}"));
    }
    std::fs::rename(&tmp, &out_path).map_err(|e| e.to_string())?;
    Ok((out_path, cut_start))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyframe_snaps_back() {
        // 30 fps in a 90 kHz timescale, keyframe every 60 frames (2 s).
        let times: Vec<u64> = (0..300).map(|i| i * 3000).collect();
        let sync = [1u32, 61, 121, 181, 241];
        assert_eq!(
            keyframe_at_or_before(&times, Some(&sync), 5 * 90_000),
            (121, 4 * 90_000)
        );
        assert_eq!(keyframe_at_or_before(&times, Some(&sync), 0), (1, 0));
        // no sync table = every frame is a keyframe
        assert_eq!(
            keyframe_at_or_before(&times, None, 5 * 90_000),
            (151, 5 * 90_000)
        );
    }

    #[test]
    fn trimmed_names_never_overwrite() {
        let dir = std::env::temp_dir().join("snow-trim-name-test");
        let _ = std::fs::create_dir_all(&dir);
        let src = dir.join("Clip 1.mp4");
        let first = trimmed_path(&src);
        assert_eq!(first.file_name().unwrap(), "Clip 1 (trim).mp4");
        std::fs::write(&first, b"x").unwrap();
        assert_eq!(
            trimmed_path(&src).file_name().unwrap(),
            "Clip 1 (trim 2).mp4"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_bad_ranges_and_formats() {
        assert!(trim(Path::new("x.mp4"), 5.0, 5.2).is_err());
        assert_eq!(trim(Path::new("x.mkv"), 0.0, 5.0).unwrap_err(), UNSUPPORTED);
    }

    /// Trims a real clip: `SNOW_TRIM_TEST=<path to an .mp4> cargo test --lib -- --ignored real_trim`
    #[test]
    #[ignore]
    fn real_trim() {
        let src = PathBuf::from(std::env::var("SNOW_TRIM_TEST").expect("SNOW_TRIM_TEST"));
        let (out, start) = trim(&src, 3.0, 8.0).expect("trim");
        println!("trimmed {} from {start:.2}s", out.display());
        assert!(std::fs::metadata(&out).unwrap().len() > 10_000);
    }
}
