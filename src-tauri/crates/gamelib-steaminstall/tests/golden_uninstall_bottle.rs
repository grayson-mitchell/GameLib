//! Replays `golden/uninstall_bottle` (96.3-10, recorded from the TypeScript `uninstallBottleGameDirectly` and
//! `requestBottleSetupForUninstall`) against `uninstall::uninstall_native` in mode `bottle`.
//!
//! Each `uninstall` step's `input` is `{ appId }`. The replay builds the [`UninstallArgs`] the uninstall route
//! would send for the case's fake HOME (the poll roots from the seeded `defaultSteamPath` and the default bottle
//! names, no bridge authority, the other stores' installs the case seeds, the protected roots the recording's own
//! safety request carries) and compares:
//!
//! - every `steampoll_*`, `safety_*` and `steamlib_*` call, in order, through the scripted ports;
//! - the `steamRequestNotice`, `removalRefusedNotice` and `gameStatusUpdate` emits;
//! - `result.result`, the `ExecResult`;
//! - `files.removed`.
//!
//! What is not compared as recorded: `result.entry`, the TS mirror after the owner's push (the owner is a scripted
//! reply here).
//!
//! The deletion. `safety_remove_tree` is a scripted Rust op here, so it removes nothing: the only file effect is
//! the manifest, which the Rust removes itself inside the fake HOME, as the TypeScript did. What the replay proves
//! is that the manifest goes exactly when the TypeScript removed it and that every refusal leaves the seeded
//! install folder and manifest on disk.
//!
//! The one `setupRequest` case is the uninstall route's, not this crate's: `gamelib-steamlaunch`'s
//! `golden_install_route.rs` replays it against the route's `BottleSetupRequired` terminal. Here the replay holds
//! what the recording says (the one frame, no Rust call, the bare refusal).
//!
//! Where the Rust answers differently from the recording ([`DELTAS`], `uninstall_bottle/deltas.json`), the replay
//! derives the expectation from the recording in [`expected_step`].
//!
//! POSIX only. Every case was recorded as `darwin` with POSIX separators.
#![cfg(unix)]

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::time::Duration;

use common::*;
use gamelib_steaminstall::bridge_facts::{bottle_steamapps_dir, bridge_bottle_name_for};
use gamelib_steaminstall::delete::{KnownInstall, PollRoots, RemovalInputs};
use gamelib_steaminstall::location::SYSTEM_STEAM_LIBRARY;
use gamelib_steaminstall::uninstall::{uninstall_native, UninstallArgs, UninstallMode};
use serde_json::{json, Value};

/// The op of a step the Rust uninstall answers.
const UNINSTALL: &str = "uninstall";

/// The cases this replay answers differently from the recording (96.3-11), each named in
/// `uninstall_bottle/deltas.json` with its reason. The expectation is derived from the recording by
/// [`expected_step`], never typed by hand, and no case file is edited.
const DELTAS: [&str; 2] = [
    "uninstall_bottle--manifest-remove-fails",
    "uninstall_bottle--observe-rejects",
];

/// The wait before the owner's one observe retry (`delete.rs` `OBSERVE_RETRY_DELAY`, 90.3-04).
const OBSERVE_RETRY: Duration = Duration::from_millis(250);

/// The recording's library seed is the one entry; the scripted owner looks entries up by appId.
fn keyed_library(case: &Case) -> Case {
    let mut keyed = case.clone();
    if let Some(entry) = case.seed_library() {
        if let Some(app_id) = entry["app_name"].as_str() {
            keyed.value["seed"]["library"] = json!({ app_id: entry });
        }
    }
    keyed
}

