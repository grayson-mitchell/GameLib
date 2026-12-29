//! The Rust replay of `golden/lifecycle` (92.2-20 recorded it from the real `NileGame`, D-13, D-18), through
//! `gamelib_nile::game`: uninstall, import, force-uninstall and move on three platforms, in one family count at the floor.
//!
//! **What a case compares.** The same fields `golden_install.rs` does (`replay::compare_install_style`): the answer, the nile
//! calls, the log lines, the renderer's messages, the writes the nile stores took, the files in nile's config folder, the
//! in-memory library and installed map, and the timeline. A move compares the calls its scripted mover saw instead of nile calls (`replay_move`).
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

use gamelib_core::process::Pipe;
use gamelib_launch::move_install::scripted::{
    MoveCall, ScriptedMover, ScriptedRemoval, ScriptedRun,
};
use gamelib_launch::move_install::{scrub_paths, Outcome};
use gamelib_launch::runner::call_runner::join_path;
use gamelib_log::Level;
use gamelib_nile::game::move_install::{nile_move_install, MoveInputs};

use gamelib_launch::runner::call_runner::{claim_abort_id, RunnerHost};
use gamelib_nile::game::import::nile_import;
use gamelib_nile::game::uninstall::{force_uninstall, uninstall};
use gamelib_nile::testing::{assert_floor, golden_cases, golden_dir, manifest_of};
use serde_json::{json, Value};

use replay::*;

/// The recorded cases the replay compares at this stage of the plan (the manifest's count once every kind replays).
const LIFECYCLE_REPLAY_FLOOR: usize = 34;
/// The cases the manifest counts.
const LIFECYCLE_CASES: usize = 34;

/// The names `golden/lifecycle/deltas.json` holds: each is where Rust differs from the TypeScript, with its reason.
const DELTAS: &[&str] = &[
    "nile-force-uninstall-shows-the-game-as-gone",
    "nile-lifecycle-post-steps-are-the-shims",
    "nile-lifecycle-refuses-an-app-in-flight",
    "nile-move-delete-through-safety",
    "nile-move-logs-name-no-path",
    "nile-move-refuses-without-a-census",
    "nile-move-windows-robocopy-copies-then-deletes-through-safety",
    "nile-move-windows-destination-is-win32",
];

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

fn is_move(name: &str) -> bool {
    base_name(name).starts_with("move")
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
        "NileGame.importGame" => {
            let folder = case["runnerCalls"][0]["commandParts"][2]
                .as_str()
                .ok_or_else(|| format!("{name}: the recording has no import folder"))?;
            let mut answer = nile_import(ctx, &host, APP, &world.roots.expand(folder)).await?;
            if let Some(map) = answer.as_object_mut() {
                map.remove("fullCommand");
            }
            Ok(answer)
        }
        "NileGame.forceUninstall" => Ok(force_uninstall(ctx, APP)),
        other => Err(format!("{name}: an entry of {other:?}")),
    }
}

/// delta `nile-force-uninstall-shows-the-game-as-gone`: the library, the store and the renderer end as they do after a clean
/// uninstall of the same game, which the `uninstall-done` recording of the same platform holds.
fn shown_as_gone(name: &str, case: &Value) -> Value {
    let mut case = case.clone();
    if base_name(name) == "force-uninstall" {
        let (_, done) = case_named(&name.replace("force-uninstall", "uninstall-done"));
        for field in ["bus", "storeWrites", "memory", "timeline"] {
            case[field] = done[field].clone();
        }
    }
    case
}

