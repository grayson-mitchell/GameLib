//! The DRM mode's contracts: the `[bridge-drm]` launch anchor, the `drm-<step>` notice reason and the step error
//! (`steamclientLayerMode.ts`, Phase 97.1-03).
//!
//! Held to the `drm_pure` goldens recorded from the TypeScript (record before port, 95 D-03). The nine [`DrmStep`]s, the
//! `[bridge-notice]` line and the notice text already live in [`crate::head::notices`] (97-02): this module reuses them,
//! it does not port them twice. `resolveBridgeMode` and `isDrmStep` are not here either: the routing is the head's
//! (`head::launch`) and `DrmStep::from_wire` is `isDrmStep`.
//!
//! Lengths are UTF-16 code units ([`js_len`]), as the TypeScript counted them: a trace path with an astral character is
//! two units here as there.

use super::trace::js_len;
use crate::head::notices::normalise_cause;
pub use crate::head::notices::DrmStep;

/// The most characters (UTF-16 units) a step error's cause keeps (`DRM_CAUSE_MAX_CHARS`). The cut itself is
/// [`normalise_cause`]'s, shared with the `[bridge-notice]` line.
pub const DRM_CAUSE_MAX_CHARS: usize = 160;

/// The most characters (UTF-16 units) of the anchor's `trace=` path.
const MAX_ANCHOR_TRACE_CHARS: usize = 1024;

/// `drmNoticeReason`: `drm-<step>`, the `reason=` of a `[bridge-notice]` line.
pub fn drm_notice_reason(step: DrmStep) -> String {
    step.reason()
}

/// A DRM step that failed, with its cause readable and bounded (`DrmStepError`, minus the `status` word the Rust types
/// carry as the `Err` arm).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrmStepError {
    pub step: DrmStep,
    pub cause: String,
}

/// `drmStepError`: builds the error arm. The cause is normalised ([`normalise_cause`]): control characters and runs of
/// whitespace read as one space, the ends trimmed, at most [`DRM_CAUSE_MAX_CHARS`] units kept, `unknown` for nothing.
pub fn drm_step_error(step: DrmStep, cause: &str) -> DrmStepError {
    DrmStepError {
        step,
        cause: normalise_cause(cause),
    }
}

/// One to `max` ASCII digits (`^[0-9]{1,max}$`).
pub(crate) fn digits(text: &str, max: usize) -> bool {
    !text.is_empty() && text.len() <= max && text.bytes().all(|b| b.is_ascii_digit())
}

/// `^[0-9]{1,4}(\.[0-9]{1,6}){2,4}$`: a CrossOver `CFBundleVersion` (`26.3.0.39832`).
pub(crate) fn is_crossover_build(text: &str) -> bool {
    let mut parts = text.split('.');
    let Some(first) = parts.next() else {
        return false;
    };
    if !digits(first, 4) {
        return false;
    }
    let rest: Vec<&str> = parts.collect();
    (2..=4).contains(&rest.len()) && rest.iter().all(|part| digits(part, 6))
}

/// A control character as the TypeScript's `[\x00-\x1f\x7f]` meant it.
pub(crate) fn is_control(c: char) -> bool {
    c <= '\u{1f}' || c == '\u{7f}'
}

/// The four values of a `[bridge-drm]` anchor line. The text is the caller's; [`format_bridge_drm_anchor`] checks it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeDrmAnchorFields {
    /// One to ten digits.
    pub app_id: String,
    /// The CrossOver build the runner clone is keyed by.
    pub crossover: String,
    /// The Valve client's manifest version: one to twenty digits.
    pub client: String,
    /// The trace file's absolute path.
    pub trace: String,
}

/// `formatBridgeDrmAnchor`: `[bridge-drm] appId=<id> mode=steamclient-layer crossover=<build> client=<version>
/// trace=<file>`. `trace=` is deliberately the LAST field and runs to the end of the line, because the macOS app folder
/// holds a space (`Application Support`); the census parser reads it as the rest of the line. `None` for any invalid
/// field: an appId off `^[0-9]{1,10}$`, a build off the CrossOver shape, a client off `^[0-9]{1,20}$`, or a trace path
/// that is not absolute, is over 1024 UTF-16 units, or holds a control character. The head's fire step logs the line; the
/// launch refuses with `bottle-stage` on `None`.
pub fn format_bridge_drm_anchor(f: &BridgeDrmAnchorFields) -> Option<String> {
    if !digits(&f.app_id, 10) {
        return None;
    }
    if !is_crossover_build(&f.crossover) {
        return None;
    }
    if !digits(&f.client, 20) {
        return None;
    }
    if !f.trace.starts_with('/')
        || js_len(&f.trace) > MAX_ANCHOR_TRACE_CHARS
        || f.trace.chars().any(is_control)
    {
        return None;
    }
    Some(format!(
        "[bridge-drm] appId={} mode=steamclient-layer crossover={} client={} trace={}",
        f.app_id, f.crossover, f.client, f.trace
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(app: &str, build: &str, client: &str, trace: &str) -> BridgeDrmAnchorFields {
        BridgeDrmAnchorFields {
            app_id: app.to_string(),
            crossover: build.to_string(),
            client: client.to_string(),
            trace: trace.to_string(),
        }
    }

    #[test]
    fn the_anchor_keeps_the_trace_path_last_spaces_and_all() {
        let line = format_bridge_drm_anchor(&fields(
            "219990",
            "26.3.0.39832",
            "1761084000",
            "/g/a b/Application Support/t.log",
        ));
        assert_eq!(
            line.as_deref(),
            Some(
                "[bridge-drm] appId=219990 mode=steamclient-layer crossover=26.3.0.39832 client=1761084000 trace=/g/a b/Application Support/t.log"
            )
        );
    }

    #[test]
    fn the_trace_length_counts_utf16_units() {
        let ok = format!("/{}", "\u{1F600}".repeat(511));
        let long = format!("/{}", "\u{1F600}".repeat(512));
        assert!(format_bridge_drm_anchor(&fields("1", "1.2.3", "1", &ok)).is_some());
        assert!(format_bridge_drm_anchor(&fields("1", "1.2.3", "1", &long)).is_none());
    }

    #[test]
    fn a_crossover_build_has_three_to_five_parts() {
        for good in ["1.2.3", "1.2.3.4", "1.2.3.4.5", "9999.999999.0.1"] {
            assert!(is_crossover_build(good), "{good}");
        }
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4.5.6",
            "12345.1.2",
            "1.2.3.",
            "1..3",
            "a.b.c",
            "1.2.3\n",
        ] {
            assert!(!is_crossover_build(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_step_error_cause_is_normalised_and_bounded() {
        let long = "x".repeat(400);
        let err = drm_step_error(DrmStep::RunnerClone, &format!("a\tb\n  c {long}"));
        assert_eq!(err.step, DrmStep::RunnerClone);
        assert!(err.cause.starts_with("a b c x"));
        assert_eq!(err.cause.encode_utf16().count(), DRM_CAUSE_MAX_CHARS);
        assert_eq!(drm_step_error(DrmStep::ValveFetch, " \t ").cause, "unknown");
        assert_eq!(drm_notice_reason(DrmStep::BottleStage), "drm-bottle-stage");
    }
}
