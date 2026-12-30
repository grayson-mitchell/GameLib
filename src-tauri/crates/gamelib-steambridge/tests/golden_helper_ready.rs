//! The `helper_ready` family (96-05, 96-08) replayed through `helper::ready::ensure_for_launch` with the real
//! `other_session::LaunchGuard` over scripted ports (96-12, D-02, SC1): the recorded TypeScript
//! `ensureLaunchHelperReady` and `ensureBridgeHelperReady`.
//!
//! Each case is a list of steps over one helper context, so the registry carries the entries from step to step.
//! A step is one of: `ensure` (a fresh `LaunchGuard` for the appId, then `ensure_for_launch` with the guard
//! asked before every real-AppID spawn), `stop`, `hasLive` and `advance` (the virtual clock moves on, no call).
//! The ports are the recording itself (`helper_ports::case_ports`): a spawner delivering each recorded timeline
//! at its virtual time, a probe built from the recorded connections, a scripted bounded run for the
//! `--steam-playing-session` replies, and a scripted pin, offline choice (the real `loginusers.vdf` reader over
//! the seeded file) and notice sequence. After each step the test compares what the recording holds:
//!
//! - the answer;
//! - the helper spawns and bounded runs in the order made (argv with the helper path spelled `<HELPER>`, the
//!   spawn's cwd, env keys and virtual time, a run's bound);
//! - the probe connections: their number and order, the port and virtual time of each, and the outcome each one
//!   gave the machine (the bytes are `helper_protocol`'s and `helper_probe_loopback`'s);
//! - the registry's entries and each handle's kill;
//! - the machine's log lines with their level;
//! - the `steamBridgeSetupRequired` and `steamRequestNotice` frames with their seq order, the `steam://` opens
//!   and the number of `loginusers.vdf` reads;
//! - the virtual time the step ended at.
//!
//! A recorded call the Rust never made and a call the recording does not hold both fail. Not compared: a
//! handle's recorded `unregisters` (the TS process table's count: the Rust helper is spawned through
//! `gamelib-proc`, which owns the registration, `helper_spawn/deltas.json` `[unregister]`) and a recorded pipe
//! `close` (no Rust event, `[close]` there). An op this file does not know fails the replay.
//!
//! Three differences from the recording are deliberate and listed in `helper_ready/deltas.json`, each case with
//! its reason and a tag the replay checks:
//!
//! - `[invalid-app-id]`: a non-numeric appId is answered `Invalid appId` and logged without the argument
//!   (T-28-04). The TS echoed the id in both. The replay applies the one transform to the recorded text.
//! - `[spawn-line]`: the Rust spawn line drops the helper path and the pinned dylib path (T-28-04), as in
//!   `helper_spawn`. The replay strips ` from <HELPER>` and the pin from the recorded line.
//! - `[pin-port]`: the pin resolver's own wait and its `steam api pin:` lines (the source line, UNPINNED, the
//!   late one) live in the shell's pin port (96-13), so the machine sees only the port's answer. The replay
//!   drops those lines from the recorded logs; the wait itself passes in the scripted pin.
//!
//! A case is listed iff the replay needed one of these to make it equal, so a listed case that did not need it
//! and a needed one nobody listed both fail. Anything else that differs is a bug in the port, not a delta (the
//! standing rule: fix the quirk, do not copy it).
//!
//! The logger is process-wide, so every test that replays takes `TURN` and reads only what it captured.

mod common;
mod helper_ports;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, Once};

use common::{load_family, load_family_in, report, Case, FakeHome, Manifest};
use gamelib_steambridge::helper::lines::InitOutcome;
use gamelib_steambridge::helper::other_session::LaunchGuard;
use gamelib_steambridge::helper::ports::{HelperClock, HelperCtx};
use gamelib_steambridge::helper::ready::ensure_for_launch;
use helper_ports::{case_ports, CasePorts};
use serde_json::{json, Value};

