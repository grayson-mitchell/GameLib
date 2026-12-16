//! The sideload uninstall-safety guarantees, held in Rust (92.3-16). The TypeScript `SideloadGame.uninstall` delete-files guard
//! was pinned by `src/backend/storeManagers/sideload/__tests__/uninstallSafety.test.ts` (82-07, D-22); that file goes with the
//! TypeScript manager, so each of its 8 cases is held here by a named test BEFORE it is deleted. Every test below asserts the
//! case's outcome on its own terms (refusal kind, folder intact or removed, library entry kept or dropped, who was asked what),
//! not just "the golden replays": `golden_uninstall.rs` replays the whole recorded corpus and these name the guarantee.
//!
//! | TypeScript case title (uninstallSafety.test.ts) | Rust test (this file unless named) |
//! | --- | --- |
//! | rejects when the check rejects: folder and library entry intact, refusal reported | `a_check_that_rejects_refuses_and_leaves_folder_and_entry` |
//! | a folder the guard calls shared is refused with folder-looks-shared and left intact | `a_shared_folder_is_refused_and_left_intact` (scripted) and `the_real_guard_refuses_a_folder_holding_a_second_executable` (the real `gamelib-safety`) |
//! | asks about the folder as a sideload-folder with the game executable and its own key | `the_folder_is_asked_about_as_a_sideload_folder_with_the_executable_and_its_own_key` |
//! | a dedicated folder is removed, then the library entry is dropped | `a_dedicated_folder_is_removed_then_the_entry_dropped` (scripted order) and `the_real_guard_removes_a_dedicated_folder_then_drops_the_entry` (the folder really goes) |
//! | a delete that rejects after the check reports failed and keeps the library entry | `a_delete_that_rejects_after_the_check_reports_failed_and_keeps_the_entry` |
//! | IN-03: a second-stage guard that refuses reports refused, not failed, and keeps the entry and folder | `a_second_stage_refusal_is_refused_not_failed` |
//! | names the other game when another store has an install in the folder | `the_other_game_is_named_when_another_store_has_an_install_in_the_folder` |
//! | without deleteFiles it never asks Rust for a safety check or a delete and just drops the library entry | `without_delete_files_no_safety_call_is_made_and_the_entry_is_dropped` |
//!
//! The census case of the shell (`sideload_dispatch`'s `check_removal` and `remove_tree` forwarding, and the safety dispatcher the
//! delete runs only through) is held by `sideload_dispatch_check_removal_forwards_the_request_and_returns_the_reply_unchanged` and
//! `sideload_dispatch_remove_tree_runs_only_through_the_safety_dispatcher` in `src-tauri/src/sideload_dispatch.rs`.
//!
//! The scripted tests take the recorded cases of `golden/uninstall` (provenance: the TypeScript that wrote them) and run them through
//! the crate's public `uninstall` entry over a fake profile with the game's folder planted in a temp directory. The real-guard tests
//! use the crate's own ports (`LocalPorts`: the real `check_removal` and `remove_tree`). Nothing touches a real profile.
mod common;

use common::{build_world, World};
use gamelib_safety::wire::Known;
use gamelib_sideload::testing::{golden_cases, golden_dir};
use gamelib_sideload::uninstall::{uninstall, RemovalInputs, UninstallResult};
use serde_json::{json, Value};

const FAMILY: &str = "uninstall";

/// The census the case's other stores held, with their titles, and the roots left to the crate's own floor.
fn inputs_of(world: &World) -> RemovalInputs {
    let mut known = Vec::new();
    let mut titles = std::collections::BTreeMap::new();
    for other in world.input["others"]
        .as_array()
        .cloned()
        .unwrap_or_default()
    {
        let key = format!(
            "{}:{}",
            other["runner"].as_str().unwrap_or_default(),
            other["appName"].as_str().unwrap_or_default()
        );
        known.push(Known {
            key: key.clone(),
            path: world
                .roots
                .expand(other["installPath"].as_str().unwrap_or_default()),
        });
        titles.insert(key, other["title"].as_str().unwrap_or_default().to_string());
    }
    RemovalInputs {
        known_installs: Some(known),
        protected_roots: Vec::new(),
        known_titles: titles,
    }
}

