//! The sign-in verdict of `gogdl auth` (`classifyGogdlAuth`, `signInProbe/classify.ts`) and the bounded capture its
//! input comes from (`createBoundedOutputCapture`), in Rust (92-15, D-17).
//!
//! The classifier is pure and this module logs nothing: captured output can carry a token-exchange object, and the TS
//! classifier had no log path either (T-49-09). The verdict is `expired` only for a proven refusal (a stored session
//! that answers `null` with the auth file present and no connection failure printed); every abort, joined spawn,
//! failed run, offline reading and unparseable answer is `unknown`; `healthy` needs a credentials object.

use std::sync::Mutex;

use gamelib_core::process::Pipe;
use gamelib_knownfix::jsvalue::JsValue;
use gamelib_launch::runner::stream::OutputSink;
use serde::Serialize;

use crate::parse::{js, output};

/// `GOG_REFRESH_CONNECTION_FAILURE_MARKER`: gogdl prints this when it could not reach GOG to refresh, so a `null`
/// answer beside it is a network failure and not an expired session.
pub const GOG_REFRESH_CONNECTION_FAILURE_MARKER: &str = "Failed to refresh credentials";

/// `SIGN_IN_PROBE_OUTPUT_CAP`: the most output the capture holds, in UTF-16 code units (a JS string's length).
pub const OUTPUT_CAP: usize = 64_000;

/// `SignInProbeOutcome`: what the probe concluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProbeVerdict {
    Healthy,
    Expired,
    Unknown,
}

/// `createBoundedOutputCapture`: the run's output, stdout and stderr interleaved as they arrived, bounded; and whether
/// any chunk arrived at all (none means a joined in-flight spawn: the capture did not see it).
#[derive(Default)]
pub struct Capture {
    held: Mutex<(String, usize, bool)>,
}

impl Capture {
    /// The text held so far, and whether a chunk was seen.
    pub fn take(&self) -> (String, bool) {
        let held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        (held.0.clone(), held.2)
    }
}

impl OutputSink for Capture {
    fn chunk(&self, _pipe: Pipe, text: &str) {
        let mut held = self.held.lock().unwrap_or_else(|e| e.into_inner());
        held.2 = true;
        for c in text.chars() {
            let units = c.len_utf16();
            if held.1 + units > OUTPUT_CAP {
                break;
            }
            held.0.push(c);
            held.1 += units;
        }
    }
}

/// What `classifyGogdlAuth` is handed.
#[derive(Debug, Clone, Copy)]
pub struct GogdlAuthRun<'a> {
    /// gogdl's stdout alone (a credentials object or a bare `null`), as the run settled it.
    pub stdout: &'a str,
    /// The whole capture (stdout and stderr interleaved), where the connection-failure line lands.
    pub output: &'a str,
    /// The capture saw at least one chunk; false is a joined spawn.
    pub observed: bool,
    /// The run exited non-zero or failed to spawn.
    pub errored: bool,
    /// The run was ended by its abort id (the bound, a shutdown, a sign-out).
    pub aborted: bool,
    /// The online monitor said online.
    pub online: bool,
    /// gogdl's auth config file is on disk.
    pub auth_config_exists: bool,
}