/// The arguments the uninstall route would send for this case (see the file doc).
fn args_for(case: &Case, home: &FakeHome, step: &Step) -> UninstallArgs {
    let app_id = step.input()["appId"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let text = |p: std::path::PathBuf| p.to_string_lossy().into_owned();
    let steam_root = case
        .seed_config()
        .and_then(|c| c["defaultSteamPath"].as_str())
        .map(|p| home.expand_text(p).replace('\'', ""))
        .unwrap_or_default();
    let known_installs = case
        .seed_stores()
        .get("other_installs")
        .and_then(Value::as_array)
        .map(|installs| {
            installs
                .iter()
                .map(|i| KnownInstall {
                    key: format!(
                        "{}:{}",
                        i["runner"].as_str().unwrap_or_default(),
                        i["appName"].as_str().unwrap_or_default()
                    ),
                    path: home.expand_text(i["installPath"].as_str().unwrap_or_default()),
                    title: i["title"].as_str().map(str::to_string),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    // The shell's protected roots are the recording's own: settings and app paths decide them, never the Rust.
    let protected_roots = step
        .rust()
        .iter()
        .find(|call| call["channel"] == json!("safety_check_removal"))
        .and_then(|call| call["args"][0]["protectedRoots"].as_array().cloned())
        .map(|roots| {
            roots
                .iter()
                .filter_map(|r| r.as_str().map(|r| home.expand_text(r)))
                .collect()
        })
        .unwrap_or_default();
    UninstallArgs {
        mode: UninstallMode::Bottle,
        native_copy: false,
        expected_path: None,
        inputs: RemovalInputs {
            roots: PollRoots {
                steam_root,
                bottle_steamapps_root: Some(text(bottle_steamapps_dir(
                    home.path(),
                    "GameLibSteam",
                ))),
                bridge_steamapps_root: bridge_bottle_name_for(&app_id)
                    .map(|name| text(bottle_steamapps_dir(home.path(), &name))),
            },
            bridge_authoritative: false,
            known_installs: Some(known_installs),
            protected_roots,
        },
        app_id,
    }
}

/// Every file and link under `home`, as `<HOME>/...`. Links are listed, never followed.
fn snapshot(home: &FakeHome) -> BTreeSet<String> {
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_dir() => walk(&path, out),
                Ok(_) => out.push(path),
                Err(_) => {}
            }
        }
    }
    let mut paths = Vec::new();
    walk(home.path(), &mut paths);
    paths
        .iter()
        .map(|p| home.normalise(&json!(p.to_string_lossy())))
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

/// The step as the Rust is held to it: the recording, except for a [`DELTAS`] case. Derived from the recording
/// in code, so the recorded facts (the rejection text, the manifest path) are never typed here.
///
/// - `observe-rejects`: the owner's observe is retried once after [`OBSERVE_RETRY`] (the native leg's 90.3-04
///   fix, shared), and a second rejection answers `failed` with the `uninstall-failed` retry notice instead of
///   rejecting the uninstall.
/// - `manifest-remove-fails`: only the words differ; Rust names a manifest that is not a regular file where Node
///   named `ERR_FS_EISDIR`.
fn expected_step(case_id: &str, step: &Step) -> Step {
    let mut value = step.value.clone();
    match case_id {
        "uninstall_bottle--observe-rejects" => {
            let rust = value["rust"].as_array_mut().expect("rust calls");
            let observe = rust.last().expect("the observe is the last call").clone();
            let reject = observe["reject"]
                .as_str()
                .expect("the recorded observe rejects")
                .to_string();
            rust.push(observe);
            rust.push(json!({ "channel": "steampoll_next_notice_seq", "args": [], "reply": 1 }));
            value["emits"] = json!([{
                "channel": "steamRequestNotice",
                "args": [{
                    "appId": step.input()["appId"],
                    "title": step.result()["entry"]["title"],
                    "kind": "uninstall-failed",
                    "seq": 1,
                }],
            }]);
            value["result"]["result"] = json!({
                "stdout": "",
                "stderr": format!("Failed to remove bottle install: Error: {reject}"),
                "failed": true,
            });
        }
        "uninstall_bottle--manifest-remove-fails" => {
            let steamapps = step
                .rust()
                .iter()
                .find(|c| c["channel"] == json!("steampoll_acf_find_other_manifests"))
                .and_then(|c| c["args"][0]["steamappsDir"].as_str().map(str::to_string))
                .expect("the recording scans the bottle's steamapps");
            let app_id = step.input()["appId"].as_str().unwrap_or_default();
            value["result"]["result"]["stderr"] = json!(format!(
                "Failed to remove bottle install: not a regular file: {steamapps}/appmanifest_{app_id}.acf"
            ));
        }
        _ => {}
    }
    Step { value }
}

/// The seeded install folder of the case's app, when it exists before the step.
fn seeded_install_folder(case: &Case, home: &FakeHome, app_id: &str) -> Option<String> {
    let library = case.seed_library()?;
    let path = library[app_id]["install"]["install_path"].as_str()?;
    let path = home.expand_text(path);
    Path::new(&path).exists().then_some(path)
}

/// The `setupRequest` step is not this crate's to replay: it holds the one `steamBottleSetupRequired` frame
/// (`{ appName }`), no Rust call, and the bare refusal the uninstall route answers.
fn setup_request_problems(at: &str, step: &Step) -> Vec<String> {
    if step.op() != "setupRequest" {
        return vec![format!("{at}: an op this replay does not know")];
    }
    let mut problems = Vec::new();
    let frame = json!({
        "channel": "steamBottleSetupRequired",
        "args": [{ "appName": step.input()["appId"] }],
    });
    if step.emits() != vec![frame] {
        problems.push(format!(
            "{at}: the recording does not hold the one setup frame"
        ));
    }
    if !step.rust().is_empty() {
        problems.push(format!("{at}: the setup request recorded a Rust call"));
    }
    if step.result()["result"] != json!({ "stdout": "", "stderr": "", "refused": true }) {
        problems.push(format!("{at}: the recorded answer is not the bare refusal"));
    }
    problems
}

/// Replays one case; every problem names the case and the step.
fn replay(case: &Case) -> Vec<String> {
    replay_as(case, true)
}

/// [`replay`], with the documented deltas applied or not: not applied, a delta case must differ from its
/// recording (a delta that does not differ is stale).
fn replay_as(case: &Case, apply_deltas: bool) -> Vec<String> {
    let case = keyed_library(case);
    let home = FakeHome::for_case(&case);
    let scripted = Scripted::new(&case, &home);
    let ctx = build_ctx(&case, &scripted, &home);

    let mut problems = Vec::new();
    for (index, recorded) in case.steps().iter().enumerate() {
        let at = format!("{} step {index} ({})", case.id, recorded.op());
        if recorded.op() != UNINSTALL {
            problems.extend(setup_request_problems(&at, recorded));
            continue;
        }
        let step = if apply_deltas {
            expected_step(&case.id, recorded)
        } else {
            recorded.clone()
        };
        let args = args_for(&case, &home, &step);
        let removed_want: BTreeSet<String> = step
            .files_removed()
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        let sleeps_want = if apply_deltas && case.id == "uninstall_bottle--observe-rejects" {
            vec![OBSERVE_RETRY]
        } else {
            Vec::new()
        };
        let folder = seeded_install_folder(&case, &home, &args.app_id);
        let before = snapshot(&home);

        scripted.begin(&step);
        let reply = uninstall_native(&ctx, &args);
        if let Err(lines) = scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
        if scripted.sleeps() != sleeps_want {
            problems.push(format!(
                "{at}: slept {:?}, expected {sleeps_want:?}",
                scripted.sleeps()
            ));
        }

        let reply = home.normalise(&reply);
        if &reply != step.result().get("result").unwrap_or(&Value::Null) {
            problems.push(format!(
                "{at}: the Rust answered {reply}, the recording says {}",
                step.result()["result"]
            ));
        }
        let after = snapshot(&home);
        let removed: BTreeSet<String> = before.difference(&after).cloned().collect();
        if removed != removed_want {
            problems.push(format!(
                "{at}: removed {removed:?}, the recording removed {removed_want:?}"
            ));
        }
        if step.result()["result"]["refused"] == json!(true) {
            if let Some(folder) = folder.filter(|f| !Path::new(f).exists()) {
                problems.push(format!(
                    "{at}: a refusal left no install folder at {folder}"
                ));
            }
        }
    }
    problems
}

fn host_guard() {
    // The route check reads the system Steam library; on a host that has one the replay would read the host's
    // own Steam, so it refuses to run there, as the recorder does.
    assert!(
        !Path::new(SYSTEM_STEAM_LIBRARY).exists(),
        "{SYSTEM_STEAM_LIBRARY} exists on this host; the bottle uninstall cannot replay here"
    );
}

#[test]
fn a_bottled_uninstall_runs_in_rust_and_matches_its_recording() {
    host_guard();
    let (cases, _) = load_family("uninstall_bottle").expect("golden/uninstall_bottle loads");
    let case = cases
        .iter()
        .find(|c| c.id == "uninstall_bottle--bottle-uninstall-removes")
        .expect("the tracer case is recorded");
    let step = &case.steps()[0];
    assert!(
        step.rust()
            .iter()
            .any(|e| e["channel"] == json!("safety_remove_tree")),
        "the tracer records its guarded removal"
    );
    let problems = replay(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_bottled_uninstall_case_does_what_the_typescript_did() {
    host_guard();
    let (cases, manifest) = load_family("uninstall_bottle").expect("golden/uninstall_bottle loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "uninstall_bottle");
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(compared, manifest.count, "every manifest case ran");
    report("uninstall_bottle", compared, manifest.floor);
}

#[test]
fn every_refusal_keeps_the_install_and_removes_nothing() {
    host_guard();
    let (cases, _) = load_family("uninstall_bottle").expect("golden/uninstall_bottle loads");
    let mut refusals = 0;
    for case in &cases {
        for step in case.steps() {
            if step.result()["result"]["refused"] != json!(true) {
                continue;
            }
            refusals += 1;
            assert!(
                step.files_removed().is_empty(),
                "{}: a refusal recorded a removal",
                case.id
            );
        }
    }
    assert!(refusals >= 8, "only {refusals} refusal steps");
}

/// A manifest in a shared installdir goes alone: no safety call, no folder removal, one observe.
#[test]
fn a_shared_installdir_removes_the_manifest_and_never_asks_for_the_folder() {
    host_guard();
    let (cases, _) = load_family("uninstall_bottle").expect("golden/uninstall_bottle loads");
    let case = cases
        .iter()
        .find(|c| c.id == "uninstall_bottle--shared-installdir-manifest-only")
        .expect("the shared case is recorded");
    let channels: Vec<Value> = case.steps()[0]
        .rust()
        .iter()
        .map(|c| c["channel"].clone())
        .collect();
    assert!(!channels.contains(&json!("safety_check_removal")));
    assert!(!channels.contains(&json!("safety_remove_tree")));
    let problems = replay(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// `uninstall_bottle/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with a reason
/// that names 96.3-11.
#[test]
fn the_documented_bottle_uninstall_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(GOLDEN_ROOT)
        .join("uninstall_bottle")
        .join("deltas.json");
    let text = fs::read_to_string(&path).expect("uninstall_bottle/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut named: Vec<&str> = deltas.keys().map(String::as_str).collect();
    named.sort_unstable();
    let mut table = DELTAS.to_vec();
    table.sort_unstable();
    assert_eq!(named, table);
    for (case, reason) in deltas {
        assert!(
            reason
                .as_str()
                .is_some_and(|r| r.len() > 80 && r.contains("96.3-11")),
            "{case}: a delta carries its reason"
        );
    }
}

/// A delta that does not differ from its recording is stale: replayed as recorded, each delta case fails.
#[test]
fn every_documented_delta_case_differs_from_its_recording() {
    host_guard();
    let (cases, _) = load_family("uninstall_bottle").expect("golden/uninstall_bottle loads");
    for id in DELTAS {
        let case = cases
            .iter()
            .find(|c| c.id == id)
            .expect("a delta case is recorded");
        assert!(
            !replay_as(case, false).is_empty(),
            "{id}: the recording replays unchanged, so its delta is stale"
        );
        let problems = replay_as(case, true);
        assert!(problems.is_empty(), "{id}: {}", problems.join("\n"));
    }
}

/// The family is every `uninstall` arm plus the one setup request, and nothing else.
#[test]
fn the_family_holds_the_uninstall_arms_and_the_one_setup_request() {
    let (cases, _) = load_family("uninstall_bottle").expect("golden/uninstall_bottle loads");
    let ops: Vec<String> = cases
        .iter()
        .flat_map(|c| c.steps().into_iter().map(|s| s.op().to_string()))
        .collect();
    assert_eq!(ops.iter().filter(|op| *op == "setupRequest").count(), 1);
    assert!(ops.iter().all(|op| op == UNINSTALL || op == "setupRequest"));
}