/// One scripted case run through the public entry: the answer, the world after it, the folder and its executable.
struct Run {
    world: World,
    result: UninstallResult,
    folder: std::path::PathBuf,
    executable: std::path::PathBuf,
}

async fn run_golden(name: &str, delete_files: bool) -> Run {
    let cases = golden_cases(FAMILY);
    let (_, golden) = cases
        .iter()
        .find(|(case, _)| case == name)
        .unwrap_or_else(|| panic!("{name} is committed in {}", golden_dir(FAMILY).display()));
    let world = build_world(name, golden).unwrap();
    let executable = std::path::PathBuf::from(
        world.roots.expand(
            world.input["library"][0]["install"]["executable"]
                .as_str()
                .unwrap(),
        ),
    );
    common::write(&executable, "");
    common::write(&executable.with_file_name("save.dat"), "x");
    let folder = executable.parent().unwrap().to_path_buf();
    let inputs = inputs_of(&world);
    let result = uninstall(&world.ctx, common::APP, delete_files, inputs).await;
    Run {
        world,
        result,
        folder,
        executable,
    }
}

fn entries(run: &Run) -> usize {
    common::library_now(&run.world)
        .as_array()
        .map_or(0, Vec::len)
}

fn calls(run: &Run) -> Vec<Value> {
    run.world.ports.rust.lock().unwrap().clone()
}

fn notices(run: &Run) -> Vec<Value> {
    run.world
        .recorded
        .emits
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e["channel"] == "removalRefusedNotice")
        .map(|e| e["args"][0].clone())
        .collect()
}

