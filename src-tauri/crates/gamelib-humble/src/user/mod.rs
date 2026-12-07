//! The Humble user (Phase 94, plan 27, D-03, D-18, D-24): the login watch over the Rust-owned login
//! window, reconnect, stop, disconnect, the session probe, health and user details, and the Humble
//! sign-in state with one Rust owner.
//!
//! Ported from `src/backend/humble/user.ts` and the Humble arm of `src/backend/signInProbe/verdict.ts`,
//! replaying the goldens `tests/fixtures/golden/user/*.json` (`tests/golden_user.rs`).
//!
//! - [`login`]: the watch, `start_login`, `reconnect`, `stop_login`, the navigation relay;
//! - [`disconnect`]: the credential, state and cookie wipe, which never fails to the caller;
//! - [`probe`]: the three-state session probe, health, user details, `is_logged_in`;
//! - [`sign_in`]: the epoch, the `humbleSignInChanged` frame and the verdict.
//!
//! Every diagnostic line is fixed text: a word, a count, never a cookie, a URL, a window label or a
//! stored value (T-94-24, T-94-53).

pub mod disconnect;
pub mod login;
pub mod probe;
pub mod sign_in;

/// The Ory sign-in page the login window opens (`HUMBLE_LOGIN_URL`).
pub const HUMBLE_LOGIN_URL: &str = "https://auth.humblebundle.com/login";

/// The origin the cookie-clear window opens off macOS (`HUMBLE_COOKIE_CLEAR_HANDLE_ORIGIN`): the window
/// exists only to hang the app-wide cookie jar off, and a window built on a Humble page keeps writing
/// Humble cookies into the jar while the delete runs (measured live on Windows, 2026-11-11). The host
/// never resolves.
pub const HUMBLE_COOKIE_CLEAR_HANDLE_ORIGIN: &str = "https://gamelib.invalid/";

/// The host the poll reads the jar for: the page host, `www.` (the apex-domain cookie is returned for it).
pub const HUMBLE_COOKIE_HOST: &str = "www.humblebundle.com";

/// The apex domain the census and the clear are scoped to.
pub const HUMBLE_COOKIE_DOMAIN: &str = "humblebundle.com";

/// `classifyCookieRead`'s answer: what a jar read proves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CookieReadVerdict {
    /// The jar is live and holds cookies.
    SupportedNonEmpty,
    /// The jar proved live earlier and now reads zero: a genuine "not signed in yet".
    SupportedButEmpty,
    /// The read failed.
    UnsupportedOrError,
    /// Zero cookies from a jar never proven live: an empty jar and a dead cookie API look the same, so
    /// this is never a reason to keep polling.
    Undecidable,
}

impl CookieReadVerdict {
    /// The word a log line names the verdict by (`SUPPORTED_NONEMPTY`, ...).
    pub fn word(self) -> &'static str {
        match self {
            CookieReadVerdict::SupportedNonEmpty => "SUPPORTED_NONEMPTY",
            CookieReadVerdict::SupportedButEmpty => "SUPPORTED_BUT_EMPTY",
            CookieReadVerdict::UnsupportedOrError => "UNSUPPORTED_OR_ERROR",
            CookieReadVerdict::Undecidable => "UNDECIDABLE",
        }
    }
}

/// The liveness proof (`classifyCookieRead`): `total` is the count of every cookie in the jar (`None`
/// when the read failed), `ever_proved_live` whether any earlier read of this window counted some.
pub fn classify_cookie_read(total: Option<u64>, ever_proved_live: bool) -> CookieReadVerdict {
    match total {
        None => CookieReadVerdict::UnsupportedOrError,
        Some(total) if total > 0 => CookieReadVerdict::SupportedNonEmpty,
        Some(_) if ever_proved_live => CookieReadVerdict::SupportedButEmpty,
        Some(_) => CookieReadVerdict::Undecidable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zero_read_is_empty_only_when_the_jar_proved_live_before() {
        assert_eq!(
            classify_cookie_read(Some(33), false),
            CookieReadVerdict::SupportedNonEmpty
        );
        assert_eq!(
            classify_cookie_read(Some(0), true),
            CookieReadVerdict::SupportedButEmpty
        );
        assert_eq!(
            classify_cookie_read(Some(0), false),
            CookieReadVerdict::Undecidable
        );
        assert_eq!(
            classify_cookie_read(None, true),
            CookieReadVerdict::UnsupportedOrError
        );
    }

    #[test]
    fn the_verdict_words_are_the_ones_the_typescript_logged() {
        assert_eq!(CookieReadVerdict::Undecidable.word(), "UNDECIDABLE");
        assert_eq!(
            CookieReadVerdict::SupportedNonEmpty.word(),
            "SUPPORTED_NONEMPTY"
        );
    }
}
