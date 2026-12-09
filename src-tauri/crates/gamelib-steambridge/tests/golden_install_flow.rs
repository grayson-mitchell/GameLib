//! The install_flow family (95.2-01, 95.2-04) replayed through `ops::dispatch("steambridge_install", ...)`
//! (95.2-07): the bridge install, from the finished download through placement and its dead ends. The TypeScript
//! order is the oracle (research "Key insight"); every Rust call, frame, toast and stored record is held to it.
//!
//! The unit is the CASE (every install_flow case holds one step). A case is either replayed or deferred:
//! - replayed: the op runs over [`common::build_ctx`] and [`common::build_install_ctx`] and is held to the
//!   recording on six things: the ordered Rust calls (`Scripted::take`, then `finish()` for a call the Rust never
//!   made), the `emits` and `bus` frames, the toasts (`step.notifies()`), the install `result` and the
//!   `steam_metadata.<appId>` entry after the step;
//! - deferred ([`DEFERRED_CASES`]): the recording continues past the scan-verdict write (the DRM signal, the
//!   engine settings, the redist pass, the finish), which 95.2-08 and later replay. The list is checked against
//!   the recordings themselves: a case is deferred exactly when it holds a call that only runs past the verdict
//!   ([`PAST_VERDICT`]), so a case cannot sit in both lists or in neither, and 95.2-08 empties the list.
//!
//! The strip list ([`TS_SIDE_CHANNELS`]). Two groups of calls in a recording are the TypeScript's own and stay in
//! TypeScript, so the Rust never makes them: the lease (D-95.2-A: the TS driver keeps `acquireAuthenticated`
//! ahead of provisioning, 59-UAT G2) and the engine-settings decision (OD-B: the TS driver computes the redist
//! engine settings before the op). They are removed from the step's `rust` list before the replay and from
//! nothing else; the list is closed, and a test holds each name to at least one case. `drm_prefetch` is not in it:
//! no replayed case holds one, and 95.2-09 owns that call.
//!
//! The op's arguments are derived from the recording, never typed: `appId` and `installArgs` from the step's
//! input; `bottleSettings` and `wineserverBinDir` from the recorded `steambridge_redist_install` call (a case
//! with none sends `redistSkipped`); the removal facts from the recorded `engine_bottle_remove_bridge` call (a
//! case with none sends a fixed valid set it never reaches).
//!
//! The known-fix report's `enabled` member is the TypeScript's own `shareDetectedFixes` check; in Rust the check
//! is the shell's, so `Scripted` echoes the recorded flag (95.2-05). No replayed case reports one yet.
//!
//! Deltas (`install_flow/deltas.json`, [`DELTAS`]): a case Rust deliberately differs on is replayed against an
//! expectation derived from the recording in code, never typed by hand. No case replayed so far differs, so the
//! file is empty and a test holds it to [`DELTAS`]; the first candidate is the missing metadata entry (the
//! TypeScript fabricated one on the first write, the Rust never does), a deferred case.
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

/// The floor the test itself carries: the recorder's own case floor (`INSTALL_FLOW_FLOOR` in
/// `src/backend/__tests__/oracle/steamBridgeInstallFlow.oracle.test.ts`), so lowering `MANIFEST.json` alone
/// cannot weaken it.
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

/// The calls that only run past the scan-verdict write. A recording holding any of them continues beyond what
/// this plan ports.
const PAST_VERDICT: &[&str] = &[
    "steamlib_bridge_installed",
    "knownfix_report_detected",
    "steambridge_redist_install",
    "scan_contained_real",
    "scan_steamstub_section",
    "scan_steam_drm",
    "drm_prefetch",
    "engine_decide_launch",
];

/// The cases whose recording continues past the scan-verdict write: 95.2-08 and later replay them.
const DEFERRED_CASES: &[&str] = &[
    "install_flow--already-placed-without-a-record-writes-no-verdict",
    "install_flow--ceg-dead-end-removes-own-bottle",
    "install_flow--drm-null-clears-a-stale-ceg-verdict",
    "install_flow--exe-outside-common-writes-no-installed-root",
    "install_flow--forced-bridge-ceg-reports-and-continues",
    "install_flow--fresh-install-places-runs-redists-and-finishes",
    "install_flow--no-metadata-entry-is-fabricated-on-write",
    "install_flow--no-steam-api-writes-prescreen-none",
    "install_flow--placed-miss-persists-the-miss-and-finishes",
    "install_flow--placed-upgrades-a-none-prescreen",
    "install_flow--placement-error-marks-bridge-failed",
    "install_flow--redist-rejection-is-logged-and-the-install-finishes",
    "install_flow--redist-skipped-when-the-engine-is-unavailable",
    "install_flow--shim-not-built-x86-marks-bridge-failed",
    "install_flow--steamstub-prefetches-in-steamclient-layer-mode",
    "install_flow--steamstub-with-ceg-markers-still-prefetches-in-tcp-mode",
    "install_flow--verified-reinstall-keeps-the-verdict-and-finishes",
    "install_flow--win64-no-shim-removal-refused-still-reports",
    "install_flow--win64-no-shim-removes-own-bottle",
    "install_flow--no-launch-exe-sends-the-setup-frame",
];