/// The floor this test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it.
const HELPER_READY_FLOOR: usize = 27;

/// The tags a delta reason carries, one per difference this replay applies.
const TAG_INVALID_APP_ID: &str = "invalid-app-id";
const TAG_SPAWN_LINE: &str = "spawn-line";
const TAG_PIN_PORT: &str = "pin-port";
const ALL_TAGS: [&str; 3] = [TAG_INVALID_APP_ID, TAG_SPAWN_LINE, TAG_PIN_PORT];

// ---------------------------------------------------------------------------------------------
// The capturing logger
// ---------------------------------------------------------------------------------------------

struct Capture;

static CAPTURE: Capture = Capture;
static CAPTURED: Mutex<Vec<(String, log::Level, String)>> = Mutex::new(Vec::new());
static INSTALL: Once = Once::new();
static TURN: Mutex<()> = Mutex::new(());

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        locked(&CAPTURED).push((
            record.target().to_string(),
            record.level(),
            record.args().to_string(),
        ));
    }

    fn flush(&self) {}
}

fn install_logger() {
    INSTALL.call_once(|| {
        let _ = log::set_logger(&CAPTURE);
        log::set_max_level(log::LevelFilter::Trace);
    });
}

fn clear_logs() {
    locked(&CAPTURED).clear();
}

