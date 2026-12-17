//! The Rust replay of `golden/uninstall` (92.2-12 recorded it from the deployed `SideloadGame.uninstall`, D-13): every case,
//! through [`gamelib_sideload::uninstall::uninstall`] over a fake profile with the game's folder planted on disk.
//!
//! The safety verdicts are SCRIPTED (`replyNote`: the verdict is `gamelib-safety`'s logic, which these goldens do not pin): the
//! ports answer what the case scripted, and what is pinned is the request the crate builds (the folder, the census it was given
//! with the other sideloads joined in, the self key, the protected roots) and what it does with each verdict: the answer, the
//! notice, the log line, the library, the notification and the shell calls that follow, in the TypeScript's order. Two further
//! tests run the real `gamelib-safety` through the default ports: the census that could not be read refuses and deletes nothing,
//! and a clean folder goes.
//!
//! **Quirk, fixed (92.3-13):** the TypeScript shortcut and Steam removals ran after the entry left the library, so their requests
//! carried the empty sentinel and removed nothing. The crate runs them before the entry is dropped, so the ports read its title;
//! the port takes the app name, so only the channels and their order are compared, and that order is the recording's.
//!
//! Every comparison is proved able to fail by editing a copy of a case (82 D-05).
mod common;

use common::{build_world, same_on_host, ScriptedPorts, World};
use gamelib_safety::wire::Known;
use gamelib_sideload::testing::{
    assert_floor, golden_cases, golden_dir, host_form_value, manifest_of, HOST_WINDOWS,
    PATH_PLACEHOLDERS,
};
use gamelib_sideload::uninstall::{uninstall, RemovalInputs};
use serde_json::{json, Value};

const FAMILY: &str = "uninstall";
/// The cases the oracle records (`CASE_FLOOR` of `uninstall.oracle.test.ts`): the committed MANIFEST says no fewer.
const CASE_FLOOR: usize = 30;
const TRACER: &str = "uninstall-delete-files--linux";

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
    }
}

