//! The sign-in capture (98.4-04, D-08): what `oauthLoginCapture.ts` and the `oauthCaptureLogin` handler's validation did, as pure logic
//! over ports. Pinned to `tests/fixtures/golden/oauth_capture/`, recorded from the real TypeScript, plus the named differences in
//! `oauth_capture/deltas.json`.
//!
//! - [`validate`]: the request check at the renderer boundary (a known runner, then an https URL), answering the two fixed messages.
//! - [`match_redirect`]: the per-runner redirect matcher (legendary on `localhost`, gog on `embed.gog.com/on_login_success`, nile on
//!   `www.amazon.com`), each needing a non-empty code.
//! - [`user_agent`]: the agent the login window presents, per runner and platform, with the diagnostic per-runner override.
//! - [`run`]: opens the login window, polls its navigation events until a match, a close, the deadline or a shutdown, closes the window
//!   once and settles once.
//!
//! The crate has no clock and no thread: [`run`] reads time and waits through [`OAuthPorts`], and the shell implements them. A log
//! line carries a runner, a window label, a status, a host, an origin on a nile mismatch, or an override's length, never a code
//! and never a full URL (T-98.4-08).

use serde_json::{json, Value};
use url::Url;

use crate::Platform;

/// Five minutes: a single sign-in interaction, half of the Humble login watch's ten.
pub const DEFAULT_DEADLINE_MS: u64 = 300_000;
/// How often the window's navigation events are drained.
pub const DEFAULT_POLL_MS: u64 = 500;

const LEGENDARY_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) EpicGamesLauncher";
// GOG's login runs a Cloudflare human check that fails when the agent claims Chrome on Windows but the engine is WKWebView. A maintained
// value: keep the Safari version current, as the store embed's is kept.
const GOG_MAC_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/27.0.1 Safari/605.1.15";
const CHROME_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/200.0";

const UNKNOWN_RUNNER: &str =
    "oauthCaptureLogin: unknown runner (expected one of legendary, gog, nile)";
const BAD_URL: &str = "oauthCaptureLogin: url must be a non-empty https URL";

/// The three stores that sign in through a captured redirect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OAuthRunner {
    Legendary,
    Gog,
    Nile,
}

impl OAuthRunner {
    /// The runner a request names; any other word is no runner.
    pub fn parse(name: &str) -> Option<OAuthRunner> {
        match name {
            "legendary" => Some(OAuthRunner::Legendary),
            "gog" => Some(OAuthRunner::Gog),
            "nile" => Some(OAuthRunner::Nile),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            OAuthRunner::Legendary => "legendary",
            OAuthRunner::Gog => "gog",
            OAuthRunner::Nile => "nile",
        }
    }

    /// The environment variable that overrides this runner's agent (diagnostic only).
    pub fn override_variable(self) -> String {
        format!("GAMELIB_OAUTH_UA_{}", self.name().to_uppercase())
    }
}

/// A request that passed [`validate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidRequest {
    pub runner: OAuthRunner,
    pub url: String,
}

/// Checks the renderer's arguments: the runner first, then the URL, so an unknown runner never reveals what the URL check says.
/// `Err` is the message of the `error` outcome. Extra arguments and extra members are ignored.
pub fn validate(args: &[Value]) -> Result<ValidRequest, String> {
    let params = args.first();
    let runner = params
        .and_then(|params| params.get("runner"))
        .and_then(Value::as_str)
        .and_then(OAuthRunner::parse)
        .ok_or_else(|| UNKNOWN_RUNNER.to_string())?;
    let url = params
        .and_then(|params| params.get("url"))
        .and_then(Value::as_str)
        .filter(|url| Url::parse(url).is_ok_and(|parsed| parsed.scheme() == "https"))
        .ok_or_else(|| BAD_URL.to_string())?;
    Ok(ValidRequest {
        runner,
        url: url.to_string(),
    })
}

/// A redirect that carried a code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedirectMatch {
    pub code: String,
    pub redirect_url: String,
}

/// What matching one URL found: the match, and the one line it may warn with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matching {
    pub found: Option<RedirectMatch>,
    /// A nile redirect on another host that carried the authorization code names the origin only: the evidence the host rule is right.
    pub warning: Option<String>,
}