/// What the crate logged since the last [`clear_logs`], as `{ level, message }`.
fn crate_logs() -> Vec<Value> {
    locked(&CAPTURED)
        .iter()
        .filter(|(target, _, _)| target.starts_with("gamelib_steambridge"))
        .map(|(_, level, message)| {
            let level = match level {
                log::Level::Info => "info",
                log::Level::Warn => "warn",
                _ => "other",
            };
            json!({ "level": level, "message": message })
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// One case's world
// ---------------------------------------------------------------------------------------------

struct World {
    ports: CasePorts,
    ctx: HelperCtx,
    /// The appIds `ensure` was asked for, in the order first asked: the registry's recorded order.
    app_ids: Vec<String>,
    /// How many `loginusers.vdf` reads the previous steps made.
    reads_before: usize,
    /// The differences this replay applied.
    tags: BTreeSet<&'static str>,
    deltas: bool,
}

fn array(value: &Value) -> Vec<Value> {
    value.as_array().cloned().unwrap_or_default()
}

fn expect_eq(what: &str, actual: &Value, recorded: &Value) -> Result<(), String> {
    if actual == recorded {
        Ok(())
    } else {
        Err(format!(
            "{what}: the Rust answered {actual}, the recording holds {recorded}"
        ))
    }
}

impl World {
    /// The pinned dylib the step's recorded helper spawns were handed, if any.
    fn recorded_pin(step: &Value) -> Option<String> {
        array(&step["spawns"]).iter().find_map(|spawn| {
            let argv = array(&spawn["argv"]);
            let at = argv
                .iter()
                .position(|a| a.as_str() == Some("--steam-api-dylib"))?;
            argv.get(at + 1)?.as_str().map(str::to_string)
        })
    }

    /// The recorded `logs` as the Rust lines are expected to read, with each delta applied when deltas are on.
    fn expected_logs(&mut self, recorded: &[Value], step: &Value) -> Vec<Value> {
        if !self.deltas {
            return recorded.to_vec();
        }
        let pin = World::recorded_pin(step);
        let bad_id = step["input"]["appId"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let mut logs = Vec::new();
        for line in recorded {
            let message = line["message"].as_str().unwrap_or_default();
            if message.starts_with("steam api pin: ") {
                self.tags.insert(TAG_PIN_PORT);
                continue;
            }
            let mut changed = message.to_string();
            if message.starts_with("ensureHelperSpawned: spawning") {
                changed = changed.replace(" from <HELPER>", "");
                if let Some(pin) = pin.as_deref().filter(|p| !p.is_empty()) {
                    changed = changed.replace(&format!(" {pin}"), "");
                }
                if changed != message {
                    self.tags.insert(TAG_SPAWN_LINE);
                }
            } else if message.starts_with("ensureBridgeHelperReady: rejected non-numeric appId") {
                changed = changed.replace(
                    &format!(" non-numeric appId \"{bad_id}\""),
                    " a non-numeric appId",
                );
                if changed != message {
                    self.tags.insert(TAG_INVALID_APP_ID);
                }
            }
            logs.push(json!({ "level": line["level"], "message": changed }));
        }
        logs
    }

    /// The recorded answer as the Rust is expected to give it.
    fn expected_answer(&mut self, recorded: &Value, step: &Value) -> Value {
        let mut answer = recorded.clone();
        let bad_id = step["input"]["appId"].as_str().unwrap_or_default();
        let echoed = format!("Invalid appId: \"{bad_id}\"");
        if self.deltas && answer["error"].as_str() == Some(echoed.as_str()) {
            self.tags.insert(TAG_INVALID_APP_ID);
            answer["error"] = json!("Invalid appId");
        }
        answer
    }

    /// The recording's `spawns` as the scripted ports project what they saw.
    fn recorded_calls(step: &Value) -> Vec<Value> {
        array(&step["spawns"])
            .iter()
            .map(|spawn| {
                if spawn["timeoutMs"].is_null() {
                    let reply = &spawn["reply"];
                    json!({
                        "argv": spawn["argv"],
                        "timeoutMs": null,
                        "cwd": reply["cwd"],
                        "envKeys": reply["envKeys"],
                        "spawnedAtMs": reply["spawnedAtMs"],
                    })
                } else {
                    json!({ "argv": spawn["argv"], "timeoutMs": spawn["timeoutMs"] })
                }
            })
            .collect()
    }

    /// The registry's entries, as the recording's `helpers`.
    fn helpers(&self) -> Value {
        let entries: Vec<Value> = self
            .app_ids
            .iter()
            .filter_map(|app_id| {
                let entry = self.ctx.registry.get(app_id)?;
                let state = entry.snapshot();
                let outcome = state.init_outcome.map(|o| match o {
                    InitOutcome::Ok => "ok",
                    InitOutcome::Failed => "failed",
                    InitOutcome::DylibMissing => "dylib-missing",
                });
                Some(json!({
                    "appId": entry.app_id,
                    "identityOnly": entry.identity_only,
                    "port": state.port,
                    "initOutcome": outcome,
                    "initError": state.init_error,
                }))
            })
            .collect();
        json!(entries)
    }

    /// Every spawned handle with its kill so far: a kill is the stop token having fired. The recorded
    /// `unregisters` are not compared (see the module doc).
    fn handles(&self) -> Value {
        let requests = self.ports.spawner.requests();
        let tokens = self.ports.spawner.stop_tokens();
        let handles: Vec<Value> = requests
            .iter()
            .zip(&tokens)
            .enumerate()
            .map(|(index, (request, token))| {
                let value_after = |flag: &str| {
                    request
                        .argv
                        .iter()
                        .position(|a| a == flag)
                        .and_then(|at| request.argv.get(at + 1))
                        .cloned()
                };
                let app_id = value_after("--report-appid")
                    .or_else(|| value_after("--appid"))
                    .unwrap_or_default();
                json!({
                    "index": index,
                    "id": format!("{}-{}", request.label, app_id),
                    "kills": if token.is_cancelled() { vec![Value::Null] } else { Vec::new() },
                })
            })
            .collect();
        json!(handles)
    }
}

fn recorded_handles(recorded: &Value) -> Value {
    json!(array(recorded)
        .iter()
        .map(|h| json!({ "index": h["index"], "id": h["id"], "kills": h["kills"] }))
        .collect::<Vec<_>>())
}

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

fn replay_value(case: &Case, deltas: bool) -> Result<BTreeSet<&'static str>, String> {
    install_logger();
    let _turn = locked(&TURN);
    let home = FakeHome::for_case(case);
    let state = tempfile::tempdir().map_err(|e| e.to_string())?;
    let ports = case_ports(&case.value, home.path(), state.path());
    let ctx = ports.ctx(state.path());
    let mut world = World {
        ports,
        ctx,
        app_ids: Vec::new(),
        reads_before: 0,
        tags: BTreeSet::new(),
        deltas,
    };
    for (n, step) in case.steps().iter().enumerate() {
        let op = step.op().to_string();
        world.ports.begin(&step.value);
        clear_logs();
        let outcome = replay_step(&mut world, &op, &step.value);
        // The ports' own complaints (a call the recording does not hold, a recorded call never made) come with
        // whatever else differed: they are often its cause.
        let problems = world.ports.finish();
        match (outcome, problems.is_empty()) {
            (Ok(()), true) => {}
            (Ok(()), false) => return Err(format!("step {n} ({op}): {}", problems.join("; "))),
            (Err(problem), true) => return Err(format!("step {n} ({op}): {problem}")),
            (Err(problem), false) => {
                return Err(format!(
                    "step {n} ({op}): {problem} [ports: {}]",
                    problems.join("; ")
                ))
            }
        }
    }
    Ok(world.tags)
}

fn replay_step(world: &mut World, op: &str, step: &Value) -> Result<(), String> {
    let input = &step["input"];
    let result = &step["result"];
    let mut observed_answer: Option<Value> = None;
    match op {
        "ensure" => {
            let app_id = input["appId"].as_str().ok_or("ensure: no appId")?;
            let offline = input["offline"].as_bool().ok_or("ensure: no offline")?;
            if !world.app_ids.iter().any(|id| id == app_id) {
                world.app_ids.push(app_id.to_string());
            }
            let mut guard = LaunchGuard::new(app_id);
            let ctx = &world.ctx;
            let mut ask = || guard.check(ctx).is_playing();
            let answer = ensure_for_launch(ctx, app_id, offline, Some(&mut ask), false, false)
                .map_err(|e| format!("ensure_for_launch ended with {e:?}"))?;
            let mut json = answer.to_json();
            // The wire answer holds no secret (T-96-34); the recorded TS answer did, so the in-process one is
            // checked and put back as the recorded placeholder.
            if json.get("secret").is_some() {
                return Err("the wire answer holds the launch secret".to_string());
            }
            if let Some(secret) = answer.secret.as_deref() {
                if secret.len() != 64 || !secret.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err("the answer's secret is not 64 hex characters".to_string());
                }
                json["secret"] = json!("<secret>");
            }
            observed_answer = Some(json);
        }
        "advance" => world
            .ports
            .clock
            .advance(input["ms"].as_u64().ok_or("advance: no ms")?),
        "hasLive" => expect_eq(
            "hasLive",
            &json!(world.ctx.registry.has_live()),
            &result["value"],
        )?,
        "stop" => {
            let app_id = input["appId"].as_str().ok_or("stop: no appId")?;
            world.ctx.registry.stop(app_id);
        }
        other => return Err(format!("unknown op `{other}`")),
    }

    if let Some(answer) = observed_answer {
        let expected = world.expected_answer(&result["answer"], step);
        expect_eq("answer", &answer, &expected)?;
    }
    expect_eq(
        "helper spawns and runs",
        &json!(world.ports.calls()),
        &json!(World::recorded_calls(step)),
    )?;
    if result.get("helpers").is_some() {
        expect_eq("registry entries", &world.helpers(), &result["helpers"])?;
    }
    if result.get("handles").is_some() {
        expect_eq(
            "handles",
            &world.handles(),
            &recorded_handles(&result["handles"]),
        )?;
    }
    let recorded_logs = array(&result["logs"]);
    let expected_logs = world.expected_logs(&recorded_logs, step);
    expect_eq("logs", &json!(crate_logs()), &json!(expected_logs))?;
    expect_eq(
        "frontend frames",
        &json!(world.ports.emits()),
        &json!(array(&step["emits"])),
    )?;
    expect_eq(
        "opens",
        &json!(world.ports.opens()),
        &json!(array(&step["opens"])),
    )?;
    if !array(&step["bus"]).is_empty() || !world.ports.frontend.bus_events().is_empty() {
        return Err("the step reached the app-runtime bus".to_string());
    }
    let reads = world.ports.offline.reads();
    expect_eq(
        "loginusers.vdf reads",
        &json!(reads - world.reads_before),
        &json!(array(&result["steamfilesReads"]).len()),
    )?;
    world.reads_before = reads;
    if !array(&step["files"]["created"]).is_empty() || !array(&step["files"]["removed"]).is_empty()
    {
        return Err("the recording holds file changes, which no op here makes".to_string());
    }
    expect_eq("atMs", &json!(world.ports.clock.now_ms()), &step["atMs"])
}

fn replay(case: &Case) -> BTreeSet<&'static str> {
    replay_value(case, true).unwrap_or_else(|problem| panic!("{}: {problem}", case.id))
}

// ---------------------------------------------------------------------------------------------
// The deltas
// ---------------------------------------------------------------------------------------------

/// Holds the cases found to differ against the documented ones: each must name exactly the other.
fn check_deltas(found: &[&str], documented: &[&str]) -> Result<(), String> {
    let mut found = found.to_vec();
    let mut documented = documented.to_vec();
    found.sort_unstable();
    documented.sort_unstable();
    for case in &documented {
        if !found.contains(case) {
            return Err(format!(
                "{case} is documented as a delta but does not differ"
            ));
        }
    }
    for case in &found {
        if !documented.contains(case) {
            return Err(format!(
                "{case} differs from the recording but is not documented"
            ));
        }
    }
    Ok(())
}

fn documented_deltas() -> serde_json::Map<String, Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join("helper_ready")
        .join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("helper_ready/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    deltas
        .as_object()
        .expect("deltas.json is an object")
        .clone()
}

/// The tags a documented reason names: each `[tag]` of [`ALL_TAGS`] it carries.
fn named_tags(reason: &str) -> BTreeSet<&'static str> {
    ALL_TAGS
        .into_iter()
        .filter(|tag| reason.contains(&format!("[{tag}]")))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------

fn case_named(id: &str) -> Case {
    let (cases, _) = load_family("helper_ready").expect("the helper_ready family loads");
    cases
        .into_iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("no recorded case {id}"))
}

