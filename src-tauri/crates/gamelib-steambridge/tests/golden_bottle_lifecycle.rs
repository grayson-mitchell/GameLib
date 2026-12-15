//! The bottle_lifecycle family (96.1-01) replayed through the Rust bottle module: the Stop button, the deadline kill
//! and the two end-of-session kills (96.1-03), provision and discard (96.1-04), and the reap, the exit settle and the
//! shared-redist step (96.1-05) of one per-game bridge bottle, held to the TypeScript goldens.
//!
//! The unit is the recorded STEP, not the case, and every step is replayed: the total is asserted equal to the
//! number replayed (`STEPS_REPLAYED == STEPS_TOTAL`), so a step the TypeScript recorded is never skipped silently and
//! no step is waiting on a later plan. The per-op counts are asserted too, so a recording that grows or shrinks fails
//! the replay until the constants are changed on purpose. The ops: `stop`, `killWineServer`, `endSession`,
//! `endSessionWith`, `provision`, `discard`, `reap`, `settleSchedule`, `settleCancel`, `advance` (the virtual settle
//! clock moves by `input.ms`; the recorded reap of a firing settle is consumed inside it) and `redist`.
//!
//! A replayed step is held to the recording on:
//! - the answer (`result.answer`);
//! - the engine calls: `common::Scripted` asserts each against the next recorded `rust` entry (channel and
//!   arguments), and reports one the recording lacks, one it holds that the Rust never made, and a recorded
//!   `wineserver -k` spawn the Rust never asked for;
//! - the bottle names those calls carry: each within the step's own `bottlesNamed`, none a sibling's (the
//!   `siblingDigestBefore` keys), and the reap exactly as many times as recorded and last, so the kill (or the
//!   failed attempt to name one) always precedes it, also when the kill was skipped;
//! - every sibling bottle's tree digest (port of the TS `treeDigest`) equal to the recorded one before and after
//!   the step: a sibling is never touched.
//!
//! Logs are not compared, except the shared-redist step's: its lines (`Steam <appId>: shared redist step ...`) carry
//! no TypeScript function name, so the step holds the lines the Rust logged to the recorded ones, level and text, and
//! the line it returns to the last. Every other TypeScript line carries a TypeScript function name, and
//! `bottle_log_hygiene` (96.1-05) covers what the Rust logs.
//!
//! The 96.1-05 ops add no behaviour delta to a recorded case: the reap, the settle and the redist step answer and
//! call exactly what the recording holds (`deltas.json` is unchanged). Two quirks are fixed outside any recorded case
//! and are covered by unit tests instead: a settle's same-instant order (`RuntimeSettleTimer` and the virtual clock
//! both fire in schedule order), and a redist rejection whose first word is a path (logged as `failed`).
//!
//! Seam translations (not behaviour deltas):
//! - The TypeScript's stock-CrossOver and DRM-runner kills spawned `<bin>/wineserver -k` itself, so the recording
//!   holds a `spawns` entry; the Rust asks `engine_bottle_kill_wineserver { bottleName, wineserverBin, extraEnv,
//!   timeoutMs }`. `common::Scripted` holds that call to the spawn (binary, `-k`, bound).
//! - The TypeScript's CrossOver create spawned `cxbottle --create` and, after a good create, `wineserver -k`
//!   itself, so the recording holds `spawns`; the Rust asks `engine_bottle_create_crossover`. `common::Scripted`
//!   answers it from those spawns (argv and bound held), writes the step's recorded `files.created` under the
//!   profile and answers the engine's `CreateBottleResult` the recorded outcome stands for.
//! - The TypeScript made a random cancel id for the built-in engine's create (`<CANCEL-ID>` in the recording); the
//!   replay names one and holds the recorded calls to it. A recorded abort during a create (`input.abortDuring`)
//!   is fired from inside the scripted create (`Scripted::on_create`), through `provision::cancel`.
//! - A recorded `<HOME>` is the fake profile's own path.
//!
//! The deltas (`bottle_lifecycle/deltas.json`, [`DELTAS`]), each a TypeScript quirk fixed rather than copied:
//! - the TypeScript Stop spawned `wineserver -k` with no bound at all (a recorded `timeoutMs: null`). The Rust Stop
//!   leaves the bound out and the engine caps an unbounded `-k` at 15 s (T-96.1-07), so the replay holds an omitted
//!   bound to the recorded `null` for exactly those steps;
//! - a rejected kill engine op threw out of the TypeScript before its reap. The Rust session end always reaps, so
//!   the replay holds the step to the recording plus that one reap call (`with_reap_after_rejected_kill`);
//! - the TypeScript CrossOver create spawned `cxbottle --create` with no bound at all (a recorded `timeoutMs:
//!   null`) and killed the wineserver after a good create with none either. The Rust create leaves the bound out
//!   and the engine caps the create at 120 s and the kill at 15 s (T-96.1-10), so the replay holds an omitted bound
//!   to the recorded `null` for exactly those steps;
//! - a failed CrossOver create: the TypeScript killed the wineserver, reaped, and then removed the bottle it made
//!   (`engine_bottle_remove_created`, recorded after the reap). The engine now kills and removes inside the create
//!   (T-96.1-09: only what the call made), so the Rust makes no call of its own for it and `Scripted` takes the
//!   recorded one as done by the create. The engine's own failure text, `Failed to create CrossOver bottle "<name>"`,
//!   replaces the TypeScript's `...CrossOver bridge bottle...` and its `Error: ` prefix (the install driver reads only
//!   `errorCode`);
//! - a cancel during a CrossOver create: the TypeScript's `AbortSignal` ended its spawn directly; the Rust ends the
//!   create through `engine_bottle_cancel_create`, one call the recording does not hold (derived, never typed).
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{
    build_bottle_ctx, load_family, report, tree_digest, Case, FakeHome, Scripted, Step,
    VirtualSettleTimer,
};
use gamelib_steambridge::bottle::guard;
use gamelib_steambridge::bottle::provision::{self, Fallback, ProvisionRequest};
use gamelib_steambridge::bottle::reap::{self, ReapScope};
use gamelib_steambridge::bottle::redist_step::{redist_step, RedistStepLine};
use gamelib_steambridge::bottle::settle;
use gamelib_steambridge::bottle::stop;
use gamelib_steambridge::bottle::{BottleCtx, BottleFacts};
use serde_json::{json, Value};

