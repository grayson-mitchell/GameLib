//! The overlay policy (`overlayPolicy.ts`): D-01 default on, D-02 a per-game toggle, D-03 a known fix can turn it off and
//! the user wins both ways. No global switch.

use serde_json::Value;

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

/// `isAbnormalOverlayExit` (D-10): a game seen and then gone within the window, with a non-zero or unknown wrapper code, is
/// abnormal. A game never seen is Phase 59's deadline, not this. `wrapper_code` is `None` for the TypeScript's `null` and
/// `undefined` alike. A stop recorded before the first sighting is a lifetime below the window, as the TypeScript read it.
pub fn is_abnormal_overlay_exit(
    first_match_ms: Option<u64>,
    stopped_ms: u64,
    wrapper_code: Option<i32>,
) -> bool {
    let Some(first) = first_match_ms else {
        return false;
    };
    let lifetime = i128::from(stopped_ms) - i128::from(first);
    if lifetime > i128::from(OVERLAY_ABNORMAL_EXIT_WINDOW_MS) {
        return false;
    }
    wrapper_code != Some(0)
}
