//! The overlay's dev input probe and release experiment (`overlayLaunch.ts`, Phase 60-11 and 60-15; the pure half, ported in
//! 97.2-01 by the operator's decision to keep them).
//!
//! The probe is a diagnostic dylib that logs what input reaches the game. It is armed only by the process's own
//! `GAMELIB_OVERLAY_INPUT_PROBE`, exactly `1`; a second variable, `GAMELIB_OVERLAY_RELEASE_EXPERIMENT`, picks one of three
//! release-on-open experiments from a closed list.
//!
//! **Nothing here reads the process environment** (T-88-33): the caller hands in the two named variables' values, so a
//! stray variable can never arm anything.
//!
//! 97.2-04 adds the effect half (`overlayInputArg`, `logOverlayInputOutcome` and `overlayProbeArg` of `launchOverlay.ts`):
//! which of the three dylibs a launch carries, and the one `overlay input fix=` outcome line every overlay launch logs. A
//! line carries words, an appId and a boolean, never a path or a thrown error's text (T-28-04, RESEARCH delta 3): the
//! TypeScript's `probe=on` line named the probe log's path and its `missing:` and `unavailable:` lines carried a Node
//! error's text, which the Rust drops (the `overlay_prepare` deltas).

use std::fs;
use std::path::{Path, PathBuf};

use super::paths::build_overlay_paths;
use super::prepare::OverlayContext;
use crate::drm::paths::join_normalised;
use crate::head::ports::NoticePorts;

/// The verdict code of the G1 experiment (`60-18 ## G1 experiment verdict`), named in every outcome line.
pub const OVERLAY_INPUT_FIX_CODE: &str = "X-RELEASE+BLOCK";

/// Which overlay route asks for the input fix. The DRM route is never one that carries it (D-04: unchanged); it only logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayRoute {
    /// The CrossOver clone (`tcp-clone`).
    TcpClone,
    /// A fallback engine's environment (`env`).
    Env,
    /// The DRM clone (`drm`).
    Drm,
}

impl OverlayRoute {
    /// `OVERLAY_INPUT_FIX_ROUTES.includes(route)`.
    fn carries_the_fix(self) -> bool {
        matches!(self, OverlayRoute::TcpClone | OverlayRoute::Env)
    }
}

/// `overlayInputLine`: `SteamGame: appId <id> overlay input fix=<code> applied=<bool>[ reason=<word>]`.
fn input_line(app_id: &str, applied: bool, reason: Option<&str>) -> String {
    let suffix = reason.map(|r| format!(" reason={r}")).unwrap_or_default();
    format!(
        "SteamGame: appId {app_id} overlay input fix={OVERLAY_INPUT_FIX_CODE} applied={applied}{suffix}"
    )
}

/// `overlayInputArg` (60-20, G1): the route-scoped `overlay_input.dylib`. Synchronous, no handle or timer, never raises a
/// notice (D-08). Together with [`log_overlay_input_outcome`] it logs exactly one `overlay input fix=` line per overlay
/// launch: a refusal (route, disabled, experiment, probe, missing) is logged here, and a candidate is returned unlogged, its
/// outcome logged once the launch values are known (60-REVIEW WR-04). The DRM route only logs.
///
/// The order is the TypeScript's: route, disabled (`GAMELIB_OVERLAY_INPUT_FIX=off`), experiment and probe (60-REVIEW WR-02:
/// never load the fix beside the probe, both hook the same entry points and each one's winemac caller check sees the other
/// image), then a regular file at the dylib's path (`lstat`: a link is not one). Anything that keeps the dylib from being
/// read is `missing`.
pub fn overlay_input_arg(
    ctx: &OverlayContext,
    notices: &dyn NoticePorts,
    app_id: &str,
    route: OverlayRoute,
) -> Option<PathBuf> {
    if !route.carries_the_fix() {
        notices.info(&input_line(app_id, false, Some("route")));
        return None;
    }
    if ctx.env.input_fix.as_deref() == Some("off") {
        notices.info(&input_line(app_id, false, Some("disabled")));
        return None;
    }
    let armed = overlay_input_probe_from_env(
        ctx.env.input_probe.as_deref(),
        ctx.env.release_experiment.as_deref(),
        app_id,
        Path::new("/"),
        &ctx.probe_dylib,
        0,
    );
    if let Some(probe) = armed {
        let reason = if probe.experiment.is_some() {
            "experiment"
        } else {
            "probe"
        };
        notices.info(&input_line(app_id, false, Some(reason)));
        return None;
    }
    if fs::symlink_metadata(&ctx.input_dylib).is_ok_and(|m| m.is_file()) {
        return Some(ctx.input_dylib.clone());
    }
    notices.warn(&input_line(app_id, false, Some("missing")));
    None
}