fn query_value(url: &Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

/// Matches `url` against `runner`'s redirect shape. A URL that does not parse matches nothing. The host and path rules are exact: a
/// suffix, a userinfo trick or a look-alike host never matches (T-98.4-09).
pub fn match_redirect(runner: OAuthRunner, url: &str) -> Matching {
    let none = Matching {
        found: None,
        warning: None,
    };
    let Ok(parsed) = Url::parse(url) else {
        return none;
    };
    let host = parsed.host_str().unwrap_or("");
    let found_with = |code: Option<String>| {
        code.filter(|code| !code.is_empty())
            .map(|code| RedirectMatch {
                code,
                redirect_url: url.to_string(),
            })
    };
    match runner {
        OAuthRunner::Legendary => Matching {
            found: if host == "localhost" {
                found_with(query_value(&parsed, "code"))
            } else {
                None
            },
            warning: None,
        },
        OAuthRunner::Gog => Matching {
            found: if host == "embed.gog.com" && parsed.path() == "/on_login_success" {
                found_with(query_value(&parsed, "code"))
            } else {
                None
            },
            warning: None,
        },
        OAuthRunner::Nile => {
            const CODE: &str = "openid.oa2.authorization_code";
            if host != "www.amazon.com" {
                let warning = parsed.query_pairs().any(|(key, _)| key == CODE).then(|| {
                    format!(
                        "[oauthLoginCapture] runner=nile origin-mismatch origin={}",
                        parsed.origin().ascii_serialization()
                    )
                });
                return Matching {
                    found: None,
                    warning,
                };
            }
            Matching {
                found: found_with(query_value(&parsed, CODE)),
                warning: None,
            }
        }
    }
}

/// The agent a run presents, and the line to log when an override chose it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserAgent {
    pub value: String,
    /// The override's length in UTF-16 units, as the TypeScript counted; never the value.
    pub log: Option<String>,
}

/// JavaScript's `trim` set: white space and line terminators, with the byte order mark and without Rust's NEL.
fn is_js_space(c: char) -> bool {
    match c {
        '\u{FEFF}' => true,
        '\u{0085}' => false,
        c => c.is_whitespace(),
    }
}

/// The agent for `runner` on `platform`. A non-empty, non-blank `ua_override` (the `GAMELIB_OAUTH_UA_<RUNNER>` variable) replaces it for
/// that runner only, and is kept exactly as given.
pub fn user_agent(runner: OAuthRunner, platform: Platform, ua_override: Option<&str>) -> UserAgent {
    if let Some(value) = ua_override.filter(|value| !value.trim_matches(is_js_space).is_empty()) {
        return UserAgent {
            value: value.to_string(),
            log: Some(format!(
                "[oauthLoginCapture] runner={} user-agent-override len={}",
                runner.name(),
                value.encode_utf16().count()
            )),
        };
    }
    let value = match (runner, platform) {
        (OAuthRunner::Legendary, _) => LEGENDARY_AGENT,
        (OAuthRunner::Gog, Platform::Mac) => GOG_MAC_AGENT,
        (OAuthRunner::Gog, _) | (OAuthRunner::Nile, _) => CHROME_AGENT,
    };
    UserAgent {
        value: value.to_string(),
        log: None,
    }
}

/// One navigation event the login window reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginEvent {
    /// `started`, `finished` or `closed`.
    pub event: String,
    pub url: String,
}

/// What draining a window's events answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Taken {
    Events(Vec<LoginEvent>),
    /// The drain failed; the text is the error's message.
    Failed(String),
    /// The run's deadline came before the drain finished. The shell stops waiting at the deadline it is handed.
    DeadlineReached,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warning,
}

/// What the capture asks of the outside. Each call may block; the shell runs a capture on a thread of its own.
pub trait OAuthPorts {
    /// Opens the visible login window and answers its label.
    fn open(&self, url: &str, user_agent: &str) -> Result<String, String>;

    /// Drains the navigation events the window has seen, giving up when the clock reaches `deadline_ms`.
    fn take_events(&self, label: &str, deadline_ms: u64) -> Taken;

    /// Closes the window. `Err` is the failure as the log line renders it.
    fn close(&self, label: &str) -> Result<(), String>;

    /// Milliseconds on the run's own clock.
    fn now_ms(&self) -> u64;

    /// Waits `ms` milliseconds.
    fn sleep(&self, ms: u64);

