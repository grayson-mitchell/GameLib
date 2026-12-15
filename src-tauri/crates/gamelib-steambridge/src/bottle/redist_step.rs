//! The shared-redist step's adapter logic (96.1-05): the Rust port of `installBridgeSharedRedists`
//! (`bridgeBottleLifecycle.ts`) around the `steambridge_redist_install` op.
//!
//! The pass itself is `redist::install_op`; this is what the TypeScript adapter did around it: build the op's arguments
//! (a DRM runner's wineserver bin directory rides along only when one is registered), narrow the reply the way
//! `parseRedistInstallReply` did, and log the one line a launch or an install read. It never fails: a rejection or a
//! reply it cannot read is a warning and the caller carries on.
//!
//! OD-3 (Open Question 4): no wire. 96.2's launch op passes `redist::install_op` (wrapped to take JSON) as `run`;
//! nothing in 96.1 calls this outside tests, and `installBridgeSharedRedists` stays for its 96.2 / 96.3 callers.
//!
//! One TypeScript quirk is fixed, not copied: a rejection logged the first whitespace-delimited word of its message,
//! whatever it was, so a message that began with a path logged the path. Here a word that holds a path separator is
//! `failed` instead (T-28-04, T-96.1-15). The fixed words the shell answers (`steambridge:not-ready`) are unchanged.
//!
//! Secret hygiene: a line carries the app id, a status word and two counts.

use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use serde_json::{json, Map, Value};

/// The five words `steambridge_redist_install` answers in `status`.
const STATUSES: [&str; 5] = ["settled", "unsettled", "offline", "skipped", "cancelled"];

/// The longest rejection word a line carries, in characters.
const WORD_MAX: usize = 64;

/// The one line a step logged: its level and its text, returned so a replay can hold it to the recording.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedistStepLine {
    pub level: log::Level,
    pub text: String,
}

/// The reply as `parseRedistInstallReply` narrowed it: `(status, installed, failed)`, or `None` for any other shape
/// (a status outside the five words included).
fn narrow(reply: &Value) -> Option<(String, usize, usize)> {
    let status = reply.get("status")?.as_str()?;
    if !STATUSES.contains(&status) {
        return None;
    }
    let strings = |member: &str| -> Option<usize> {
        let items = reply.get(member)?.as_array()?;
        items.iter().all(Value::is_string).then_some(items.len())
    };
    Some((
        status.to_string(),
        strings("installed")?,
        strings("failed")?,
    ))
}

/// The first whitespace-delimited word of a rejection's message: what the line names. A word that holds a path
/// separator, is overlong, or is empty is `failed`.
fn rejection_word(message: &str) -> &str {
    let word = message
        .split(char::is_whitespace)
        .next()
        .unwrap_or_default();
    if word.is_empty() || word.contains(['/', '\\']) || word.chars().count() > WORD_MAX {
        "failed"
    } else {
        word
    }
}

