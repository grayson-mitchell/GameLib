//! The Rust replay of `golden/library` (92.2-12 recorded it from the deployed `SideloadLibraryManager` and `SideloadGame`,
//! D-13): every case, through the crate's library functions over a fake profile, with the shell's shortcut writer scripted.
//!
//! What it compares, each against the recording and named in the failure: the answer (or the text of the throw), the frames sent
//! to the renderer, the library the store holds afterwards, the general log lines and the shell calls the case reached (here the
//! shortcut add; its request body is the TypeScript's empty sentinel, which the Rust port does not build, so the replay pins
//! the call). The one delta (`golden/library/deltas.json`, `sideload-shortcut-add-follows-the-stored-game`): the recording
//! started the shortcut add before the game was stored, Rust after, so the replay asks that the game is stored when it starts.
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

    // The shell calls: the recording's channels, in order. The recording's shortcut add ran before the game was stored; Rust's
    // runs after (delta sideload-shortcut-add-follows-the-stored-game).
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
        check(stored == Some(true), || {
            format!("{name}: the game was not stored when the shortcut add started ({stored:?}); delta sideload-shortcut-add-follows-the-stored-game stores it first")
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

#[test]
fn deltas_json_names_the_shortcut_order_delta() {
    let bytes = std::fs::read(golden_dir(FAMILY).join("deltas.json")).expect("deltas.json");
    let deltas: Value = serde_json::from_slice(&bytes).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let keys: Vec<&str> = deltas.keys().map(String::as_str).collect();
    assert_eq!(keys, ["sideload-shortcut-add-follows-the-stored-game"]);
    assert!(deltas
        .values()
        .all(|r| r.as_str().is_some_and(|r| r.len() > 40)));
}

#[tokio::test(start_paused = true)]
async fn a_shortcut_writer_that_never_answers_does_not_hold_the_add() {
    // WR-18: the game is stored before the shortcut add starts, and the add is bounded, so a hung writer costs the bound and
    // a warning, never the game.
    let cases = golden_cases(FAMILY);
    let (_, golden) = cases.iter().find(|(name, _)| name == TRACER).unwrap();
    let mut golden = golden.clone();
    golden["input"]["shortcuts"] = json!("hangs");
    let world = build_world(TRACER, &golden).unwrap();
    let game = world.roots.expand_value(&world.input["gameInfo"]);
    let input: SideloadGameInput = serde_json::from_value(game).unwrap();
    let began = tokio::time::Instant::now();
    library::add_new_app(&world.ctx, input).await.unwrap();
    assert!(began.elapsed() >= library::SHORTCUT_ADD_BOUND);
    assert_eq!(
        *world.ports.stored_at_shortcut_add.lock().unwrap(),
        Some(true)
    );
    let library_now = common::library_now(&world);
    assert_eq!(
        library_now.as_array().map(Vec::len),
        Some(1),
        "the game is stored"
    );
    assert!(
        world
            .recorded
            .log_lines()
            .iter()
            .any(|l| l.contains("Could not add shortcuts for") && l.contains("timed out")),
        "the timeout is logged"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_empty_app_name_is_refused_before_anything_is_stored() {
    // IN-16: the safety census rejects an entry with no app_name, and one such entry makes every guarded removal in every store
    // answer `known-installs-unreadable`. So the add refuses an empty name first: before the bundle is read, before the store is
    // touched, with no refresh and no shortcut add.
    let cases = golden_cases(FAMILY);
    for name in [
        "add-new-app-existing--linux",
        "add-new-app-mac-bundle-missing--darwin",
    ] {
        let (_, golden) = cases
            .iter()
            .find(|(case, _)| case == name)
            .unwrap_or_else(|| panic!("{name}: the golden is committed"));
        let mut golden = golden.clone();
        golden["input"]["gameInfo"]["app_name"] = json!("");
        let world = build_world(name, &golden).unwrap();
        let before = common::library_now(&world);
        if name == "add-new-app-existing--linux" {
            assert!(
                before.as_array().is_some_and(|games| !games.is_empty()),
                "{name}: the library is seeded with games"
            );
        }
        let game = world.roots.expand_value(&world.input["gameInfo"]);
        let input: SideloadGameInput = serde_json::from_value(game).unwrap();
        assert_eq!(input.app_name, "", "{name}: the name is empty");
        let answer = library::add_new_app(&world.ctx, input).await;
        assert_eq!(
            answer,
            Err(library::BAD_ARGS.to_string()),
            "{name}: the answer"
        );
        assert_eq!(
            common::library_now(&world),
            before,
            "{name}: the library changed"
        );
        assert!(
            world.recorded.emits.lock().unwrap().is_empty(),
            "{name}: a frame was sent to the renderer"
        );
        assert!(
            ScriptedPorts::channels(&world.ports).is_empty(),
            "{name}: the shell was called"
        );
    }
}
