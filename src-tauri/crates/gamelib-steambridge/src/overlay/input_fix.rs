//! The overlay's dev input probe and release experiment (`overlayLaunch.ts`, Phase 60-11 and 60-15; the pure half, ported in
//! 97.2-01 by the operator's decision to keep them).
//!
//! The probe is a diagnostic dylib that logs what input reaches the game. It is armed only by the process's own
//! `GAMELIB_OVERLAY_INPUT_PROBE`, exactly `1`; a second variable, `GAMELIB_OVERLAY_RELEASE_EXPERIMENT`, picks one of three
//! release-on-open experiments from a closed list.
//!
//! **Nothing here reads the process environment** (T-88-33): the caller hands in the two named variables' values, so a
//! stray variable can never arm anything. The effect half (the dev probe's dylib build and path) is a later plan's.

use std::path::Path;

use crate::drm::paths::join_normalised;

/// The release-on-open experiments (60-15), an exact-match allowlist. `key:release+block` is excluded on purpose: the
/// shim's `sendEvent:` block would swallow the Shift+Tab the key source counts.
pub const RELEASE_EXPERIMENTS: [&str; 3] = ["cb:release", "cb:release+block", "key:release"];

/// `isValidReleaseExperiment`: whether `value` is one of [`RELEASE_EXPERIMENTS`], exactly.
pub fn is_valid_release_experiment(value: &str) -> bool {
    RELEASE_EXPERIMENTS.contains(&value)
}

/// The dev input probe (`OverlayProbe`): the diagnostic dylib, its log, and the experiment when one is picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayProbe {
    pub dylib_path: String,
    pub log_path: String,
    pub experiment: Option<String>,
}

/// `overlayInputProbeFromEnv`: the probe when `probe_env` (the value of `GAMELIB_OVERLAY_INPUT_PROBE`) is exactly `1`,
/// else `None`. The log is `<trace_root>/input-probe-<appId>-<now>.log`; the experiment is kept only when
/// `experiment_env` (`GAMELIB_OVERLAY_RELEASE_EXPERIMENT`) is one of [`RELEASE_EXPERIMENTS`].
///
/// Two differences from the TypeScript, both fixing a path the probe's log could be steered through (T-97.2-01): an `app_id`
/// that is not one to ten digits answers `None` (the TypeScript joined whatever it was given, so `../../x` left the trace
/// root), and a `trace_root` that is not absolute answers `None` (the TypeScript's relative log path was refused later by
/// the path check, so the probe was dropped either way). The first is recorded as a delta
/// (`overlay_pure--probe-app-id-must-be-digits`).
pub fn overlay_input_probe_from_env(
    probe_env: Option<&str>,
    experiment_env: Option<&str>,
    app_id: &str,
    trace_root: &Path,
    dylib_path: &Path,
    now_ms: u64,
) -> Option<OverlayProbe> {
    if probe_env != Some("1") {
        return None;
    }
    let plain_id =
        !app_id.is_empty() && app_id.len() <= 10 && app_id.bytes().all(|b| b.is_ascii_digit());
    let trace_root = trace_root.to_string_lossy();
    if !plain_id || !trace_root.starts_with('/') {
        return None;
    }
    let log_name = format!("input-probe-{app_id}-{now_ms}.log");
    Some(OverlayProbe {
        dylib_path: dylib_path.to_string_lossy().into_owned(),
        log_path: join_normalised(&trace_root, &[&log_name]),
        experiment: experiment_env
            .filter(|e| is_valid_release_experiment(e))
            .map(str::to_string),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(probe_env: Option<&str>, experiment: Option<&str>) -> Option<OverlayProbe> {
        overlay_input_probe_from_env(
            probe_env,
            experiment,
            "620",
            Path::new("/g/trace"),
            Path::new("/r/probe.dylib"),
            1_700_000_000_000,
        )
    }

    #[test]
    fn only_the_exact_value_one_arms_the_probe() {
        assert!(probe(Some("1"), None).is_some());
        for off in [
            None,
            Some("0"),
            Some("true"),
            Some(""),
            Some(" 1"),
            Some("11"),
        ] {
            assert_eq!(probe(off, None), None, "{off:?}");
        }
    }

    #[test]
    fn the_experiment_is_an_exact_three_word_allowlist() {
        for word in RELEASE_EXPERIMENTS {
            assert_eq!(
                probe(Some("1"), Some(word)).and_then(|p| p.experiment),
                Some(word.to_string())
            );
        }
        for bad in [
            "key:release+block",
            "garbage",
            "",
            "CB:RELEASE",
            "cb:release ",
        ] {
            assert_eq!(
                probe(Some("1"), Some(bad)).expect("armed").experiment,
                None,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn the_log_sits_in_the_trace_root() {
        let p = probe(Some("1"), None).expect("armed");
        assert_eq!(p.log_path, "/g/trace/input-probe-620-1700000000000.log");
        assert_eq!(p.dylib_path, "/r/probe.dylib");
    }

    #[test]
    fn an_app_id_that_could_leave_the_trace_root_arms_nothing() {
        for bad in ["../../x", "", "abc", "12345678901", "6/20"] {
            assert_eq!(
                overlay_input_probe_from_env(
                    Some("1"),
                    None,
                    bad,
                    Path::new("/g/trace"),
                    Path::new("/r/probe.dylib"),
                    1
                ),
                None,
                "{bad:?}"
            );
        }
    }
}