fn folder_intact(run: &Run) -> bool {
    run.executable.exists() && run.folder.join("save.dat").exists()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_check_that_rejects_refuses_and_leaves_folder_and_entry() {
    let run = run_golden("uninstall-refused-check-rejects--darwin", true).await;
    assert!(run.result.refused && !run.result.failed, "{:?}", run.result);
    assert_eq!(run.result.stderr, "rust-invoke-failed");
    assert!(folder_intact(&run), "the folder was left alone");
    assert_eq!(entries(&run), 1, "the library entry stays");
    assert!(run.world.recorded.notified.lock().unwrap().is_empty());
    let notices = notices(&run);
    assert_eq!(notices.len(), 1);
    assert_eq!(
        notices[0],
        json!({
            "kind": "uninstall",
            "outcome": "refused",
            "reason": "rust-invoke-failed",
            "title": "Oracle Sideload",
            "appName": common::APP,
            "runner": "sideload"
        })
    );
    // Only the check was asked: nothing was deleted.
    assert_eq!(
        run.world.ports.channels(),
        vec!["safety_check_removal".to_string()]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_shared_folder_is_refused_and_left_intact() {
    let run = run_golden("uninstall-refused-shared-folder--darwin", true).await;
    assert!(run.result.refused && !run.result.failed, "{:?}", run.result);
    assert_eq!(run.result.stderr, "folder-looks-shared");
    assert!(folder_intact(&run));
    assert_eq!(entries(&run), 1);
    assert_eq!(notices(&run)[0]["reason"], "folder-looks-shared");
    assert!(
        !run.world
            .ports
            .channels()
            .contains(&"safety_remove_tree".to_string()),
        "a refusal never reaches the delete"
    );
}

/// The real guard, not a scripted verdict: a second executable at the folder's top level reads as shared, and nothing goes.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_real_guard_refuses_a_folder_holding_a_second_executable() {
    let (world, folder, executable) = real_world("shared-real");
    let sibling = folder.join("other-tool.exe");
    common::write(&sibling, "x");
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&sibling, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let result = uninstall(
        &world.ctx,
        common::APP,
        true,
        RemovalInputs {
            known_installs: Some(Vec::new()),
            ..RemovalInputs::default()
        },
    )
    .await;
    assert!(result.refused && !result.failed, "{result:?}");
    assert_eq!(result.stderr, "folder-looks-shared");
    assert!(
        folder.exists() && executable.exists() && sibling.exists(),
        "the shared folder is intact"
    );
    assert_eq!(library_titles(&world), vec!["Oracle Sideload".to_string()]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_folder_is_asked_about_as_a_sideload_folder_with_the_executable_and_its_own_key() {
    let run = run_golden("uninstall-delete-files--linux", true).await;
    let calls = calls(&run);
    let check = calls
        .iter()
        .find(|c| c["channel"] == "safety_check_removal")
        .expect("the guard was asked");
    let request = &check["args"][0];
    let folder = run.world.roots.normalise(run.folder.to_str().unwrap());
    let targets = request["targets"].as_array().unwrap();
    assert_eq!(targets.len(), 1, "one folder is asked about");
    assert_eq!(targets[0]["kind"], "sideload-folder");
    assert_eq!(
        targets[0]["executable"],
        run.executable.file_name().unwrap().to_str().unwrap(),
        "the game's own executable, by name"
    );
    assert_eq!(
        run.world
            .roots
            .normalise(targets[0]["path"].as_str().unwrap()),
        folder
    );
    assert_eq!(request["selfKey"], format!("sideload:{}", common::APP));
    // The caller's own entry is excluded from the known installs.
    let keys: Vec<&str> = request["knownInstalls"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|k| k["key"].as_str())
        .collect();
    assert!(!keys.contains(&format!("sideload:{}", common::APP).as_str()));
    assert!(
        keys.contains(&"gog:g1"),
        "the other stores' games stay: {keys:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dedicated_folder_is_removed_then_the_entry_dropped() {
    let run = run_golden("uninstall-delete-files--linux", true).await;
    assert_eq!(run.result, UninstallResult::default(), "answered done");
    assert_eq!(entries(&run), 0, "the entry is dropped");
    assert!(notices(&run).is_empty());
    // The order: the delete is asked, THEN the bookkeeping that follows the entry's removal (the scripted port deletes nothing;
    // the folder really going is the real-guard test below).
    let channels = run.world.ports.channels();
    let delete = channels
        .iter()
        .position(|c| c == "safety_remove_tree")
        .unwrap();
    let recent = channels
        .iter()
        .position(|c| c == "info_recent_remove")
        .unwrap();
    assert!(delete < recent, "{channels:?}");
    assert_eq!(
        calls(&run)
            .iter()
            .filter(|c| c["channel"] == "info_recent_remove")
            .map(|c| c["args"].clone())
            .collect::<Vec<_>>(),
        vec![json!([{ "appName": common::APP }])]
    );
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_real_guard_removes_a_dedicated_folder_then_drops_the_entry() {
    let (world, folder, _) = real_world("dedicated-real");
    let result = uninstall(
        &world.ctx,
        common::APP,
        true,
        RemovalInputs {
            known_installs: Some(Vec::new()),
            ..RemovalInputs::default()
        },
    )
    .await;
    assert_eq!(result, UninstallResult::default(), "{result:?}");
    assert!(!folder.exists(), "the folder was removed");
    assert!(library_titles(&world).is_empty(), "the entry is gone");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_delete_that_rejects_after_the_check_reports_failed_and_keeps_the_entry() {
    let run = run_golden("uninstall-remove-rejects--darwin", true).await;
    assert!(run.result.failed && !run.result.refused, "{:?}", run.result);
    assert_eq!(run.result.stderr, "rust-invoke-failed");
    assert_eq!(entries(&run), 1, "the entry stays");
    let notices = notices(&run);
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0]["outcome"], "failed");
    assert_eq!(notices[0]["reason"], "rust-invoke-failed");
    // The delete was reached (the check passed twice), and nothing followed it.
    let channels = run.world.ports.channels();
    assert_eq!(
        channels.last().map(String::as_str),
        Some("safety_remove_tree")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_stage_refusal_is_refused_not_failed() {
    let run = run_golden("uninstall-second-check-refuses--linux", true).await;
    assert!(run.result.refused, "{:?}", run.result);
    assert!(!run.result.failed, "a refusal is not a failure");
    assert_eq!(run.result.stderr, "folder-looks-shared");
    let checks = run
        .world
        .ports
        .channels()
        .iter()
        .filter(|c| *c == "safety_check_removal")
        .count();
    assert_eq!(checks, 2, "the second check is the one that refused");
    let notices = notices(&run);
    assert_eq!(notices.len(), 1, "one notice");
    assert_eq!(notices[0]["outcome"], "refused");
    assert_eq!(notices[0]["reason"], "folder-looks-shared");
    assert_eq!(entries(&run), 1);
    assert!(folder_intact(&run));
    assert!(!run
        .world
        .ports
        .channels()
        .contains(&"safety_remove_tree".to_string()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_other_game_is_named_when_another_store_has_an_install_in_the_folder() {
    let run = run_golden("uninstall-refused-nested-known-install--linux", true).await;
    assert!(run.result.refused, "{:?}", run.result);
    assert_eq!(run.result.stderr, "nested-known-install");
    let notices = notices(&run);
    assert_eq!(notices[0]["reason"], "nested-known-install");
    assert_eq!(notices[0]["otherTitle"], "Other Game");
    assert!(folder_intact(&run));
    assert_eq!(entries(&run), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_delete_files_no_safety_call_is_made_and_the_entry_is_dropped() {
    let run = run_golden("uninstall-keep-files--linux", false).await;
    assert_eq!(run.result, UninstallResult::default(), "answered done");
    // No safety check or delete is asked: the calls are the recent-games bookkeeping and the two shortcut removals.
    let mut channels = run.world.ports.channels();
    channels.sort();
    assert_eq!(
        channels,
        vec![
            "info_recent_remove".to_string(),
            "shortcuts_remove".to_string(),
            "shortcuts_steam_remove".to_string()
        ]
    );
    assert!(folder_intact(&run), "the files stay");
    assert_eq!(entries(&run), 0, "the entry is dropped");
}

// ---------------------------------------------------------------------------------------------------------
// The real `gamelib-safety` behind the default ports
// ---------------------------------------------------------------------------------------------------------

/// A world whose ports are the crate's own (`LocalPorts`: the real `check_removal` and `remove_tree`), with a game planted in a
/// folder of its own.
#[cfg(unix)]
fn real_world(name: &str) -> (World, std::path::PathBuf, std::path::PathBuf) {
    let golden = json!({
        "platform": "linux",
        "input": { "library": [{
            "runner": "sideload",
            "app_name": common::APP,
            "title": "Oracle Sideload",
            "install": { "executable": "<HOME>/Games/Real Oracle/game", "platform": "linux", "is_dlc": false },
            "folder_name": "<HOME>/Games/Real Oracle",
            "art_cover": "",
            "art_square": "",
            "is_installed": true,
            "canRunOffline": true
        }] }
    });
    let world = build_world(name, &golden).unwrap();
    let folder = world.roots.home.join("Games/Real Oracle");
    let executable = folder.join("game");
    common::write(&executable, "#!/bin/sh\n");
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let world = world.with_ports(std::sync::Arc::new(gamelib_sideload::ctx::LocalPorts));
    (world, folder, executable)
}

#[cfg(unix)]
fn library_titles(world: &World) -> Vec<String> {
    common::library_now(world)
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|g| g["title"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}