/// `classifyGogdlAuth`: first match wins.
pub fn classify_gogdl_auth(run: GogdlAuthRun<'_>) -> ProbeVerdict {
    if run.aborted || !run.observed || run.errored || !run.online {
        return ProbeVerdict::Unknown;
    }
    // `JSON.parse(input.stdout.trim())`: the JS trim, unlike the credentials parse, which has none.
    let Ok(parsed) = output::json_parse(js::trim(run.stdout)) else {
        return ProbeVerdict::Unknown;
    };
    match parsed {
        JsValue::Null => {
            if run.auth_config_exists && !run.output.contains(GOG_REFRESH_CONNECTION_FAILURE_MARKER)
            {
                ProbeVerdict::Expired
            } else {
                ProbeVerdict::Unknown
            }
        }
        // `typeof parsed === 'object' && !Array.isArray(parsed) && 'access_token' in parsed`: the key is there
        // whatever its value is.
        JsValue::Object(ref entries) if entries.iter().any(|(key, _)| key == "access_token") => {
            ProbeVerdict::Healthy
        }
        _ => ProbeVerdict::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN_OBJECT: &str = r#"{"access_token": "tok-PLANTED-1", "expires_in": 3600}"#;

    fn run<'a>(stdout: &'a str, output: &'a str) -> GogdlAuthRun<'a> {
        GogdlAuthRun {
            stdout,
            output,
            observed: true,
            errored: false,
            aborted: false,
            online: true,
            auth_config_exists: true,
        }
    }

    fn verdict(stdout: &str) -> ProbeVerdict {
        classify_gogdl_auth(run(stdout, stdout))
    }

    #[test]
    fn a_credentials_object_is_healthy_and_a_null_with_an_auth_file_is_expired() {
        assert_eq!(verdict(TOKEN_OBJECT), ProbeVerdict::Healthy);
        assert_eq!(verdict("null"), ProbeVerdict::Expired);
        // The JS trim is applied before the parse.
        assert_eq!(verdict("\u{A0}null\n"), ProbeVerdict::Expired);
        // The key counts whatever its value is (`'access_token' in parsed`).
        assert_eq!(verdict(r#"{"access_token": null}"#), ProbeVerdict::Healthy);
    }

    #[test]
    fn a_null_needs_the_auth_file_and_no_connection_failure_line() {
        let mut no_file = run("null", "null");
        no_file.auth_config_exists = false;
        assert_eq!(classify_gogdl_auth(no_file), ProbeVerdict::Unknown);
        let printed = format!("{GOG_REFRESH_CONNECTION_FAILURE_MARKER}: timed out\nnull");
        let with_line = run("null", &printed);
        assert_eq!(classify_gogdl_auth(with_line), ProbeVerdict::Unknown);
    }

    #[test]
    fn everything_that_is_not_a_credentials_object_or_null_is_unknown() {
        for stdout in [
            "",
            "access_token=x",
            "[]",
            r#"[{"access_token": "x"}]"#,
            "5",
            r#""x""#,
            "{}",
        ] {
            assert_eq!(verdict(stdout), ProbeVerdict::Unknown, "{stdout:?}");
        }
    }

    #[test]
    fn the_checks_run_in_the_order_classify_ts_has() {
        let mut aborted = run(TOKEN_OBJECT, "");
        aborted.aborted = true;
        assert_eq!(classify_gogdl_auth(aborted), ProbeVerdict::Unknown);
        let mut joined = run(TOKEN_OBJECT, "");
        joined.observed = false;
        assert_eq!(classify_gogdl_auth(joined), ProbeVerdict::Unknown);
        let mut errored = run(TOKEN_OBJECT, "");
        errored.errored = true;
        assert_eq!(classify_gogdl_auth(errored), ProbeVerdict::Unknown);
        let mut offline = run(TOKEN_OBJECT, "");
        offline.online = false;
        assert_eq!(classify_gogdl_auth(offline), ProbeVerdict::Unknown);
    }

    #[test]
    fn the_capture_is_bounded_in_utf16_units_and_knows_whether_it_saw_anything() {
        let capture = Capture::default();
        assert_eq!(capture.take(), (String::new(), false));
        capture.chunk(Pipe::Stdout, &"a".repeat(OUTPUT_CAP - 1));
        // A character of two units does not fit in the one unit left.
        capture.chunk(Pipe::Stderr, "\u{1F600}b");
        let (text, observed) = capture.take();
        assert!(observed);
        assert_eq!(text.encode_utf16().count(), OUTPUT_CAP - 1);
        capture.chunk(Pipe::Stderr, "c");
        assert!(capture.take().0.ends_with('c'));
        assert_eq!(capture.take().0.encode_utf16().count(), OUTPUT_CAP);
    }
}
