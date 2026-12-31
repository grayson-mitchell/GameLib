//! The launch_exe family (95-06) replayed through `gamelib_steambridge::launch_exe` (95-09): the Windows
//! launch executable of a bridge title (`resolveBridgeLaunchExe`), the working directory of its process
//! (`containWorkingDir`, `resolveBridgeLaunchWorkingDir`) and the Refresh backfill
//! (`backfillBridgeLaunchTargets`), over the scripted CM channel and an in-memory `steam_metadata` store.
//!
//! Each step holds three things to the recording: the answer, the channel calls in order (the scripted CM
//! asserts every call against the next recorded entry, so a call the TypeScript did not make, a different
//! one and a recorded one never made each fail), and the store (the `steam_metadata` entry after the step,
//! and how many `.bridge` writes the Rust made against the recorded count). The recording's `fileText` is
//! the whole store document: every entry in it is compared, not only the title's own.
//!
//! Three differences from the recording, each a documented delta (`launch_exe/deltas.json`, the table
//! [`DELTAS`]); the replay derives each expected value from the recording and never by hand:
//!
//! - an answer that fails the refusals (a `..` executable segment, a denylisted installdir) is not recorded
//!   in `.bridge.launchTarget` (the TypeScript wrote the raw PICS values first and refused them on the next
//!   read), and the `..` executable answers `None` (the recording answered a path outside the install
//!   folder, the 95-06 finding);
//! - the Rust never fabricates a `steam_metadata` entry for an app that has none (Pitfall 5: the library
//!   owner creates entries, a bridge write replaces the `.bridge` sub-record only), so a write the
//!   recording made for such an app is not made, and a backfill does not count it.
//!
//! `.bridge.autoCloud` (261231-f3g) and `.bridge.saveFolders` (261231-ia7) are newer than the recording. [`CountingStore`] keeps it out of the comparison: a
//! record with a launch target reads as one whose flag is already known, and a write of the flag alone is not
//! counted or kept. The flag has its own tests in `launch_exe.rs`.
//!
//! Every step of every case must be an op this file knows: an unknown op fails the replay, so a recorded
//! step can never be skipped. Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use common::{build_ctx, load_family, report, Case, FakeHome, Scripted, Step};
use gamelib_steambridge::launch_exe::{
    backfill_launch_targets, contain_working_dir, resolve_launch_exe, resolve_launch_working_dir,
};
use gamelib_steambridge::ports::BridgeStore;
use serde_json::{json, Value};

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it.
const LAUNCH_EXE_FLOOR: usize = 59;

/// The cases replayed as a documented delta from the recording (`launch_exe/deltas.json`): the answer is
/// `None`, nothing is recorded, and the entry stays as the step found it.
const DELTAS: [&str; 2] = [
    "launch_exe--executable-with-dot-dot-segments-is-not-contained-today",
    "launch_exe--installdir-denylist-never-yields-a-path",
];

/// The cases whose recording fabricated a `steam_metadata` entry the Rust does not (the second delta in the
/// module doc): a backfilled app id the seed holds no entry for.
const FABRICATING: [&str; 3] = [
    "launch_exe--backfill-an-answer-without-an-installdir-is-not-recorded",
    "launch_exe--backfill-entry-choice-matches-the-resolver",
    "launch_exe--backfill-only-ids-missing-a-target-one-bulk-read",
];

/// The `steam_metadata` keys that are not an app's entry.
fn is_app_key(key: &str) -> bool {
    key != "__internal__" && key != "__timestamp"
}

/// A [`BridgeStore`] over the scripted one that counts the writes that took.
struct CountingStore {
    inner: Arc<Scripted>,
    writes: AtomicUsize,
}

impl BridgeStore for CountingStore {
    fn bridge_record(&self, app_id: &str) -> Option<Value> {
        let mut record = self.inner.bridge_record(app_id)?;
        if record.get("launchTarget").is_some() {
            record["autoCloud"] = json!(false);
            record["saveFolders"] = json!([]);
        }
        Some(record)
    }

    fn replace_bridge_record(&self, app_id: &str, record: Option<Value>) -> Result<bool, String> {
        let mut record = record;
        let flagged = record
            .as_mut()
            .and_then(Value::as_object_mut)
            .is_some_and(|r| r.remove("autoCloud").is_some() | r.remove("saveFolders").is_some());
        let held = self.inner.bridge_record(app_id).unwrap_or(json!({}));
        if flagged && record.as_ref() == Some(&held) {
            return Ok(true);
        }
        let wrote = self.inner.replace_bridge_record(app_id, record)?;
        if wrote {
            self.writes.fetch_add(1, Ordering::SeqCst);
        }
        Ok(wrote)
    }
}

