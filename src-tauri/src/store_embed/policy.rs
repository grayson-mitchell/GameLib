use super::*;

/// Disposition returned by `store_embed_navigation_policy` (D-29, T-40-04-02/03/09). Kept as an
/// enum rather than a bare `bool` so the `Handoff` case (steam://) is impossible to confuse with
/// plain `Allow` at the call site -- both return `false` to `on_navigation`'s underlying `bool`
/// contract, but only `Handoff` carries the side effect of opening the URL externally.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum StoreEmbedNavigationDecision {
    /// Allow the navigation to proceed inside the embed. Ordinary `http`/`https` (D-28): no
    /// origin allowlist, so store checkout keeps working end to end.
    Allow,
    /// Block the navigation inside the embed. No side effect beyond the log.
    Block,
    /// Block the navigation inside the embed AND hand `url` to the OS via the existing
    /// `open_external` path (steam:// rungameid links reachable from a store page).
    Handoff,
}

/// Named, unit-tested scheme policy for `store_embed_open`'s `on_navigation` hook (D-29,
/// T-40-04-02/03/09), replacing the bare `|_url| true` placeholder plan `40-02` left in place.
///
/// `on_navigation` -- not `on_page_load` -- is the correct hook for this BLOCKER. `on_navigation`
/// fires for every frame including subframes/iframes (`40-EMBED-API-VERIFICATION.md` Q4; spike
/// 013 measured 5 of 8 `on_navigation` events firing for third-party iframes on this exact wry
/// build), which is exactly the coverage a stateless blocker needs: a store page cannot smuggle a
/// `gamelib://` navigation past this policy by hiding it in an iframe. `on_page_load` stays
/// main-frame-only by construction (the WKNavigationDelegate contract) and is reserved for
/// deadline-armed relays that must observe exactly one authoritative main-frame event (the
/// `013-015` rule the login flows above follow) -- it is the wrong hook for a control with no
/// deadline and no need to ignore subframes.
///
/// Pure and side-effect-free so it can be proven by `#[cfg(test)] mod tests` without constructing
/// a `Webview`. The caller (the `on_navigation` closure in `store_embed_open` below) is
/// responsible for the one side effect the `Handoff` variant implies -- calling the existing
/// `open_external` command function directly, never a second, duplicated opener call.
///
/// `steam:` HAND-OFF IS GATED ON THE TOP-LEVEL PAGE, NOT ON THE FRAME (todo 2026-10-05
/// store-embed-hands-off-steam-urls-and-popups-from-any-frame). The ask was "main-frame `steam:`
/// navigations only", but `on_navigation` cannot tell frames apart: tauri 2.11.5's hook is
/// `Fn(&Url) -> bool` and wry 0.55.1's `navigation_handler` is `Fn(String) -> bool` -- no frame,
/// no gesture, no initiator. So the safe behaviour available is: hand `steam:` off only while the
/// embed's top-level page (`top_level_host`, recorded from the main-frame-only `on_page_load`) is
/// a Valve host, where the store's own install/launch buttons live; block it everywhere else,
/// including the default when no page has loaded yet. An iframe embedded IN a Valve page can still
/// trigger a hand-off -- the caller's `STORE_EMBED_STEAM_THROTTLE` caps that at one per
/// `STORE_EMBED_HANDOFF_MIN_GAP`.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub(crate) fn store_embed_navigation_policy(
    url: &tauri::Url,
    top_level_host: Option<&str>,
) -> StoreEmbedNavigationDecision {
    let scheme = url.scheme();
    if scheme == "gamelib" {
        // The sharpest edge in the phase (T-40-04-02): a store page driving the app's own deep
        // link would let it act with the app's own IPC surface. Scheme-only in the log --
        // never the full URL -- matching `open_external_scheme_check`'s T-28-04 convention.
        shell_eprintln!(
            "[shell] store_embed: blocked in-embed navigation to the app's own scheme \
             ('gamelib') -- T-40-04-02"
        );
        return StoreEmbedNavigationDecision::Block;
    }
    if scheme == "http" || scheme == "https" {
        if is_app_page_url(url) {
            shell_eprintln!(
                "[shell] store_embed: blocked in-embed navigation to one of the app's own pages"
            );
            return StoreEmbedNavigationDecision::Block;
        }
        return StoreEmbedNavigationDecision::Allow;
    }
    if scheme == "steam" {
        if top_level_host.is_some_and(store_embed_is_valve_host) {
            return StoreEmbedNavigationDecision::Handoff;
        }
        // Scheme-only in the log, as above -- never the steam: URL itself.
        shell_eprintln!(
            "[shell] store_embed: blocked steam: hand-off -- the top-level page is not a Valve \
             host"
        );
        return StoreEmbedNavigationDecision::Block;
    }
    // Default-deny (T-40-04-03): any scheme outside the enumerated set above, not an allowlist
    // of known-bad schemes. A future store/wiki origin registering some other custom scheme
    // falls here automatically rather than needing a new arm added reactively.
    shell_eprintln!(
        "[shell] store_embed: blocked in-embed navigation to unrecognized scheme '{scheme}'"
    );
    StoreEmbedNavigationDecision::Block
}

