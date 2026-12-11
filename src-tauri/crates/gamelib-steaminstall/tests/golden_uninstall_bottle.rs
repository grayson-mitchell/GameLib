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
//! POSIX only. Every case was recorded as `darwin` with POSIX separators.
#![cfg(unix)]

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use common::*;
use gamelib_steaminstall::bridge_facts::{bottle_steamapps_dir, bridge_bottle_name_for};
use gamelib_steaminstall::delete::{KnownInstall, PollRoots, RemovalInputs};
use gamelib_steaminstall::location::SYSTEM_STEAM_LIBRARY;
use gamelib_steaminstall::uninstall::{uninstall_native, UninstallArgs, UninstallMode};
use serde_json::{json, Value};

/// The cases this replay holds (the family's `uninstall` steps; Task 2 of 96.3-11 completes the list).
const REPLAYED: [&str; 1] = ["uninstall_bottle--bottle-uninstall-removes"];

/// The cases the next task of 96.3-11 replays.
const NOT_YET: [&str; 13] = [
    "uninstall_bottle--acf-path-outside-common-refused",
    "uninstall_bottle--copy-already-absent",
    "uninstall_bottle--entry-not-in-bottle-refused",
    "uninstall_bottle--guard-refuses-with-notice",
    "uninstall_bottle--manifest-downloading-refused",
    "uninstall_bottle--manifest-remove-fails",
    "uninstall_bottle--manifest-unreadable-refused",
    "uninstall_bottle--nested-installdir-refused",
    "uninstall_bottle--non-numeric-appid-refused",
    "uninstall_bottle--observe-rejects",
    "uninstall_bottle--removal-fails-after-start",
    "uninstall_bottle--shared-installdir-manifest-only",
    "uninstall_bottle--unprovisioned-requests-setup",
];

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

/// Replays one case; every problem names the case and the step.
fn replay(case: &Case) -> Vec<String> {
    let case = keyed_library(case);
    let home = FakeHome::for_case(&case);
    let scripted = Scripted::new(&case, &home);
    let ctx = build_ctx(&case, &scripted, &home);

    let mut problems = Vec::new();
    for (index, step) in case.steps().iter().enumerate() {
        let at = format!("{} step {index} ({})", case.id, step.op());
        if step.op() != "uninstall" {
            problems.push(format!("{at}: an op this replay does not know"));
            continue;
        }
        let args = args_for(&case, &home, step);
        let removed_want: BTreeSet<String> = step
            .files_removed()
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        let before = snapshot(&home);

        scripted.begin(step);
        let reply = uninstall_native(&ctx, &args);
        if let Err(lines) = scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
        if !scripted.sleeps().is_empty() {
            problems.push(format!("{at}: slept {:?}", scripted.sleeps()));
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
fn the_cases_are_replayed_or_named_as_not_yet_replayed() {
    let (cases, manifest) = load_family("uninstall_bottle").expect("golden/uninstall_bottle loads");
    let mut named: Vec<&str> = REPLAYED.iter().chain(NOT_YET.iter()).copied().collect();
    named.sort_unstable();
    let on_disk: Vec<&str> = cases.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(named, on_disk);
    assert_eq!(on_disk.len(), manifest.count);
}