const FAMILY: &str = "bottle_lifecycle";

/// The cancel id a replayed provision carries where the recording holds the TypeScript's random `<CANCEL-ID>`, and
/// where a recorded abort is fired through `provision::cancel`.
const REPLAY_CANCEL_ID: &str = "replay-cancel-1";

/// The floor the test itself carries: the recorder's own case floor (`BOTTLE_LIFECYCLE_FLOOR` in
/// `src/backend/__tests__/oracle/steamBridgeBottleLifecycle.oracle.test.ts`, retired in 96.1-08 with the TS it recorded;
/// the goldens stay committed and this test is what replays them), so lowering `MANIFEST.json` alone cannot weaken it.
const BOTTLE_LIFECYCLE_FLOOR: usize = 64;

/// Every recorded step of the family: 88 at the time of writing (96.1-01), the family's measured step count.
const STEPS_TOTAL: usize = 88;
/// The steps replayed: all of them. stop 9, killWineServer 7, endSession 5, endSessionWith 8 (`bottle::stop`),
/// provision 14, discard 3 (`bottle::provision`), reap 6 (`bottle::reap`), settleSchedule 10, settleCancel 3,
/// advance 16 (`bottle::settle` on virtual time) and redist 7 (`bottle::redist_step`).
const STEPS_REPLAYED: usize = 88;

/// The cases replayed as a documented delta from the recording (`bottle_lifecycle/deltas.json`).
const DELTAS: [&str; 13] = [
    "bottle_lifecycle--discard-after-provision-removes-what-it-created",
    "bottle_lifecycle--discard-new-bottle-removes-only-its-own",
    "bottle_lifecycle--discard-refused-foreign-name",
    "bottle_lifecycle--end-session-kill-rejects-answers-false",
    "bottle_lifecycle--provision-cancelled-during-create",
    "bottle_lifecycle--provision-create-fails",
    "bottle_lifecycle--provision-create-fails-into-an-existing-directory",
    "bottle_lifecycle--provision-create-throws",
    "bottle_lifecycle--provision-create-times-out",
    "bottle_lifecycle--provision-creates-the-per-game-bottle",
    "bottle_lifecycle--stop-own-bottle-stopped",
    "bottle_lifecycle--stop-prefix-sharing-ids",
    "bottle_lifecycle--stop-wineserver-kill-fails",
];

/// Every op the family records, with the number of steps recorded for it.
const OPS: [(&str, usize); 11] = [
    ("stop", 9),
    ("killWineServer", 7),
    ("endSession", 5),
    ("endSessionWith", 8),
    ("provision", 14),
    ("discard", 3),
    ("reap", 6),
    ("settleSchedule", 10),
    ("settleCancel", 3),
    ("advance", 16),
    ("redist", 7),
];

fn bottles_root(home: &Path) -> PathBuf {
    home.join("Library/Application Support/CrossOver/Bottles")
}