/// Whether an http(s) `url` is one of the app's own addresses. Windows serves every custom scheme as
/// `http://<scheme>.localhost` (`tauri.localhost`, `gamelib-art.localhost`), and Tauri trusts a page
/// there as the app itself. No website lives under `.localhost`, so the whole suffix is refused.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
fn is_app_page_url(url: &tauri::Url) -> bool {
    url.host_str()
        .is_some_and(|host| host.trim_end_matches('.').ends_with(".localhost"))
}

/// Whether `host` is Valve's store or community site (or a subdomain of either) -- the pages
/// whose own buttons legitimately produce `steam:` links. Exact apex or a `.`-prefixed suffix,
/// so `evilsteampowered.com` does not match.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
fn store_embed_is_valve_host(host: &str) -> bool {
    ["steampowered.com", "steamcommunity.com"]
        .iter()
        .any(|apex| host == *apex || host.ends_with(&format!(".{apex}")))
}

/// Minimum gap between two hand-offs of the same kind out of the store embed (a `steam:` URL to
/// the Steam client, or a `window.open` popup to the system browser). Neither hook carries a user
/// gesture, so a page -- or an ad frame inside it -- could otherwise fire them in a loop.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
const STORE_EMBED_HANDOFF_MIN_GAP: Duration = Duration::from_secs(2);

