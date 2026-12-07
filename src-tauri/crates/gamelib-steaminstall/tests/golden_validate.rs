//! Replays `golden/validate` (90.1-08, recorded from the TypeScript `validateRegisteredSteamGame`)
//! against `validate::validate`.
//!
//! Each step's `input` is `{ appId, platform, existingController }`. The replay runs the op over the
//! case's fake HOME with the platform the case ran as, and compares the running read, every helper run
//! (argv, and the `VALIDATE_WAIT_TIMEOUT_MS` bound), the opened `steam://validate` URL and
//! `result.result`. A thrown error is compared as `{ threw: "Error", message }`.
//!
//! `existingController: true` is the case where Stop was pressed while Steam validated: the game's
//! live controller was reused and aborted during the helper's wait. The replay cancels the token it
//! passes as the helper run starts. `result.abortHeld` is the TS abort registry's state afterwards,
//! which the shell owns; it is not compared.

mod common;
mod helper_port;

use common::*;
use gamelib_steaminstall::helper::VALIDATE_WAIT_TIMEOUT_MS;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::validate::{validate, ValidateArgs};
use helper_port::HelperPort;
use serde_json::{json, Value};

/// Where the validate oracle put the bundled helper.
const HELPER: &str = "GameLib/steam-bridge/gamelib-steam-bridge-helper";

fn platform(input: &Value, case: &Case) -> &'static str {
    match input["platform"].as_str() {
        Some("linux") => "linux",
        Some("win32") => "win32",
        Some("darwin") => "darwin",
        _ => case.platform(),
    }
}

fn replay(case: &Case) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let helper = HelperPort::new(scripted.clone(), &home, HELPER);
    let mut ctx = build_ctx(case, &scripted, &home);
    ctx.helper = helper.clone();

    let mut problems = Vec::new();
    for (index, step) in case.steps().iter().enumerate() {
        let at = format!("{} step {index} ({})", case.id, step.op());
        if step.op() != "validateRegistered" {
            problems.push(format!("{at}: an op this replay does not know"));
            continue;
        }
        for spawn in step.spawns() {
            if spawn["timeoutMs"] != json!(VALIDATE_WAIT_TIMEOUT_MS) {
                problems.push(format!(
                    "{at}: a recorded run is not bounded by the wait timeout"
                ));
            }
        }
        let input = step.input();
        ctx.platform = platform(input, case);
        let cancel = CancelToken::new();
        if input["existingController"] == json!(true) {
            helper.abort_on_next_run();
        }
        scripted.begin(step);
        helper.begin(step);
        let args = ValidateArgs {
            app_id: input["appId"].as_str().unwrap_or_default().to_string(),
        };
        let result = match validate(&ctx, &args, &cancel) {
            Ok(reply) => reply,
            Err(message) => json!({ "threw": "Error", "message": message }),
        };
        if let Err(lines) = scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
        let result = home.normalise(&result);
        if Some(&result) != step.result().get("result") {
            problems.push(format!(
                "{at}: the Rust answered {result}, the recording says {}",
                step.result()["result"]
            ));
        }
    }
    problems
}

#[test]
fn every_validate_case_answers_what_the_typescript_answered() {
    let (cases, manifest) = load_family("validate").expect("golden/validate loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "validate");
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(compared, manifest.count, "every manifest case ran");
    report("validate", compared, manifest.floor);
}
