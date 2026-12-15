//! The Rust replay of `golden/library` (92.2-12 recorded it from the deployed `SideloadLibraryManager` and `SideloadGame`,
//! D-13): every case, through the crate's library functions over a fake profile, with the shell's shortcut writer scripted.
//!
//! What it compares, each against the recording and named in the failure: the answer (or the text of the throw), the frames sent
//! to the renderer, the library the store holds afterwards, the general log lines and the shell calls the case reached (here the
//! shortcut add; its request body is the TypeScript's empty sentinel, which the Rust port does not build, so the replay pins
//! the call and its place before the store write, the quirk the golden records).
//!
//! Every comparison is proved able to fail by editing a copy of a case (82 D-05).
mod common;

use common::{build_world, same_on_host, ScriptedPorts, World};
use gamelib_sideload::library::{self, SideloadGameInput};
use gamelib_sideload::testing::{assert_floor, golden_cases, golden_dir, manifest_of};
use serde_json::{json, Value};

const FAMILY: &str = "library";
/// The cases the oracle records (`CASE_FLOOR` of `library.oracle.test.ts`): the committed MANIFEST says no fewer.
const CASE_FLOOR: usize = 30;
/// The tracer case: `addNewApp` of a native linux game.
const TRACER: &str = "add-new-app--linux";

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
    }
}

/// What the case's bundle seeds on disk (`library.oracle.test.ts`): the executable of an `.app` is its first `Contents/MacOS`
/// file.
fn seed_disk(name: &str, world: &World) {
    let macos = world
        .roots
        .home
        .join("Applications/Oracle.app/Contents/MacOS");
    if name.starts_with("add-new-app-mac-bundle--") {
        common::write(&macos.join("OracleBin"), "");
    } else if name.starts_with("add-new-app-mac-bundle-empty--") {
        std::fs::create_dir_all(&macos).unwrap();
    }
}

async fn run_case(name: &str, golden: &Value) -> Result<(), String> {
    let world = build_world(name, golden)?;
    seed_disk(name, &world);
    let entry = golden["entry"].as_str().unwrap_or_default();
    let ctx = &world.ctx;

    // The answer: `Ok(returned)` or `Err(threw)`.
    let answer: Result<Value, String> = match entry {
        "SideloadLibraryManager.addNewApp" => {
            let game = world.roots.expand_value(&world.input["gameInfo"]);
            let input: SideloadGameInput =
                serde_json::from_value(game).map_err(|e| format!("{name}: the game: {e}"))?;
            library::add_new_app(ctx, input).await.map(|()| Value::Null)
        }
        "SideloadLibraryManager.getGameInfo" => Ok(library::manager_game_info(ctx)),
        "SideloadLibraryManager.getListOfGames" => library::list_of_games(ctx).map(Value::Array),
        "SideloadLibraryManager.listUpdateableGames" => {
            Ok(json!(library::list_updateable_games(ctx)))
        }
        "SideloadLibraryManager.runRunnerCommand" => Ok(library::run_runner_command(ctx)),
        "SideloadLibraryManager.changeGameInstallPath" => {
            library::change_game_install_path(ctx);
            Ok(Value::Null)
        }
        "SideloadLibraryManager.getInstallInfo" => Ok(library::get_install_info(ctx)),
        "SideloadLibraryManager.changeVersionPinnedStatus" => {
            library::change_version_pinned_status(ctx);
            Ok(Value::Null)
        }
        "SideloadLibraryManager.installState" => {
            library::install_state(ctx);
            Ok(Value::Null)
        }
        "SideloadLibraryManager.refresh" => Ok(library::refresh(ctx)),
        "SideloadLibraryManager.getLaunchOptions" => Ok(json!(library::get_launch_options())),
        "SideloadGame.getGameInfo" => Ok(library::game_info(
            ctx,
            world.input["appName"].as_str().unwrap_or_default(),
        )),
        other => {
            return Err(format!(
                "{name}: an entry the replay does not know: {other}"
            ))
        }
    };

    // The answer.
    match (&answer, golden["result"].get("threw")) {
        (Err(text), Some(want)) => {
            let got = json!(world.roots.normalise(text));
            check(same_on_host(&got, want), || {
                format!("{name}: threw {got}, the recording threw {want}")
            })?;
        }
        (Ok(value), None) => {
            let got = world.roots.normalise_value(value);
            let want = &golden["result"]["returned"];
            check(same_on_host(&got, want), || {
                format!("{name}: answered {got}, the recording answered {want}")
            })?;
        }
        (got, want) => {
            return Err(format!(
                "{name}: answered {got:?}, the recording's threw is {want:?}"
            ))
        }
    }

    // The frames sent to the renderer.
    let emits = Value::Array(world.recorded.emits.lock().unwrap().clone());
    check(same_on_host(&emits, &golden["emits"]), || {
        format!(
            "{name}: sent {emits}, the recording sent {}",
            golden["emits"]
        )
    })?;

    // The library afterwards.
    let library = common::library_now(&world);
    let want = &golden["state"]["library"];
    check(same_on_host(&library, want), || {
        format!("{name}: the library holds {library}, the recording's holds {want}")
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

    // The shell calls: the recording's channels, in order. The shortcut add ran before the game was stored (the quirk).
    let channels: Vec<String> = golden["rust"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|r| r["channel"].as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default();
    let got = ScriptedPorts::channels(&world.ports);
    check(got == channels, || {
        format!("{name}: reached {got:?}, the recording reached {channels:?}")
    })?;
    if !channels.is_empty() {
        let stored = *world.ports.stored_at_shortcut_add.lock().unwrap();
        check(stored == Some(false), || {
            format!("{name}: the game was already stored when the shortcut add started ({stored:?}); the TypeScript stored it after")
        })?;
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
async fn every_library_golden_replays() {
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

/// A comparison that cannot fail proves nothing (82 D-05): editing a copy of a case makes the replay fail.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_changed_recording_fails_the_replay() {
    let cases = golden_cases(FAMILY);
    let (_, golden) = cases
        .iter()
        .find(|(name, _)| name == TRACER)
        .expect("the tracer case is committed");
    for edit in [
        |g: &mut Value| g["state"]["library"][0]["title"] = json!("Another Title"),
        |g: &mut Value| g["emits"] = json!([]),
        |g: &mut Value| g["log"] = json!(["WARNING -: unexpected"]),
        |g: &mut Value| g["rust"] = json!([]),
        |g: &mut Value| g["result"]["returned"] = json!(true),
    ] {
        let mut copy = golden.clone();
        edit(&mut copy);
        assert!(
            run_case(TRACER, &copy).await.is_err(),
            "an edited recording passed"
        );
    }
}