/// Replays every case of `cases` and holds the count to the floor. An empty family, or a manifest that lowered
/// its floor, is an `Err` rather than a vacuous pass. The cases that needed a delta are exactly the documented
/// ones, each documented with a reason that carries the tag of every difference it needed.
fn replay_all(
    cases: &[Case],
    manifest: Manifest,
    documented: &serde_json::Map<String, Value>,
) -> Result<usize, String> {
    if manifest.count < HELPER_READY_FLOOR || manifest.floor < HELPER_READY_FLOOR {
        return Err(format!(
            "the manifest ({} cases, floor {}) is below the test's floor {HELPER_READY_FLOOR}",
            manifest.count, manifest.floor
        ));
    }
    if cases.len() != manifest.count {
        return Err(format!(
            "{} cases loaded, the manifest says {}",
            cases.len(),
            manifest.count
        ));
    }
    let mut replayed = 0usize;
    let mut found: Vec<&str> = Vec::new();
    for case in cases {
        let tags = replay_value(case, true).map_err(|problem| format!("{}: {problem}", case.id))?;
        replayed += 1;
        if tags.is_empty() {
            continue;
        }
        found.push(case.id.as_str());
        let reason = documented
            .get(&case.id)
            .and_then(Value::as_str)
            .unwrap_or_default();
        if named_tags(reason) != tags {
            return Err(format!(
                "{}: the reason names {:?}, the replay needed {tags:?}",
                case.id,
                named_tags(reason)
            ));
        }
    }
    if replayed != manifest.count || replayed < HELPER_READY_FLOOR {
        return Err(format!("{replayed} replayed, none may be deferred"));
    }
    let named: Vec<&str> = documented.keys().map(String::as_str).collect();
    check_deltas(&found, &named).map_err(|problem| {
        format!("the cases that differ are not the documented ones: {problem}")
    })?;
    Ok(replayed)
}

