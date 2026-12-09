//! The install_flow family (95.2-01, 95.2-04) replayed through `ops::dispatch("steambridge_install", ...)` and,
//! after an answer that owes the finish, `ops::dispatch("steambridge_install_finish", ...)` (95.2-07, 95.2-08):
//! the whole bridge install, from the finished download to the owed finish. The TypeScript order is the oracle
//! (research "Key insight"); every Rust call, frame, toast and stored record is held to it.
//!
//! The unit is the CASE (every install_flow case holds one step). Every case is replayed; none is deferred. A
//! case is held to the recording on six things: the ordered Rust calls (`Scripted::take`, then `finish()` for a
//! call the Rust never made), the `emits` and `bus` frames, the toasts (`step.notifies()`), the install `result`,
//! the `drmPrefetch` of the answer and the `steam_metadata.<appId>` entry after the step. The op's own frames and
//! calls come first; the finish call then sends the marker, the one `done` and the one toast, so the combined
//! frames, calls and toast equal the recording (SC1/SC2).
//!
//! The strip lists. Three kinds of call in a recording are the TypeScript's own and stay in TypeScript, so the
//! Rust never makes them. They are removed from the step's `rust` list before the replay and from nothing else;
//! each list is closed, and a test holds each name to at least one case.
//! - [`TS_SIDE_CHANNELS`]: the lease (D-95.2-A: the TS driver keeps `acquireAuthenticated` ahead of provisioning,
//!   59-UAT G2) and the engine-settings decision (OD-B: the TS driver computes the redist engine settings before
//!   the op).
//! - [`TS_TAIL_CHANNELS`]: `drm_prefetch`. The op answers `drmPrefetch` and the TS driver's tail makes the call
//!   (95.2-09 owns it), so the replay holds the answer's `drmPrefetch` to the recorded call's arguments instead
//!   of expecting the Rust to make it.
//!
//! The op's arguments are derived from the recording, never typed: `appId` and `installArgs` from the step's
//! input; `bottleSettings` and `wineserverBinDir` from the recorded `steambridge_redist_install` call (a case
//! with none sends `redistSkipped`); the removal facts from the recorded `engine_bottle_remove_bridge` call (a
//! case with none sends a fixed valid set it never reaches).
//!
//! The known-fix report's `enabled` member is the TypeScript's own `shareDetectedFixes` check; in Rust the check
//! is the shell's, so `Scripted` echoes the recorded flag (95.2-05).
//!
//! Deltas (`install_flow/deltas.json`, [`DELTAS`]): a case Rust deliberately differs on is replayed against an
//! expectation derived from the recording in code, never typed by hand. Two cases differ, and each is found from
//! its recording, so a case cannot be listed without differing nor differ without being listed:
//! - Pitfall 5: the TypeScript fabricated a `steam_metadata` entry on the first write for an app that had none;
//!   the Rust never does, so the expected entry is none where the recording holds one the seed did not.
//! - Pitfall 10: the TypeScript prefetched the DRM downloads for any SteamStub exe, a CEG-marked one included
//!   (which then ran in `tcp` mode); the Rust answers a prefetch only for a `steamclient-layer` title, so the
//!   expected `drmPrefetch` is null where the recorded call carries CEG markers.
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod common;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use common::{build_ctx, build_install_ctx, load_family, report, Case, FakeHome, Scripted, Step};
use gamelib_steambridge::install;
use gamelib_steambridge::install::InstallArgs;
use gamelib_steambridge::ops;
use serde_json::{json, Value};

const OP: &str = "steambridge_install";

/// The floor the test itself carries: the case floor the recorder held when the goldens were frozen (the recorder,
/// `steamBridgeInstallFlow.oracle.test.ts`, was deleted in 95.2-15, so the goldens are frozen), so lowering
/// `MANIFEST.json` alone cannot weaken it.
const INSTALL_FLOW_FLOOR: usize = 23;

/// The calls a recording holds that stay in TypeScript. Closed: nothing else is stripped.
const TS_SIDE_CHANNELS: &[&str] = &[
    // D-95.2-A: the TS driver keeps `acquireAuthenticated` ahead of provisioning (59-UAT G2), so the lease is
    // acquired and released outside the op.
    "steamsvc_session_acquire",
    "steamcm_session_release",
    // OD-B: the TS driver computes the redist engine settings before the op and hands them over as
    // `bottleSettings` (or the reason the pass is skipped).
    "engine_decide_launch",
    "engine_bottle_prepare",
];

/// The calls the TS driver's tail makes from the op's answer. Closed, and checked against the answer.
const TS_TAIL_CHANNELS: &[&str] = &["drm_prefetch"];

/// The cases replayed as a documented delta from the recording (`install_flow/deltas.json`).
const DELTAS: [&str; 2] = [
    "install_flow--no-metadata-entry-is-fabricated-on-write",
    "install_flow--steamstub-with-ceg-markers-still-prefetches-in-tcp-mode",
];