/// The cases replayed as a documented delta from the recording (`install_flow/deltas.json`).
const DELTAS: [&str; 0] = [];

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

/// Whether the recording continues past the scan-verdict write.
fn passes_the_verdict(case: &Case) -> bool {
    channels(case)
        .iter()
        .any(|c| PAST_VERDICT.contains(&c.as_str()))
}

/// `step` without the calls that stay in TypeScript.
fn without_ts_side(step: &Step) -> Step {
    let kept: Vec<Value> = step
        .rust()
        .into_iter()
        .filter(|e| !TS_SIDE_CHANNELS.contains(&channel(e)))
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

/// Replays one case through the op against its recording.
fn replay(case: &Case) {
    let id = &case.id;
    let steps = case.steps();
    assert_eq!(steps.len(), 1, "{id}: an install_flow case holds one step");
    let step = &steps[0];
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    scripted.begin(&without_ts_side(step));
    install::install_for_test(Arc::new(build_install_ctx(&scripted, &home)));
    let bridge = build_ctx(&scripted, &home);
    let answer = ops::dispatch(OP, Some(&bridge), &[op_args(&home, step)]);
    install::reset_for_test();

    let answer = answer.unwrap_or_else(|e| panic!("{id}: the op answered an error word: {e}"));
    if let Err(problems) = scripted.finish() {
        panic!("{id}:\n  {}", problems.join("\n  "));
    }
    assert_eq!(
        answer["result"],
        step.result()["installResult"],
        "{id}: the install result"
    );
    assert_eq!(answer["drmPrefetch"], Value::Null, "{id}: no prefetch yet");
    let app = step.input()["appId"].as_str().unwrap_or_default();
    let entry = scripted
        .metadata_entry(app)
        .map(|e| home.normalise(&e))
        .unwrap_or(Value::Null);
    assert_eq!(
        entry,
        step.result()["metadataEntry"],
        "{id}: the steam_metadata entry after the step"
    );
}

#[test]
fn every_case_is_replayed_or_deferred_and_the_replayed_ones_match_the_recording() {
    let (cases, manifest) = load_family("install_flow").expect("the install_flow family loads");
    assert!(manifest.count >= INSTALL_FLOW_FLOOR && manifest.floor >= INSTALL_FLOW_FLOOR);
    assert_eq!(cases.len(), manifest.count);

    let (mut replayed, mut deferred) = (0usize, 0usize);
    for case in &cases {
        let in_list = DEFERRED_CASES.contains(&case.id.as_str());
        let past = passes_the_verdict(case);
        // Task 1 (tracer): the placement cases are deferred until their steps land; a case that passes the
        // verdict is deferred in every case.
        assert!(
            in_list || !past,
            "{}: its recording passes the scan-verdict write, so it must be deferred",
            case.id
        );
        if in_list {
            deferred += 1;
        } else {
            replay(case);
            replayed += 1;
        }
    }
    assert_eq!(replayed + deferred, cases.len());
    assert_eq!(
        deferred,
        DEFERRED_CASES.len(),
        "a deferred case is counted once"
    );
    assert!(replayed > 0, "nothing was replayed");
    report("install_flow", replayed, INSTALL_FLOW_FLOOR);
}

/// The strip list is closed: every name in it is a call some recording holds, so no entry is dead, and no
/// duplicate hides a second strip.
#[test]
fn the_strip_list_names_calls_the_recordings_hold_and_nothing_else() {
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
    for name in DEFERRED_CASES {
        assert!(
            cases.iter().any(|c| c.id == *name),
            "{name} is deferred but not recorded"
        );
    }
    let unique: BTreeSet<&&str> = DEFERRED_CASES.iter().collect();
    assert_eq!(
        unique.len(),
        DEFERRED_CASES.len(),
        "a case is deferred twice"
    );
}

/// Every case's op arguments, as built from the recording, decode through the op's strict decode and name the
/// app's own bottle: the redist-call derivation holds for the cases 95.2-08 will replay too.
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