/// The recorded digests of the sibling bottles, by bottle name (`siblingDigestBefore` or `siblingDigestAfter`).
fn recorded_digests(step: &Step, member: &str) -> BTreeMap<String, Vec<String>> {
    step.result()[member]
        .as_object()
        .map(|siblings| {
            siblings
                .iter()
                .map(|(name, lines)| {
                    let lines = lines
                        .as_array()
                        .map(|l| {
                            l.iter()
                                .filter_map(|x| x.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    (name.clone(), lines)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A sibling's digest as the profile holds it now, against the recording. One line per difference.
fn check_digests(home: &Path, step: &Step, member: &str, when: &str) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, want) in recorded_digests(step, member) {
        let got = tree_digest(&bottles_root(home).join(&name));
        if got != want {
            problems.push(format!(
                "sibling {name} {when} the step: its digest differs from the recording ({} lines recorded, {} found)",
                want.len(),
                got.len()
            ));
        }
    }
    problems
}

/// Every whole name or path segment in `value`'s strings: a string split at `/`, `\` and whitespace.
fn names_in(value: &Value) -> Vec<String> {
    match value {
        Value::String(s) => s
            .split(|c: char| c == '/' || c == '\\' || c.is_whitespace())
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect(),
        Value::Array(items) => items.iter().flat_map(names_in).collect(),
        Value::Object(map) => map.values().flat_map(names_in).collect(),
        _ => Vec::new(),
    }
}

/// Holds the engine calls the Rust made to the step's own bottle names and to the kill-then-reap order.
/// `calls` are `(op, args)` as made; `siblings` the names the step must never name.
fn check_calls(step: &Step, calls: &[(String, Value)], siblings: &BTreeSet<String>) -> Vec<String> {
    let mut problems = Vec::new();
    let own: BTreeSet<String> = step.result()["bottlesNamed"]
        .as_array()
        .map(|names| {
            names
                .iter()
                .filter_map(|n| n.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    for (op, args) in calls {
        if let Some(name) = args["bottleName"].as_str() {
            if siblings.contains(name) {
                problems.push(format!("{op} names the sibling bottle {name}"));
            } else if !own.contains(name) {
                problems.push(format!(
                    "{op} names {name}, which is not one of the step's own"
                ));
            }
        }
        // Whole names only: `GameLibSteamBridge-2060` is a prefix of `GameLibSteamBridge-206060`, so a substring
        // match would call the own bottle a sibling (the adjacency case this replay exists for).
        for sibling in siblings {
            if names_in(args).iter().any(|n| n == sibling) {
                problems.push(format!("{op} carries the sibling's name {sibling}"));
            }
        }
    }
    let reaps = calls
        .iter()
        .filter(|(op, _)| op == "engine_bottle_reap_survivors")
        .count();
    let want_reaps = step
        .rust()
        .iter()
        .filter(|e| e["channel"] == json!("engine_bottle_reap_survivors"))
        .count();
    if reaps != want_reaps || reaps > 1 {
        problems.push(format!(
            "the reap ran {reaps} time(s), the recording holds {want_reaps} (never more than one)"
        ));
    }
    // A stop kills first and reaps last. A provision reaps after the create and records the marker after it, as
    // recorded, so the rule is the stop ops' own.
    if step.op() != "provision"
        && reaps == 1
        && calls.last().map(|(op, _)| op.as_str()) != Some("engine_bottle_reap_survivors")
    {
        problems.push("the reap is not the last call: the kill must come first".to_string());
    }
    problems
}

/// A replayed step's `facts`, decoded into the type the wire will use (96.1-06).
fn facts_of(home: &FakeHome, step: &Step) -> BottleFacts {
    serde_json::from_value(home.expand(&step.input()["facts"]))
        .unwrap_or_else(|e| panic!("the step's facts do not decode into BottleFacts: {e}"))
}

/// Whether the recording cancels the provision while its create runs.
fn abort_during_create(step: &Step) -> bool {
    step.input()["abortDuring"] == json!("create")
}

/// Puts the replay's cancel id where the recording holds the TypeScript's random one.
fn use_replay_cancel_id(value: &mut Value) {
    match value {
        Value::String(s) if s == "<CANCEL-ID>" => *s = REPLAY_CANCEL_ID.to_string(),
        Value::Array(items) => items.iter_mut().for_each(use_replay_cancel_id),
        Value::Object(map) => map.values_mut().for_each(use_replay_cancel_id),
        _ => {}
    }
}

/// A provision step as the Rust is held to it: the recording, with each named delta derived from it (never typed)
/// and the cancel id seam applied, plus the answer expected and whether any delta applied.
struct ProvisionExpectation {
    step: Step,
    answer: Value,
    delta: bool,
}

fn provision_expectation(step: &Step) -> ProvisionExpectation {
    let mut expected = step.clone();
    let mut answer = step.result()["answer"].clone();
    let mut delta = is_unbounded_create_step(step);
    if let Some(rust) = expected.value["rust"].as_array_mut() {
        rust.iter_mut().for_each(use_replay_cancel_id);
    }
    let channels: Vec<Value> = step.rust().iter().map(|e| e["channel"].clone()).collect();
    let has = |channel: &str| channels.contains(&json!(channel));
    // The engine removes what a failed create made inside the create: no call of the Rust's own.
    if has("engine_bottle_remove_created") {
        delta = true;
    }
    // The TypeScript's AbortSignal ended its CrossOver spawn directly; the Rust cancels the create by its id.
    if abort_during_create(step) && !has("engine_bottle_create_fallback") {
        if let (Some(at), Some(rust)) = (
            channels
                .iter()
                .position(|c| c == &json!("engine_cx_resolve_bin_dir")),
            expected.value["rust"].as_array_mut(),
        ) {
            rust.insert(
                at + 1,
                json!({
                    "channel": "engine_bottle_cancel_create",
                    "args": [{ "cancelId": REPLAY_CANCEL_ID }],
                    "reply": true
                }),
            );
            delta = true;
        }
    }
    // The engine's failure text against the TypeScript's.
    if answer["errorCode"] == json!("crossover-create-failed") {
        if let Some(text) = answer["error"].as_str() {
            let engine = text
                .replace("CrossOver bridge bottle", "CrossOver bottle")
                .replace(": Error: ", ": ");
            if engine != text {
                answer["error"] = json!(engine);
                delta = true;
            }
        }
    }
    ProvisionExpectation {
        step: expected,
        answer,
        delta,
    }
}

/// A `discard` step as the Rust is held to it. The TypeScript removed whatever its caller named; the Rust removes
/// only a per-game bottle that a provision earlier in the same case (this process) answered `createdHere: true`
/// for, which `created` holds from the recordings of those provisions. Anything else is refused before the engine
/// call, so the removal the TypeScript recorded is not expected and the answer is `false`: a named delta. An
/// allowed discard answers the recorded removal's own reply (the TypeScript's answer was `void`).
fn discard_expectation(step: &Step, created: &BTreeSet<String>) -> ProvisionExpectation {
    let name = step.input()["bottleName"].as_str().unwrap_or_default();
    let mut expected = step.clone();
    if guard::per_game_app_id(name).is_some() && created.contains(name) {
        let reply = step
            .rust()
            .iter()
            .find(|e| e["channel"] == json!("engine_bottle_remove_created"))
            .map_or(json!(false), |e| e["reply"].clone());
        return ProvisionExpectation {
            step: expected,
            answer: reply,
            delta: false,
        };
    }
    if let Some(rust) = expected.value["rust"].as_array_mut() {
        rust.retain(|e| e["channel"] != json!("engine_bottle_remove_created"));
    }
    ProvisionExpectation {
        step: expected,
        answer: json!(false),
        delta: true,
    }
}

/// A `provision` step's request. Its recorded `facts` carry the settings and the hint wine binaries, which the
/// request holds as its own members (the stop ops' `BottleFacts` denies `fallbackSettings`).
fn provision_request(home: &FakeHome, step: &Step) -> ProvisionRequest {
    let input = step.input();
    let facts = home.expand(&input["facts"]);
    ProvisionRequest {
        bottle_name: input["bottleName"].as_str().unwrap_or_default().to_string(),
        wine_version_type: input["wineVersion"]["type"].as_str().map(str::to_string),
        fallback: input.get("fallbackEngine").map(|engine| Fallback {
            engine: home.expand(engine),
            pin_id: input["fallbackPinId"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
        }),
        fallback_settings: facts["fallbackSettings"].clone(),
        create_timeout_ms: input["createTimeoutMs"].as_u64(),
        hint_wine_bins: facts["hintWineBins"]
            .as_array()
            .map(|bins| {
                bins.iter()
                    .filter_map(|b| b.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        cancel_id: (input.get("fallbackEngine").is_some() || abort_during_create(step))
            .then(|| REPLAY_CANCEL_ID.to_string()),
        aborted: input["aborted"] == json!(true),
    }
}

/// Makes the call the step records, through the Rust port, and answers what it answered as JSON.
fn call(run: &CaseRun, step: &Step) -> Value {
    let CaseRun {
        home, ctx, timer, ..
    } = run;
    let input = step.input();
    if step.op() == "provision" {
        return provision::provision(ctx, &provision_request(home, step)).to_json();
    }
    if step.op() == "discard" {
        return json!(provision::discard(
            ctx,
            input["bottleName"].as_str().unwrap_or_default()
        ));
    }
    match step.op() {
        "reap" => return reap_call(ctx, input),
        "settleSchedule" => {
            return json!(settle::schedule(
                ctx,
                input["appId"].as_str().unwrap_or_default(),
                input["bottleName"].as_str().unwrap_or_default(),
                input["delayMs"].as_u64(),
            ));
        }
        // The TypeScript cancel resolved void.
        "settleCancel" => {
            settle::cancel(ctx, input["appId"].as_str().unwrap_or_default());
            return Value::Null;
        }
        "advance" => {
            timer.advance(input["ms"].as_u64().unwrap_or(0));
            return Value::Null;
        }
        _ => {}
    }
    let app_id = input["appId"].as_str().unwrap_or_default();
    let facts = facts_of(home, step);
    let timeout_ms = input["timeoutMs"].as_u64().unwrap_or(0);
    let bottle_name = input["bottleName"].as_str();
    match step.op() {
        "stop" => stop::stop(ctx, app_id, &facts).to_json(),
        "killWineServer" => json!(stop::kill(ctx, app_id, &facts, timeout_ms)),
        "endSession" => json!(stop::end_session(
            ctx,
            app_id,
            bottle_name,
            &facts,
            timeout_ms,
            input["engineHint"]["wineserverBin"].as_str(),
        )),
        "endSessionWith" => json!(stop::end_session_with(
            ctx,
            app_id,
            bottle_name,
            &facts,
            input["runnerBinDir"].as_str(),
            timeout_ms,
        )),
        other => unreachable!("{other} is not a bottle op this replay knows"),
    }
}

/// What the redist step logged, by level and text, captured process-wide (the family's one real logger).
static REDIST_LOGS: std::sync::Mutex<Vec<(log::Level, String)>> = std::sync::Mutex::new(Vec::new());

/// Captures the lines `bottle::redist_step` logs: the recording holds them verbatim (they carry no TypeScript name).
struct RedistCapture;

impl log::Log for RedistCapture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        if record.target().ends_with("::redist_step") {
            REDIST_LOGS
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((record.level(), record.args().to_string()));
        }
    }
    fn flush(&self) {}
}

fn capture_redist_logs() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        static CAPTURE: RedistCapture = RedistCapture;
        log::set_logger(&CAPTURE).expect("install the capture logger");
        log::set_max_level(log::LevelFilter::Trace);
    });
}

fn take_captured_redist_logs() -> Vec<(log::Level, String)> {
    std::mem::take(&mut *REDIST_LOGS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// A `redist` step: the adapter over a run port that takes the recorded `steambridge_redist_install` entry (its
/// arguments held to the recording, its reply or rejection answered). Returns the line it logged.
fn redist_call(run: &CaseRun, step: &Step) -> RedistStepLine {
    let input = step.input();
    let scripted = run.scripted.clone();
    let port = move |args: &Value| scripted.take("steambridge_redist_install", vec![args.clone()]);
    redist_step(
        &port,
        input["appId"].as_str().unwrap_or_default(),
        run.home.expand(&input["bottleSettings"]),
        input["allowLogon"] == json!(true),
    )
}

/// The lines the step logged are exactly the recorded ones (level and text), and the line it returned is the last.
fn check_redist_logs(
    step: &Step,
    line: &RedistStepLine,
    captured: Vec<(log::Level, String)>,
) -> Vec<String> {
    let recorded: Vec<(String, String)> = step.result()["logs"]
        .as_array()
        .map(|logs| {
            logs.iter()
                .map(|l| {
                    (
                        l["level"].as_str().unwrap_or_default().to_string(),
                        l["message"].as_str().unwrap_or_default().to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    let got: Vec<(String, String)> = captured
        .iter()
        .map(|(level, text)| (level.as_str().to_lowercase(), text.clone()))
        .collect();
    let mut problems = Vec::new();
    if got != recorded {
        problems.push(format!(
            "the step logged {got:?}, the recording holds {recorded:?}"
        ));
    }
    let returned = (line.level.as_str().to_lowercase(), line.text.clone());
    if got.last() != Some(&returned) {
        problems.push(format!(
            "the returned line {returned:?} is not the last line logged"
        ));
    }
    problems
}

/// A `reap` step: the typed reap over the engine port, answered as the TypeScript's `ReapSurvivorsReply` (`null` for
/// its `undefined`).
fn reap_call(ctx: &BottleCtx, input: &Value) -> Value {
    let scope = match input["scope"].as_str() {
        Some("idle-only") => ReapScope::IdleOnly,
        Some("observe") => ReapScope::Observe,
        _ => ReapScope::All,
    };
    reap::reap(
        ctx.engine.as_ref(),
        input["bottleName"].as_str().unwrap_or_default(),
        scope,
        input["graceMs"].as_u64(),
    )
    .map_or(Value::Null, |report| report.to_json())
}

/// A provision step whose recorded `cxbottle --create` carried no bound (`timeoutMs: null`): the create delta of
/// [`DELTAS`]. The engine caps that create at 120 s, and the kill after a good create at 15 s.
fn is_unbounded_create_step(step: &Step) -> bool {
    step.op() == "provision"
        && step.spawns().iter().any(|s| {
            s["timeoutMs"].is_null()
                && s["argv"]
                    .as_array()
                    .is_some_and(|a| a.contains(&json!("--create")))
        })
}

/// The files under `dir`, as `<HOME>`-expanded absolute paths, sorted. A missing directory lists as nothing.
fn files_under(dir: &Path) -> Vec<String> {
    fn walk(current: &Path, out: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(current) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push(path.to_string_lossy().into_owned());
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, &mut out);
    out.sort();
    out
}

/// What a provision created: the files under its bottle are exactly the step's recorded `files.created`.
fn check_created_files(home: &Path, step: &Step) -> Vec<String> {
    let want: BTreeSet<String> = step
        .files_created()
        .iter()
        .filter_map(|p| p.as_str())
        .map(|p| p.replace("<HOME>", &home.to_string_lossy()))
        .collect();
    if want.is_empty() {
        return Vec::new();
    }
    let name = step.input()["bottleName"].as_str().unwrap_or_default();
    let got: BTreeSet<String> = files_under(&bottles_root(home).join(name))
        .into_iter()
        .collect();
    if got == want {
        return Vec::new();
    }
    vec![format!(
        "the bottle holds {} file(s), the recording created {}",
        got.len(),
        want.len()
    )]
}

/// A step whose recorded `wineserver -k` spawn carried no bound (`timeoutMs: null`): the delta of [`DELTAS`].
fn is_unbounded_kill_step(step: &Step) -> bool {
    step.spawns().iter().any(|s| {
        s["timeoutMs"].is_null()
            && s["argv"].as_array().and_then(|a| a.last()) == Some(&json!("-k"))
    })
}

/// The recording a step is held to when its `engine_bottle_kill_wineserver` was rejected and the recording holds
/// no reap after it: the TypeScript's `killWith` threw out of the kill and never reached its reap, so a bottle
/// the failed `-k` left running was not ended. The Rust session end reaps whatever the kill answered (a quirk is
/// fixed, never copied), so the expectation is the recording plus one `engine_bottle_reap_survivors` call for the
/// kill's own bottle, scope `all`. `None` for a step the recording already matches.
fn with_reap_after_rejected_kill(step: &Step) -> Option<Step> {
    let rust = step.rust();
    let rejected = rust.iter().rposition(|e| {
        e["channel"] == json!("engine_bottle_kill_wineserver") && e.get("reject").is_some()
    })?;
    if rust[rejected + 1..]
        .iter()
        .any(|e| e["channel"] == json!("engine_bottle_reap_survivors"))
    {
        return None;
    }
    let bottle = rust[rejected]["args"][0]["bottleName"].clone();
    let mut derived = step.clone();
    derived.value["rust"].as_array_mut()?.push(json!({
        "channel": "engine_bottle_reap_survivors",
        "args": [{ "bottleName": bottle, "scope": "all" }],
        "reply": { "found": [], "terminated": 0, "killed": 0, "kept": [] }
    }));
    Some(derived)
}

/// Replays one step against the recording. `Err` holds every difference, each naming the case and the step.
fn replay_step(
    id: &str,
    index: usize,
    step: &Step,
    run: &CaseRun,
    created: &BTreeSet<String>,
) -> Result<bool, Vec<String>> {
    let CaseRun {
        home,
        scripted,
        ctx,
        ..
    } = run;
    let at = |p: String| format!("{id} step {index} ({}): {p}", step.op());
    let mut problems: Vec<String> = Vec::new();
    problems.extend(
        check_digests(home.path(), step, "siblingDigestBefore", "before")
            .into_iter()
            .map(&at),
    );

    // A step the recording and the Rust differ on by a named delta is held to the recording plus that delta,
    // derived from it (never typed by hand).
    let reap_fix = with_reap_after_rejected_kill(step);
    let provisioned = match step.op() {
        "provision" => Some(provision_expectation(step)),
        "discard" => Some(discard_expectation(step, created)),
        _ => None,
    };
    let expected = match (&provisioned, &reap_fix) {
        (Some(p), _) => &p.step,
        (None, Some(fix)) => fix,
        (None, None) => step,
    };
    let want_answer = provisioned
        .as_ref()
        .map_or_else(|| step.result()["answer"].clone(), |p| p.answer.clone());
    let unbounded = step.op() != "provision" && is_unbounded_kill_step(step);
    let unbounded_create = is_unbounded_create_step(step);
    let delta = unbounded || reap_fix.is_some() || provisioned.as_ref().is_some_and(|p| p.delta);
    scripted.omitted_kill_bound_is_null(unbounded);
    scripted.engine_caps_unbounded_spawns(unbounded_create);
    scripted.take_engine_calls();
    scripted.begin(expected);
    if abort_during_create(step) {
        // The recorded abort lands from inside the create, through the Rust's own cancel.
        let cancelling = ctx.clone();
        scripted.on_create(Some(Arc::new(move || {
            provision::cancel(&cancelling, REPLAY_CANCEL_ID);
        })));
    }
    let mut redist_line = None;
    let answer = if step.op() == "redist" {
        capture_redist_logs();
        take_captured_redist_logs();
        redist_line = Some(redist_call(run, step));
        // The TypeScript adapter resolved void.
        Value::Null
    } else {
        call(run, step)
    };
    if let Some(line) = &redist_line {
        problems.extend(
            check_redist_logs(step, line, take_captured_redist_logs())
                .into_iter()
                .map(&at),
        );
    }
    scripted.on_create(None);
    if let Err(found) = scripted.finish() {
        problems.extend(found.into_iter().map(&at));
    }
    scripted.omitted_kill_bound_is_null(false);
    scripted.engine_caps_unbounded_spawns(false);
    problems.extend(check_created_files(home.path(), step).into_iter().map(&at));

    if answer != want_answer {
        problems.push(at(format!(
            "answered {answer}, the recording holds {want_answer}"
        )));
    }
    let siblings: BTreeSet<String> = recorded_digests(step, "siblingDigestBefore")
        .into_keys()
        .collect();
    problems.extend(
        check_calls(expected, &scripted.take_engine_calls(), &siblings)
            .into_iter()
            .map(&at),
    );
    problems.extend(
        check_digests(home.path(), step, "siblingDigestAfter", "after")
            .into_iter()
            .map(&at),
    );
    if problems.is_empty() {
        Ok(delta)
    } else {
        Err(problems)
    }
}

/// One fresh case run: the profile, the scripted ports, the case's one context and its virtual settle clock.
struct CaseRun {
    home: FakeHome,
    scripted: Arc<Scripted>,
    ctx: BottleCtx,
    timer: Arc<VirtualSettleTimer>,
}

fn case_run(case: &Case) -> CaseRun {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let (ctx, timer) = build_bottle_ctx(&scripted, &home);
    CaseRun {
        home,
        scripted,
        ctx,
        timer,
    }
}

#[test]
fn the_bottle_lifecycle_goldens_replay_through_the_rust_stop() {
    let (cases, manifest) = load_family(FAMILY).expect("the bottle_lifecycle family loads");
    assert!(
        cases.len() >= BOTTLE_LIFECYCLE_FLOOR && manifest.floor >= BOTTLE_LIFECYCLE_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {BOTTLE_LIFECYCLE_FLOOR}",
        cases.len(),
        manifest.floor
    );

    let (mut total, mut replayed) = (0, 0);
    let mut per_op: BTreeMap<String, usize> = BTreeMap::new();
    let mut deltas: Vec<String> = Vec::new();
    let mut failures: Vec<String> = Vec::new();

    for case in &cases {
        let run = case_run(case);
        // The per-game bottles this case's recorded provisions created (and its discards have not yet removed): what
        // the Rust may be asked to discard.
        let mut created: BTreeSet<String> = BTreeSet::new();
        for (index, step) in case.steps().iter().enumerate() {
            total += 1;
            *per_op.entry(step.op().to_string()).or_default() += 1;
            match replay_step(&case.id, index, step, &run, &created) {
                Ok(delta) => {
                    replayed += 1;
                    let name = step.input()["bottleName"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string();
                    match step.op() {
                        "provision" if step.result()["answer"]["createdHere"] == json!(true) => {
                            created.insert(name);
                        }
                        "discard" => {
                            created.remove(&name);
                        }
                        _ => {}
                    }
                    if delta && !deltas.contains(&case.id) {
                        deltas.push(case.id.clone());
                    }
                }
                Err(found) => failures.extend(found),
            }
        }
    }

    assert!(
        failures.is_empty(),
        "{} difference(s) from the recording:\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
    assert_eq!(
        total, STEPS_TOTAL,
        "the recording grew or shrank: re-count the treatments"
    );
    for (op, count) in OPS {
        assert_eq!(
            per_op.get(op).copied().unwrap_or(0),
            count,
            "steps recorded for {op}"
        );
    }
    assert_eq!(
        per_op.values().sum::<usize>(),
        total,
        "every recorded op is one the replay knows"
    );
    assert_eq!(replayed, STEPS_REPLAYED, "replayed steps");
    assert_eq!(
        replayed, total,
        "every recorded step replays: none waits on a later plan"
    );
    deltas.sort();
    assert_eq!(deltas, DELTAS, "the delta is exactly the documented cases");
    report(FAMILY, replayed, BOTTLE_LIFECYCLE_FLOOR);
    common::print_line(&format!(
        "golden {FAMILY}: replayed {replayed} of {total} steps"
    ));
}

/// What the reason of a provision or discard delta must name, by what the replay derives for the case: an unbounded
/// create (`120 s`), the engine's failure text (`bridge bottle`), the removal inside the create
/// (`engine_bottle_remove_created`), the cancel through the engine (`AbortSignal`).
fn provision_needles(case: &str) -> &'static [&'static str] {
    const BOUND: &str = "T-96.1-10";
    match case {
        "bottle_lifecycle--provision-creates-the-per-game-bottle"
        | "bottle_lifecycle--discard-after-provision-removes-what-it-created" => {
            &["96.1-04", BOUND, "120 s"]
        }
        "bottle_lifecycle--provision-create-fails"
        | "bottle_lifecycle--provision-create-throws" => &[
            "96.1-04",
            BOUND,
            "120 s",
            "bridge bottle",
            "engine_bottle_remove_created",
        ],
        "bottle_lifecycle--provision-create-fails-into-an-existing-directory" => {
            &["96.1-04", BOUND, "120 s", "bridge bottle"]
        }
        "bottle_lifecycle--provision-create-times-out" => {
            &["96.1-04", "T-96.1-09", "engine_bottle_remove_created"]
        }
        "bottle_lifecycle--discard-new-bottle-removes-only-its-own" => {
            &["96.1-04", "T-96.1-09", "no provision"]
        }
        "bottle_lifecycle--discard-refused-foreign-name" => {
            &["96.1-04", "T-96.1-09", "before the engine call"]
        }
        "bottle_lifecycle--provision-cancelled-during-create" => &[
            "96.1-04",
            BOUND,
            "120 s",
            "engine_bottle_remove_created",
            "AbortSignal",
        ],
        other => panic!("{other}: a delta this test does not know the reason of"),
    }
}

/// `bottle_lifecycle/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with a reason.
#[test]
fn the_documented_bottle_lifecycle_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join(FAMILY)
        .join("deltas.json");
    let text = fs::read_to_string(&path).expect("bottle_lifecycle/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut named: Vec<&str> = deltas.keys().map(String::as_str).collect();
    named.sort_unstable();
    let mut table = DELTAS.to_vec();
    table.sort_unstable();
    assert_eq!(named, table);
    for (case, reason) in deltas {
        let reason = reason.as_str().unwrap_or_default();
        assert!(reason.len() > 80, "{case}: a delta carries its reason");
        let needles: &[&str] = if case.contains("kill-rejects") {
            &["96.1-03", "reap", "standing rule"]
        } else if case.contains("provision") || case.contains("discard") {
            provision_needles(case)
        } else {
            &["96.1-03", "T-96.1-07", "15 s"]
        };
        for needle in needles {
            assert!(reason.contains(needle), "{case}: the reason names {needle}");
        }
    }
}

/// The replay can fail: the same step, with its recording tampered with, is reported naming the case.
fn tampered(id: &str, edit: impl FnOnce(&mut Value)) -> Vec<String> {
    let (cases, _) = load_family(FAMILY).expect("the family loads");
    let case = cases
        .iter()
        .find(|c| c.id == id)
        .expect("the case is recorded");
    let mut step = case.steps().remove(0);
    edit(&mut step.value);
    replay_step(&case.id, 0, &step, &case_run(case), &BTreeSet::new())
        .expect_err("a tampered recording must fail the replay")
}

#[test]
fn a_missing_extra_or_wrong_engine_call_fails_the_step_naming_the_case() {
    const OWN: &str = "bottle_lifecycle--stop-own-bottle-stopped";
    // A recorded call the Rust never makes.
    let missing = tampered(OWN, |s| {
        let extra =
            json!({ "channel": "engine_bottle_reap_survivors", "args": [{}], "reply": null });
        s["rust"].as_array_mut().unwrap().push(extra);
    });
    assert!(missing.iter().all(|m| m.contains(OWN)), "{missing:?}");
    assert!(
        missing.iter().any(|m| m.contains("never made")),
        "{missing:?}"
    );
    // A call the Rust makes that the recording does not hold.
    let unrecorded = tampered(OWN, |s| {
        s["rust"].as_array_mut().unwrap().pop();
    });
    assert!(
        unrecorded
            .iter()
            .any(|m| m.contains("engine_bottle_reap_survivors")),
        "{unrecorded:?}"
    );
    // A different answer.
    let answer = tampered(OWN, |s| {
        s["result"]["answer"] = json!({ "status": "absent" })
    });
    assert!(answer.iter().any(|m| m.contains("answered")), "{answer:?}");
}

#[test]
fn a_tampered_provision_recording_fails_the_step_naming_the_case() {
    const CREATE: &str = "bottle_lifecycle--provision-creates-the-per-game-bottle";
    let answer = tampered(CREATE, |s| {
        s["result"]["answer"]["createdHere"] = json!(false)
    });
    assert!(answer.iter().all(|m| m.contains(CREATE)), "{answer:?}");
    assert!(answer.iter().any(|m| m.contains("answered")), "{answer:?}");
    // The marker the Rust records after the reap is a call the recording must hold.
    let marker = tampered(CREATE, |s| {
        s["rust"].as_array_mut().unwrap().pop();
    });
    assert!(
        marker
            .iter()
            .any(|m| m.contains("engine_bottle_record_crossover")),
        "{marker:?}"
    );
    // A bound the engine's cap does not stand for: the recorded spawn names a different one.
    let bound = tampered(CREATE, |s| {
        s["spawns"][0]["timeoutMs"] = json!(5000);
    });
    assert!(bound.iter().any(|m| m.contains("spawn")), "{bound:?}");
}

#[test]
fn a_cancel_the_recording_does_not_hold_or_a_wrong_failure_code_fails_the_step() {
    const FALLBACK: &str = "bottle_lifecycle--provision-fallback-cancelled-during-create";
    let dropped = tampered(FALLBACK, |s| {
        let rust = s["rust"].as_array_mut().unwrap();
        rust.retain(|e| e["channel"] != json!("engine_bottle_cancel_create"));
    });
    assert!(
        dropped
            .iter()
            .any(|m| m.contains("engine_bottle_cancel_create")),
        "{dropped:?}"
    );
    const TIMES_OUT: &str = "bottle_lifecycle--provision-create-times-out";
    // The create answered a timeout; a recording that says it failed instead is a different answer.
    let code = tampered(TIMES_OUT, |s| {
        s["result"]["answer"]["errorCode"] = json!("crossover-create-failed");
    });
    assert!(code.iter().any(|m| m.contains("answered")), "{code:?}");
    // A removal the recording holds twice is one the engine's create does not make twice.
    let twice = tampered(TIMES_OUT, |s| {
        let rust = s["rust"].as_array_mut().unwrap();
        let removal = rust
            .iter()
            .find(|e| e["channel"] == json!("engine_bottle_remove_created"))
            .cloned()
            .unwrap();
        rust.push(removal);
    });
    assert!(
        twice
            .iter()
            .any(|m| m.contains("engine_bottle_remove_created") && m.contains("never made")),
        "{twice:?}"
    );
}

/// What a discard is expected to do is derived from the recordings of the provisions before it, never typed: a bottle
/// no provision created, and a name that is no per-game bottle, expect no removal and `false`.
#[test]
fn a_discard_is_expected_to_reach_the_engine_only_for_a_bottle_a_provision_created() {
    const NAME: &str = "GameLibSteamBridge-206060";
    let discard = |name: &str| Step {
        value: json!({ "op": "discard", "input": { "bottleName": name },
            "rust": [{ "channel": "engine_bottle_remove_created",
                       "args": [{ "bottleName": name }], "reply": true }] }),
    };
    let created: BTreeSet<String> = [NAME.to_string()].into();

    let allowed = discard_expectation(&discard(NAME), &created);
    assert_eq!(allowed.answer, json!(true));
    assert!(!allowed.delta);
    assert_eq!(allowed.step.rust().len(), 1);

    for (name, set) in [
        (NAME, BTreeSet::new()),
        ("a/../b", [NAME.to_string(), "a/../b".to_string()].into()),
        ("GameLibSteam", ["GameLibSteam".to_string()].into()),
    ] {
        let refused = discard_expectation(&discard(name), &set);
        assert_eq!(refused.answer, json!(false), "{name}");
        assert!(refused.delta, "{name}");
        assert!(refused.step.rust().is_empty(), "{name}");
    }
}

#[test]
fn a_changed_sibling_or_a_call_naming_one_fails_the_step() {
    const OWN: &str = "bottle_lifecycle--stop-own-bottle-stopped";
    let digest = tampered(OWN, |s| {
        s["result"]["siblingDigestAfter"]["GameLibSteamBridge-1284190"]
            .as_array_mut()
            .unwrap()
            .pop();
    });
    assert!(
        digest
            .iter()
            .any(|m| m.contains("GameLibSteamBridge-1284190") && m.contains("digest")),
        "{digest:?}"
    );

    let step = Step {
        value: json!({ "result": { "bottlesNamed": ["GameLibSteamBridge-1"] }, "rust": [] }),
    };
    let sibling: BTreeSet<String> = ["GameLibSteamBridge-2".to_string()].into();
    let named = check_calls(
        &step,
        &[(
            "engine_bottle_kill_wineserver".to_string(),
            json!({ "bottleName": "GameLibSteamBridge-2" }),
        )],
        &sibling,
    );
    assert!(
        named.iter().any(|m| m.contains("names the sibling")),
        "{named:?}"
    );
    let strange = check_calls(
        &step,
        &[(
            "engine_bottle_kill_wineserver".to_string(),
            json!({ "bottleName": "Other" }),
        )],
        &sibling,
    );
    assert!(
        strange
            .iter()
            .any(|m| m.contains("not one of the step's own")),
        "{strange:?}"
    );
}

#[test]
fn a_bottle_whose_name_starts_with_a_siblings_is_not_named_the_sibling() {
    let step = Step {
        value: json!({ "result": { "bottlesNamed": ["GameLibSteamBridge-206060"] }, "rust": [] }),
    };
    let sibling: BTreeSet<String> = ["GameLibSteamBridge-2060".to_string()].into();
    let own = (
        "engine_bottle_kill_wineserver".to_string(),
        json!({ "bottleName": "GameLibSteamBridge-206060" }),
    );
    assert!(check_calls(&step, &[own], &sibling).is_empty());
    let path = (
        "engine_bottle_remove".to_string(),
        json!({ "bottleName": "GameLibSteamBridge-206060", "path": "/b/GameLibSteamBridge-2060/drive_c" }),
    );
    let found = check_calls(&step, &[path], &sibling);
    assert!(
        found
            .iter()
            .any(|m| m.contains("carries the sibling's name")),
        "{found:?}"
    );
}

#[test]
fn the_reap_after_a_rejected_kill_is_derived_from_the_recording_and_only_where_it_is_missing() {
    let kill = |extra: Value| {
        let mut entry = json!({ "channel": "engine_bottle_kill_wineserver",
            "args": [{ "bottleName": "GameLibSteamBridge-1" }] });
        entry
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        entry
    };
    let reap = json!({ "channel": "engine_bottle_reap_survivors", "args": [{}], "reply": null });
    let step = |rust: Vec<Value>| Step {
        value: json!({ "rust": rust }),
    };

    let derived = with_reap_after_rejected_kill(&step(vec![kill(json!({ "reject": "boom" }))]))
        .expect("a rejected kill with no reap gets one");
    let rust = derived.rust();
    assert_eq!(rust.len(), 2);
    assert_eq!(
        rust[1]["args"],
        json!([{ "bottleName": "GameLibSteamBridge-1", "scope": "all" }])
    );
    assert!(
        with_reap_after_rejected_kill(&step(vec![kill(json!({ "reject": "boom" })), reap]))
            .is_none()
    );
    assert!(with_reap_after_rejected_kill(&step(vec![kill(json!({ "reply": true }))])).is_none());
    assert!(with_reap_after_rejected_kill(&step(vec![])).is_none());
}

#[test]
fn the_reap_is_last_and_runs_exactly_as_recorded() {
    let step = Step {
        value: json!({ "result": { "bottlesNamed": ["B"] },
            "rust": [{ "channel": "engine_bottle_reap_survivors" }] }),
    };
    let none = BTreeSet::new();
    let reap = |name: &str| (name.to_string(), json!({ "bottleName": "B" }));
    let ok = check_calls(
        &step,
        &[
            reap("engine_bottle_kill_wineserver"),
            reap("engine_bottle_reap_survivors"),
        ],
        &none,
    );
    assert!(ok.is_empty(), "{ok:?}");
    let first = check_calls(
        &step,
        &[
            reap("engine_bottle_reap_survivors"),
            reap("engine_bottle_kill_wineserver"),
        ],
        &none,
    );
    assert!(
        first.iter().any(|m| m.contains("not the last call")),
        "{first:?}"
    );
    let twice = check_calls(
        &step,
        &[
            reap("engine_bottle_reap_survivors"),
            reap("engine_bottle_reap_survivors"),
        ],
        &none,
    );
    assert!(twice.iter().any(|m| m.contains("2 time(s)")), "{twice:?}");
    let skipped = check_calls(&step, &[reap("engine_bottle_kill_wineserver")], &none);
    assert!(
        skipped.iter().any(|m| m.contains("0 time(s)")),
        "{skipped:?}"
    );
}

/// The virtual clock's rule, which `RuntimeSettleTimer` keeps on the real one: due time first, then the order
/// scheduled; a cancelled callback never fires; nothing fires before its time.
#[test]
fn the_virtual_clock_fires_in_due_order_then_schedule_order_and_honours_a_cancel() {
    use gamelib_steambridge::bottle::settle::SettleTimer;
    use std::sync::Mutex;

    let timer = VirtualSettleTimer::new();
    let order: Arc<Mutex<Vec<u32>>> = Arc::default();
    let at = |n: u32, delay: u64| {
        let order = order.clone();
        timer.after(delay, Box::new(move || order.lock().unwrap().push(n)))
    };
    at(1, 100);
    at(2, 50);
    at(3, 100);
    let cancelled = at(4, 100);
    at(5, 100);
    cancelled.cancel();
    assert_eq!(timer.pending(), 4);
    timer.advance(49);
    assert!(order.lock().unwrap().is_empty(), "nothing before its time");
    timer.advance(1);
    assert_eq!(*order.lock().unwrap(), vec![2]);
    timer.advance(50);
    assert_eq!(*order.lock().unwrap(), vec![2, 1, 3, 5]);
    assert_eq!(timer.pending(), 0);
}

/// A settle or reap whose recording is tampered with fails the replay, naming the case.
#[test]
fn a_tampered_settle_or_reap_recording_fails_the_step_naming_the_case() {
    const REFUSED: &str = "bottle_lifecycle--settle-refused-not-its-own-bottle";
    let answer = tampered(REFUSED, |s| s["result"]["answer"] = json!(true));
    assert!(answer.iter().all(|m| m.contains(REFUSED)), "{answer:?}");
    assert!(answer.iter().any(|m| m.contains("answered")), "{answer:?}");

    const REAPED: &str = "bottle_lifecycle--reap-survivors-reaped";
    let counts = tampered(REAPED, |s| s["result"]["answer"]["killed"] = json!(0));
    assert!(counts.iter().any(|m| m.contains("answered")), "{counts:?}");
    let scope = tampered(REAPED, |s| {
        s["rust"][0]["args"][0]["scope"] = json!("idle-only");
    });
    assert!(
        scope
            .iter()
            .any(|m| m.contains("engine_bottle_reap_survivors")),
        "{scope:?}"
    );
}

/// A redist step is held to the recorded run-port arguments and to the recorded line, level and text.
#[test]
fn a_tampered_redist_recording_fails_the_step_naming_the_case() {
    const SETTLED: &str = "bottle_lifecycle--redist-adapter-settled";
    let text = tampered(SETTLED, |s| {
        s["result"]["logs"][0]["message"] =
            json!("Steam 206060: shared redist step settled (9 installed, 0 failed)");
    });
    assert!(text.iter().all(|m| m.contains(SETTLED)), "{text:?}");
    assert!(
        text.iter().any(|m| m.contains("recording holds")),
        "{text:?}"
    );
    let level = tampered(SETTLED, |s| s["result"]["logs"][0]["level"] = json!("warn"));
    assert!(
        level.iter().any(|m| m.contains("recording holds")),
        "{level:?}"
    );
    let args = tampered(SETTLED, |s| {
        s["rust"][0]["args"][0]["allowLogon"] = json!(false);
    });
    assert!(
        args.iter()
            .any(|m| m.contains("steambridge_redist_install")),
        "{args:?}"
    );

    const DRM: &str = "bottle_lifecycle--redist-adapter-with-a-drm-runner-names-its-wineserver-dir";
    // The recorded DRM runner dir is no part of the Rust's call any more (97.3-11), so the member is dropped from the
    // recording and the bottle settings are what a tamper changes.
    let dir = tampered(DRM, |s| {
        s["rust"][0]["args"][0]["bottleSettings"] = json!({ "wineCrossoverBottle": "Other" });
    });
    assert!(
        dir.iter().any(|m| m.contains("steambridge_redist_install")),
        "{dir:?}"
    );
}
