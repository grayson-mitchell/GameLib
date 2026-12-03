//! Replays `golden/helper` (90.1-06, recorded from the TypeScript `steamInstallApp.ts` requests) against
//! `helper.rs`.
//!
//! A step's `op` names the TS request and its `input` the arguments. The replay calls the Rust request
//! with the same arguments over the case's fake HOME (the helper at `<HOME>/bin/steam-bridge-helper`,
//! present when the case seeded it) and compares:
//!
//! - every helper run, argv and timeout (`[]` for a refusal before a spawn);
//! - `result.outcome`, the typed outcome;
//! - `result.logs`, the warning lines (captured from the `log` facade on this thread).
//!
//! `result.run` is the TS runner's options (the 64 KiB cap, `windowsHide`, the empty stdin, whether a
//! signal rode along); those are the shell `HelperRun`'s to apply, so they are not compared here.
//!
//! `moveRegisteredSteamGame` (`moveNative.ts`, Phase 101) is where the TS refuses an over-long library
//! path. The Rust refuses it in `request_move_app` itself, before any spawn, with `path-too-long`; the
//! replay maps that answer to the caller's recorded `{ status: 'error', error }` with
//! `library_path_too_long_message`.

mod common;
mod helper_port;

use std::cell::RefCell;
use std::sync::Once;

use common::*;
use gamelib_steaminstall::helper::{
    library_path_too_long_message, request_install_app, request_move_app, request_uninstall_app,
    request_validate_app, MoveAppOpts, MoveAppOutcome, PATH_TOO_LONG,
};
use gamelib_steaminstall::plan::CancelToken;
use helper_port::HelperPort;
use serde_json::{json, Value};

const HELPER: &str = "bin/steam-bridge-helper";

thread_local! {
    static LINES: RefCell<Vec<Value>> = const { RefCell::new(Vec::new()) };
}

/// Captures warnings and errors on the thread that logged them.
struct Capture;

impl log::Log for Capture {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Warn
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            let level = if record.level() == log::Level::Error {
                "error"
            } else {
                "warning"
            };
            LINES.with(|l| {
                l.borrow_mut().push(json!({
                    "level": level,
                    "prefix": "Steam",
                    "text": record.args().to_string(),
                }))
            });
        }
    }
    fn flush(&self) {}
}

fn install_logger() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        static CAPTURE: Capture = Capture;
        log::set_logger(&CAPTURE).expect("install the capture logger");
        log::set_max_level(log::LevelFilter::Warn);
    });
}

fn take_lines() -> Vec<Value> {
    LINES.with(|l| std::mem::take(&mut *l.borrow_mut()))
}

fn platform(input: &Value, case: &Case) -> &'static str {
    match input["platform"].as_str() {
        Some("linux") => "linux",
        Some("win32") => "win32",
        Some("darwin") => "darwin",
        _ => case.platform(),
    }
}

fn to_json<T: serde::Serialize>(value: T) -> Value {
    serde_json::to_value(value).expect("an outcome serialises")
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
        let input = home.expand(step.input());
        let app_id = input["appId"].as_str().unwrap_or_default();
        ctx.platform = platform(&input, case);
        let cancel = CancelToken::new();
        scripted.begin(step);
        helper.begin(step);
        take_lines();
        let outcome = match step.op() {
            "requestSteamInstallApp" => to_json(request_install_app(
                &ctx,
                app_id,
                input["libraryPath"].as_str(),
            )),
            "requestSteamUninstallApp" => to_json(request_uninstall_app(&ctx, app_id)),
            "requestSteamValidateApp" => to_json(request_validate_app(
                &ctx,
                app_id,
                input["wait"] == json!(true),
                Some(&cancel),
            )),
            "requestSteamMoveApp" => to_json(request_move_app(
                &ctx,
                app_id,
                &MoveAppOpts {
                    library_path: input["libraryPath"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                    wait: input["wait"] == json!(true),
                    add_library: input["addLibrary"] == json!(true),
                },
                Some(&cancel),
            )),
            "moveRegisteredSteamGame" => {
                let picked = input["pickedSegments"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .fold(home.path().to_path_buf(), |p, s| p.join(s));
                let outcome = request_move_app(
                    &ctx,
                    app_id,
                    &MoveAppOpts {
                        library_path: picked.to_string_lossy().into_owned(),
                        wait: true,
                        add_library: true,
                    },
                    Some(&cancel),
                );
                match outcome {
                    MoveAppOutcome::Unavailable { reason } if reason == PATH_TOO_LONG => {
                        json!({ "status": "error", "error": library_path_too_long_message() })
                    }
                    other => to_json(other),
                }
            }
            other => {
                problems.push(format!("{at}: an op this replay does not know: {other}"));
                continue;
            }
        };
        let logs = Value::Array(take_lines());
        if let Err(lines) = scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
        let outcome = home.normalise(&outcome);
        if Some(&outcome) != step.result().get("outcome") {
            problems.push(format!(
                "{at}: the Rust answered {outcome}, the recording says {}",
                step.result()["outcome"]
            ));
        }
        let logs = home.normalise(&logs);
        if Some(&logs) != step.result().get("logs") {
            problems.push(format!(
                "{at}: the Rust logged {logs}, the recording logged {}",
                step.result()["logs"]
            ));
        }
    }
    problems
}

#[test]
fn every_helper_case_answers_and_logs_what_the_typescript_did() {
    install_logger();
    let (cases, manifest) = load_family("helper").expect("golden/helper loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "helper");
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(compared, manifest.count, "every manifest case ran");
    report("helper", compared, manifest.floor);
}

#[test]
fn every_refusal_before_a_spawn_runs_nothing() {
    install_logger();
    let (cases, _) = load_family("helper").expect("golden/helper loads");
    let mut refusals = 0;
    for case in &cases {
        for step in case.steps() {
            if !step.spawns().is_empty() {
                continue;
            }
            refusals += 1;
            // The scripted port fails the step if the Rust ran anything the recording did not.
            assert!(replay(case).is_empty(), "{}", replay(case).join("\n"));
        }
    }
    assert!(refusals >= 7, "only {refusals} refused-before-spawn steps");
}