async fn replay_case(name: &str, case: &Value) -> Result<(), String> {
    let case = &shown_as_gone(name, case);
    check_post_steps(name, case)?;
    if is_move(name) {
        return replay_move(name, case).await;
    }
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

// ---------------------------------------------------------------------------------------------------------
// The move
// ---------------------------------------------------------------------------------------------------------

/// The folder the oracle handed `moveInstall`, as the recording spells it.
const NEW_BASE: &str = "<HOME>/Moved";
/// The old folder the seeded record points at, as the recording spells it.
const OLD_PATH: &str = "<HOME>/Games/Caravan SandWitch";

fn exit_code(value: &Value) -> Option<i32> {
    value.as_i64().map(|c| c as i32)
}

/// One scripted `rsync --version` (the recording's `input.probeScript`).
fn probe_run(step: &Value) -> ScriptedRun {
    let mut run = ScriptedRun::exiting(exit_code(&step["code"]));
    if let Some(stdout) = step["stdout"].as_str() {
        run = run.with_chunks(vec![(Pipe::Stdout, stdout.to_string())]);
    }
    if let Some(stderr) = step["stderr"].as_str() {
        run = run.with_stderr(stderr);
    }
    if step["timedOut"] == true {
        run = run.timing_out();
    }
    run
}

/// One scripted spawn (an entry of `input.spawnScript`): the chunks the child printed, its exit and its stderr.
fn spawn_run(step: &Value) -> ScriptedRun {
    let answer = &step["answer"];
    let chunks: Vec<(Pipe, String)> = match answer["chunks"].as_array() {
        Some(list) => list
            .iter()
            .map(|c| (Pipe::Stdout, c.as_str().unwrap_or("").to_string()))
            .collect(),
        None => Vec::new(),
    };
    ScriptedRun::exiting(exit_code(&answer["code"]))
        .with_chunks(chunks)
        .with_stderr(answer["stderr"].as_str().unwrap_or(""))
}

/// The mover the recording scripted: the probe, each spawn, and the removal the TS `rm -rf` becomes (a `rm` that failed and was
/// ignored by the TS is a removal that failed here).
fn mover_of(case: &Value) -> ScriptedMover {
    let mut mover = ScriptedMover::new();
    for probe in case["input"]["probeScript"]
        .as_array()
        .into_iter()
        .flatten()
    {
        mover = mover.probing(probe_run(probe));
    }
    let mut removal = ScriptedRemoval::default();
    for step in case["input"]["spawnScript"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if step["command"] == "rm" {
            if step["answer"]["code"] != 0 {
                removal.outcome = Outcome::Failed;
            }
        } else {
            mover = mover.spawning(spawn_run(step));
        }
    }
    mover.removing(removal)
}

/// What a move case compares against, in the crate's real paths.
struct MovePaths {
    windows: bool,
    old: String,
    new_base: String,
    /// The destination as the recording spells it (`<new base>/<folder name>`), in placeholder form.
    recorded_destination: String,
    /// The destination as the mover builds it for the target platform, in real paths.
    destination: String,
    home: String,
}

impl MovePaths {
    fn of(world: &World, windows: bool) -> MovePaths {
        let old = world.roots.expand(OLD_PATH);
        let new_base = world.roots.expand(NEW_BASE);
        let name = "Caravan SandWitch";
        MovePaths {
            windows,
            destination: join_path(windows, &new_base, name),
            recorded_destination: format!("{NEW_BASE}/{name}"),
            old,
            new_base,
            home: world
                .ctx
                .launch
                .engine
                .paths
                .user_home
                .to_string_lossy()
                .into_owned(),
        }
    }

    /// The safety request of the old folder's delete (`nile-move-delete-through-safety`): one `game-install` target; the title's
    /// own record the one known install; the home floor, the destination and the folder the user chose protected.
    fn request(&self) -> Value {
        let mut roots = vec![self.home.clone()];
        for name in ["Desktop", "Documents", "Downloads", "Applications"] {
            roots.push(
                std::path::Path::new(&self.home)
                    .join(name)
                    .to_string_lossy()
                    .into_owned(),
            );
        }
        roots.push(self.destination.clone());
        roots.push(self.new_base.clone());
        json!({
            "targets": [{
                "id": APP, "path": self.old, "kind": "game-install", "trustRoot": null, "executable": null
            }],
            "knownInstalls": [{ "key": format!("nile:{APP}"), "path": self.old }],
            "selfKey": format!("nile:{APP}"),
            "protectedRoots": roots,
        })
    }

    /// The recorded value with the destination in the target platform's form (`nile-move-windows-destination-is-win32`): whole
    /// strings only, never a substring, so a planted edit elsewhere is still seen.
    fn rewrite(&self, value: &Value) -> Value {
        if !self.windows {
            return value.clone();
        }
        map_strings(value, &|text| {
            if text == self.recorded_destination {
                self.destination.clone()
            } else {
                text.to_string()
            }
        })
    }
}

/// The calls the mover is expected to make: the recorded probes and spawns, with the TS `rm -rf` as the safety check and removal
/// of the same request, and robocopy as Rust runs it.
fn expected_calls(paths: &MovePaths, case: &Value) -> Result<Vec<MoveCall>, String> {
    let expand = |text: &str| text.replace("<HOME>", &paths.home_root());
    let strings = |value: &Value| -> Vec<String> {
        value
            .as_array()
            .into_iter()
            .flatten()
            .map(|a| expand(a.as_str().unwrap_or("")))
            .collect()
    };
    let mut calls = Vec::new();
    for probe in case["processCalls"].as_array().into_iter().flatten() {
        calls.push(MoveCall::Probe {
            command: probe["command"]
                .as_str()
                .ok_or("a probe's command")?
                .to_string(),
            args: strings(&probe["argv"]),
            timeout_ms: probe["options"]["timeoutMs"]
                .as_u64()
                .ok_or("a probe's timeout")? as u128,
        });
    }
    for spawn in case["spawnCalls"].as_array().into_iter().flatten() {
        let command = spawn["command"].as_str().ok_or("a spawn's command")?;
        let mut args = strings(&spawn["argv"]);
        if command == "rm" {
            if args != ["-rf".to_string(), paths.old.clone()] {
                return Err(format!("the golden's rm is {args:?}"));
            }
            calls.push(MoveCall::Check(paths.request()));
            calls.push(MoveCall::Remove(paths.request()));
            continue;
        }
        if command == "robocopy" {
            // `nile-move-windows-robocopy-copies-then-deletes-through-safety`: the recorded `/MOVE` is gone, the recorded `/MIR` is
            // `/E`, and the destination is win32's; after the good exit the old folder goes through safety.
            args = args
                .into_iter()
                .filter(|a| a != "/MOVE")
                .flat_map(|a| {
                    if a == "/MIR" {
                        // The shared mover's bounded retries (98.2 review WR-01) follow the copy flag.
                        ["/E", "/R:2", "/W:5"].map(str::to_string).to_vec()
                    } else {
                        vec![a]
                    }
                })
                .map(|a| {
                    if a == paths
                        .recorded_destination
                        .replace("<HOME>", &paths.home_root())
                    {
                        paths.destination.clone()
                    } else {
                        a
                    }
                })
                .collect();
        }
        calls.push(MoveCall::Spawn {
            command: command.to_string(),
            args,
        });
        if command == "robocopy" {
            calls.push(MoveCall::Check(paths.request()));
            calls.push(MoveCall::Remove(paths.request()));
        }
    }
    Ok(calls)
}

impl MovePaths {
    /// What `<HOME>` is in this case.
    fn home_root(&self) -> String {
        self.old
            .strip_suffix("/Games/Caravan SandWitch")
            .unwrap_or_default()
            .to_string()
    }
}

/// The log lines Rust writes for the recorded ones (`nile-move-logs-name-no-path`): each folder as `<path>`, and, after a
/// `Finished Moving` whose old-folder delete failed in the TS, the one warning of a removal that failed
/// (`nile-move-delete-through-safety`).
fn expected_move_log(paths: &MovePaths, case: &Value) -> Vec<Value> {
    let origin = format!("{OLD_PATH}/");
    let scrub = [
        origin.as_str(),
        OLD_PATH,
        paths.recorded_destination.as_str(),
        NEW_BASE,
    ];
    let rm_failed = case["input"]["spawnScript"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|s| s["command"] == "rm" && s["answer"]["code"] != 0);
    let mut out = Vec::new();
    for line in case["log"].as_array().into_iter().flatten() {
        let text = scrub_paths(line.as_str().unwrap_or_default(), &scrub);
        let finished = text.contains(": Finished Moving ");
        out.push(json!(text));
        if finished && rm_failed {
            out.push(json!(format!(
                "{} Backend: Left the old install folder in place: delete-failed",
                Level::Warning.as_str()
            )));
        }
    }
    out
}

/// A move case: the recorded `moveInstall` replayed over a scripted mover that spawns and deletes nothing.
async fn run_move(
    name: &str,
    case: &Value,
    inputs: &MoveInputs,
) -> Result<(World, ScriptedMover, Value, BTreeMap<String, String>), String> {
    let world = world(name, case, script_of(name, case)?)?;
    let mover = mover_of(case);
    let before = snapshot_files(&world.ctx.paths.nile_config);
    let paths = MovePaths::of(
        &world,
        world.ctx.platform == gamelib_nile::ctx::Platform::Windows,
    );
    let answer = nile_move_install(&world.ctx, APP, &paths.new_base, inputs, &mover)
        .await?
        .to_value();
    settle(&world.ctx);
    Ok((world, mover, answer, before))
}

async fn replay_move(name: &str, case: &Value) -> Result<(), String> {
    let (world, mover, answer, before) = run_move(name, case, &MoveInputs::empty()).await?;
    let windows = world.ctx.platform == gamelib_nile::ctx::Platform::Windows;
    let paths = MovePaths::of(&world, windows);
    // The rewritten recording holds the real win32 destination, so it is normalised as the crate's side is: on a Windows host
    // the real home is then `<HOME>` on both sides (on a POSIX host the `\`-joined destination matches no root and stays real
    // on both).
    let rewrite = |value: &Value| world.roots.normalise_value(&paths.rewrite(value));

    same_case(
        name,
        "result",
        world.roots.normalise_value(&answer),
        rewrite(&case["result"]["returned"]),
    )?;
    compare_calls(name, case, &world)?;
    let seen = mover.calls();
    let want = expected_calls(&paths, case).map_err(|e| format!("{name}: spawnCalls: {e}"))?;
    if seen != want {
        return Err(format!(
            "{name}: mover calls: the crate made {seen:?}, the recording gives {want:?}"
        ));
    }
    if !mover.misses().is_empty() || mover.unconsumed() != 0 {
        return Err(format!("{name}: the mover script was not used exactly"));
    }
    compare_log(name, &world, expected_move_log(&paths, case))?;
    let expect = Expect {
        progress: Vec::new(),
        ..Expect::recorded(case)
    };
    compare_messages(name, case, &world, &expect)?;
    compare_state(name, case, &world, &before, &rewrite)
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

fn world_of(case_name: &str) -> (World, Value) {
    let cases = golden_cases("lifecycle");
    let (name, case) = cases
        .into_iter()
        .find(|(n, _)| n == case_name)
        .unwrap_or_else(|| panic!("{case_name} is on disk"));
    let script = script_of(&name, &case).expect("a script");
    (world(&name, &case, script).expect("a world"), case)
}

#[tokio::test]
async fn a_second_op_of_an_app_in_flight_answers_already_running_and_runs_nothing() {
    let (world, _) = world_of("uninstall-done--darwin");
    let host = RunnerHost::default();
    let claim = claim_abort_id(&world.ctx.launch, APP).expect("the app is free");
    assert_eq!(
        uninstall(&world.ctx, &host, APP).await.unwrap_err(),
        "nile_uninstall:already-running"
    );
    assert_eq!(
        nile_import(&world.ctx, &host, APP, "/anywhere")
            .await
            .unwrap_err(),
        "nile_import:already-running"
    );
    assert!(world.runner.calls().is_empty(), "no nile run started");
    drop(claim);
    // The claim is released: the same op now runs.
    assert!(uninstall(&world.ctx, &host, APP).await.is_ok());
}

#[tokio::test]
async fn the_force_uninstall_op_drops_the_game_and_refuses_a_bad_app_name() {
    let (world, _) = world_of("force-uninstall--darwin");
    let answered = gamelib_nile::dispatch("nile_force_uninstall", &[json!(APP)], &world.ctx).await;
    assert_eq!(answered, Ok(Value::Null));
    let installed =
        std::fs::read_to_string(&world.ctx.paths.installed_json).expect("installed.json");
    assert_eq!(installed.trim(), "[]");
    for bad in [json!("-x"), json!(""), json!("a b")] {
        assert_eq!(
            gamelib_nile::dispatch("nile_force_uninstall", &[bad], &world.ctx).await,
            Err("nile_force_uninstall:bad-args".to_string())
        );
    }
}

#[tokio::test]
async fn the_import_and_uninstall_ops_refuse_arguments_that_would_misdirect_the_run() {
    let (world, _) = world_of("import-done--darwin");
    let host = json!({});
    for (op, args) in [
        ("nile_import", vec![json!("-x"), json!("/g"), host.clone()]),
        ("nile_import", vec![json!(APP), json!(""), host.clone()]),
        ("nile_import", vec![json!(APP), host.clone()]),
        ("nile_uninstall", vec![json!("--all"), host.clone()]),
        ("nile_uninstall", vec![json!(APP)]),
    ] {
        assert_eq!(
            gamelib_nile::dispatch(op, &args, &world.ctx).await,
            Err(format!("{op}:bad-args")),
            "{op} {args:?}"
        );
    }
    assert!(world.runner.calls().is_empty(), "no nile run started");
}

fn case_named(case_name: &str) -> (String, Value) {
    golden_cases("lifecycle")
        .into_iter()
        .find(|(n, _)| n == case_name)
        .unwrap_or_else(|| panic!("{case_name} is on disk"))
}

#[tokio::test]
async fn a_move_case_with_one_field_edited_fails_naming_the_case_and_the_field() {
    for case_name in [
        "move-unix--darwin",
        "move-windows--win32",
        "move-refused--linux",
        "move-error--darwin",
    ] {
        let (name, case) = case_named(case_name);
        let mut failing: BTreeMap<&str, Value> = BTreeMap::new();
        failing.insert(
            "result",
            edited(&case, |c| {
                c["result"]["returned"]["status"] = json!("abort")
            }),
        );
        failing.insert(
            "log",
            edited(&case, |c| c["log"][0] = json!("INFO Nile: x")),
        );
        failing.insert(
            "spawnCalls",
            edited(&case, |c| {
                if let Some(calls) = c["spawnCalls"].as_array_mut() {
                    calls.pop();
                    calls.push(json!({"command": "rm", "argv": ["-rf", "/x"]}));
                }
            }),
        );
        if case_name != "move-error--darwin" {
            failing.insert(
                "progress",
                edited(&case, |c| {
                    c["progress"][0]["progress"]["percent"] = json!(99)
                }),
            );
            failing.insert(
                "files.filesWritten",
                edited(&case, |c| c["files"]["filesWritten"] = json!({})),
            );
            failing.insert(
                "memory",
                edited(&case, |c| {
                    c["memory"]["library"][0]["install"]["install_path"] = json!("<HOME>/Elsewhere")
                }),
            );
        }
        // The unedited case replays, so an edit's failure is the edit's (WR-10).
        replay_case(&name, &case)
            .await
            .unwrap_or_else(|e| panic!("{name} unedited: {e}"));
        for (field, edit) in failing {
            let error = replay_case(&name, &edit)
                .await
                .expect_err("an edited case does not replay");
            // The failure names the case and the compared field the edit touched, not merely the case.
            let names = format!("{name}: {field}");
            assert!(error.starts_with(&names), "{name} {field}: {error}");
        }
    }
}

/// A destination in another store's install folder moves nothing, and the answer names that game.
#[tokio::test]
async fn a_move_into_another_games_install_moves_nothing_and_names_it() {
    let (name, case) = case_named("move-unix--darwin");
    let world = world(&name, &case, script_of(&name, &case).unwrap()).unwrap();
    let mover = mover_of(&case);
    let new_base = world.roots.expand(NEW_BASE);
    let inputs: MoveInputs = serde_json::from_value(json!({
        "knownInstalls": [{ "key": "gog:other", "path": new_base }],
        "knownTitles": { "gog:other": "Other Game" }
    }))
    .unwrap();
    let answer = nile_move_install(&world.ctx, APP, &new_base, &inputs, &mover)
        .await
        .unwrap()
        .to_value();
    assert_eq!(
        answer["error"],
        gamelib_launch::move_install::destination_inside(Some("Other Game"))
    );
    assert!(mover.calls().is_empty(), "no probe, no spawn, no delete");
}

#[tokio::test]
async fn a_move_without_a_census_moves_nothing_and_says_so() {
    let (name, case) = case_named("move-unix--darwin");
    let inputs = MoveInputs {
        known_installs: None,
        ..MoveInputs::empty()
    };
    let (world, mover, answer, before) = run_move(&name, &case, &inputs).await.expect("an answer");
    assert_eq!(
        answer,
        json!({ "status": "error", "error": gamelib_nile::game::move_install::NO_CENSUS })
    );
    assert!(mover.calls().is_empty(), "no probe, no spawn, no delete");
    assert!(
        world.recorder.frontend_on("progressUpdate").is_empty(),
        "nothing moved, so no progress"
    );
    assert_eq!(
        snapshot_files(&world.ctx.paths.nile_config),
        before,
        "the record still points at the old folder"
    );
    // A title with no install path answers the mover's own text, census or not.
    let (name, case) = case_named("move-no-install-path--darwin");
    let (_, mover, answer, _) = run_move(&name, &case, &inputs).await.expect("an answer");
    assert_eq!(answer["error"], "No install path found");
    assert!(mover.calls().is_empty());
}

#[tokio::test]
async fn the_callers_census_and_roots_and_the_crates_own_installs_reach_the_safety_request() {
    let (name, case) = case_named("move-unix--linux");
    let inputs: MoveInputs = serde_json::from_value(json!({
        "knownInstalls": [
            { "key": "gog:abc", "path": "/g/abc" },
            // The caller's Amazon entries are replaced by what the crate holds.
            { "key": "nile:stale", "path": "/stale" }
        ],
        "protectedRoots": ["/p/root"]
    }))
    .expect("inputs");
    let (_, mover, _, _) = run_move(&name, &case, &inputs).await.expect("an answer");
    let requests: Vec<Value> = mover
        .calls()
        .into_iter()
        .filter_map(|call| match call {
            MoveCall::Check(request) => Some(request),
            _ => None,
        })
        .collect();
    assert_eq!(requests.len(), 1, "one check of the old folder");
    let known: Vec<(String, String)> = requests[0]["knownInstalls"]
        .as_array()
        .expect("a list")
        .iter()
        .map(|k| {
            (
                k["key"].as_str().unwrap().to_string(),
                k["path"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(known.len(), 2, "{known:?}");
    assert_eq!(known[0], ("gog:abc".to_string(), "/g/abc".to_string()));
    assert_eq!(known[1].0, format!("nile:{APP}"));
    let roots = requests[0]["protectedRoots"].as_array().expect("roots");
    assert_eq!(
        roots[0], "/p/root",
        "the caller's roots come first, then the home floor"
    );
    assert!(roots.len() >= 8, "{roots:?}");
}

#[test]
fn the_lifecycle_modules_delete_and_rename_nothing_themselves() {
    // T-92.2-45: every move and delete goes through the launch mover and gamelib-safety. A planted call must be seen.
    fn offending(source: &str) -> usize {
        source
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .filter(|line| {
                [
                    "remove_dir_all",
                    "fs::rename",
                    "remove_file",
                    "remove_dir(",
                    "Command::new",
                ]
                .iter()
                .any(|needle| line.contains(needle))
            })
            .count()
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/game");
    for module in ["move_install.rs", "uninstall.rs", "import.rs"] {
        let source = std::fs::read_to_string(root.join(module)).expect("a module");
        assert_eq!(
            offending(&source),
            0,
            "{module} deletes or renames by itself"
        );
        let planted = format!("{source}\nfn x() {{ let _ = std::fs::remove_dir_all(\"/\"); }}\n");
        assert_eq!(
            offending(&planted),
            1,
            "the scan sees a planted delete in {module}"
        );
    }
}

#[tokio::test]
async fn a_move_of_an_app_in_flight_answers_already_running_and_moves_nothing() {
    let (name, case) = case_named("move-unix--darwin");
    let world = world(&name, &case, script_of(&name, &case).unwrap()).unwrap();
    let mover = mover_of(&case);
    let claim = claim_abort_id(&world.ctx.launch, APP).expect("the app is free");
    assert_eq!(
        nile_move_install(&world.ctx, APP, "/anywhere", &MoveInputs::empty(), &mover)
            .await
            .unwrap_err(),
        "nile_move_install:already-running"
    );
    assert!(mover.calls().is_empty());
    drop(claim);
}

#[tokio::test]
async fn the_move_op_refuses_arguments_that_would_misdirect_the_move() {
    let (name, case) = case_named("move-unix--darwin");
    let world = world(&name, &case, script_of(&name, &case).unwrap()).unwrap();
    for args in [
        vec![json!("-x"), json!("/n"), json!({})],
        vec![json!(APP), json!(""), json!({})],
        vec![json!(APP), json!("/n"), json!({ "knownInstall": [] })],
        vec![
            json!(APP),
            json!("/n"),
            json!({ "knownInstalls": [{ "key": "k" }] }),
        ],
        vec![json!(APP), json!("/n")],
        vec![json!(APP)],
    ] {
        assert_eq!(
            gamelib_nile::dispatch("nile_move_install", &args, &world.ctx).await,
            Err("nile_move_install:bad-args".to_string()),
            "{args:?}"
        );
    }
}

#[tokio::test]
async fn a_force_uninstall_keeps_the_other_amazon_games_installed() {
    let (world, _) = world_of("force-uninstall--darwin");
    let ctx = &world.ctx;
    std::fs::write(
        &ctx.paths.installed_json,
        json!([
            { "id": APP, "version": "1.0.0", "path": "/games/gone", "size": 1 },
            { "id": "other-app", "version": "1.0.0", "path": "/games/other", "size": 1 }
        ])
        .to_string(),
    )
    .unwrap();
    gamelib_nile::library::load::refresh_installed(ctx);

    force_uninstall(ctx, APP);

    let installed: Vec<String> = gamelib_nile::library::snapshot(ctx)
        .installed
        .iter()
        .map(|(id, _)| id.clone())
        .collect();
    assert_eq!(installed, ["other-app"], "only the removed game is gone");
}

#[tokio::test]
async fn a_move_after_a_force_uninstall_still_names_every_amazon_install() {
    // WR-01: a force-uninstall once left the in-memory installed map empty until the next refresh; the guard's Amazon part is read from installed.json, so the other installs (and the title's own record) still reach the safety check.
    let (name, case) = case_named("move-unix--linux");
    let world = world(&name, &case, script_of(&name, &case).unwrap()).unwrap();
    let mover = mover_of(&case);
    let paths = MovePaths::of(&world, false);
    force_uninstall(&world.ctx, "ghost-app");
    assert!(
        gamelib_nile::library::load::get_install_metadata(&world.ctx, APP).is_some(),
        "the title is still in installed.json"
    );
    nile_move_install(
        &world.ctx,
        APP,
        &paths.new_base,
        &MoveInputs::empty(),
        &mover,
    )
    .await
    .expect("an answer");
    let requests: Vec<Value> = mover
        .calls()
        .into_iter()
        .filter_map(|call| match call {
            MoveCall::Check(request) => Some(request),
            _ => None,
        })
        .collect();
    assert_eq!(requests.len(), 1, "one check of the old folder");
    let keys: Vec<&str> = requests[0]["knownInstalls"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(|k| k["key"].as_str())
        .collect();
    assert!(
        keys.contains(&format!("nile:{APP}").as_str()),
        "the Amazon installs come from installed.json, not the emptied map: {keys:?}"
    );
}
