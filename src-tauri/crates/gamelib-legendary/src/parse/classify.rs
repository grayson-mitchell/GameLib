//! The two classifiers over legendary's captured output (Phase 91, D-13): the sign-in probe's status classifier
//! (`classifyLegendaryStatus`, `signInProbe/classify.ts`) and the launch-failure classifier
//! (`classifyLegendaryLaunchFailure`, `legendary/launchFailure.ts`). `golden/classify` (52 cases, 91-06 and
//! 91-07) pins both over the real transcripts, each marker alone, the cap boundary and CRLF.
//!
//! Both read CAPTURED output (the bounded capture of what the run printed), never the runner result's stderr:
//! the runner replaces stderr with `Process exited with code N` on a non-zero exit, so the evidence is gone by
//! then. The rule is "proven failure only": `expired` comes from exactly one evidence shape (the stored
//! credentials marker), every network error, abort or unparsable output is `unknown`, and `healthy` needs
//! positive evidence and is checked last.
//!
//! The classifiers answer a verdict and never echo the text: the output can carry tokens, so this module has no
//! log path (T-49-09). The dialog texts the launch failure picks are i18n strings the renderer side owns (91.1),
//! so only the three kinds are here.

use super::js::is_js_whitespace;

/// legendary's `Stored credentials are no longer valid` line (the account's refresh token is dead).
pub const EPIC_AUTH_FAILURE_MARKER: &str = "Stored credentials are no longer valid";
/// legendary's `HTTP request for login failed` line (a network error while signing in).
pub const EPIC_NETWORK_FAILURE_MARKER: &str = "HTTP request for login failed";
/// legendary's `launch` failure line, without the trailing `!`.
pub const LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER: &str = "Login failed, cannot continue";

/// legendary prints its login lines before the game starts, so a small head capture is enough and memory stays
/// bounded for the whole play session. Characters.
pub const LEGENDARY_LAUNCH_OUTPUT_CAP: usize = 16_000;
/// The default bound of a sign-in probe's capture (`DEFAULT_OUTPUT_CAPTURE_LIMIT`). Characters.
pub const SIGN_IN_PROBE_OUTPUT_CAP: usize = 64_000;

/// A sign-in probe's verdict (`SignInProbeOutcome`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInProbeOutcome {
    Healthy,
    Expired,
    Unknown,
}

impl SignInProbeOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            SignInProbeOutcome::Healthy => "healthy",
            SignInProbeOutcome::Expired => "expired",
            SignInProbeOutcome::Unknown => "unknown",
        }
    }
}

/// Why a failed `legendary launch` could not sign in (`LegendaryLaunchFailure`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchFailure {
    Credentials,
    Network,
    Login,
}

impl LaunchFailure {
    /// Every kind, in the order the dialog table lists them.
    pub const ALL: [LaunchFailure; 3] = [
        LaunchFailure::Credentials,
        LaunchFailure::Network,
        LaunchFailure::Login,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            LaunchFailure::Credentials => "credentials",
            LaunchFailure::Network => "network",
            LaunchFailure::Login => "login",
        }
    }

    /// The reverse of [`LaunchFailure::as_str`].
    pub fn parse(word: &str) -> Option<LaunchFailure> {
        LaunchFailure::ALL.into_iter().find(|k| k.as_str() == word)
    }
}

/// What the status classifier reads (`ClassifierInput`).
#[derive(Debug, Clone, Copy)]
pub struct StatusInput<'a> {
    /// Everything the capture held (stdout and stderr, interleaved).
    pub output: &'a str,
    /// False when the capture saw zero chunks: a joined in-flight spawn, "we did not see this spawn".
    pub observed: bool,
    /// The runner exited non-zero or failed to spawn.
    pub errored: bool,
    /// The probe was aborted (bound hit, shutdown, or a sign-out).
    pub aborted: bool,
}

/// `legendary status --json`: both failure branches (stale credentials, network error) exit 1 with the same
/// trailing `Log in failed!`, so the exit code cannot discriminate; the preceding log line does.
pub fn classify_status(input: &StatusInput<'_>) -> SignInProbeOutcome {
    if input.aborted || !input.observed {
        return SignInProbeOutcome::Unknown;
    }
    if input.output.contains(EPIC_AUTH_FAILURE_MARKER) {
        return SignInProbeOutcome::Expired;
    }
    if input.output.contains(EPIC_NETWORK_FAILURE_MARKER) {
        return SignInProbeOutcome::Unknown;
    }
    if input.errored {
        return SignInProbeOutcome::Unknown;
    }
    if has_account_name(input.output) {
        return SignInProbeOutcome::Healthy;
    }
    SignInProbeOutcome::Unknown
}

/// `/"account"\s*:\s*"(?!<not logged in>)[^"]+"/.test(output)`, written out: the `regex` crate has no
/// look-ahead. `<not logged in>` means the credentials vanished mid-probe: not healthy.
fn has_account_name(output: &str) -> bool {
    const KEY: &str = "\"account\"";
    const NOT_LOGGED_IN: &str = "<not logged in>";
    let mut from = 0;
    while let Some(found) = output[from..].find(KEY) {
        let start = from + found;
        let rest = output[start + KEY.len()..].trim_start_matches(is_js_whitespace);
        if let Some(rest) = rest.strip_prefix(':') {
            let rest = rest.trim_start_matches(is_js_whitespace);
            if let Some(value) = rest.strip_prefix('"') {
                // `[^"]+"`: at least one non-quote character, then the closing quote.
                if !value.starts_with(NOT_LOGGED_IN) && value.find('"').is_some_and(|end| end > 0) {
                    return true;
                }
            }
        }
        // The key starts with a one-byte quote, so the next candidate starts one byte on.
        from = start + 1;
    }
    false
}