/// `logOverlayInputOutcome` (60-REVIEW WR-04): the outcome line of a candidate from [`overlay_input_arg`], read from the
/// values the launch actually carries (the `CX_ENV` tokens, or the `KEY=value` of the env values). `applied=true` only when
/// `DYLD_INSERT_LIBRARIES` names the module; otherwise (a prepare error, a runner refused, an unsafe path the value builder
/// dropped, a throw) `applied=false reason=not-injected`. No candidate, no line. Never fails.
pub fn log_overlay_input_outcome(
    notices: &dyn NoticePorts,
    app_id: &str,
    candidate: Option<&Path>,
    carried: &[String],
) {
    let Some(candidate) = candidate else {
        return;
    };
    let wanted = candidate.to_string_lossy();
    let key = "DYLD_INSERT_LIBRARIES=";
    let applied = carried.iter().any(|entry| {
        let Some(value) = entry.strip_prefix(key) else {
            return false;
        };
        let value = value
            .strip_prefix('\'')
            .and_then(|v| v.strip_suffix('\''))
            .filter(|_| value.len() >= 2)
            .unwrap_or(value);
        value.split(':').any(|part| part == wanted)
    });
    if applied {
        notices.info(&input_line(app_id, true, None));
    } else {
        notices.warn(&input_line(app_id, false, Some("not-injected")));
    }
}

/// `mkdirSync(traceRoot, { recursive: true, mode: 0o700 })`.
fn make_trace_root(root: &Path) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(root)
}

/// `overlayProbeArg` (60-11, G1): the dev-only input probe. Armed only when the process was started with
/// `GAMELIB_OVERLAY_INPUT_PROBE=1`. Never blocks a launch and never raises a notice: a missing or unusable probe logs one
/// warning of fixed words and the launch goes on without it. The trace root is made `0700` (it holds the probe's log).
///
/// The `probe=on` line names the experiment and nothing else: the TypeScript's also carried the probe log's path with the
/// home shortened to `~`, which the Rust drops (a log line carries no path).
pub fn overlay_probe_arg(
    ctx: &OverlayContext,
    notices: &dyn NoticePorts,
    app_id: &str,
    now_ms: u64,
) -> Option<OverlayProbe> {
    let trace_root = build_overlay_paths(&ctx.app_folder)?.trace_root;
    let probe = overlay_input_probe_from_env(
        ctx.env.input_probe.as_deref(),
        ctx.env.release_experiment.as_deref(),
        app_id,
        &trace_root,
        &ctx.probe_dylib,
        now_ms,
    )?;
    if !fs::symlink_metadata(&probe.dylib_path).is_ok_and(|m| m.is_file()) {
        notices.warn(&format!(
            "SteamGame: appId {app_id} overlay input probe=missing"
        ));
        return None;
    }
    if make_trace_root(&trace_root).is_err() {
        notices.warn(&format!(
            "SteamGame: appId {app_id} overlay input probe=unavailable"
        ));
        return None;
    }
    notices.info(&format!(
        "SteamGame: appId {app_id} overlay input probe=on experiment={}",
        probe.experiment.as_deref().unwrap_or("off")
    ));
    if ctx.env.release_experiment.is_some() && probe.experiment.is_none() {
        notices.warn(&format!(
            "SteamGame: appId {app_id} overlay release experiment=invalid (ignored)"
        ));
    }
    Some(probe)
}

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