/// The reason a replayed case without a redist call sends in place of bottle settings.
const REDIST_SKIPPED: &str = "the replay case never reaches the redist pass";

fn channel(entry: &Value) -> &str {
    entry["channel"].as_str().unwrap_or_default()
}

fn channels(case: &Case) -> Vec<String> {
    case.steps()
        .iter()
        .flat_map(Step::rust)
        .map(|e| channel(&e).to_string())
        .collect()
}

/// `step` without the calls that stay in TypeScript.
fn without_ts_side(step: &Step) -> Step {
    let kept: Vec<Value> = step
        .rust()
        .into_iter()
        .filter(|e| {
            !TS_SIDE_CHANNELS.contains(&channel(e)) && !TS_TAIL_CHANNELS.contains(&channel(e))
        })
        .collect();
    let mut value = step.value.clone();
    value["rust"] = Value::Array(kept);
    Step { value }
}

fn first_call(step: &Step, name: &str) -> Option<Value> {
    step.rust().into_iter().find(|e| channel(e) == name)
}

/// The op's argument object, built from the recording.
fn op_args(home: &FakeHome, step: &Step) -> Value {
    let app = step.input()["appId"].clone();
    let mut args = json!({
        "appId": app,
        "installArgs": home.expand(&step.input()["installArgs"]),
    });
    match first_call(step, "steambridge_redist_install") {
        Some(call) => {
            let recorded = home.expand(&call["args"][0]);
            args["bottleSettings"] = recorded["bottleSettings"].clone();
            if let Some(dir) = recorded.get("wineserverBinDir") {
                args["wineserverBinDir"] = dir.clone();
            }
        }
        None => args["redistSkipped"] = json!(REDIST_SKIPPED),
    }
    args["removal"] = match first_call(step, "engine_bottle_remove_bridge") {
        Some(call) => {
            let recorded = home.expand(&call["args"][0]);
            json!({
                "knownInstalls": recorded["knownInstalls"],
                "selfKey": recorded["selfKey"],
                "protectedRoots": recorded["protectedRoots"],
                "protectedNames": recorded["protectedNames"],
            })
        }
        None => json!({
            "selfKey": format!("steam:{}", app.as_str().unwrap_or_default()),
            "protectedRoots": [home.text()],
            "protectedNames": [],
        }),
    };
    args
}

/// The seed's `steam_metadata` entry for the step's app, if it holds one.
fn seeded_entry(case: &Case, app: &str) -> Option<Value> {
    case.seed_stores()
        .get("steam_metadata")
        .and_then(|m| m.get(app))
        .cloned()
}

/// Pitfall 5: the recording holds a metadata entry the seed did not (the TypeScript fabricated it).
fn fabricated_entry(case: &Case, step: &Step) -> bool {
    let app = step.input()["appId"].as_str().unwrap_or_default();
    seeded_entry(case, app).is_none() && !step.result()["metadataEntry"].is_null()
}

/// The `drmPrefetch` the recorded `drm_prefetch` call implies, and whether the Rust differs from the recording
/// there. The TypeScript prefetched for any SteamStub exe; the Rust answers a prefetch only for a title with no
/// CEG markers (a `steamclient-layer` one), so a recorded call that carries markers is the delta (Pitfall 10).
fn expected_prefetch(step: &Step) -> (Value, bool) {
    let Some(call) = first_call(step, "drm_prefetch") else {
        return (Value::Null, false);
    };
    let args = &call["args"][0];
    let markers = args["cegMarkers"].as_array().cloned().unwrap_or_default();
    if markers.is_empty() {
        (
            json!({ "drmWrapper": args["drmWrapper"], "cegMarkers": [] }),
            false,
        )
    } else {
        (Value::Null, true)
    }
}

/// The cases this replay treats as a documented delta, found from the recordings.
fn is_delta(case: &Case) -> bool {
    let step = &case.steps()[0];
    fabricated_entry(case, step) || expected_prefetch(step).1
}

