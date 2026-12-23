//! The overlay policy (`overlayPolicy.ts`): D-01 default on, D-02 a per-game toggle, D-03 a known fix can turn it off and
//! the user wins both ways. No global switch.

use serde_json::Value;

use crate::session::registry::RunEvidence;

/// A title's stored overlay override (`OverlayOverride`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayOverride {
    Automatic,
    On,
    Off,
}

/// `parseOverlayOverride`: the stored value is user-written and unvalidated; only the strings `on` and `off` count.
pub fn parse_overlay_override(value: Option<&Value>) -> OverlayOverride {
    match value.and_then(Value::as_str) {
        Some("on") => OverlayOverride::On,
        Some("off") => OverlayOverride::Off,
        _ => OverlayOverride::Automatic,
    }
}

/// Why the overlay is on or off (`source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlaySource {
    Platform,
    User,
    KnownFix,
    Default,
}

impl OverlaySource {
    /// The TypeScript's word: `platform`, `user`, `known-fix` or `default`.
    pub fn as_str(self) -> &'static str {
        match self {
            OverlaySource::Platform => "platform",
            OverlaySource::User => "user",
            OverlaySource::KnownFix => "known-fix",
            OverlaySource::Default => "default",
        }
    }
}

/// The answer of [`resolve_overlay_enabled`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayDecision {
    pub enabled: bool,
    pub source: OverlaySource,
}

/// `resolveOverlayEnabled`: platform first (the overlay is macOS only), then the user's `on` and `off`, then a known fix,
/// then the default (on).
pub fn resolve_overlay_enabled(
    platform: &str,
    user_override: Option<&Value>,
    known_fix_off: bool,
) -> OverlayDecision {
    let decide = |enabled, source| OverlayDecision { enabled, source };
    if platform != "darwin" {
        return decide(false, OverlaySource::Platform);
    }
    match parse_overlay_override(user_override) {
        OverlayOverride::On => decide(true, OverlaySource::User),
        OverlayOverride::Off => decide(false, OverlaySource::User),
        OverlayOverride::Automatic if known_fix_off => decide(false, OverlaySource::KnownFix),
        OverlayOverride::Automatic => decide(true, OverlaySource::Default),
    }
}

/// The window of an abnormal exit, in milliseconds (`OVERLAY_ABNORMAL_EXIT_WINDOW_MS`): a game seen and then gone within it
/// is abnormal (D-10).
pub const OVERLAY_ABNORMAL_EXIT_WINDOW_MS: u64 = 30_000;

/// `isAbnormalOverlayExit` (D-10): a game seen and then gone within the window is abnormal when Wine reported a crash, or
/// when it never showed a window and its wrapper code is non-zero or unknown. A game never seen is Phase 59's deadline, not this. `wrapper_code` is `None` for
/// the TypeScript's `null` and `undefined` alike. A stop recorded before the first sighting is a lifetime below the window,
/// as the TypeScript read it.
///
/// **The window comes before the code (quick 261224-e7i).** Under CrossOver the wrapper outlives the game by 3 to 4 s, so
/// at the reactions' 3 s grace the code is usually unknown and proves nothing: a player who quits a game that showed its
/// window must not be told it closed soon after starting. With no evidence (`RunEvidence::default()`) the verdict is the
/// TypeScript's.
pub fn is_abnormal_overlay_exit(
    first_match_ms: Option<u64>,
    stopped_ms: u64,
    wrapper_code: Option<i32>,
    evidence: RunEvidence,
) -> bool {
    let Some(first) = first_match_ms else {
        return false;
    };
    let lifetime = i128::from(stopped_ms) - i128::from(first);
    if lifetime > i128::from(OVERLAY_ABNORMAL_EXIT_WINDOW_MS) {
        return false;
    }
    // A crash Wine reported counts whatever the window and the code say.
    if evidence.crash_logged {
        return true;
    }
    evidence.looks_failed() && wrapper_code != Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_WINDOW: RunEvidence = RunEvidence {
        window_seen: false,
        crash_logged: false,
    };
    const WINDOW: RunEvidence = RunEvidence {
        window_seen: true,
        crash_logged: false,
    };

    #[test]
    fn a_game_that_showed_its_window_is_not_abnormal_whatever_the_wrapper_code() {
        for code in [None, Some(1), Some(0)] {
            assert!(
                !is_abnormal_overlay_exit(Some(1_000), 6_000, code, WINDOW),
                "{code:?}"
            );
        }
    }

    #[test]
    fn a_logged_crash_is_abnormal_with_a_window_and_with_a_clean_wrapper_code() {
        let crashed = RunEvidence {
            window_seen: true,
            crash_logged: true,
        };
        for code in [None, Some(1), Some(0)] {
            assert!(
                is_abnormal_overlay_exit(Some(1_000), 6_000, code, crashed),
                "{code:?}"
            );
        }
    }

    #[test]
    fn with_no_window_the_wrapper_code_decides() {
        for (code, abnormal) in [(None, true), (Some(1), true), (Some(0), false)] {
            assert_eq!(
                is_abnormal_overlay_exit(Some(1_000), 6_000, code, NO_WINDOW),
                abnormal,
                "{code:?}"
            );
        }
    }

    #[test]
    fn a_game_never_seen_or_gone_after_the_window_is_never_abnormal() {
        for evidence in [NO_WINDOW, WINDOW] {
            assert!(!is_abnormal_overlay_exit(None, 6_000, None, evidence));
            assert!(!is_abnormal_overlay_exit(
                Some(1_000),
                1_001 + OVERLAY_ABNORMAL_EXIT_WINDOW_MS,
                None,
                evidence
            ));
        }
    }
}
