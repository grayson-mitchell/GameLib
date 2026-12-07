//! Replays `golden/trigger` (90-01, recorded from the TypeScript `createSteamAuthTrigger`) against
//! [`AuthTriggerState`].
//!
//! A step's `input` is the operation the oracle ran (`noteSteamAuthTrigger`, `noteRefreshTrigger`, `consume`,
//! `reset`), so this test drives the same operations and types none of what the TypeScript recorded. What it
//! compares is the step's `result`: the value the call returned (null for every op but `consume`) and the label
//! after it. The origin of a `noteRefreshTrigger` step is whatever JSON the oracle sent (a number, an object,
//! `null`): only a string is an origin, the rest reaches the crate as an absent one, which is how the shell
//! hands it over.
//!
//! Quick 261205-2aj deleted the keyring-unlock latch (it had no reader) and edited the recordings in place,
//! because the TypeScript is gone (90-18): the `unlocked` member was removed, and the 20 `noteSteamAuthTrigger`
//! steps' returned flag became null.

mod common;

use common::*;
use gamelib_steamsvc::trigger::{AuthTriggerState, SteamAuthTrigger};
use serde_json::{json, Value};

/// A runner that is present but names no Steam-inclusive dispatch, for a JSON value that is not a string.
const NON_STRING_RUNNER: &str = "<not a string>";

fn run_step(state: &AuthTriggerState, input: &Value) -> Result<Value, String> {
    let returned = match input["op"].as_str().unwrap_or_default() {
        "noteSteamAuthTrigger" => {
            let label = input["trigger"].as_str().unwrap_or_default();
            let trigger = SteamAuthTrigger::from_label(label)
                .ok_or_else(|| format!("a trigger the oracle never recorded: {label}"))?;
            state.note(trigger);
            Value::Null
        }
        "noteRefreshTrigger" => {
            let runner = match &input["runner"] {
                Value::Null => None,
                Value::String(runner) => Some(runner.as_str()),
                _ => Some(NON_STRING_RUNNER),
            };
            state.note_refresh_trigger(runner, input["origin"].as_str());
            Value::Null
        }
        "consume" => match state.consume_grant() {
            Some(grant) => json!(grant.as_str()),
            None => Value::Null,
        },
        "reset" => {
            state.reset();
            Value::Null
        }
        other => return Err(format!("an op the oracle never recorded: {other}")),
    };
    Ok(json!({
        "returned": returned,
        "label": state.current_label(),
    }))
}

#[test]
fn the_trigger_state_answers_what_the_typescript_trigger_answered() {
    let (cases, manifest) = load_family("trigger").expect("golden/trigger loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "trigger");
        let state = AuthTriggerState::new();
        for (index, step) in case.steps().iter().enumerate() {
            match run_step(&state, step.input()) {
                Ok(result) if &result == step.result() => {}
                Ok(result) => problems.push(format!(
                    "{} step {index} ({}): the result was {result}, the recording says {}",
                    case.id,
                    step.op(),
                    step.result()
                )),
                Err(e) => problems.push(format!("{} step {index}: {e}", case.id)),
            }
        }
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(compared, manifest.count, "every manifest case ran");
    report(&format!(
        "golden trigger: compared {compared} floor {}",
        manifest.floor
    ));
}