/// Replays one case through the op against its recording.
fn replay(case: &Case) {
    let id = &case.id;
    let steps = case.steps();
    assert_eq!(steps.len(), 1, "{id}: an install_flow case holds one step");
    let step = &steps[0];
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    scripted.begin(&without_ts_side(step));
    let app = step.input()["appId"].as_str().unwrap_or_default();
    install::install_for_test(Arc::new(build_install_ctx(&scripted, &home)));
    let bridge = build_ctx(&scripted, &home);
    let owed_before = install::finish::owed_count_for(app);
    let answer = ops::dispatch(OP, Some(&bridge), &[op_args(&home, step)]);
    // The shell's TS driver calls the finish channel once the op answers and the install owes it (SC2).
    let owed = install::finish::owed_count_for(app) > owed_before;
    let finished = owed.then(|| {
        ops::dispatch(
            "steambridge_install_finish",
            Some(&bridge),
            &[json!({ "appId": app })],
        )
    });
    install::reset_for_test();

    let answer = answer.unwrap_or_else(|e| panic!("{id}: the op answered an error word: {e}"));
    if owed {
        assert_eq!(
            answer["result"]["status"], "done",
            "{id}: only a finished install owes the finish"
        );
        assert_eq!(
            finished,
            Some(Ok(json!({ "sent": true }))),
            "{id}: the finish settles what was owed"
        );
        assert_eq!(
            install::finish::owed_count_for(app),
            owed_before,
            "{id}: nothing is left owed"
        );
    }
    if let Err(problems) = scripted.finish() {
        panic!("{id}:\n  {}", problems.join("\n  "));
    }
    assert_eq!(
        answer["result"],
        step.result()["installResult"],
        "{id}: the install result"
    );
    assert_eq!(
        answer["drmPrefetch"],
        expected_prefetch(step).0,
        "{id}: the DRM prefetch the answer hands the TS tail"
    );
    let entry = scripted
        .metadata_entry(app)
        .map(|e| home.normalise(&e))
        .unwrap_or(Value::Null);
    let expected_entry = if fabricated_entry(case, step) {
        Value::Null
    } else {
        step.result()["metadataEntry"].clone()
    };
    assert_eq!(
        entry, expected_entry,
        "{id}: the steam_metadata entry after the step"
    );
}

#[test]
fn every_case_is_replayed_and_matches_the_recording() {
    let (cases, manifest) = load_family("install_flow").expect("the install_flow family loads");
    assert!(manifest.count >= INSTALL_FLOW_FLOOR && manifest.floor >= INSTALL_FLOW_FLOOR);
    assert_eq!(cases.len(), manifest.count);

    let mut replayed = 0usize;
    let mut deltas: Vec<&str> = Vec::new();
    for case in &cases {
        if is_delta(case) {
            deltas.push(case.id.as_str());
        }
        replay(case);
        replayed += 1;
    }
    assert_eq!(
        replayed, manifest.count,
        "every case is replayed, none deferred"
    );
    assert!(
        replayed >= INSTALL_FLOW_FLOOR,
        "{replayed} replayed, below the floor"
    );
    deltas.sort_unstable();
    let mut table = DELTAS.to_vec();
    table.sort_unstable();
    assert_eq!(
        deltas, table,
        "the cases that differ are the documented ones"
    );
    report("install_flow", replayed, INSTALL_FLOW_FLOOR);
}

/// The strip lists are closed: every name in them is a call some recording holds, so no entry is dead, and no
/// duplicate hides a second strip.
#[test]
fn the_strip_lists_name_calls_the_recordings_hold_and_nothing_else() {
    let (cases, _) = load_family("install_flow").expect("the install_flow family loads");
    let held: BTreeSet<String> = cases.iter().flat_map(channels).collect();
    for name in TS_SIDE_CHANNELS {
        assert!(held.contains(*name), "no case holds {name}");
    }
    let unique: BTreeSet<&&str> = TS_SIDE_CHANNELS.iter().collect();
    assert_eq!(
        unique.len(),
        TS_SIDE_CHANNELS.len(),
        "a name is listed twice"
    );
    for name in TS_TAIL_CHANNELS {
        assert!(held.contains(*name), "no case holds {name}");
        assert!(
            !TS_SIDE_CHANNELS.contains(name),
            "{name} is in both strip lists"
        );
    }
}

/// Every case's op arguments, as built from the recording, decode through the op's strict decode and name the
/// app's own bottle: the redist-call derivation holds for every replayed case.
#[test]
fn the_op_arguments_built_from_every_recording_decode_and_name_the_apps_own_bottle() {
    let (cases, _) = load_family("install_flow").expect("the install_flow family loads");
    for case in &cases {
        let home = FakeHome::for_case(case);
        let step = &case.steps()[0];
        let args: InstallArgs = serde_json::from_value(op_args(&home, step))
            .unwrap_or_else(|e| panic!("{}: the built arguments do not decode: {e}", case.id));
        assert!(args.within_bounds(), "{}: within the bounds", case.id);
        assert_eq!(
            args.per_game_bottle(),
            Some(format!(
                "GameLibSteamBridge-{}",
                step.input()["appId"].as_str().unwrap_or_default()
            )),
            "{}: the per-game bottle",
            case.id
        );
        let has_redist = first_call(step, "steambridge_redist_install").is_some();
        assert_eq!(args.bottle_settings.is_some(), has_redist, "{}", case.id);
        assert_eq!(args.redist_skipped.is_some(), !has_redist, "{}", case.id);
    }
}

/// `install_flow/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with a reason.
#[test]
fn the_documented_install_flow_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join("install_flow")
        .join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("install_flow/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut named: Vec<&str> = deltas.keys().map(String::as_str).collect();
    named.sort_unstable();
    let mut table = DELTAS.to_vec();
    table.sort_unstable();
    assert_eq!(named, table);
    for (case, reason) in deltas {
        assert!(
            reason.as_str().unwrap_or_default().len() > 80,
            "{case}: a delta carries its reason"
        );
    }
}
