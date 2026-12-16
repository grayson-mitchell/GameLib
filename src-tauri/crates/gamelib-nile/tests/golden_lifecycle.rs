//! The Rust replay of `golden/lifecycle` (92.2-20 recorded it from the real `NileGame`, D-13, D-18), through
//! `gamelib_nile::game`: uninstall, import, force-uninstall and move on three platforms, in one family count at the floor.
//!
//! **What a case compares.** The same fields `golden_install.rs` does (`replay::compare_install_style`): the answer, the nile
//! calls, the log lines, the renderer's messages, the writes the nile stores took, the files in nile's config folder, the
//! in-memory library and installed map, and the timeline. A move compares its own calls instead (`compare_move`).
//!
//! **The post-steps** (T-92.2-46). `golden/lifecycle` names, in `postSteps`, the TypeScript steps the entry ran that are not nile's:
//! `removeShortcuts` and `removeNonSteamGame` after a done uninstall, `addShortcuts` after a done import. Rust runs none of them
//! (92.3's shim does, delta `nile-lifecycle-post-steps-are-the-shims`), so the replay holds the recording's `postSteps` to
//! [`POST_STEPS`] and removes their channels from the expected Rust-side calls: a recording that stops naming one, or names one
//! this table does not, fails here.
//!
//! **The scripted answers** (the nile transcript's chunks and exit) are the oracle's (`lifecycle.oracle.test.ts`); the recording
//! holds what each seam delivered.
//!
//! **Deltas.** Rust differs from the TS in a few named places (`golden/lifecycle/deltas.json`, each with its reason). A recorded
//! case a delta changes is compared against what Rust does instead; the DELTAS list holds exactly the keys of the file.
//!
//! A comparison is proved able to fail: a case with one field edited fails naming the case and the field.

mod replay;

use std::collections::BTreeMap;
use std::sync::Arc;

use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_nile::game::uninstall::uninstall;
use gamelib_nile::testing::{assert_floor, golden_cases, golden_dir, manifest_of};
use serde_json::{json, Value};

use replay::*;

/// The recorded cases the replay compares at this stage of the plan (the manifest's count once every kind replays).
const LIFECYCLE_REPLAY_FLOOR: usize = 1;
/// The cases the manifest counts.
const LIFECYCLE_CASES: usize = 34;

/// The names `golden/lifecycle/deltas.json` holds: each is where Rust differs from the TypeScript, with its reason.
const DELTAS: &[&str] = &["nile-lifecycle-post-steps-are-the-shims"];

/// What the TypeScript's post-steps were, by case (T-92.2-46): the steps 92.3's shim keeps.
const POST_STEPS: &[(&str, &[&str])] = &[
    ("uninstall-done", &["removeShortcuts", "removeNonSteamGame"]),
    ("import-done", &["addShortcuts"]),
];

/// The Rust channels each named post-step asked, which Rust does not.
const POST_STEP_CHANNELS: &[&str] = &[
    "shortcuts_add",
    "shortcuts_remove",
    "shortcuts_steam_remove",
];

/// A case to replay alone while debugging; `None` is every case.
const ONLY: Option<&str> = None;

fn base_name(name: &str) -> &str {
    name.split("--").next().unwrap_or(name)
}

/// The cases this stage of the plan replays.
fn selected(name: &str) -> bool {
    base_name(name) == "uninstall-done"
        && name.ends_with("--darwin")
        && ONLY.map_or(true, |only| only == name)
}

// ---------------------------------------------------------------------------------------------------------
// What the oracle scripted
// ---------------------------------------------------------------------------------------------------------

/// The record nile writes into `installed.json` when an import finishes (`installedRecord`), as `JSON.stringify` spells it.
fn installed_text() -> String {
    format!(
        r#"[{{"id":"{APP}","version":"1.0.0","path":"<HOME>/Games/{TITLE}","size":3268445776}}]"#
    )
}

/// The files nile writes when the `at`-th run of a case ends (the oracle's `uninstalling` and `importing` steps).
fn nile_writes(name: &str, _at: usize) -> Vec<(String, String)> {
    let text = match base_name(name) {
        "uninstall-done" => "[]".to_string(),
        "import-done" => installed_text(),
        _ => return Vec::new(),
    };
    vec![("installed.json".to_string(), text)]
}

fn script_of(name: &str, case: &Value) -> Result<Script, String> {
    Ok(Script {
        replies: replies_of(name, case, &nile_writes)?,
        answers: Vec::new(),
        max_workers: None,
        no_dialogs: false,
    })
}

// ---------------------------------------------------------------------------------------------------------
// What the recording says Rust does, deltas applied
// ---------------------------------------------------------------------------------------------------------

/// The post-steps the recording names, held to [`POST_STEPS`].
fn check_post_steps(name: &str, case: &Value) -> Result<(), String> {
    let want: Vec<&str> = POST_STEPS
        .iter()
        .find(|(base, _)| *base == base_name(name))
        .map(|(_, steps)| steps.to_vec())
        .unwrap_or_default();
    let have: Vec<&str> = case["postSteps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if have == want {
        Ok(())
    } else {
        Err(format!(
            "{name}: postSteps: the recording names {have:?}, the shim keeps {want:?}"
        ))
    }
}

