//! Epic sign-out (Phase 91.1-09, D-10): `LegendaryUser.logout` of `src/backend/storeManagers/legendary/user.ts` in Rust,
//! driving the shell's login window through the [`gamelib_core::login_window::LoginWindow`] seam.
//!
//! [`logout`] runs `auth --delete`, the storage step and the cookie step ([`wipe`]), then the credential cleanup on every
//! path. The constants below are the TS values; the Epic cookie host list is defined once, here, and the shell's macOS
//! cookie-domain list is this one.

use std::sync::OnceLock;

use regex::Regex;

pub mod login;
pub mod logout;
pub mod probe;
pub mod user_info;
pub mod wipe;

/// The real Epic login page. The storage step must load it: web storage is origin-scoped and only reachable from a
/// document that origin served. Nothing else may open a window at this address (a window on it re-seeds the cookie jar the
/// sweep is emptying: `epic-cookie-clear-read-divergence`).
pub const EPIC_LOGIN_ORIGIN: &str = "https://www.epicgames.com/id/login?responseType=code";

/// Where a hidden window is pointed off macOS: an RFC 2606 reserved host that cannot resolve, so the window carries a
/// cookie store without reaching Epic.
pub const COOKIE_HANDLE_ORIGIN: &str = "https://gamelib.invalid/";

/// A label that can never name a real window (the shell mints `loginwin-{n}-...`). On macOS the cookie arms need exactly
/// that: no window, so they take the default-data-store path.
pub const EPIC_COOKIE_CLEAR_NO_WINDOW_LABEL: &str = "epic-cookie-clear-no-window";

/// Epic-owned apex domains. The shell suffix-matches each against a cookie's own domain, so an apex covers its
/// subdomains. Maintained by hand (Epic can add a domain); a blanket wipe stays banned, the jar is app-wide and holds
/// other stores' sessions. The shell's macOS `EPIC_COOKIE_DOMAINS` is this list.
pub const EPIC_COOKIE_HOSTS: [&str; 5] = [
    "epicgames.com",
    "fortnite.com",
    "unrealengine.com",
    "twinmotion.com",
    "metahuman.com",
];

/// JavaScript white space and line terminators, as a regex class body (`\S` is the complement).
const JS_WS: &str = r" \t\n\x0B\x0C\r\x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}";

fn platform_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^Mozilla/5\.0 \(([^)]+)\)").expect("a valid pattern"))
}

fn chrome_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(&format!("Chrome/([^{JS_WS}]+)")).expect("a valid pattern"))
}

fn electron_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(&format!(" Electron/[^{JS_WS}]+")).expect("a valid pattern"))
}

/// `standardBrowserUserAgent` (`src/backend/login/userAgent.ts`): a plain Chrome user agent from the runtime's own
/// fallback, with no `Electron/x.y.z` and no app-name token. A string without a `Mozilla/5.0 (<platform>)` group or a
/// `Chrome/<version>` token only loses its first ` Electron/<version>`.
pub fn standard_browser_user_agent(user_agent_fallback: &str) -> String {
    let platform = platform_re()
        .captures(user_agent_fallback)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str());
    let version = chrome_re()
        .captures(user_agent_fallback)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str());
    match (platform, version) {
        (Some(platform), Some(version)) if !platform.is_empty() && !version.is_empty() => format!(
            "Mozilla/5.0 ({platform}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{version} Safari/537.36"
        ),
        _ => electron_re()
            .replace(user_agent_fallback, "")
            .into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_electron_and_app_tokens_are_dropped_from_the_fallback() {
        let fallback = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) GameLib/1.0.0 Chrome/130.0.6723.0 Electron/33.0.0 Safari/537.36";
        assert_eq!(
            standard_browser_user_agent(fallback),
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.6723.0 Safari/537.36"
        );
    }

    #[test]
    fn a_fallback_of_an_unknown_shape_only_loses_its_first_electron_token() {
        assert_eq!(
            standard_browser_user_agent("odd Electron/1.2.3 Electron/4.5.6 end"),
            "odd Electron/4.5.6 end"
        );
    }
}