/// The tracer: the ready-on-first-probe case replays through the Rust machine with the real guard, needing only
/// the pin-port and spawn-line transforms.
#[test]
fn the_ready_on_first_probe_case_replays_through_ensure_for_launch() {
    let case = case_named("helper_ready--ready-on-first-probe");
    let tags = replay(&case);
    assert_eq!(tags, BTreeSet::from([TAG_PIN_PORT, TAG_SPAWN_LINE]));
}

/// Every case replays and equals its recording, none deferred.
#[test]
fn every_case_is_replayed_and_matches_the_recording() {
    let (cases, manifest) = load_family("helper_ready").expect("the helper_ready family loads");
    let replayed = replay_all(&cases, manifest, &documented_deltas())
        .unwrap_or_else(|problem| panic!("{problem}"));
    report("helper_ready", replayed, HELPER_READY_FLOOR);
}

/// An empty family fails the replay, whatever its manifest says, and a missing family or a manifest below its
/// own floor does not load.
#[test]
fn an_empty_family_or_a_lowered_floor_fails() {
    let empty = tempfile::tempdir().unwrap();
    let family = empty.path().join("helper_ready");
    std::fs::create_dir_all(&family).unwrap();
    std::fs::write(
        family.join("MANIFEST.json"),
        r#"{ "count": 0, "floor": 0 }"#,
    )
    .unwrap();
    let (cases, manifest) = load_family_in(empty.path(), "helper_ready").expect("loads empty");
    assert!(cases.is_empty());
    let outcome = replay_all(&cases, manifest, &documented_deltas());
    assert!(outcome.is_err(), "an empty family must not pass");
    let nowhere = tempfile::tempdir().unwrap();
    assert!(load_family_in(nowhere.path(), "helper_ready").is_err());
    std::fs::write(
        family.join("MANIFEST.json"),
        r#"{ "count": 0, "floor": 7 }"#,
    )
    .unwrap();
    assert!(load_family_in(empty.path(), "helper_ready").is_err());
}

