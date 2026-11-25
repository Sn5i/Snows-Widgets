//! v0.6 Audio Engine v2, stage 1: validated routing graphs.
//!
//! Preserves the existing DirectShow and TCP capture paths. Both normal recording
//! and replay call this same router; source capture migration is a separate stage.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteMode {
    /// Historical behavior: one combined audio stream.
    Mixed,
    /// Historical behavior: one editable stream per input.
    Separate,
    /// v0.6 opt-in: one combined stream followed by the independent streams.
    MixedAndSeparate,
}

pub struct AudioRouting {
    pub arguments: Vec<String>,
}

pub fn build_routing(
    num_sources: usize,
    mode: RouteMode,
    source_labels: &[String],
) -> AudioRouting {
    if num_sources == 0 {
        return AudioRouting {
            arguments: Vec::new(),
        };
    }
    debug_assert_eq!(num_sources, source_labels.len());
    let mut args = Vec::new();
    let mut filters = String::new();
    for i in 1..=num_sources {
        if mode == RouteMode::MixedAndSeparate {
            filters.push_str(&format!(
                "[{i}:a]aresample=48000:async=1000,aformat=sample_fmts=fltp:channel_layouts=stereo,asplit=2[m{i}][a{i}];"
            ));
        } else {
            filters.push_str(&format!(
                "[{i}:a]aresample=48000:async=1000,aformat=sample_fmts=fltp:channel_layouts=stereo[a{i}];"
            ));
        }
    }
    // FFmpeg's amix normalization differs across versions. Preserve the
    // previously tested recipe so an existing mixed-only setup behaves the same.
    if mode == RouteMode::Mixed || mode == RouteMode::MixedAndSeparate {
        if num_sources > 1 {
            let label_prefix = if mode == RouteMode::Mixed { "a" } else { "m" };
            let ins: String = (1..=num_sources)
                .map(|i| format!("[{label_prefix}{i}]"))
                .collect();
            filters.push_str(&format!(
                "{ins}amix=inputs={num_sources}:duration=longest:dropout_transition=0,volume={num_sources}[mixed];"
            ));
        } else if mode == RouteMode::MixedAndSeparate {
            filters.push_str("[m1]anull[mixed];");
        } else {
            filters.push_str("[a1]anull[mixed];");
        }
    }
    args.extend([
        "-filter_complex".into(),
        filters.trim_end_matches(';').to_owned(),
    ]);
    let mut labels: Vec<String> = Vec::new();
    if mode != RouteMode::Separate {
        args.extend(["-map".into(), "[mixed]".into()]);
        labels.push("Mixed audio".into());
    }
    if mode != RouteMode::Mixed {
        for i in 1..=num_sources {
            args.extend(["-map".into(), format!("[a{i}]")]);
            labels.push(source_labels[i - 1].clone());
        }
    }
    for (i, title) in labels.iter().enumerate() {
        // FFmpeg metadata values are argv values, not a shell command.
        // Replace line breaks to prevent malformed container metadata.
        let clean = title.replace('\r', " ").replace('\n', " ");
        args.extend([format!("-metadata:s:a:{i}"), format!("title={clean}")]);
    }
    AudioRouting { arguments: args }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn labels(n: usize) -> Vec<String> {
        (1..=n).map(|i| format!("Device {i}")).collect()
    }
    fn mappings(args: &[String]) -> Vec<String> {
        args.windows(2)
            .filter(|w| w[0] == "-map")
            .map(|w| w[1].clone())
            .collect()
    }
    #[test]
    fn zero_sources_emits_no_audio_arguments() {
        assert!(build_routing(0, RouteMode::MixedAndSeparate, &[])
            .arguments
            .is_empty());
    }
    #[test]
    fn mixed_only_is_one_track() {
        let a = build_routing(3, RouteMode::Mixed, &labels(3));
        assert_eq!(mappings(&a.arguments), vec!["[mixed]"]);
        assert!(a.arguments.join(" ").contains("amix=inputs=3"));
    }
    #[test]
    fn separate_only_preserves_track_count() {
        let a = build_routing(2, RouteMode::Separate, &labels(2));
        assert_eq!(mappings(&a.arguments), vec!["[a1]", "[a2]"]);
    }
    #[test]
    fn both_outputs_mixed_first_then_individual_sources() {
        let a = build_routing(2, RouteMode::MixedAndSeparate, &labels(2));
        assert_eq!(mappings(&a.arguments), vec!["[mixed]", "[a1]", "[a2]"]);
        assert!(a.arguments.join(" ").contains("asplit=2"));
    }
    #[test]
    fn both_with_one_source_has_two_valid_outputs() {
        let a = build_routing(1, RouteMode::MixedAndSeparate, &labels(1));
        assert_eq!(mappings(&a.arguments), vec!["[mixed]", "[a1]"]);
        assert!(a.arguments.join(" ").contains("[m1]anull[mixed]"));
    }
}