/// The census the case's other stores held: `<runner>:<appName>` at the install path, titled; and no census at all for the case
/// where a store's `getListOfGames` threw.
fn inputs_of(world: &World, golden: &Value) -> RemovalInputs {
    let input = &world.input;
    let others = input["others"].as_array().cloned().unwrap_or_default();
    let mut known = Vec::new();
    let mut titles = std::collections::BTreeMap::new();
    for other in &others {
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
    // The caller's own roots; the home-derived floor is the crate's.
    let floor = [
        "<HOME>",
        "Desktop",
        "Documents",
        "Downloads",
        "Applications",
    ];
    let given: Vec<String> = golden["rust"]
        .as_array()
        .and_then(|rust| rust.first())
        .and_then(|first| first["args"][0]["protectedRoots"].as_array())
        .map(|roots| {
            roots
                .iter()
                .filter_map(Value::as_str)
                .filter(|root| {
                    !floor
                        .iter()
                        .any(|f| *root == *f || root.ends_with(&format!("/{f}")) && *f != "<HOME>")
                })
                .map(|root| world.roots.expand(root))
                .collect()
        })
        .unwrap_or_default();
    RemovalInputs {
        known_installs: if input.get("throwingStore").is_some() {
            None
        } else {
            Some(known)
        },
        protected_roots: given,
        known_titles: titles,
    }
}

/// A request as the golden recorded it, in the golden's words: the unset `trustRoot` is not a member, the protected roots are a
/// set (the crate adds its floor after the caller's roots; the order of a set means nothing to the guard). The roots are sorted
/// in the host's path form, so a Windows host's `<HOME>\Applications` sorts where the recording's `<HOME>/Applications` does.
fn comparable_request(world: &World, request: &Value) -> Value {
    let mut request = host_form_value(
        &world.roots.normalise_value(request),
        PATH_PLACEHOLDERS,
        HOST_WINDOWS,
    );
    if let Some(targets) = request["targets"].as_array_mut() {
        for target in targets {
            if let Some(object) = target.as_object_mut() {
                if object.get("trustRoot") == Some(&Value::Null) {
                    object.remove("trustRoot");
                }
            }
        }
    }
    if let Some(roots) = request["protectedRoots"].as_array_mut() {
        roots.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
    }
    request
}

async fn run_case(name: &str, golden: &Value) -> Result<(), String> {
    let world = build_world(name, golden)?;
    let app = common::APP;
    let args = &world.input["args"];
    let delete_files = args["deleteFiles"].as_bool().unwrap_or(false);

    // The folder the case planted: the executable's directory, holding the executable.
    let executable = world.roots.expand(
        world.input["library"][0]["install"]["executable"]
            .as_str()
            .unwrap_or_default(),
    );
    let folder = std::path::Path::new(&executable)
        .parent()
        .map(std::path::Path::to_path_buf);
    if !executable.is_empty() {
        common::write(std::path::Path::new(&executable), "");
    }

    let inputs = inputs_of(&world, golden);
    let result = uninstall(&world.ctx, app, delete_files, inputs).await;

    // The answer.
    let got = result.to_value();
    let want = &golden["result"]["returned"];
    check(same_on_host(&got, want), || {
        format!("{name}: answered {got}, the recording answered {want}")
    })?;

    // The frames sent to the renderer, in order.
    let emits = world
        .roots
        .normalise_value(&Value::Array(world.recorded.emits.lock().unwrap().clone()));
    check(same_on_host(&emits, &golden["emits"]), || {
        format!(
            "{name}: sent {emits}, the recording sent {}",
            golden["emits"]
        )
    })?;

    // The library and the notification.
    let library = common::library_now(&world);
    check(same_on_host(&library, &golden["state"]["library"]), || {
        format!(
            "{name}: the library holds {library}, the recording's holds {}",
            golden["state"]["library"]
        )
    })?;
    let notified = Value::Array(world.recorded.notified.lock().unwrap().clone());
    check(notified == golden["state"]["notified"], || {
        format!(
            "{name}: notified {notified}, the recording notified {}",
            golden["state"]["notified"]
        )
    })?;

    // The general log.
    let log = json!(world
        .recorded
        .log_lines()
        .iter()
        .map(|l| world.roots.normalise(l))
        .collect::<Vec<_>>());
    check(same_on_host(&log, &golden["log"]), || {
        format!(
            "{name}: logged {log}, the recording logged {}",
            golden["log"]
        )
    })?;

    // The shell calls: the channels in order, and each safety request as the TypeScript built it.
    let recorded_calls = world.ports.rust.lock().unwrap().clone();
    let want_calls = golden["rust"].as_array().cloned().unwrap_or_default();
    let channels: Vec<String> = ScriptedPorts::channels(&world.ports);
    let want_channels: Vec<String> = want_calls
        .iter()
        .map(|r| r["channel"].as_str().unwrap_or_default().to_string())
        .collect();
    check(channels == want_channels, || {
        format!("{name}: reached {channels:?}, the recording reached {want_channels:?}")
    })?;
    for (got, want) in recorded_calls.iter().zip(&want_calls) {
        if !want["channel"]
            .as_str()
            .unwrap_or_default()
            .starts_with("safety_")
        {
            continue;
        }
        let got_request = comparable_request(&world, &got["args"][0]);
        let want_request = comparable_request(&world, &want["args"][0]);
        check(same_on_host(&got_request, &want_request), || {
            format!(
                "{name}: {} was asked {got_request}, the recording asked {want_request}",
                want["channel"]
            )
        })?;
    }

    // A refusal deletes nothing: the planted folder and its executable are still there.
    if golden["result"]["returned"]["refused"] == json!(true) {
        if let Some(folder) = &folder {
            check(
                folder.exists() && std::path::Path::new(&executable).exists(),
                || format!("{name}: a refused uninstall left the folder gone"),
            )?;
        }
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_tracer_case_replays() {
    let cases = golden_cases(FAMILY);
    let (_, golden) = cases
        .iter()
        .find(|(name, _)| name == TRACER)
        .expect("the tracer case is committed");
    run_case(TRACER, golden).await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_uninstall_golden_replays() {
    let cases = golden_cases(FAMILY);
    let (count, floor) = manifest_of(&golden_dir(FAMILY));
    assert!(
        floor >= CASE_FLOOR && count >= floor,
        "the manifest's floor was lowered"
    );
    assert_eq!(cases.len(), count, "the manifest's count is the corpus");
    let mut failures = Vec::new();
    for (name, golden) in &cases {
        if let Err(text) = run_case(name, golden).await {
            failures.push(text);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert_floor(FAMILY, cases.len(), count);
}

/// Every refusal the corpus records is replayed and is a refusal (a floor on the family inside the family).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_refusals_are_all_replayed() {
    let cases = golden_cases(FAMILY);
    let refusals: Vec<_> = cases
        .iter()
        .filter(|(name, _)| name.starts_with("uninstall-refused-") || name.contains("census-null"))
        .collect();
    assert!(refusals.len() >= 13, "the refusals of the corpus");
    for (name, golden) in refusals {
        assert_eq!(
            golden["result"]["returned"]["refused"],
            json!(true),
            "{name} is a refusal"
        );
        run_case(name, golden).await.unwrap();
    }
}

/// A comparison that cannot fail proves nothing (82 D-05): editing a copy of a case makes the replay fail.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_recording_fails_the_replay() {
    let cases = golden_cases(FAMILY);
    let (_, golden) = cases
        .iter()
        .find(|(name, _)| name == TRACER)
        .expect("the tracer case is committed");
    for edit in [
        |g: &mut Value| g["result"]["returned"]["stderr"] = json!("x"),
        |g: &mut Value| g["emits"] = json!([]),
        |g: &mut Value| g["state"]["notified"] = json!([]),
        |g: &mut Value| g["log"] = json!([]),
        |g: &mut Value| g["rust"][0]["args"][0]["selfKey"] = json!("sideload:other"),
        |g: &mut Value| {
            g["rust"] = json!([]);
        },
    ] {
        let mut copy = golden.clone();
        edit(&mut copy);
        assert!(
            run_case(TRACER, &copy).await.is_err(),
            "an edited recording passed"
        );
    }
}

// ---------------------------------------------------------------------------------------------------------
// The real `gamelib-safety` behind the default ports
// ---------------------------------------------------------------------------------------------------------

/// A world whose ports are the crate's own (`LocalPorts`: the real `check_removal` and `remove_tree`), with a game planted in a
/// folder of its own.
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
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let world = world.with_ports(std::sync::Arc::new(gamelib_sideload::ctx::LocalPorts));
    (world, folder, executable)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_census_that_could_not_be_read_refuses_through_the_real_guard() {
    let (world, folder, executable) = real_world("census-null-real");
    let result = uninstall(
        &world.ctx,
        common::APP,
        true,
        RemovalInputs {
            known_installs: None,
            ..RemovalInputs::default()
        },
    )
    .await;
    assert!(result.refused, "{result:?}");
    assert_eq!(result.stderr, "known-installs-unreadable");
    assert!(
        folder.exists() && executable.exists(),
        "nothing was deleted"
    );
    assert_eq!(
        library_titles(&world),
        vec!["Oracle Sideload".to_string()],
        "the entry stays"
    );
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_clean_folder_goes_through_the_real_guard() {
    let (world, folder, _) = real_world("clean-real");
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
    assert!(
        !result.refused && !result.failed,
        "the guard refused a clean folder: {result:?}"
    );
    assert!(!folder.exists(), "the folder was removed");
    assert!(library_titles(&world).is_empty(), "the entry is gone");
}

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