/// `deltas.json`: every entry is a recorded case, carries a written reason and names at least one known tag.
#[test]
fn every_documented_delta_is_a_recorded_case_with_a_reason() {
    let (cases, _) = load_family("helper_ready").expect("the helper_ready family loads");
    let ids: BTreeSet<&str> = cases.iter().map(|c| c.id.as_str()).collect();
    for (case, reason) in &documented_deltas() {
        assert!(ids.contains(case.as_str()), "{case} is not a recorded case");
        let reason = reason.as_str().unwrap_or_default();
        assert!(reason.len() > 80, "{case}: a delta carries its reason");
        assert!(
            !named_tags(reason).is_empty(),
            "{case}: the reason names no known tag"
        );
    }
}

/// A deltas entry naming a case that does not differ fails the check, and so does a difference nobody listed.
#[test]
fn a_planted_delta_that_does_not_differ_or_a_difference_not_listed_fails_the_check() {
    let found = ["a", "b"];
    assert_eq!(check_deltas(&found, &["b", "a"]), Ok(()));
    let problem = check_deltas(&found, &["a", "b", "c"]).expect_err("a non-difference fails");
    assert!(problem.contains("c is documented") && problem.contains("does not differ"));
    let problem = check_deltas(&found, &["a"]).expect_err("an unlisted difference fails");
    assert!(problem.contains("b differs") && problem.contains("not documented"));
}