    /// Whether the app is shutting down.
    fn shutdown_requested(&self) -> bool;

    fn log(&self, level: LogLevel, message: &str);
}

/// What a run settled as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Captured {
        runner: OAuthRunner,
        code: String,
        redirect_url: String,
    },
    Cancelled,
    Timeout,
    Error(String),
}

impl Outcome {
    fn status(&self) -> &'static str {
        match self {
            Outcome::Captured { .. } => "captured",
            Outcome::Cancelled => "cancelled",
            Outcome::Timeout => "timeout",
            Outcome::Error(_) => "error",
        }
    }

    /// The reply the renderer reads.
    pub fn to_json(&self) -> Value {
        match self {
            Outcome::Captured {
                runner,
                code,
                redirect_url,
            } => json!({
                "status": "captured",
                "runner": runner.name(),
                "code": code,
                "redirectUrl": redirect_url,
            }),
            Outcome::Cancelled => json!({ "status": "cancelled" }),
            Outcome::Timeout => json!({ "status": "timeout" }),
            Outcome::Error(message) => json!({ "status": "error", "message": message }),
        }
    }
}

/// What a run is asked to do, with the facts the shell measured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureRequest {
    pub runner: OAuthRunner,
    pub url: String,
    pub platform: Platform,
    /// The value of `GAMELIB_OAUTH_UA_<RUNNER>`, when set.
    pub ua_override: Option<String>,
    pub deadline_ms: u64,
    pub poll_ms: u64,
}

impl CaptureRequest {
    /// A request with the default deadline and poll interval.
    pub fn new(
        runner: OAuthRunner,
        url: &str,
        platform: Platform,
        ua_override: Option<&str>,
    ) -> CaptureRequest {
        CaptureRequest {
            runner,
            url: url.to_string(),
            platform,
            ua_override: ua_override.map(str::to_string),
            deadline_ms: DEFAULT_DEADLINE_MS,
            poll_ms: DEFAULT_POLL_MS,
        }
    }
}

/// Ends the run once: closes the window (a close failure is only logged), logs the status and answers the outcome.
fn settle(
    request: &CaptureRequest,
    ports: &dyn OAuthPorts,
    label: Option<&str>,
    outcome: Outcome,
    reason: Option<&str>,
) -> Outcome {
    let runner = request.runner.name();
    if let Some(label) = label {
        if let Err(error) = ports.close(label) {
            ports.log(
                LogLevel::Warning,
                &format!("[oauthLoginCapture] runner={runner} close failed (non-fatal): {error}"),
            );
        }
    }
    let suffix = reason
        .map(|reason| format!(" reason={reason}"))
        .unwrap_or_default();
    ports.log(
        LogLevel::Info,
        &format!(
            "[oauthLoginCapture] runner={runner} status={}{suffix}",
            outcome.status()
        ),
    );
    outcome
}