/// Runs the shared-redist step for `app_id` through `run` (the op: its arguments in, its reply out), logs the one line
/// and returns it.
///
/// `bottle_settings` must name the game's own per-game bridge bottle (the op refuses any other, the shared bottle
/// included). `allow_logon` is always sent as a boolean. `drm_runner_bin_dir` is a registered DRM runner's bin directory
/// and rides along as `wineserverBinDir` only when `Some` and not empty, so the op can end that runner's wineserver.
pub fn redist_step(
    run: &dyn Fn(&Value) -> Result<Value, String>,
    app_id: &str,
    bottle_settings: Value,
    allow_logon: bool,
    drm_runner_bin_dir: Option<&str>,
) -> RedistStepLine {
    let mut args = Map::new();
    args.insert("appId".to_string(), json!(app_id));
    args.insert("bottleSettings".to_string(), bottle_settings);
    args.insert("allowLogon".to_string(), json!(allow_logon));
    if let Some(dir) = drm_runner_bin_dir.filter(|d| !d.is_empty()) {
        args.insert("wineserverBinDir".to_string(), json!(dir));
    }
    let logged = if bridge_bottle_name_for(app_id).is_some() {
        app_id
    } else {
        "unknown"
    };
    let line = match run(&Value::Object(args)) {
        Ok(reply) => {
            let (status, installed, failed) = narrow(&reply).unwrap_or_else(|| {
                log::warn!("steambridge_redist_install: the reply is not a pass outcome");
                ("unsettled".to_string(), 0, 0)
            });
            let level = if status == "settled" || status == "skipped" {
                log::Level::Info
            } else {
                log::Level::Warn
            };
            RedistStepLine {
                level,
                text: format!(
                    "Steam {logged}: shared redist step {status} ({installed} installed, {failed} failed)"
                ),
            }
        }
        Err(message) => RedistStepLine {
            level: log::Level::Warn,
            text: format!(
                "Steam {logged}: shared redist step failed, launching anyway: {}",
                rejection_word(&message)
            ),
        },
    };
    log::log!(line.level, "{}", line.text);
    line
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    const SETTINGS: &str = "GameLibSteamBridge-206060";

    fn settings() -> Value {
        json!({ "wineCrossoverBottle": SETTINGS })
    }

    /// Runs the step against a canned reply and returns the line and the arguments the run port saw.
    fn step(
        reply: Result<Value, String>,
        allow_logon: bool,
        dir: Option<&str>,
    ) -> (RedistStepLine, Value) {
        let seen = RefCell::new(Value::Null);
        let run = |args: &Value| {
            *seen.borrow_mut() = args.clone();
            reply.clone()
        };
        let line = redist_step(&run, "206060", settings(), allow_logon, dir);
        (line, seen.into_inner())
    }

    fn settled() -> Result<Value, String> {
        Ok(json!({ "status": "settled", "installed": [], "failed": [] }))
    }

    #[test]
    fn a_drm_runner_dir_rides_along_and_without_one_the_member_is_absent() {
        let (_, with) = step(settled(), false, Some("/fixed/drm-runner/bin"));
        assert_eq!(
            with,
            json!({ "appId": "206060", "bottleSettings": { "wineCrossoverBottle": SETTINGS },
                    "allowLogon": false, "wineserverBinDir": "/fixed/drm-runner/bin" })
        );
        for dir in [None, Some("")] {
            let (_, without) = step(settled(), true, dir);
            assert!(without.get("wineserverBinDir").is_none(), "{without}");
            assert_eq!(without["allowLogon"], json!(true));
        }
    }

    #[test]
    fn settled_and_skipped_log_at_info_and_the_rest_at_warn() {
        for (status, level) in [
            ("settled", log::Level::Info),
            ("skipped", log::Level::Info),
            ("offline", log::Level::Warn),
            ("cancelled", log::Level::Warn),
            ("unsettled", log::Level::Warn),
        ] {
            let reply = Ok(json!({ "status": status, "installed": ["a"], "failed": ["b", "c"] }));
            let (line, _) = step(reply, false, None);
            assert_eq!(line.level, level, "{status}");
            assert_eq!(
                line.text,
                format!("Steam 206060: shared redist step {status} (1 installed, 2 failed)")
            );
        }
    }

    #[test]
    fn a_reply_that_is_not_a_pass_outcome_fails_closed_to_unsettled() {
        for reply in [
            json!({ "status": "aborted" }),
            json!({ "status": "settled", "installed": [1], "failed": [] }),
            json!({ "status": "settled", "installed": [] }),
            json!({ "installed": [], "failed": [] }),
            json!(null),
            json!("settled"),
        ] {
            let (line, _) = step(Ok(reply.clone()), false, None);
            assert_eq!(line.level, log::Level::Warn, "{reply}");
            assert_eq!(
                line.text, "Steam 206060: shared redist step unsettled (0 installed, 0 failed)",
                "{reply}"
            );
        }
    }

    #[test]
    fn a_rejection_names_its_first_word_and_the_launch_carries_on() {
        let (line, _) = step(
            Err("steambridge:not-ready the shell has not booted".to_string()),
            false,
            None,
        );
        assert_eq!(line.level, log::Level::Warn);
        assert_eq!(
            line.text,
            "Steam 206060: shared redist step failed, launching anyway: steambridge:not-ready"
        );
    }

    #[test]
    fn a_rejection_word_that_is_a_path_or_empty_is_not_logged() {
        for message in [
            "",
            "   leading blank",
            "/Users/someone/engine failed",
            "C:\\engine\\wine gone",
        ] {
            let (line, _) = step(Err(message.to_string()), false, None);
            assert!(line.text.ends_with(": failed"), "{message}: {}", line.text);
        }
        let long = "x".repeat(WORD_MAX + 1);
        let (line, _) = step(Err(long), false, None);
        assert!(line.text.ends_with(": failed"));
    }

    #[test]
    fn an_app_id_that_is_not_numeric_is_not_logged() {
        let run = |_: &Value| settled();
        let line = redist_step(&run, "/Users/someone/x", settings(), false, None);
        assert!(line.text.starts_with("Steam unknown:"), "{}", line.text);
    }
}