/// What the launch-failure classifier reads.
#[derive(Debug, Clone, Copy)]
pub struct LaunchInput<'a> {
    pub output: &'a str,
    pub errored: bool,
    pub aborted: bool,
}

/// Why a failed `legendary launch` could not sign in, or `None` for any other failure (a game crash). Checked
/// in order: credentials, then network, then the generic login line.
pub fn classify_launch_failure(input: &LaunchInput<'_>) -> Option<LaunchFailure> {
    if !input.errored || input.aborted {
        return None;
    }
    if input.output.contains(EPIC_AUTH_FAILURE_MARKER) {
        return Some(LaunchFailure::Credentials);
    }
    if input.output.contains(EPIC_NETWORK_FAILURE_MARKER) {
        return Some(LaunchFailure::Network);
    }
    if input.output.contains(LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER) {
        return Some(LaunchFailure::Login);
    }
    None
}

/// The bounded capture of runner output (`createBoundedOutputCapture`): the first `cap` characters of what the
/// run printed, and whether any chunk arrived at all. The TS counts UTF-16 code units; this counts characters,
/// which is the same for the BMP text legendary prints.
#[derive(Debug, Clone)]
pub struct OutputCapture {
    cap: usize,
    held: String,
    held_chars: usize,
    seen: bool,
}

impl OutputCapture {
    pub fn new(cap: usize) -> OutputCapture {
        OutputCapture {
            cap,
            held: String::new(),
            held_chars: 0,
            seen: false,
        }
    }

    /// One raw chunk from either pipe.
    pub fn on_output(&mut self, chunk: &str) {
        self.seen = true;
        let room = self.cap.saturating_sub(self.held_chars);
        if room == 0 {
            return;
        }
        let taken: String = chunk.chars().take(room).collect();
        self.held_chars += taken.chars().count();
        self.held.push_str(&taken);
    }

    pub fn text(&self) -> &str {
        &self.held
    }

    /// The number of characters held.
    pub fn len(&self) -> usize {
        self.held_chars
    }

    pub fn is_empty(&self) -> bool {
        self.held_chars == 0
    }

    /// True once at least one chunk has arrived, false for a joined spawn.
    pub fn observed(&self) -> bool {
        self.seen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(output: &str, observed: bool, errored: bool, aborted: bool) -> SignInProbeOutcome {
        classify_status(&StatusInput {
            output,
            observed,
            errored,
            aborted,
        })
    }

    #[test]
    fn healthy_needs_a_named_account_and_a_clean_exit() {
        let named = "{\"account\": \"someone\", \"games_available\": 3}";
        assert_eq!(
            status(named, true, false, false),
            SignInProbeOutcome::Healthy
        );
        assert_eq!(
            status(named, true, true, false),
            SignInProbeOutcome::Unknown
        );
        assert_eq!(
            status(named, false, false, false),
            SignInProbeOutcome::Unknown
        );
        assert_eq!(
            status("{\"account\" :\n \"x\"}", true, false, false),
            SignInProbeOutcome::Healthy
        );
        assert_eq!(
            status("{\"account\": \"<not logged in>\"}", true, false, false),
            SignInProbeOutcome::Unknown
        );
        assert_eq!(
            status("{\"account\": \"\"}", true, false, false),
            SignInProbeOutcome::Unknown
        );
        assert_eq!(
            status("{\"account\": \"unterminated", true, false, false),
            SignInProbeOutcome::Unknown
        );
    }

    #[test]
    fn a_later_account_key_still_counts_after_a_not_logged_in_one() {
        let output = "{\"account\": \"<not logged in>\"}\n{\"account\": \"real\"}";
        assert_eq!(
            status(output, true, false, false),
            SignInProbeOutcome::Healthy
        );
    }

    #[test]
    fn auth_marker_wins_over_network_and_an_abort_wins_over_both() {
        let both = format!("{EPIC_NETWORK_FAILURE_MARKER} {EPIC_AUTH_FAILURE_MARKER}");
        assert_eq!(
            status(&both, true, true, false),
            SignInProbeOutcome::Expired
        );
        assert_eq!(status(&both, true, true, true), SignInProbeOutcome::Unknown);
        assert_eq!(
            status(EPIC_NETWORK_FAILURE_MARKER, true, true, false),
            SignInProbeOutcome::Unknown
        );
    }

    #[test]
    fn launch_failure_order_is_credentials_network_login() {
        let classify = |output: &str| {
            classify_launch_failure(&LaunchInput {
                output,
                errored: true,
                aborted: false,
            })
        };
        assert_eq!(
            classify(LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER),
            Some(LaunchFailure::Login)
        );
        let network =
            format!("{LEGENDARY_LAUNCH_LOGIN_FAILED_MARKER} {EPIC_NETWORK_FAILURE_MARKER}");
        assert_eq!(classify(&network), Some(LaunchFailure::Network));
        let credentials = format!("{network} {EPIC_AUTH_FAILURE_MARKER}");
        assert_eq!(classify(&credentials), Some(LaunchFailure::Credentials));
        assert_eq!(classify("wine: unhandled page fault"), None);
        let clean = classify_launch_failure(&LaunchInput {
            output: EPIC_AUTH_FAILURE_MARKER,
            errored: false,
            aborted: false,
        });
        assert_eq!(clean, None);
    }

    #[test]
    fn the_capture_keeps_the_first_cap_characters_and_remembers_it_saw_a_chunk() {
        let mut capture = OutputCapture::new(5);
        assert!(!capture.observed());
        capture.on_output("abc");
        capture.on_output("defgh");
        capture.on_output("ij");
        assert_eq!(capture.text(), "abcde");
        assert_eq!(capture.len(), 5);
        assert!(capture.observed());
    }
}