/// With the deltas off the cases that carry one fail: the Rust really does log and answer differently there.
#[test]
fn without_the_deltas_the_differing_cases_fail() {
    for (id, names) in [
        ("helper_ready--ready-on-first-probe", "logs"),
        ("helper_ready--non-numeric-appid", "answer"),
        ("helper_ready--pin-outlives-its-wait-is-unpinned", "logs"),
    ] {
        let case = case_named(id);
        let problem = replay_value(&case, false).expect_err("the recording holds the TS lines");
        assert!(problem.contains(names), "{id}: {problem}");
    }
}

fn mutated(case: &Case, change: impl FnOnce(&mut Value)) -> Case {
    let mut value = case.value.clone();
    change(&mut value);
    Case {
        value,
        ..case.clone()
    }
}

/// A planted mutation of a recorded case fails the replay, and each failure names what differs: a changed
/// answer status, a dropped log line, a dropped probe connection, a changed spawn argument, a changed frame, an
/// added open, a changed end time and a recorded call the Rust never made.
#[test]
fn a_mutated_case_fails_the_replay() {
    let case = case_named("helper_ready--steam-not-running-hold-then-ready");
    assert!(
        replay_value(&case, true).is_ok(),
        "the unmutated case replays"
    );

    let status = mutated(&case, |v| {
        v["steps"][0]["result"]["answer"]["status"] = json!("fallback-identity");
    });
    let problem = replay_value(&status, true).expect_err("another status");
    assert!(problem.contains("answer"), "{problem}");

    let logs = mutated(&case, |v| {
        v["steps"][0]["result"]["logs"]
            .as_array_mut()
            .unwrap()
            .pop();
    });
    let problem = replay_value(&logs, true).expect_err("a missing log line");
    assert!(problem.contains("logs"), "{problem}");

    let connection = mutated(&case, |v| {
        v["steps"][0]["result"]["frames"] = json!([]);
    });
    let problem = replay_value(&connection, true).expect_err("a missing probe connection");
    assert!(problem.contains("no further connection"), "{problem}");

    let argv = mutated(&case, |v| {
        v["steps"][0]["spawns"][1]["argv"][1] = json!("--steam-kick-other-session");
    });
    let problem = replay_value(&argv, true).expect_err("another argument");
    assert!(problem.contains("helper spawns"), "{problem}");

    let frame = mutated(&case, |v| {
        v["steps"][0]["emits"][0]["args"][0]["seq"] = json!(9);
    });
    let problem = replay_value(&frame, true).expect_err("another seq");
    assert!(problem.contains("frontend frames"), "{problem}");

    let opens = mutated(&case, |v| {
        v["steps"][0]["opens"] = json!([]);
    });
    let problem = replay_value(&opens, true).expect_err("a missing open");
    assert!(problem.contains("opens"), "{problem}");

    let end = mutated(&case, |v| {
        v["steps"][0]["atMs"] = json!(1);
    });
    let problem = replay_value(&end, true).expect_err("another end time");
    assert!(problem.contains("atMs"), "{problem}");

    let spare = mutated(&case, |v| {
        let spawn = v["steps"][0]["spawns"][1].clone();
        v["steps"][0]["spawns"].as_array_mut().unwrap().push(spawn);
    });
    let problem = replay_value(&spare, true).expect_err("a call the Rust never made");
    assert!(problem.contains("never made"), "{problem}");
}

/// An op nobody replays fails rather than passing silently.
#[test]
fn an_unknown_op_fails_the_replay() {
    let case = case_named("helper_ready--ready-on-first-probe");
    let teleport = mutated(&case, |v| v["steps"][0]["op"] = json!("teleport"));
    let problem = replay_value(&teleport, true).expect_err("an unknown op");
    assert!(problem.contains("unknown op"), "{problem}");
}