/// The recorded `storeWrites`' app keys: one `set` of the key (and one of its timestamp) per write.
fn recorded_written_keys(step: &Step) -> Vec<String> {
    step.result()["storeWrites"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|w| w["key"].as_str())
        .filter(|key| !key.starts_with("__timestamp."))
        .map(str::to_string)
        .collect()
}

fn path_answer(home: &FakeHome, path: Option<std::path::PathBuf>) -> Value {
    match path {
        Some(path) => home.normalise(&json!(path.to_string_lossy())),
        None => Value::Null,
    }
}

fn replay(case: &Case) -> Vec<String> {
    let mut problems = Vec::new();
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let counting = Arc::new(CountingStore {
        inner: scripted.clone(),
        writes: AtomicUsize::new(0),
    });
    let mut ctx = build_ctx(&scripted, &home);
    ctx.store = counting.clone();
    let delta = DELTAS.contains(&case.id.as_str());
    let entry_app = case
        .seed_config()
        .and_then(|c| c["appId"].as_str())
        .unwrap_or("1000000")
        .to_string();
    // The apps that have an entry at the start: the Rust writes nothing for any other.
    let seeded: Vec<String> = case
        .seed_stores()
        .get("steam_metadata")
        .and_then(Value::as_object)
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();

    for (i, step) in case.steps().iter().enumerate() {
        let at = format!("{} step {i} ({})", case.id, step.op());
        scripted.begin(step);
        counting.writes.store(0, Ordering::SeqCst);
        let before = scripted.metadata_entry(&entry_app);
        let input = step.input();
        let app_id = input["appId"].as_str().unwrap_or_default();

        let answer = match step.op() {
            "resolveBridgeLaunchExe" => {
                let offline = input["opts"]["offline"] == json!(true);
                path_answer(&home, resolve_launch_exe(&ctx, app_id, offline))
            }
            "resolveBridgeLaunchWorkingDir" => {
                path_answer(&home, resolve_launch_working_dir(&ctx, app_id))
            }
            "containWorkingDir" => {
                let root = home.path().join("install-root");
                path_answer(
                    &home,
                    contain_working_dir(&root, input["workingdir"].as_str()),
                )
            }
            "backfillBridgeLaunchTargets" => {
                let ids: Vec<String> = input["appIds"]
                    .as_array()
                    .map(|ids| {
                        ids.iter()
                            .filter_map(|id| id.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                let lease = input["lease"]["leaseId"].as_u64().unwrap_or(0) as u32;
                json!(backfill_launch_targets(&ctx, lease, &ids))
            }
            other => panic!("a launch_exe op this replay does not know: {other}"),
        };

        if let Err(calls) = scripted.finish() {
            problems.extend(calls.into_iter().map(|c| format!("{at}: {c}")));
        }

        // What the recording says, with the documented differences applied.
        let written = recorded_written_keys(step);
        let made: Vec<&String> = written.iter().filter(|k| seeded.contains(k)).collect();
        let (want_answer, want_writes, want_store) = if delta {
            (
                Value::Null,
                0,
                // The whole store as the step found it: nothing was written.
                before.clone().map(|e| json!({ entry_app.clone(): e })),
            )
        } else {
            let mut doc: Value = step.result()["fileText"]
                .as_str()
                .and_then(|text| serde_json::from_str(text).ok())
                .unwrap_or(Value::Null);
            if let Some(map) = doc.as_object_mut() {
                // An entry the recording fabricated for an app that had none is not made.
                map.retain(|k, _| !is_app_key(k) || seeded.contains(k));
            }
            let mut want = step.result()["returned"].clone();
            if step.op() == "backfillBridgeLaunchTargets" {
                let fabricated = written.len() - made.len();
                want = json!(want.as_u64().unwrap_or(0) as usize - fabricated);
            }
            (want, made.len(), Some(doc))
        };

        if answer != want_answer {
            problems.push(format!(
                "{at}: recorded {want_answer}, the Rust answered {answer}"
            ));
        }
        let wrote = counting.writes.load(Ordering::SeqCst);
        if wrote != want_writes {
            problems.push(format!(
                "{at}: recorded {want_writes} .bridge write(s), the Rust made {wrote}"
            ));
        }
        match want_store {
            Some(Value::Object(want)) => {
                for (key, entry) in want.iter().filter(|(k, _)| is_app_key(k)) {
                    let got = scripted.metadata_entry(key);
                    if got.as_ref() != Some(entry) {
                        problems.push(format!(
                            "{at}: the {key} entry is recorded as {entry}, the Rust left {}",
                            got.map_or("none".to_string(), |g| g.to_string())
                        ));
                    }
                }
            }
            _ => {
                // No store document (the delta had no entry to keep): the title's entry stays absent.
                if scripted.metadata_entry(&entry_app).is_some() {
                    problems.push(format!("{at}: an entry appeared that nothing seeded"));
                }
            }
        }
        // A write goes through the `.bridge` sub-record only: the keys of the entry other than `bridge` are
        // byte-equal to what the step started with.
        if let (Some(before), Some(after)) = (&before, scripted.metadata_entry(&entry_app)) {
            for (key, value) in before.as_object().into_iter().flatten() {
                if key != "bridge" && after.get(key) != Some(value) {
                    problems.push(format!("{at}: the Rust changed the entry's {key} member"));
                }
            }
        }
    }
    problems
}

#[test]
fn every_launch_exe_case_replays_through_the_rust_launch_exe() {
    let (cases, manifest) = load_family("launch_exe").expect("the launch_exe family loads");
    assert!(
        manifest.floor >= LAUNCH_EXE_FLOOR && cases.len() >= LAUNCH_EXE_FLOOR,
        "the launch_exe family is {} cases, floor {}; this test carries its own floor {LAUNCH_EXE_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let mut problems = Vec::new();
    for case in &cases {
        problems.extend(replay(case));
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    report("launch_exe", cases.len(), LAUNCH_EXE_FLOOR);
}

/// `launch_exe/deltas.json` names exactly the cases [`DELTAS`] and [`FABRICATING`] replay differently, each
/// with a reason.
#[test]
fn the_documented_launch_exe_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join("launch_exe")
        .join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("launch_exe/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut named: Vec<&str> = deltas.keys().map(String::as_str).collect();
    named.sort_unstable();
    let mut table: Vec<&str> = DELTAS.iter().chain(FABRICATING.iter()).copied().collect();
    table.sort_unstable();
    assert_eq!(named, table);

    // FABRICATING is exactly the cases whose recording writes an entry for an app the seed lacks.
    let (cases, _) = load_family("launch_exe").expect("the launch_exe family loads");
    let mut fabricating: Vec<&str> = cases
        .iter()
        .filter(|case| {
            let seeded: Vec<String> = case
                .seed_stores()
                .get("steam_metadata")
                .and_then(Value::as_object)
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default();
            case.steps().iter().any(|step| {
                recorded_written_keys(step)
                    .iter()
                    .any(|key| !seeded.contains(key))
            })
        })
        .map(|case| case.id.as_str())
        .collect();
    fabricating.sort_unstable();
    let mut listed = FABRICATING.to_vec();
    listed.sort_unstable();
    assert_eq!(fabricating, listed);
    for (case, reason) in deltas {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 80),
            "{case}: a delta carries its reason"
        );
    }
}

#[test]
#[should_panic(expected = "a launch_exe op this replay does not know")]
fn an_op_the_replay_does_not_know_fails_rather_than_skips() {
    let value = json!({
        "family": "launch_exe", "case": "planted", "tag": "none", "platform": "darwin",
        "seed": { "config": { "appId": "1000000" }, "library": null, "stores": {}, "files": {} },
        "steps": [{
            "op": "someNewOracleOp", "input": {}, "result": { "returned": null },
            "rust": [], "emits": [], "bus": [], "opens": [], "spawns": [],
            "files": { "created": [], "removed": [] }, "atMs": 0
        }]
    });
    let case = Case {
        id: "planted".to_string(),
        text: value.to_string(),
        value,
    };
    let _ = replay(&case);
}

#[test]
fn a_replay_that_disagrees_with_the_recording_fails() {
    // The guard that proves the comparison can fail: a drive-lettered workingdir refuses, recorded as taken.
    let value = json!({
        "family": "launch_exe", "case": "planted", "tag": "none", "platform": "darwin",
        "seed": { "config": { "appId": "1000000" }, "library": null, "stores": {}, "files": {} },
        "steps": [{
            "op": "containWorkingDir", "input": { "workingdir": "C:\\Windows" },
            "result": { "returned": "<HOME>/install-root/C:/Windows", "entry": null,
                         "storeWrites": [], "fileText": "{}" },
            "rust": [], "emits": [], "bus": [], "opens": [], "spawns": [],
            "files": { "created": [], "removed": [] }, "atMs": 0
        }]
    });
    let case = Case {
        id: "planted".to_string(),
        text: value.to_string(),
        value,
    };
    let problems = replay(&case);
    assert!(
        problems
            .iter()
            .any(|p| p.contains("the Rust answered null")),
        "{problems:?}"
    );
}