/// delta `nile-lifecycle-post-steps-are-the-shims`: the channels the TS post-steps asked the Rust side are not asked by these ops.
fn expected_rust(case: &Value) -> Vec<Value> {
    case["rust"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|call| {
            !call["channel"]
                .as_str()
                .is_some_and(|channel| POST_STEP_CHANNELS.contains(&channel))
        })
        .cloned()
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// One case
// ---------------------------------------------------------------------------------------------------------

async fn drive(name: &str, case: &Value, world: &World) -> Result<Value, String> {
    let host = RunnerHost::default();
    let ctx = &world.ctx;
    match case["entry"].as_str().unwrap_or_default() {
        "NileGame.uninstall" => {
            let mut answer = uninstall(ctx, &host, APP).await?;
            if let Some(map) = answer.as_object_mut() {
                map.remove("fullCommand");
            }
            Ok(answer)
        }
        other => Err(format!("{name}: an entry of {other:?}")),
    }
}

async fn replay_case(name: &str, case: &Value) -> Result<(), String> {
    check_post_steps(name, case)?;
    let world = world(name, case, script_of(name, case)?)?;
    let spawns = Arc::new(Spawns::new(world.recorder.clone(), Vec::new()));

    let before = snapshot_files(&world.ctx.paths.nile_config);
    let answer = drive(name, case, &world).await?;
    settle(&world.ctx);

    let expect = Expect {
        rust: expected_rust(case),
        ..Expect::recorded(case)
    };
    compare_install_style(name, case, &world, &spawns, &before, &answer, expect)
}

async fn replay_cases(cases: &[(String, Value)]) -> Result<usize, String> {
    let mut compared = 0;
    for (name, case) in cases {
        if !selected(name) {
            continue;
        }
        replay_case(name, case).await?;
        compared += 1;
    }
    Ok(compared)
}

// ---------------------------------------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------------------------------------

#[test]
fn the_manifest_counts_the_cases_on_disk() {
    let dir = golden_dir("lifecycle");
    let (count, floor) = manifest_of(&dir);
    assert_eq!(count, golden_cases("lifecycle").len());
    assert_eq!(count, floor);
    assert_eq!(count, LIFECYCLE_CASES);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn golden_lifecycle_replays_every_case_in_one_family_at_the_floor() {
    let cases = golden_cases("lifecycle");
    let compared = replay_cases(&cases).await.unwrap_or_else(|e| panic!("{e}"));
    let floor = if ONLY.is_some() {
        1
    } else {
        LIFECYCLE_REPLAY_FLOOR
    };
    assert_floor("golden/lifecycle replay", compared, floor);
}

#[test]
fn deltas_json_names_the_replay_differences() {
    let bytes = std::fs::read(golden_dir("lifecycle").join("deltas.json"));
    let Ok(bytes) = bytes else {
        assert!(
            ONLY.is_some(),
            "deltas.json exists once the whole family replays"
        );
        return;
    };
    let file: Value = serde_json::from_slice(&bytes).expect("deltas.json is JSON");
    let file = file.as_object().expect("deltas.json is an object");
    let mut keys: Vec<&str> = file.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut want = DELTAS.to_vec();
    want.sort_unstable();
    assert_eq!(
        keys, want,
        "deltas.json and the replay name the same deltas"
    );
    for (key, reason) in file {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 40),
            "{key}: a delta carries its reason"
        );
    }
}

fn edited(case: &Value, edit: impl FnOnce(&mut Value)) -> Value {
    let mut copy = case.clone();
    edit(&mut copy);
    copy
}

#[tokio::test]
async fn a_case_with_one_field_edited_fails_naming_the_case_and_the_field() {
    let cases = golden_cases("lifecycle");
    let (name, case) = cases
        .iter()
        .find(|(n, _)| n == "uninstall-done--darwin")
        .expect("the tracer case is on disk");
    let mut failing: BTreeMap<&str, Value> = BTreeMap::new();
    failing.insert(
        "result",
        edited(case, |c| c["result"]["returned"]["stdout"] = json!("x")),
    );
    failing.insert(
        "commandParts",
        edited(case, |c| {
            c["runnerCalls"][0]["commandParts"][0] = json!("import")
        }),
    );
    failing.insert("log", edited(case, |c| c["log"] = json!(["INFO Nile: x"])));
    failing.insert(
        "files.filesWritten",
        edited(case, |c| c["files"]["filesWritten"] = json!({})),
    );
    failing.insert(
        "bus",
        edited(case, |c| c["bus"][0]["args"][0] = json!("gog")),
    );
    failing.insert(
        "postSteps",
        edited(case, |c| c["postSteps"] = json!(["removeShortcuts"])),
    );
    for (field, edit) in failing {
        let error = replay_case(name, &edit)
            .await
            .expect_err("an edited case does not replay");
        assert!(
            error.starts_with(&format!("{name}: ")) && error.contains(field),
            "{field}: {error}"
        );
    }
}