/// Opens the login window and watches it until the redirect arrives, the person closes the window, the deadline passes or the app
/// shuts down. The first drain runs as soon as the window is open, then one runs at each multiple of the poll interval after that; a
/// drain that is still running skips the ticks it overlaps. A tick that falls on the deadline loses to the deadline. Never fails: every
/// failure is an outcome.
pub fn run(request: &CaptureRequest, ports: &dyn OAuthPorts) -> Outcome {
    let runner = request.runner.name();
    let started = ports.now_ms();
    let deadline = started + request.deadline_ms;
    let poll_ms = request.poll_ms.max(1);

    let agent = user_agent(
        request.runner,
        request.platform,
        request.ua_override.as_deref(),
    );
    if let Some(line) = &agent.log {
        ports.log(LogLevel::Info, line);
    }

    let opened = ports.open(&request.url, &agent.value);
    if ports.now_ms() >= deadline {
        // The deadline came while the window was still opening: a window that opened is closed at once rather than left behind.
        if let Ok(label) = &opened {
            if let Err(error) = ports.close(label) {
                ports.log(
                    LogLevel::Warning,
                    &format!(
                        "[oauthLoginCapture] runner={runner} close failed (non-fatal): {error}"
                    ),
                );
            }
        }
        return settle(request, ports, None, Outcome::Timeout, None);
    }
    let label = match opened {
        Ok(label) => label,
        Err(message) => return settle(request, ports, None, Outcome::Error(message), None),
    };
    ports.log(
        LogLevel::Info,
        &format!("[oauthLoginCapture] runner={runner} label={label}"),
    );

    let opened_at = ports.now_ms();
    let mut last_host: Option<String> = None;
    loop {
        match ports.take_events(&label, deadline) {
            Taken::DeadlineReached => {
                return settle(request, ports, Some(&label), Outcome::Timeout, None)
            }
            Taken::Failed(message) => {
                return settle(request, ports, Some(&label), Outcome::Error(message), None)
            }
            Taken::Events(events) => {
                for event in events {
                    // A close is checked first: it carries no URL, and in one batch whichever comes first wins.
                    if event.event == "closed" {
                        return settle(
                            request,
                            ports,
                            Some(&label),
                            Outcome::Cancelled,
                            Some("window-closed"),
                        );
                    }
                    // Only the host is logged: the redirect carries the code in its query.
                    let host = Url::parse(&event.url)
                        .map(|parsed| parsed.host_str().unwrap_or("").to_string())
                        .unwrap_or_else(|_| "<unparseable>".to_string());
                    if last_host.as_deref() != Some(host.as_str()) {
                        ports.log(
                            LogLevel::Info,
                            &format!("[oauthLoginCapture] runner={runner} nav host={host}"),
                        );
                        last_host = Some(host);
                    }
                    let matching = match_redirect(request.runner, &event.url);
                    if let Some(warning) = &matching.warning {
                        ports.log(LogLevel::Warning, warning);
                    }
                    if let Some(found) = matching.found {
                        return settle(
                            request,
                            ports,
                            Some(&label),
                            Outcome::Captured {
                                runner: request.runner,
                                code: found.code,
                                redirect_url: found.redirect_url,
                            },
                            None,
                        );
                    }
                }
            }
        }

        let now = ports.now_ms();
        let next_tick = opened_at + ((now.saturating_sub(opened_at)) / poll_ms + 1) * poll_ms;
        if next_tick >= deadline {
            ports.sleep(deadline.saturating_sub(now));
            if ports.shutdown_requested() {
                return settle(
                    request,
                    ports,
                    Some(&label),
                    Outcome::Cancelled,
                    Some("shutdown"),
                );
            }
            return settle(request, ports, Some(&label), Outcome::Timeout, None);
        }
        ports.sleep(next_tick - now);
        if ports.shutdown_requested() {
            return settle(
                request,
                ports,
                Some(&label),
                Outcome::Cancelled,
                Some("shutdown"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    use super::*;

    /// A clock the test moves, a queue of drain answers, and every log line kept.
    struct Fake {
        now: Cell<u64>,
        stop_at: u64,
        takes: RefCell<VecDeque<Taken>>,
        logs: RefCell<Vec<String>>,
        closes: Cell<u32>,
        opens: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(stop_at: u64, takes: Vec<Taken>) -> Fake {
            Fake {
                now: Cell::new(0),
                stop_at,
                takes: RefCell::new(takes.into()),
                logs: RefCell::new(Vec::new()),
                closes: Cell::new(0),
                opens: RefCell::new(Vec::new()),
            }
        }
    }

    impl OAuthPorts for Fake {
        fn open(&self, _url: &str, user_agent: &str) -> Result<String, String> {
            self.opens.borrow_mut().push(user_agent.to_string());
            Ok("w0".to_string())
        }
        fn take_events(&self, _label: &str, _deadline_ms: u64) -> Taken {
            self.takes
                .borrow_mut()
                .pop_front()
                .unwrap_or(Taken::Events(Vec::new()))
        }
        fn close(&self, _label: &str) -> Result<(), String> {
            self.closes.set(self.closes.get() + 1);
            Ok(())
        }
        fn now_ms(&self) -> u64 {
            self.now.get()
        }
        fn sleep(&self, ms: u64) {
            self.now.set((self.now.get() + ms).min(self.stop_at));
        }
        fn shutdown_requested(&self) -> bool {
            self.now.get() >= self.stop_at
        }
        fn log(&self, _level: LogLevel, message: &str) {
            self.logs.borrow_mut().push(message.to_string());
        }
    }

    fn request(runner: OAuthRunner) -> CaptureRequest {
        CaptureRequest::new(runner, "https://login.example.test/", Platform::Linux, None)
    }

    fn finished(url: &str) -> LoginEvent {
        LoginEvent {
            event: "finished".to_string(),
            url: url.to_string(),
        }
    }

    #[test]
    fn validate_checks_the_runner_before_the_url() {
        let both_bad = vec![json!({ "runner": "steam", "url": "http://x.test/" })];
        assert_eq!(validate(&both_bad).unwrap_err(), UNKNOWN_RUNNER);
        let bad_url = vec![json!({ "runner": "gog", "url": "http://x.test/" })];
        assert_eq!(validate(&bad_url).unwrap_err(), BAD_URL);
        let good = vec![json!({ "runner": "nile", "url": "HTTPS://x.test/" })];
        assert_eq!(validate(&good).unwrap().runner, OAuthRunner::Nile);
        assert_eq!(validate(&[]).unwrap_err(), UNKNOWN_RUNNER);
    }

    #[test]
    fn the_matcher_holds_each_runners_host_rule() {
        let hit = match_redirect(OAuthRunner::Legendary, "http://localhost:1/?code=c");
        assert_eq!(hit.found.unwrap().code, "c");
        let look_alike =
            match_redirect(OAuthRunner::Legendary, "http://localhost.evil.test/?code=c");
        assert!(look_alike.found.is_none());
        let wrong_path = match_redirect(OAuthRunner::Gog, "https://embed.gog.com/other?code=c");
        assert!(wrong_path.found.is_none());
        let empty = match_redirect(
            OAuthRunner::Gog,
            "https://embed.gog.com/on_login_success?code=",
        );
        assert!(empty.found.is_none());
    }

    #[test]
    fn a_nile_mismatch_warns_with_the_origin_and_never_the_code() {
        let url = "https://www.amazon.co.uk:8443/ap?openid.oa2.authorization_code=SECRET";
        let matching = match_redirect(OAuthRunner::Nile, url);
        assert!(matching.found.is_none());
        let warning = matching.warning.unwrap();
        assert!(
            warning.ends_with("origin=https://www.amazon.co.uk:8443"),
            "{warning}"
        );
        assert!(!warning.contains("SECRET"));
    }

    #[test]
    fn an_override_logs_its_length_only_and_blank_overrides_are_ignored() {
        let used = user_agent(OAuthRunner::Gog, Platform::Linux, Some("agent/9"));
        assert_eq!(used.value, "agent/9");
        assert!(used.log.unwrap().ends_with("len=7"));
        let blank = user_agent(OAuthRunner::Gog, Platform::Linux, Some(" \t\u{FEFF} "));
        assert_eq!(blank.value, CHROME_AGENT);
        assert!(blank.log.is_none());
        assert_eq!(
            user_agent(OAuthRunner::Gog, Platform::Mac, None).value,
            GOG_MAC_AGENT
        );
    }

    #[test]
    fn a_capture_logs_the_host_and_never_the_code() {
        let fake = Fake::new(
            10_000,
            vec![Taken::Events(vec![finished(
                "http://localhost:8080/?code=SECRET",
            )])],
        );
        let outcome = run(&request(OAuthRunner::Legendary), &fake);
        assert!(matches!(outcome, Outcome::Captured { .. }));
        assert_eq!(fake.closes.get(), 1);
        for line in fake.logs.borrow().iter() {
            assert!(!line.contains("SECRET"), "{line}");
        }
    }

    #[test]
    fn a_tick_on_the_deadline_loses_to_the_deadline() {
        let mut request = request(OAuthRunner::Legendary);
        request.deadline_ms = 1000;
        let fake = Fake::new(10_000, Vec::new());
        assert_eq!(run(&request, &fake), Outcome::Timeout);
        assert_eq!(fake.now.get(), 1000);
        assert_eq!(fake.closes.get(), 1);
    }

    #[test]
    fn a_shutdown_settles_cancelled_and_closes_the_window_once() {
        let fake = Fake::new(1200, Vec::new());
        assert_eq!(run(&request(OAuthRunner::Nile), &fake), Outcome::Cancelled);
        assert_eq!(fake.closes.get(), 1);
        assert!(fake
            .logs
            .borrow()
            .last()
            .unwrap()
            .ends_with("status=cancelled reason=shutdown"));
    }
}
