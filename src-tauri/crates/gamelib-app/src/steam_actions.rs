//! The game page's three Steam actions (98.2-04): the "Launch without Steam" verdict, the one-shot launch without
//! Steam and "Play here". Each is one call into a Rust crate, wrapped by the appId guard and the reply shaping the
//! TypeScript handlers had (`steamFlowRegistration.ts`), pinned to `tests/fixtures/golden/steam_actions/`.
//!
//! The appId is renderer input: only a string of one to ten ASCII digits reaches the port (T-98.2-09), and the crates
//! behind it check the digits again. Every failure fails closed: the verdict answers `error` (the toggle is hidden),
//! the other two answer `false`. Nothing here logs: a failed call is handed back in [`Shaped::failure`] for the shell
//! to log.

use serde_json::{json, Map, Value};

/// The most digits a renderer appId may carry (`^\d{1,10}$`).
const APP_ID_MAX_DIGITS: usize = 10;

/// What a failed reply parse reports: a fixed text, never a value from the reply (T-28-04).
const BAD_REPLY: &str = "the reply does not have the documented shape";

/// The three crate calls, each answering the op's raw reply or its fixed error code.
pub trait SteamActionsPort {
    /// `steamlaunch_direct_launch_verdict`.
    fn direct_launch_verdict(&self, app_id: &str) -> Result<Value, String>;
    /// `steamlaunch_launch_without_steam_once`.
    fn launch_without_steam_once(&self, app_id: &str) -> Result<Value, String>;
    /// `steambridge_play_here`.
    fn play_here(&self, app_id: &str) -> Result<Value, String>;
}

/// One shaped answer.
#[derive(Debug, PartialEq)]
pub struct Shaped {
    /// What the renderer is answered.
    pub answer: Value,
    /// The appId and the fixed error of a call that failed or answered something unreadable; `None` when the call
    /// answered, and when the appId was refused (no call was made).
    pub failure: Option<(String, String)>,
}

/// The appId of a renderer argument, when it is a string of one to ten ASCII digits.
fn renderer_app_id(arg: Option<&Value>) -> Option<&str> {
    let text = arg?.as_str()?;
    let digits = (1..=APP_ID_MAX_DIGITS).contains(&text.len())
        && text.bytes().all(|byte| byte.is_ascii_digit());
    digits.then_some(text)
}

/// Guards the appId, makes the one call and narrows its reply; `closed` answers every refusal and failure.
fn shape(
    arg: Option<&Value>,
    closed: Value,
    call: impl FnOnce(&str) -> Result<Value, String>,
    narrow: impl FnOnce(Value) -> Option<Value>,
) -> Shaped {
    let Some(app_id) = renderer_app_id(arg) else {
        return Shaped {
            answer: closed,
            failure: None,
        };
    };
    let narrowed =
        call(app_id).and_then(|reply| narrow(reply).ok_or_else(|| BAD_REPLY.to_string()));
    match narrowed {
        Ok(answer) => Shaped {
            answer,
            failure: None,
        },
        Err(error) => Shaped {
            answer: closed,
            failure: Some((app_id.to_string(), error)),
        },
    }
}

/// The verdict view answered when the appId is refused, the call fails or the reply is unreadable.
pub fn verdict_error_view() -> Value {
    json!({ "applies": false, "reason": "error" })
}

/// `steamDirectLaunchVerdict`: the crate's verdict without its launch plan (`SteamDirectLaunchView`).
pub fn verdict_view(arg: Option<&Value>, port: &impl SteamActionsPort) -> Shaped {
    shape(
        arg,
        verdict_error_view(),
        |app_id| port.direct_launch_verdict(app_id),
        view_of,
    )
}

/// `steamLaunchWithoutSteamOnce`: the launch's own boolean.
pub fn once_reply(arg: Option<&Value>, port: &impl SteamActionsPort) -> Shaped {
    shape(
        arg,
        Value::Bool(false),
        |app_id| port.launch_without_steam_once(app_id),
        |reply| reply.is_boolean().then_some(reply),
    )
}

/// `steamPlayHere`: `true` only for `{ ok: true, ... }`. A refusal and any other shape read `false` with no failure:
/// they are the op's answers, not a failed call.
pub fn play_here_reply(arg: Option<&Value>, port: &impl SteamActionsPort) -> Shaped {
    shape(
        arg,
        Value::Bool(false),
        |app_id| port.play_here(app_id),
        |reply| {
            Some(Value::Bool(
                reply.get("ok").and_then(Value::as_bool) == Some(true),
            ))
        },
    )
}

/// `true` when `map` holds no member outside `allowed`.
fn only(map: &Map<String, Value>, allowed: &[&str]) -> bool {
    map.keys().all(|key| allowed.contains(&key.as_str()))
}

/// The string member `key` of `map`, when it is one of `words`.
fn word<'a>(map: &'a Map<String, Value>, key: &str, words: &[&str]) -> Option<&'a str> {
    let value = map.get(key)?.as_str()?;
    words.contains(&value).then_some(value)
}

/// A launch plan's shape: a required `args` of strings and two optional strings.
fn is_launch_plan(value: &Value) -> bool {
    let Some(plan) = value.as_object() else {
        return false;
    };
    only(plan, &["binaryPath", "args", "workingDir"])
        && plan
            .get("args")
            .and_then(Value::as_array)
            .is_some_and(|args| args.iter().all(Value::is_string))
        && ["binaryPath", "workingDir"]
            .iter()
            .all(|key| match plan.get(*key) {
                Some(value) => value.is_string(),
                None => true,
            })
}

/// The view of a `{ kind: 'answered', verdict }` reply, read strictly: an unknown member or word fails it.
fn view_of(reply: Value) -> Option<Value> {
    let answer = reply.as_object()?;
    if !only(answer, &["kind", "verdict"]) {
        return None;
    }
    word(answer, "kind", &["answered"])?;
    let verdict = answer.get("verdict")?.as_object()?;
    if verdict.get("applies")?.as_bool()? {
        if !only(verdict, &["applies", "kind", "warning", "launch"])
            || !is_launch_plan(verdict.get("launch")?)
        {
            return None;
        }
        let kind = word(
            verdict,
            "kind",
            &["mac-native", "bridge", "windows", "linux-native", "proton"],
        )?;
        let warning = word(verdict, "warning", &["none", "steam-api", "unknown"])?;
        return Some(json!({ "applies": true, "kind": kind, "warning": warning }));
    }
    if !only(verdict, &["applies", "reason"]) {
        return None;
    }
    let reason = word(
        verdict,
        "reason",
        &[
            "host-unsupported",
            "route-unsupported",
            "not-installed",
            "steam-drm",
            "mac-arch-unsupported",
        ],
    )?;
    Some(json!({ "applies": false, "reason": reason }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(kind: &str) -> Value {
        json!({
            "kind": "answered",
            "verdict": { "applies": true, "kind": kind, "warning": "none", "launch": { "args": [] } },
        })
    }

    #[test]
    fn every_direct_launch_kind_reaches_the_renderer_and_no_other_word_does() {
        for kind in ["mac-native", "bridge", "windows", "linux-native", "proton"] {
            assert_eq!(
                view_of(reply(kind)),
                Some(json!({ "applies": true, "kind": kind, "warning": "none" })),
                "{kind}"
            );
        }
        for kind in ["linux", "Windows", ""] {
            assert_eq!(view_of(reply(kind)), None, "{kind}");
        }
    }
}