/// Admits at most one hand-off per `min_gap`. Pure apart from its own `last` field, so the
/// rate-limit decision is unit-testable with constructed `Instant`s.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
#[derive(Debug, Default)]
pub(crate) struct HandoffThrottle {
    last: Option<std::time::Instant>,
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
impl HandoffThrottle {
    pub(crate) fn admit(&mut self, now: std::time::Instant, min_gap: Duration) -> bool {
        if let Some(last) = self.last {
            if now.saturating_duration_since(last) < min_gap {
                return false;
            }
        }
        self.last = Some(now);
        true
    }
}

/// Label of the single in-app OAuth link popup; a second `window.open` while it is up fails to
/// build (duplicate label) and is denied, which is the cap on stacking.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
const STORE_EMBED_LINK_POPUP_LABEL: &str = "store-embed-link-popup";

/// Builds the in-app popup for an allowlisted OAuth authorize `window.open` (see the
/// `on_new_window` comment). `window_features` carries the opener's webview configuration /
/// environment / related view, so the popup shares the embed's data store and cookies and keeps
/// `window.opener`. A plain titled window, deliberately not a child or sheet: child attachment
/// was measured live-broken on macOS (login-window-ux-macos spike findings, D-C). Navigation is
/// limited to http(s), never the app's own addresses; `window.close()` from the page closes it. The title is the origin-derived
/// `login_window_title` (WR-07), never a composed or hard-coded string.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub(crate) fn store_embed_open_link_popup(
    app: &AppHandle,
    url: tauri::Url,
    features: tauri::webview::NewWindowFeatures,
) -> Result<tauri::WebviewWindow, String> {
    let origin = url.origin().ascii_serialization();
    tauri::WebviewWindowBuilder::new(
        app,
        STORE_EMBED_LINK_POPUP_LABEL,
        tauri::WebviewUrl::External("about:blank".parse().map_err(|e| format!("{e}"))?),
    )
    .window_features(features)
    .user_agent(STORE_EMBED_USER_AGENT)
    .title(login_window_title(&origin, None))
    .inner_size(520.0, 700.0)
    .center()
    .on_navigation(|u| matches!(u.scheme(), "https" | "http" | "about") && !is_app_page_url(u))
    .build()
    .map_err(|e| e.to_string())
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub(crate) static STORE_EMBED_STEAM_THROTTLE: Mutex<HandoffThrottle> =
    Mutex::new(HandoffThrottle { last: None });

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub(crate) static STORE_EMBED_POPUP_THROTTLE: Mutex<HandoffThrottle> =
    Mutex::new(HandoffThrottle { last: None });

/// The embed's current top-level host, recorded from `on_page_load` (main frame only) and read
/// by the `on_navigation` closure for `store_embed_navigation_policy`'s `steam:` gate.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub(crate) static STORE_EMBED_TOP_LEVEL_HOST: Mutex<Option<String>> = Mutex::new(None);

/// Take one admission from `throttle`, failing CLOSED on a poisoned lock: a refused hand-off is
/// the safe direction for a gate whose job is to stop unrequested ones.
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub(crate) fn store_embed_handoff_admitted(throttle: &Mutex<HandoffThrottle>) -> bool {
    match throttle.lock() {
        Ok(mut guard) => guard.admit(std::time::Instant::now(), STORE_EMBED_HANDOFF_MIN_GAP),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- store_embed_navigation_policy (Phase 40 Plan 04, D-29, T-40-04-02/03/09) ----
    //
    // Covers block / allow / hand-off / default-deny per the plan's own verification list.
    // `on_navigation`'s actual side effect (calling `open_external` on `Handoff`) lives in the
    // closure inside `store_embed_open`, not here -- this function is pure by construction so
    // it can be driven without a live `AppHandle`.

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn store_embed_navigation_policy_blocks_the_apps_own_scheme() {
        // T-40-04-02: the sharpest edge in the phase. A store page must never be able to drive
        // the app's own deep link from inside the embed.
        let url = tauri::Url::parse("gamelib://launch?appName=1207659037&runner=gog").unwrap();
        assert_eq!(
            store_embed_navigation_policy(&url, Some("store.steampowered.com")),
            StoreEmbedNavigationDecision::Block
        );
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn store_embed_navigation_policy_blocks_the_apps_own_pages() {
        for candidate in [
            "http://gamelib-art.localhost/https%3A%2F%2Fevil.example%2Fx.svg",
            "https://gamelib-art.localhost/x",
            "http://GAMELIB-ART.LOCALHOST./x",
            "http://tauri.localhost/index.html",
            "http://ipc.localhost/sidecar_invoke",
        ] {
            let url = tauri::Url::parse(candidate).unwrap();
            assert_eq!(
                store_embed_navigation_policy(&url, Some("store.steampowered.com")),
                StoreEmbedNavigationDecision::Block,
                "{candidate}"
            );
        }
        let lookalike = tauri::Url::parse("https://localhost.example.com/").unwrap();
        assert_eq!(
            store_embed_navigation_policy(&lookalike, None),
            StoreEmbedNavigationDecision::Allow
        );
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn store_embed_navigation_policy_allows_https_freely() {
        // D-28 forbids an origin allowlist -- ordinary https navigation (e.g. a GOG checkout
        // redirect chain through several distinct hosts) must stay free.
        for candidate in [
            "https://store.gog.com/game/some_game",
            "https://checkout.stripe.com/pay/cs_test_abc",
            "https://www.amazon.com/gp/cart/view.html",
        ] {
            let url = tauri::Url::parse(candidate).unwrap();
            assert_eq!(
                store_embed_navigation_policy(&url, Some("store.steampowered.com")),
                StoreEmbedNavigationDecision::Allow,
                "expected free https navigation to `{candidate}` under D-28"
            );
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn store_embed_navigation_policy_allows_http_freely() {
        let url = tauri::Url::parse("http://example.com/").unwrap();
        assert_eq!(
            store_embed_navigation_policy(&url, Some("store.steampowered.com")),
            StoreEmbedNavigationDecision::Allow
        );
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn store_embed_navigation_policy_blocks_steam_unless_the_top_level_page_is_valve() {
        // todo 2026-10-05: `on_navigation` cannot tell an ad iframe from the main frame, so a
        // `steam:` hand-off is gated on the top-level page. Off a Valve page -- or before any
        // page has loaded -- it is blocked, not handed to the Steam client.
        let url = tauri::Url::parse("steam://run/570").unwrap();
        for top in [
            None,
            Some("store.gog.com"),
            Some("www.amazon.com"),
            Some("evilsteampowered.com"),
            Some("steampowered.com.example"),
        ] {
            assert_eq!(
                store_embed_navigation_policy(&url, top),
                StoreEmbedNavigationDecision::Block,
                "expected steam: to be blocked with top-level host {top:?}"
            );
        }
        for top in [
            "store.steampowered.com",
            "steamcommunity.com",
            "help.steampowered.com",
        ] {
            assert_eq!(
                store_embed_navigation_policy(&url, Some(top)),
                StoreEmbedNavigationDecision::Handoff,
                "expected steam: to be handed off from `{top}`"
            );
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn store_embed_navigation_policy_https_is_unaffected_by_the_top_level_host() {
        // The steam: gate must not leak into D-28's free https navigation.
        let url = tauri::Url::parse("https://checkout.stripe.com/pay/cs_test_abc").unwrap();
        assert_eq!(
            store_embed_navigation_policy(&url, None),
            StoreEmbedNavigationDecision::Allow
        );
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn handoff_throttle_admits_one_per_gap() {
        let gap = Duration::from_secs(2);
        let t0 = std::time::Instant::now();
        let mut throttle = HandoffThrottle::default();
        assert!(throttle.admit(t0, gap), "the first hand-off is admitted");
        assert!(
            !throttle.admit(t0, gap),
            "a burst at the same instant is refused"
        );
        assert!(!throttle.admit(t0 + Duration::from_millis(1999), gap));
        assert!(
            throttle.admit(t0 + gap, gap),
            "admitted again once the gap has passed"
        );
        assert!(!throttle.admit(t0 + gap + Duration::from_millis(1), gap));
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn handoff_throttle_refusals_do_not_extend_the_window() {
        // A page spamming refused requests must not lock out the next legitimate one forever.
        let gap = Duration::from_secs(2);
        let t0 = std::time::Instant::now();
        let mut throttle = HandoffThrottle::default();
        assert!(throttle.admit(t0, gap));
        for ms in (100..2000).step_by(100) {
            assert!(!throttle.admit(t0 + Duration::from_millis(ms), gap));
        }
        assert!(throttle.admit(t0 + gap, gap));
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn store_embed_navigation_policy_hands_off_steam_scheme() {
        // A store page's own "launch"/"install" button can produce a steam:// URL. It must
        // never load inside the embed -- it is handed to the OS via the existing
        // `open_external` path instead (D-28/D-29).
        let url = tauri::Url::parse("steam://rungameid/440").unwrap();
        assert_eq!(
            store_embed_navigation_policy(&url, Some("store.steampowered.com")),
            StoreEmbedNavigationDecision::Handoff
        );
    }

    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
    #[test]
    fn store_embed_navigation_policy_default_denies_unknown_schemes() {
        // T-40-04-03: default-deny on anything outside the enumerated set, not an allowlist of
        // known-bad schemes.
        for candidate in [
            "ftp://example.com/",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "itms-apps://apps.apple.com/app/id123",
        ] {
            let url = tauri::Url::parse(candidate).unwrap();
            assert_eq!(
                store_embed_navigation_policy(&url, Some("store.steampowered.com")),
                StoreEmbedNavigationDecision::Block,
                "expected `{candidate}` to be default-denied"
            );
        }
    }
}
