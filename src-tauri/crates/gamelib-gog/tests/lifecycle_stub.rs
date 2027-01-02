//! The folder ops of the GOG lifecycle over the real guard (92-23, D-13, D-17): `gog_uninstall` removes through the production
//! seam (`LaunchMover` over `gamelib-safety`, no scripted answer), so what these tests prove is that the install folder, the
//! support folder and the manifest really leave the disk, that a refusal changes nothing, and that a null census refuses.
//!
//! The tracer is the 92-07 layout of a real capture (`layouts/uninstall-capture-title.json`): the tests seed the layout's `before`
//! under a fake profile, uninstall, and compare the disk with the layout's `after`.
//!
//! Repair, import and move run beside them: a repair over the real stub process (the branch password appears in its argv only
//! after `--password`, and an abort id ends a held run), an import over a scripted runner (another product's folder is refused
//! before any write; a re-import keeps what the previous record held), and the record of a new install path, both the function
//! a move uses and `gog_change_install_path`, which records only a folder that is shown to be the game's own.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::testing::RecordingEmitter;
use gamelib_gog::command::Secret;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::dispatch;
use gamelib_gog::game::move_install::{record_install_path, RecordFailure};
use gamelib_gog::library::branches::set_branch_password;
use gamelib_gog::library::install_info::install_info_key;
use gamelib_gog::library::overlay::refresh_installed;
use gamelib_gog::runner::{CallRunnerSeam, GogRunner, SeamFuture};
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_gog::testing::fixtures_root;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{
    claim_abort_id, join_path, run_abort, ExecResult, RunnerCallArgs, RunnerHost,
};
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

const APP: &str = "1313144493";
const FOLDER: &str = "Hero_of_the_Kingdom_TLT3.app";
const TITLE: &str = "Capture Title";

/// Collects the lines the ops log.
#[derive(Default)]
struct Lines(std::sync::Mutex<Vec<String>>, OnLine);

/// Run once, at the first line that contains the text.
type OnLine = std::sync::Mutex<Option<(&'static str, Box<dyn FnOnce() + Send>)>>;

impl LaunchLogSink for Lines {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }

    fn submit(&self, _batches: Vec<TargetBatch>) {}

    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        let hook = {
            let mut armed = self.1.lock().unwrap();
            match armed.as_ref() {
                Some((text, _)) if msg.contains(*text) => armed.take(),
                _ => None,
            }
        };
        if let Some((_, run)) = hook {
            run();
        }
        self.0
            .lock()
            .unwrap()
            .push(format!("{} {}: {msg}", prefix.as_str(), level.as_str()));
    }
}

struct World {
    home: FakeHome,
    ctx: GogCtx,
    emitter: Arc<RecordingEmitter>,
    lines: Arc<Lines>,
}

fn world() -> World {
    let home = FakeHome::new("gog-lifecycle-");
    let root = home.root().to_path_buf();
    // The user's alternative binary: what `getGOGdlBin` reads first (a scripted runner stands in for the run itself).
    std::fs::write(
        root.join("config.json"),
        json!({ "version": "v0", "defaultSettings": { "altGogdlBin": common::STUB } }).to_string(),
    )
    .unwrap();
    let emitter = Arc::new(RecordingEmitter::new());
    let lines = Arc::new(Lines::default());
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            EnginePlatform::Mac,
            EnginePaths {
                app_folder: root.clone(),
                user_data: root.clone(),
                tools_path: root.join("tools"),
                user_home: root.join("home"),
                temp: root.join("temp"),
            },
            Shutdown::new(),
        )
        .with_online(true)
        .with_emitter(emitter.clone()),
    );
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        None,
        "https://relay.test",
        "1.2.3",
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), root.join("runtimes")));
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        InfoPlatform::Mac,
        InfoPaths {
            app_folder: root.clone(),
            user_data: root.clone(),
            temp: root.join("temp"),
            public_dir: None,
        },
        "0.11.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    let launch =
        Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(lines.clone()));
    let ctx = GogCtx::new(
        launch,
        GogPaths::derive(&root, &root, &root.join("tools")),
        Platform::Mac,
    );
    World {
        home,
        ctx,
        emitter,
        lines,
    }
}

impl World {
    fn install_path(&self) -> PathBuf {
        self.home.root().join("home/Games").join(FOLDER)
    }

    /// The record of the capture title installed under [`World::install_path`].
    fn installed_record(&self) -> Value {
        json!({
            "platform": "osx",
            "executable": "",
            "install_path": self.install_path().to_string_lossy(),
            "install_size": "1 GB",
            "is_dlc": false,
            "version": "1.0.12",
            "appName": APP,
            "installedDLCs": [],
            "language": "en-US",
            "buildId": "59717408887793011",
            "versionEtag": "\"db527b50f7c94def6a59731f9d671e2e\"",
            "pinnedVersion": false
        })
    }

    /// The capture title in the library (with the cloud-save templates when asked for).
    fn seed_library(&self, save_templates: Option<Value>) {
        let mut entry = json!({
            "runner": "gog",
            "app_name": APP,
            "title": TITLE,
            "art_cover": "",
            "art_square": "",
            "folder_name": FOLDER,
            "install": {},
            "is_installed": false,
            "canRunOffline": false
        });
        if let Some(templates) = save_templates {
            entry["gog_save_location"] = templates;
        }
        cache(&self.ctx, GogCache::Library)
            .unwrap()
            .set("games", Json::from(json!([entry])))
            .unwrap();
    }

    /// The capture title installed: its record, its library entry (with `saves` as a cloud-save template when asked for) and
    /// the library refreshed.
    fn seed_record(&self, save_templates: Option<Value>) {
        store(&self.ctx, GogStore::Installed)
            .unwrap()
            .set("installed", Json::from(json!([self.installed_record()])))
            .unwrap();
        self.seed_library(save_templates);
        refresh_installed(&self.ctx);
    }

    fn write(&self, path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn installed_count(&self) -> usize {
        match store(&self.ctx, GogStore::Installed)
            .unwrap()
            .get("installed")
        {
            Some(Json::Arr(list)) => list.len(),
            _ => 0,
        }
    }

    fn pushed(&self, channel: &str) -> Vec<Value> {
        self.emitter
            .pushed()
            .into_iter()
            .filter(|(name, _)| name == channel)
            .map(|(_, args)| args[0].clone())
            .collect()
    }

    fn logged(&self) -> String {
        self.lines.0.lock().unwrap().join("\n")
    }
}

fn host() -> Value {
    json!({ "env": {}, "path": "" })
}

fn uninstall_args(removal: Value) -> [Value; 4] {
    [json!(APP), json!({}), removal, host()]
}

fn census(known: Value) -> Value {
    json!({ "knownInstalls": known, "protectedRoots": [], "knownTitles": {} })
}

/// The 92-07 layout: the files of a real capture's install and gogdl config folder, before and after an uninstall.
fn layout() -> Value {
    let path = fixtures_root().join("layouts/uninstall-capture-title.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Seeds the layout's `before` and returns the files it wrote, as paths.
fn seed_layout(world: &World, entries: &Value) -> Vec<PathBuf> {
    let mut written = Vec::new();
    for entry in entries.as_array().unwrap() {
        let root = match entry["root"].as_str().unwrap() {
            "install" => world.install_path(),
            _ => world.ctx.paths.gogdl_config_path.clone(),
        };
        let path = root.join(entry["path"].as_str().unwrap());
        world.write(&path, "x");
        written.push(path);
    }
    written
}

/// The tracer: a real guarded uninstall of the replayed layout removes the layout's before-minus-after set and the entry, and
/// pushes the game to the library.
#[tokio::test]
async fn tracer_uninstall_removes_the_layouts_set_and_the_entry_and_pushes_the_game() {
    let world = world();
    world.seed_record(None);
    let layout = layout();
    let written = seed_layout(&world, &layout["before"]);
    // The layout's `after` is empty: everything seeded is to go.
    assert_eq!(layout["after"], json!([]));

    let answer = dispatch(
        "gog_uninstall",
        &uninstall_args(census(json!([]))),
        &world.ctx,
    )
    .await;

    assert_eq!(
        answer,
        Ok(json!({ "stdout": "", "stderr": "" })),
        "{}",
        world.logged()
    );
    let removed = written.iter().filter(|path| !path.exists()).count();
    assert_eq!(removed, written.len(), "every file of the layout went");
    assert!(
        !world.install_path().exists(),
        "the install folder is gone with them"
    );
    let installed = world.installed_count();
    let pushed = world.pushed("pushGameToLibrary");
    println!(
        "tracer uninstall removed={removed} installed={installed} pushed={}",
        pushed.len()
    );
    assert_eq!(installed, 0);
    assert_eq!(pushed.len(), 1);
    assert_eq!(pushed[0]["app_name"], APP);
    assert_eq!(pushed[0]["is_installed"], false);
    assert_eq!(pushed[0]["install"], json!({ "is_dlc": false }));
}

/// Another game's install finishes while this one is being removed: its record is there afterwards.
#[tokio::test]
async fn an_uninstall_keeps_the_record_of_a_game_installed_meanwhile() {
    let world = world();
    world.seed_record(None);
    seed_layout(&world, &layout()["before"]);
    let root = world.home.root().to_path_buf();
    let other = GogCtx::new(
        world.ctx.launch.clone(),
        GogPaths::derive(&root, &root, &root.join("tools")),
        Platform::Mac,
    );
    let mine = world.installed_record();
    let install_other = move || {
        let records = json!([mine, { "appName": "1207658924", "install_path": "/games/other" }]);
        store(&other, GogStore::Installed)
            .unwrap()
            .set("installed", Json::from(records))
            .unwrap();
    };
    *world.lines.1.lock().unwrap() = Some(("Removing <path>", Box::new(install_other)));

    let args = uninstall_args(census(json!([])));
    let answer = dispatch("gog_uninstall", &args, &world.ctx).await;

    assert_eq!(answer, Ok(json!({ "stdout": "", "stderr": "" })));
    assert!(world.lines.1.lock().unwrap().is_none(), "the hook ran");
    let left = store(&world.ctx, GogStore::Installed)
        .unwrap()
        .get("installed")
        .unwrap()
        .to_value();
    assert_eq!(left.as_array().unwrap().len(), 1, "{left}");
    assert_eq!(left[0]["appName"], "1207658924");
}

/// A census with another game's install inside this one refuses before anything runs: nothing is removed, the record stays,
/// and the notice names the other game.
#[tokio::test]
async fn a_nested_known_install_is_refused_and_nothing_changes() {
    let world = world();
    world.seed_record(None);
    let written = seed_layout(&world, &layout()["before"]);
    let inner = world.install_path().join("Contents");
    let removal = json!({
        "knownInstalls": [{ "key": "legendary:other", "path": inner.to_string_lossy() }],
        "protectedRoots": [],
        "knownTitles": { "legendary:other": "Other Game" }
    });

    let answer = dispatch("gog_uninstall", &uninstall_args(removal), &world.ctx)
        .await
        .unwrap();

    assert_eq!(answer["refused"], true);
    assert_eq!(answer["stderr"], "nested-known-install");
    assert!(
        written.iter().all(|path| path.exists()),
        "nothing was removed"
    );
    assert_eq!(world.installed_count(), 1);
    let notices = world.pushed("removalRefusedNotice");
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0]["outcome"], "refused");
    assert_eq!(notices[0]["otherTitle"], "Other Game");
    assert_eq!(notices[0]["title"], TITLE);
    assert!(world.pushed("pushGameToLibrary").is_empty());
}

/// A census that could not be read (`knownInstalls: null`) is never "no known installs": the guard answers unknown and the
/// uninstall refuses.
#[tokio::test]
async fn a_census_that_could_not_be_read_refuses_the_uninstall() {
    let world = world();
    world.seed_record(None);
    let written = seed_layout(&world, &layout()["before"]);

    let answer = dispatch(
        "gog_uninstall",
        &uninstall_args(census(Value::Null)),
        &world.ctx,
    )
    .await
    .unwrap();

    assert_eq!(answer["refused"], true);
    assert_eq!(answer["stderr"], "known-installs-unreadable");
    assert!(written.iter().all(|path| path.exists()));
    assert_eq!(world.installed_count(), 1);
}

/// A save folder inside the install folder, named by the library entry's cloud-save template, is kept: the delete goes around
/// it, and the record still goes.
#[tokio::test]
async fn a_save_folder_inside_the_install_is_kept_around() {
    let world = world();
    world.seed_record(Some(
        json!([{ "name": "Saves", "location": "<?INSTALL?>/saves" }]),
    ));
    let install = world.install_path();
    world.write(&install.join("Contents/Info.plist"), "plist");
    world.write(&install.join("data/a.bin"), "a");
    world.write(&install.join("saves/slot1.sav"), "save");

    let answer = dispatch(
        "gog_uninstall",
        &uninstall_args(census(json!([]))),
        &world.ctx,
    )
    .await;

    assert_eq!(
        answer,
        Ok(json!({ "stdout": "", "stderr": "" })),
        "{}",
        world.logged()
    );
    assert!(install.join("saves/slot1.sav").exists(), "the save stayed");
    assert!(!install.join("Contents").exists());
    assert!(!install.join("data").exists());
    assert_eq!(world.installed_count(), 0);
    assert!(
        world
            .logged()
            .contains("Kept 1 save folder(s) inside the install folder"),
        "{}",
        world.logged()
    );
}

/// No log line of an uninstall names a seeded path (`gog-uninstall-logs-name-no-path`): not the install folder, not the profile,
/// not a kept save folder.
#[tokio::test]
async fn no_uninstall_log_line_names_a_seeded_path() {
    let world = world();
    world.seed_record(Some(
        json!([{ "name": "Saves", "location": "<?INSTALL?>/saves" }]),
    ));
    let install = world.install_path();
    world.write(&install.join("data/a.bin"), "a");
    world.write(&install.join("saves/slot1.sav"), "save");

    let answer = dispatch(
        "gog_uninstall",
        &uninstall_args(census(json!([]))),
        &world.ctx,
    )
    .await;

    assert_eq!(answer, Ok(json!({ "stdout": "", "stderr": "" })));
    let logged = world.logged();
    assert!(logged.contains("Removing <path>"), "{logged}");
    for seeded in [
        install.to_string_lossy().into_owned(),
        world.home.root().to_string_lossy().into_owned(),
        "slot1.sav".to_string(),
        FOLDER.to_string(),
    ] {
        assert!(
            !logged.contains(&seeded),
            "{seeded} is in the log: {logged}"
        );
    }
}

/// An uninstall of a game that is not installed is the op's fixed failure, with nothing joined to a path; bad arguments are the
/// fixed `bad-args`.
#[tokio::test]
async fn an_app_that_is_not_installed_and_bad_arguments_answer_their_fixed_texts() {
    let world = world();
    let answer = dispatch(
        "gog_uninstall",
        &uninstall_args(census(json!([]))),
        &world.ctx,
    )
    .await;
    assert_eq!(answer, Err("gog_uninstall:failed".to_string()));

    for args in [
        vec![json!(APP)],
        vec![json!("../x"), json!({}), census(json!([])), host()],
        vec![json!(APP), json!({ "other": 1 }), census(json!([])), host()],
    ] {
        let answer = dispatch("gog_uninstall", &args, &world.ctx).await;
        assert_eq!(answer, Err("gog_uninstall:bad-args".to_string()));
    }
    let answer = dispatch("gog_force_uninstall", &[json!("../x")], &world.ctx).await;
    assert_eq!(answer, Err("gog_force_uninstall:bad-args".to_string()));
}

/// Force-uninstall drops only the entry: every file stays, the renderer is told, and the answer is nothing.
#[tokio::test]
async fn force_uninstall_drops_the_entry_and_keeps_every_file() {
    let world = world();
    world.seed_record(None);
    let written = seed_layout(&world, &layout()["before"]);

    let answer = dispatch("gog_force_uninstall", &[json!(APP)], &world.ctx).await;

    assert_eq!(answer, Ok(Value::Null));
    assert_eq!(world.installed_count(), 0);
    assert!(
        written.iter().all(|path| path.exists()),
        "no file was removed"
    );
    let pushed = world.pushed("pushGameToLibrary");
    assert_eq!(pushed.len(), 1);
    assert_eq!(pushed[0]["is_installed"], false);
}

// ---------------------------------------------------------------------------------------------------------
// A scripted runner: the answers of a flow whose gogdl output the test dictates
// ---------------------------------------------------------------------------------------------------------

/// The credentials gogdl prints for `auth`.
const AUTH: &str = r#"{"access_token":"t","expires_in":3600,"token_type":"bearer","scope":"","session_id":"s","refresh_token":"r","user_id":"u","loginType":0}"#;

fn answered(stdout: &str) -> ExecResult {
    ExecResult {
        stdout: stdout.to_string(),
        stderr: String::new(),
        full_command: String::new(),
        error: None,
        abort: None,
    }
}

fn failed(error: &str) -> ExecResult {
    ExecResult {
        error: Some(error.to_string()),
        stderr: error.to_string(),
        ..answered("")
    }
}

/// Answers each run from a queue and keeps the gogdl subcommand of every run.
struct Scripted {
    answers: Mutex<VecDeque<ExecResult>>,
    seen: Mutex<Vec<String>>,
}

impl Scripted {
    fn new(answers: Vec<ExecResult>) -> Arc<Scripted> {
        Arc::new(Scripted {
            answers: Mutex::new(answers.into()),
            seen: Mutex::new(Vec::new()),
        })
    }

    fn subcommands(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

impl GogRunner for Scripted {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        _host: &'a RunnerHost,
        _sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            self.seen
                .lock()
                .unwrap()
                .push(args.command_parts.get(2).cloned().unwrap_or_default());
            self.answers
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| failed("no scripted answer"))
        })
    }
}

fn import_args(world: &World) -> [Value; 3] {
    let folder = world.home.root().join("imports/Capture Title");
    [json!(APP), json!(folder.to_string_lossy()), host()]
}

// ---------------------------------------------------------------------------------------------------------
// Repair
// ---------------------------------------------------------------------------------------------------------

/// A game with no credentials answers the TS text and runs no repair.
#[tokio::test]
async fn a_repair_with_no_credentials_answers_the_ts_text_with_no_run() {
    let world = world();
    world.seed_record(None);
    let runner = Scripted::new(vec![failed("Process exited with code 1")]);
    let ctx = world.ctx.clone().with_runner(runner.clone());

    let answer = dispatch("gog_repair", &[json!(APP), host()], &ctx).await;

    assert_eq!(
        answer,
        Ok(json!({ "stderr": "Unable to repair game, no credentials", "stdout": "" }))
    );
    assert_eq!(runner.subcommands(), ["auth"], "no repair was run");
}

/// Answers `auth` from the real transcript and runs everything else for real (the stub).
struct AuthThenStub {
    real: CallRunnerSeam,
}

impl GogRunner for AuthThenStub {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        if args.command_parts.get(2).map(String::as_str) == Some("auth") {
            return Box::pin(async { answered(AUTH) });
        }
        self.real.run(args, host, sink)
    }
}

/// A rig whose gogdl is the stub, with the capture title installed under it.
fn stub_world() -> (common::Rig, Arc<common::RecordingLog>) {
    let (rig, log) = common::Rig::logged();
    let ctx = &rig.ctx;
    let install_path = rig.home.root().join("Games").join(FOLDER);
    let record = json!({
        "platform": "osx", "executable": "", "install_path": install_path.to_string_lossy(),
        "install_size": "1 GB", "is_dlc": false, "version": "1.0.12", "appName": APP,
        "installedDLCs": [], "language": "en-US", "buildId": "59717408887793011"
    });
    store(ctx, GogStore::Installed)
        .unwrap()
        .set("installed", Json::from(json!([record])))
        .unwrap();
    let entry = Json::from(json!({
        "runner": "gog", "app_name": APP, "title": TITLE, "art_cover": "", "art_square": "",
        "folder_name": FOLDER, "install": {}, "is_installed": false, "canRunOffline": false
    }));
    cache(ctx, GogCache::Library)
        .unwrap()
        .set("games", Json::Arr(vec![entry]))
        .unwrap();
    refresh_installed(ctx);
    (rig, log)
}

/// The stored branch password reaches gogdl in its argv after `--password` and appears nowhere else: not in the answer, not in
/// a log line (T-92-127).
#[tokio::test]
async fn the_branch_password_appears_only_after_the_password_flag() {
    const PASSWORD: &str = "pw-PLANTED-23";
    let (rig, log) = stub_world();
    let ctx = rig.ctx.clone().with_runner(Arc::new(AuthThenStub {
        real: CallRunnerSeam::new(rig.ctx.launch.clone()),
    }));
    set_branch_password(&ctx, APP, &Secret::new(PASSWORD));
    let case = common::transcript("repair-capture-title");

    let answer = dispatch("gog_repair", &[json!(APP), rig.host(&case)], &ctx)
        .await
        .unwrap();

    assert!(answer.get("error").is_none(), "{answer}");
    let record = rig.recorded();
    let argv: Vec<&str> = record["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|word| word.as_str().unwrap())
        .collect();
    assert_eq!(argv[2], "repair");
    let at = argv
        .iter()
        .position(|w| *w == "--password")
        .expect("the flag");
    assert_eq!(argv[at + 1], PASSWORD, "the password follows its flag");
    assert_eq!(
        argv.iter().filter(|w| w.contains(PASSWORD)).count(),
        1,
        "the password is in one word of the argv"
    );
    assert!(!answer.to_string().contains(PASSWORD), "{answer}");
    assert!(!log.all().join("\n").contains(PASSWORD));
}

/// A repair held in flight is ended by its abort id: the answer is the run's abort and no process is left.
#[tokio::test]
async fn an_abort_id_ends_a_held_repair_and_leaves_no_process() {
    let (rig, _log) = stub_world();
    let ctx = rig.ctx.clone().with_runner(Arc::new(AuthThenStub {
        real: CallRunnerSeam::new(rig.ctx.launch.clone()),
    }));
    let case = rig.tmp.path().join("held-repair");
    std::fs::create_dir_all(&case).unwrap();
    std::fs::copy(
        common::transcript("repair-capture-title").join("chunks.json"),
        case.join("chunks.json"),
    )
    .unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "hold": true, "exit": { "code": 0, "signal": null } }).to_string(),
    )
    .unwrap();
    let args = [json!(APP), rig.host(&case)];

    let repair = dispatch("gog_repair", &args, &ctx);
    let driver = async {
        let waited = Instant::now();
        while rig.spawn_count() < 1 {
            assert!(waited.elapsed() < Duration::from_secs(30), "no stub");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let pid = rig.spawned_pids()[0];
        assert!(common::pid_alive(pid));
        assert!(
            run_abort(&ctx.launch, APP),
            "the run answers to its app name"
        );
        pid
    };
    let (answer, pid) = tokio::join!(repair, driver);

    assert_eq!(answer.unwrap()["abort"], true);
    let waited = Instant::now();
    while common::pid_alive(pid) {
        assert!(
            waited.elapsed() < Duration::from_secs(5),
            "the stub outlived the abort"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// ---------------------------------------------------------------------------------------------------------
// The details read of the game page
// ---------------------------------------------------------------------------------------------------------

/// An uninstall that starts while the game page's `gogdl info` still runs is run, not refused. The read ends after it and is
/// answered, and what it keeps says nothing of the install that is gone.
#[tokio::test]
async fn an_uninstall_during_the_details_read_is_run() {
    let (rig, _log) = stub_world();
    let ctx = &rig.ctx;
    store(ctx, GogStore::Config)
        .unwrap()
        .set("isLoggedIn", Json::Bool(true))
        .unwrap();
    // With a save location stored, the read asks GOG for none.
    let mut games = cache(ctx, GogCache::Library)
        .unwrap()
        .get_opt("games")
        .unwrap()
        .to_value();
    games[0]["gog_save_location"] = json!([{ "name": "saves", "location": "<?INSTALL?>/saves" }]);
    cache(ctx, GogCache::Library)
        .unwrap()
        .set("games", Json::from(games))
        .unwrap();
    let install_path = rig.home.root().join("Games").join(FOLDER);
    std::fs::create_dir_all(&install_path).unwrap();
    std::fs::write(install_path.join("game.bin"), "x").unwrap();

    let details = json!({
        "size": { "*": { "download_size": 2048, "disk_size": 4096 } },
        "languages": ["en-US"], "folder_name": FOLDER, "buildId": "2", "versionName": "2.0"
    });
    let case = common::scripted_case(rig.tmp.path(), "info", &details.to_string(), "", 0);
    let release = rig.tmp.path().join("release");
    std::fs::write(
        case.join("meta.json"),
        json!({ "waitFor": release.to_string_lossy(), "exit": { "code": 0, "signal": null } })
            .to_string(),
    )
    .unwrap();
    let host = rig.host(&case);
    let info_args = [json!(APP), json!("windows"), Value::Null, host.clone()];

    let info = dispatch("gog_install_info", &info_args, ctx);
    let driver = async {
        let waited = Instant::now();
        while rig.spawn_count() < 1 {
            assert!(waited.elapsed() < Duration::from_secs(30), "no stub");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let args = [json!(APP), json!({}), census(json!([])), host.clone()];
        let gone = dispatch("gog_uninstall", &args, ctx).await;
        let still_read = common::pid_alive(rig.spawned_pids()[0]);
        std::fs::write(&release, "go").unwrap();
        (gone, still_read)
    };
    let (answer, (gone, still_read)) = tokio::join!(info, driver);

    assert_eq!(gone, Ok(json!({ "stdout": "", "stderr": "" })));
    assert!(still_read, "the read still ran when the uninstall ended");
    assert!(!install_path.exists());
    assert_eq!(answer.unwrap()["manifest"]["download_size"], 2048);
    let installed = store(ctx, GogStore::Installed).unwrap().get("installed");
    assert_eq!(installed.unwrap().to_value(), json!([]));
    let kept = cache(ctx, GogCache::InstallInfo)
        .unwrap()
        .get_opt(&install_info_key(APP, "windows", "null", None))
        .expect("the read is cached")
        .to_value();
    assert_eq!(
        kept["game"]["buildId"], "2",
        "GOG's build, not the record's"
    );
    assert!(kept["game"].get("install").is_none(), "{kept}");
    let game = dispatch("gog_game_info", &[json!(APP)], ctx).await.unwrap();
    assert_eq!(game["is_installed"], false);
    assert!(game["install"].get("install_path").is_none(), "{game}");
}

// ---------------------------------------------------------------------------------------------------------
// Import
// ---------------------------------------------------------------------------------------------------------

/// A folder that holds another GOG product answers the TS refusal before anything is written.
#[tokio::test]
async fn an_import_of_another_products_folder_is_refused_before_any_write() {
    let world = world();
    world.seed_library(None);
    let other = r#"{"appName":"9999999999","buildId":"1","platform":"osx","installedLanguage":"en-US","dlcs":[],"versionName":"1"}"#;
    let runner = Scripted::new(vec![answered(other)]);
    let ctx = world.ctx.clone().with_runner(runner.clone());

    let answer = dispatch("gog_import", &import_args(&world), &ctx)
        .await
        .unwrap();

    assert_eq!(
        answer["error"],
        "Refusing to import: the chosen folder contains GOG product 9999999999, but the selected game is 1313144493"
    );
    assert_eq!(answer["stdout"], other, "the run's own answer stays");
    assert_eq!(world.installed_count(), 0, "no record was written");
    assert!(world.pushed("pushGameToLibrary").is_empty());
    assert_eq!(runner.subcommands(), ["import"]);
}

/// A relative folder, or one with a dot segment, is the fixed `bad-args` and no run is made.
#[tokio::test]
async fn an_import_folder_that_is_not_a_plain_absolute_path_is_refused_with_no_run() {
    let world = world();
    world.seed_library(None);
    let runner = Scripted::new(Vec::new());
    let ctx = world.ctx.clone().with_runner(runner.clone());
    for folder in ["imports/game", "/tmp/../etc"] {
        let answer = dispatch("gog_import", &[json!(APP), json!(folder), host()], &ctx).await;
        assert_eq!(answer, Err("gog_import:bad-args".to_string()), "{folder}");
    }
    assert!(runner.subcommands().is_empty());
}

/// A re-import keeps the fields of the previous record that the import does not set, and the import's own fields win.
#[tokio::test]
async fn a_reimport_keeps_the_previous_records_other_fields() {
    let world = world();
    world.seed_record(None);
    // The install info is cached and the gogdl manifest exists, so the import makes only its own run.
    cache(&world.ctx, GogCache::InstallInfo)
        .unwrap()
        .set(
            &install_info_key(APP, "windows", "null", None),
            Json::from(json!({
                "game": { "app_name": APP, "version": "2.0", "buildId": "2" },
                "manifest": { "disk_size": 1_048_576 }
            })),
        )
        .unwrap();
    world.write(&world.ctx.paths.manifests_dir.join(APP), "{}");
    let data = r#"{"appName":"1313144493","buildId":"2","platform":"osx","installedLanguage":"de-DE","dlcs":["111"],"versionName":"2.0"}"#;
    let runner = Scripted::new(vec![answered(data)]);
    let ctx = world.ctx.clone().with_runner(runner.clone());
    let args = import_args(&world);
    let folder = args[1].as_str().unwrap().to_string();

    let answer = dispatch("gog_import", &args, &ctx).await.unwrap();

    assert!(answer.get("error").is_none(), "{answer}");
    let list = match store(&ctx, GogStore::Installed).unwrap().get("installed") {
        Some(Json::Arr(list)) => list,
        other => panic!("{other:?}"),
    };
    assert_eq!(list.len(), 1, "the entry is replaced, not duplicated");
    let record = list[0].to_value();
    assert_eq!(record["install_path"], folder.as_str());
    assert_eq!(record["executable"], folder.as_str());
    assert_eq!(record["buildId"], "2");
    assert_eq!(record["language"], "de-DE");
    assert_eq!(record["installedDLCs"], json!(["111"]));
    assert_eq!(record["installedWithDLCs"], true);
    assert_eq!(record["install_size"], "1 MiB");
    assert_eq!(
        record["versionEtag"], "\"db527b50f7c94def6a59731f9d671e2e\"",
        "a field the import does not own survives"
    );
    assert_eq!(record["pinnedVersion"], false);
    let pushed = world.pushed("pushGameToLibrary");
    assert_eq!(pushed.len(), 1);
    assert_eq!(pushed[0]["is_installed"], true);
    assert_eq!(pushed[0]["install"]["install_path"], folder.as_str());
}

// ---------------------------------------------------------------------------------------------------------
// Move: the record of a new install path
// ---------------------------------------------------------------------------------------------------------

/// A Mac install whose new path does not end with the game's folder name gets it appended; one that does is recorded as it is.
#[test]
fn a_mac_install_path_is_completed_with_the_folder_name_only_when_it_lacks_it() {
    let world = world();
    world.seed_record(None);
    let parent = world.home.root().join("moved");
    let recorded = |world: &World| -> String {
        match store(&world.ctx, GogStore::Installed)
            .unwrap()
            .get("installed")
        {
            Some(Json::Arr(list)) => list[0].to_value()["install_path"]
                .as_str()
                .unwrap()
                .to_string(),
            other => panic!("{other:?}"),
        }
    };

    assert_eq!(
        record_install_path(&world.ctx, APP, &parent.to_string_lossy()),
        Ok(())
    );
    // The same `join_path(windows_paths, ..)` the production completes the path with; a Mac context joins with `/` on any host.
    assert_eq!(
        recorded(&world),
        join_path(false, &parent.to_string_lossy(), FOLDER)
    );

    let whole = world.home.root().join("again").join(FOLDER);
    assert_eq!(
        record_install_path(&world.ctx, APP, &whole.to_string_lossy()),
        Ok(())
    );
    assert_eq!(recorded(&world), whole.to_string_lossy());
}

/// A game the library does not hold, or the installed list does not hold, is a failure the caller can read, and nothing is written.
#[test]
fn recording_a_path_for_an_unknown_or_uninstalled_game_fails_and_writes_nothing() {
    let world = world();
    assert_eq!(
        record_install_path(&world.ctx, APP, "/elsewhere"),
        Err(RecordFailure::NoGameData)
    );
    world.seed_library(None);
    assert_eq!(
        record_install_path(&world.ctx, APP, "/elsewhere"),
        Err(RecordFailure::NotInstalled)
    );
    assert_eq!(world.installed_count(), 0);
}

// ---------------------------------------------------------------------------------------------------------
// `gog_change_install_path`: the path of a game the user moved by hand (quick 261227-hqf)
// ---------------------------------------------------------------------------------------------------------

const CHANGE: &str = "gog_change_install_path";
/// The library's folder name of a game seeded as a Windows build.
const WIN_FOLDER: &str = "Capture Title";

/// The install path a snapshot holds for the one installed game.
fn snapshot_path(snapshot: &Value) -> Value {
    assert_eq!(snapshot["installed"][0]["appName"], APP, "{snapshot}");
    snapshot["installed"][0]["info"]["install_path"].clone()
}

fn rejected(code: &str) -> Result<Value, String> {
    Err(format!("{CHANGE}:{code}"))
}

impl World {
    /// A real folder under the profile, with one file in it.
    fn folder(&self, relative: &str) -> PathBuf {
        let path = self.home.root().join(relative);
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("game.dat"), "data").unwrap();
        path
    }

    /// Writes this game's GOG file into `folder`.
    fn mark(&self, folder: &Path, app: &str) {
        self.write(&folder.join(format!("goggame-{app}.info")), "{}");
    }

    /// Writes this game's GOG file into the Mac bundle `folder`.
    fn mark_mac(&self, folder: &Path) {
        self.mark(&folder.join("Contents").join("Resources"), APP);
    }

    /// The game installed as a `platform` build recorded at `installed_at`, its library entry naming `folder_name`.
    fn seed_game(&self, platform: &str, folder_name: &str, installed_at: &Path) {
        let mut record = self.installed_record();
        record["platform"] = json!(platform);
        record["install_path"] = json!(installed_at.to_string_lossy());
        store(&self.ctx, GogStore::Installed)
            .unwrap()
            .set("installed", Json::from(json!([record])))
            .unwrap();
        cache(&self.ctx, GogCache::Library)
            .unwrap()
            .set(
                "games",
                Json::from(json!([{
                    "runner": "gog",
                    "app_name": APP,
                    "title": TITLE,
                    "art_cover": "",
                    "art_square": "",
                    "folder_name": folder_name,
                    "install": {},
                    "is_installed": false,
                    "canRunOffline": false
                }])),
            )
            .unwrap();
        refresh_installed(&self.ctx);
    }

    async fn change(&self, path: &Path) -> Result<Value, String> {
        dispatch(
            CHANGE,
            &[json!(APP), json!(path.to_string_lossy())],
            &self.ctx,
        )
        .await
    }

    /// The bytes of `installed.json`: what a refusal must leave as it was.
    fn installed_bytes(&self) -> Vec<u8> {
        std::fs::read(&self.ctx.paths.installed_json).unwrap()
    }

    /// The path `installed.json` holds, read from disk: what a restart reads.
    fn path_on_disk(&self) -> String {
        let file: Value = serde_json::from_slice(&self.installed_bytes()).unwrap();
        file["installed"][0]["install_path"]
            .as_str()
            .unwrap()
            .to_string()
    }

    async fn snapshot(&self) -> Value {
        dispatch("gog_library_snapshot", &[], &self.ctx)
            .await
            .unwrap()
    }

    fn log_lines(&self) -> Vec<String> {
        self.lines.0.lock().unwrap().clone()
    }

    /// No line holds a path of this profile.
    fn assert_no_path_is_logged(&self) {
        let root = self.home.root().to_string_lossy().into_owned();
        for line in self.log_lines() {
            assert!(!line.contains(&root), "{line}");
        }
    }

    /// The change is refused because `path` is not the game's own folder, and nothing is written.
    async fn assert_not_the_game_folder(&self, path: &Path) {
        let before = self.installed_bytes();
        assert_eq!(
            self.change(path).await,
            rejected("not-the-game-folder"),
            "{}",
            path.display()
        );
        assert_eq!(self.installed_bytes(), before, "{}", path.display());
    }
}

/// The path of a Mac game, chosen as the folder that holds it, is completed with the game's folder name and recorded in
/// `installed.json` and in the snapshot; the game is no longer missing its folder.
#[tokio::test]
async fn a_changed_path_is_recorded_and_the_game_leaves_the_missing_folders() {
    let world = world();
    world.seed_record(None);
    let before = world.snapshot().await;
    assert_eq!(before["missingInstallFolders"], json!([APP]));
    let game = world.folder(&format!("moved/{FOLDER}"));
    world.mark_mac(&game);
    let parent = world.home.root().join("moved");

    assert_eq!(world.change(&parent).await, Ok(Value::Null));

    let want = join_path(false, &parent.to_string_lossy(), FOLDER);
    assert_eq!(world.path_on_disk(), want);
    let after = world.snapshot().await;
    assert_eq!(snapshot_path(&after), want.as_str());
    assert!(after["rev"].as_u64() > before["rev"].as_u64(), "{after}");
    assert_eq!(after["missingInstallFolders"], json!([]));
    world.assert_no_path_is_logged();
}

/// A path that already ends with the folder name is recorded as it is.
#[tokio::test]
async fn a_path_that_ends_with_the_folder_name_is_recorded_as_it_is() {
    let world = world();
    world.seed_record(None);
    let game = world.folder(&format!("moved/{FOLDER}"));
    world.mark_mac(&game);

    assert_eq!(world.change(&game).await, Ok(Value::Null));

    assert_eq!(world.path_on_disk(), game.to_string_lossy());
}

#[tokio::test]
async fn a_game_not_in_the_library_or_not_installed_is_rejected_and_nothing_is_written() {
    let world = world();
    let game = world.folder(&format!("moved/{FOLDER}"));

    assert_eq!(world.change(&game).await, rejected("not-in-library"));
    world.seed_library(None);
    assert_eq!(world.change(&game).await, rejected("not-installed"));

    assert_eq!(world.installed_count(), 0);
    assert!(!world.ctx.paths.installed_json.exists());
    world.assert_no_path_is_logged();
}

/// `installed.json` refuses the write (it is a folder now): the op rejects, and the store, the snapshot and its `rev` keep
/// the old path.
#[tokio::test]
async fn a_write_installed_json_refuses_is_rejected_and_the_old_path_stays() {
    let world = world();
    world.seed_record(None);
    let before = world.snapshot().await;
    world.mark_mac(&world.folder(&format!("moved/{FOLDER}")));
    let blocked = &world.ctx.paths.installed_json;
    std::fs::remove_file(blocked).unwrap();
    std::fs::create_dir(blocked).unwrap();
    std::fs::write(blocked.join("in-the-way"), "x").unwrap();

    let answer = world.change(&world.home.root().join("moved")).await;

    assert_eq!(answer, rejected("write-failed"));
    let old = world.install_path().to_string_lossy().into_owned();
    let stored = store(&world.ctx, GogStore::Installed)
        .unwrap()
        .get("installed")
        .unwrap()
        .to_value();
    assert_eq!(stored[0]["install_path"], old.as_str());
    let after = world.snapshot().await;
    assert_eq!(snapshot_path(&after), old.as_str());
    assert_eq!(after["rev"], before["rev"]);
    let warnings = world
        .log_lines()
        .iter()
        .filter(|line| line.contains("could not be saved"))
        .count();
    assert_eq!(warnings, 1, "{:?}", world.log_lines());
    world.assert_no_path_is_logged();
}

#[tokio::test]
async fn bad_arguments_to_a_path_change_are_the_fixed_text_and_write_nothing() {
    let world = world();
    world.seed_record(None);
    let before = world.installed_bytes();
    let good = world.folder(&format!("moved/{FOLDER}"));
    let good = good.to_string_lossy().into_owned();
    let dotted = format!("{good}/../{FOLDER}");
    let nul = format!("{good}\0");
    let cases: Vec<Vec<Value>> = vec![
        vec![json!(APP), json!(format!("moved/{FOLDER}"))],
        vec![json!(APP), json!(dotted)],
        vec![json!(APP), json!(nul)],
        vec![json!(APP), json!("")],
        vec![json!("../x"), json!(good)],
        vec![json!(APP)],
        vec![],
        vec![json!(APP), json!(good), json!("more")],
        vec![json!(APP), json!(7)],
        vec![json!(7), json!(good)],
        vec![json!({ "appName": APP, "newPath": good })],
    ];
    for args in cases {
        assert_eq!(
            dispatch(CHANGE, &args, &world.ctx).await,
            rejected("bad-args"),
            "{args:?}"
        );
    }
    assert_eq!(world.installed_bytes(), before);
}

/// A game that is being installed, moved or updated keeps its path: the app's abort claim is taken.
#[tokio::test]
async fn a_path_change_of_an_app_in_flight_is_refused() {
    let world = world();
    world.seed_record(None);
    let before = world.installed_bytes();
    let game = world.folder(&format!("moved/{FOLDER}"));
    world.mark_mac(&game);
    let claim = claim_abort_id(&world.ctx.launch, APP).unwrap();

    assert_eq!(world.change(&game).await, rejected("already-running"));
    assert_eq!(world.installed_bytes(), before);

    drop(claim);
    assert_eq!(world.change(&game).await, Ok(Value::Null));
}

/// The library entry has no folder name until the install info was read: a folder with the game's marker is still recorded,
/// and one without it is not.
#[tokio::test]
async fn a_library_entry_with_no_folder_name_is_recorded_on_the_marker_alone() {
    let world = world();
    let old = world.home.root().join("old/Renamed By Hand");
    world.seed_game("windows", "", &old);
    let game = world.folder("new/Renamed By Hand");

    world.assert_not_the_game_folder(&game).await;
    world.mark(&game, APP);
    assert_eq!(world.change(&game).await, Ok(Value::Null));
    assert_eq!(world.path_on_disk(), game.to_string_lossy());
}

/// A Mac game with no folder name is completed with the last part of the recorded path, and needs the marker.
#[tokio::test]
async fn a_mac_path_with_no_folder_name_is_completed_from_the_recorded_path() {
    let world = world();
    world.seed_game("osx", "", &world.home.root().join("old").join(FOLDER));
    let game = world.folder(&format!("new/{FOLDER}"));
    let parent = world.home.root().join("new");

    world.assert_not_the_game_folder(&parent).await;
    world.mark(&game.join("Contents").join("Resources"), APP);
    assert_eq!(world.change(&parent).await, Ok(Value::Null));
    assert_eq!(
        world.path_on_disk(),
        join_path(false, &parent.to_string_lossy(), FOLDER)
    );
}

/// A Mac path is completed, so a folder that does not hold the game is refused.
#[tokio::test]
async fn a_mac_folder_that_does_not_hold_the_game_is_refused() {
    let world = world();
    world.seed_record(None);
    let elsewhere = world.folder("Downloads");

    world.assert_not_the_game_folder(&elsewhere).await;
}

/// The folder above the game's is never recorded, whatever it is called: `gog_uninstall` would delete everything in it.
#[tokio::test]
async fn the_folder_above_the_game_is_refused_and_installed_json_is_as_it_was() {
    let world = world();
    world.seed_game("windows", WIN_FOLDER, &world.home.root().join("old/x"));

    // A shared folder that holds the game and another file.
    let shared = world.folder("Games");
    world.folder(&format!("Games/{WIN_FOLDER}"));
    world.assert_not_the_game_folder(&shared).await;

    // A parent that bears the game's folder name, over a game with no marker and over one with it.
    let outer = world.folder(&format!("Store/{WIN_FOLDER}"));
    let inner = world.folder(&format!("Store/{WIN_FOLDER}/{WIN_FOLDER}"));
    world.assert_not_the_game_folder(&outer).await;
    world.mark(&inner, APP);
    world.assert_not_the_game_folder(&outer).await;

    // A Linux build keeps its files in `game`; a Windows game folder the user renamed to that does not make the folder above
    // it the game's.
    let holder = world.folder("Disk");
    let renamed = world.folder("Disk/game");
    world.mark(&renamed, APP);
    world.assert_not_the_game_folder(&holder).await;

    assert!(
        world.log_lines().contains(
            &"Gog WARNING: The chosen folder is not this game's own folder; the install path was not changed"
                .to_string()
        ),
        "{:?}",
        world.log_lines()
    );
    world.assert_no_path_is_logged();
}

#[tokio::test]
async fn a_path_that_is_no_folder_of_the_game_is_refused() {
    let world = world();
    world.seed_game("windows", WIN_FOLDER, &world.home.root().join("old/x"));

    let file = world.home.root().join(WIN_FOLDER);
    world.write(&file, "a file with the game's folder name");
    world.assert_not_the_game_folder(&file).await;
    world
        .assert_not_the_game_folder(&world.home.root().join("gone").join(WIN_FOLDER))
        .await;
    // A drive root is not absolute once its separator is trimmed, so only the unix root reaches the folder check.
    #[cfg(unix)]
    world.assert_not_the_game_folder(Path::new("/")).await;

    // The right name, but the folder holds another GOG game.
    let other = world.folder(&format!("other/{WIN_FOLDER}"));
    world.mark(&other, "9999999999");
    world.assert_not_the_game_folder(&other).await;
}

/// This game's marker is enough, under GOG's folder name or any other.
#[tokio::test]
async fn a_moved_folder_and_a_renamed_one_with_the_marker_are_recorded() {
    let world = world();
    world.seed_game("windows", WIN_FOLDER, &world.home.root().join("old/x"));

    let moved = world.folder(&format!("disk/{WIN_FOLDER}"));
    world.mark(&moved, APP);
    assert_eq!(world.change(&moved).await, Ok(Value::Null));
    assert_eq!(world.path_on_disk(), moved.to_string_lossy());

    let renamed = world.folder("disk/My copy");
    world.mark(&renamed, APP);
    assert_eq!(world.change(&renamed).await, Ok(Value::Null));
    assert_eq!(world.path_on_disk(), renamed.to_string_lossy());
    world.assert_no_path_is_logged();
}

/// The folder name is compared as the target platform compares paths: any case on Windows and macOS, the exact case on Linux.
#[tokio::test]
async fn the_folder_name_folds_case_except_on_linux() {
    let world = world();
    world.seed_game("linux", WIN_FOLDER, &world.home.root().join("old/x"));
    let lowered = world.folder("disk/capture title");
    world.gameinfo(&lowered, None);

    let mut linux = world.ctx.clone();
    linux.platform = Platform::Linux;
    let args = [json!(APP), json!(lowered.to_string_lossy())];
    assert_eq!(
        dispatch(CHANGE, &args, &linux).await,
        rejected("not-the-game-folder")
    );
    assert_eq!(world.change(&lowered).await, Ok(Value::Null));
}

// ---------------------------------------------------------------------------------------------------------
// The own-folder rule, each refused and each accepted shape through the op (quick 261227-hqf)
// ---------------------------------------------------------------------------------------------------------

/// Another GOG game.
const OTHER_APP: &str = "9999999999";
/// A DLC of the capture title.
const DLC_APP: &str = "1555555555";

/// A Linux installer's `gameinfo`: the short old form (no id) when `app` is `None`.
fn gameinfo_text(app: Option<&str>) -> String {
    match app {
        Some(app) => format!("{TITLE}\n1.0\n2.0\nen-US\n{app}\n{app}\n57000000000000001\n"),
        None => format!("{TITLE}\n1.0\n"),
    }
}

impl World {
    /// The game installed as a `platform` build, its recorded folder `old/x` on disk, its library folder `WIN_FOLDER`. A
    /// Linux build runs on a Linux host, which compares names exactly.
    fn seed_build(&mut self, platform: &str) {
        if platform == "linux" {
            self.ctx.platform = Platform::Linux;
        }
        let old = self.folder("old/x");
        self.seed_game(platform, WIN_FOLDER, &old);
    }

    /// The GOG file of the DLC `dlc` of the game `root`, as gogdl reads it (`rootGameId`).
    fn mark_dlc(&self, folder: &Path, dlc: &str, root: &str) {
        self.write(
            &folder.join(format!("goggame-{dlc}.info")),
            &json!({ "gameId": dlc, "rootGameId": root, "name": "Extra" }).to_string(),
        );
    }

    fn gameinfo(&self, folder: &Path, app: Option<&str>) {
        self.write(&folder.join("gameinfo"), &gameinfo_text(app));
    }

    async fn assert_recorded(&self, path: &Path) {
        assert_eq!(
            self.change(path).await,
            Ok(Value::Null),
            "{}",
            path.display()
        );
        assert_eq!(self.path_on_disk(), path.to_string_lossy());
    }

    /// Picks `picked`, then uninstalls through the real guard. `beside`, a file that is not the game's, must survive, and
    /// the pick must have been refused.
    async fn assert_refused_and_uninstall_spares(&self, picked: &Path, beside: &Path) {
        let answer = self.change(picked).await;
        let removed = dispatch(
            "gog_uninstall",
            &uninstall_args(census(json!([]))),
            &self.ctx,
        )
        .await
        .unwrap();
        assert!(
            beside.is_file(),
            "{} was deleted after {answer:?}",
            beside.display()
        );
        assert_eq!(answer, rejected("not-the-game-folder"));
        assert_eq!(removed, json!({ "stdout": "", "stderr": "" }));
        assert_eq!(self.installed_count(), 0);
    }
}

/// The verifier's first probe: this game's GOG file lies loose in a shared folder, above the real game folder.
#[tokio::test]
async fn a_parent_with_a_loose_file_of_this_game_is_refused_and_uninstall_spares_it() {
    let mut world = world();
    world.seed_build("windows");
    let shared = world.folder("Games");
    let precious = shared.join("precious.txt");
    world.write(&precious, "mine");
    world.mark(&shared, APP);
    world.mark(&world.folder(&format!("Games/{WIN_FOLDER}")), APP);

    world
        .assert_refused_and_uninstall_spares(&shared, &precious)
        .await;
}

/// The verifier's second probe: a shared folder with this game's file, another game's file and another game's subfolder.
#[tokio::test]
async fn a_shared_folder_with_another_games_folder_is_refused_and_uninstall_spares_it() {
    let mut world = world();
    world.seed_build("windows");
    let shared = world.folder("Games");
    let precious = shared.join("precious.txt");
    world.write(&precious, "mine");
    world.mark(&shared, APP);
    world.mark(&shared, OTHER_APP);
    world.mark(&world.folder("Games/Other Game"), OTHER_APP);

    world
        .assert_refused_and_uninstall_spares(&shared, &precious)
        .await;
}

/// Other games' files lie loose beside this game's, with no subfolder to give the shared folder away: a game file of
/// another game's own, one that cannot be read as GOG's, and another game's `gameinfo`.
#[tokio::test]
async fn a_folder_with_another_games_loose_file_is_refused_and_uninstall_spares_it() {
    let loose: [(&str, String); 4] = [
        (
            "goggame-9999999999.info",
            json!({ "gameId": OTHER_APP, "rootGameId": OTHER_APP }).to_string(),
        ),
        ("goggame-9999999999.info", "{}".to_string()),
        ("goggame-9999999999.info", "not json".to_string()),
        ("gameinfo", gameinfo_text(Some(OTHER_APP))),
    ];
    for (name, text) in loose {
        let mut world = world();
        world.seed_build("windows");
        let shared = world.folder("Games");
        world.mark(&shared, APP);
        let beside = shared.join(name);
        world.write(&beside, &text);

        world
            .assert_refused_and_uninstall_spares(&shared, &beside)
            .await;
    }
}

/// The verifier's parent named like the game, over a renamed game folder with no GOG file, on each kind of build.
#[tokio::test]
async fn a_parent_named_like_the_game_over_an_unmarked_folder_is_refused_and_uninstall_spares_it() {
    for platform in ["windows", "linux"] {
        let mut world = world();
        world.seed_build(platform);
        let outer = world.folder(&format!("Store/{WIN_FOLDER}"));
        let precious = outer.join("precious.txt");
        world.write(&precious, "mine");
        world.folder(&format!("Store/{WIN_FOLDER}/renamed by hand"));

        world
            .assert_refused_and_uninstall_spares(&outer, &precious)
            .await;
    }
}

/// A direct subfolder that holds a GOG file of any game, this one included, makes the picked folder a parent, although
/// this game's file is in it.
#[tokio::test]
async fn a_folder_with_a_game_in_a_subfolder_is_refused() {
    let files: [(&str, String); 7] = [
        ("goggame-1313144493.info", "{}".to_string()),
        ("goggame-9999999999.info", "{}".to_string()),
        (
            "Contents/Resources/goggame-9999999999.info",
            "{}".to_string(),
        ),
        ("game/goggame-1313144493.info", "{}".to_string()),
        ("gameinfo", gameinfo_text(Some(OTHER_APP))),
        ("gameinfo", gameinfo_text(Some(APP))),
        // A short one names no game, but it is still an install.
        ("gameinfo", gameinfo_text(None)),
    ];
    for (name, text) in files {
        let mut world = world();
        world.seed_build("windows");
        let shared = world.folder("Games");
        world.mark(&shared, APP);
        let inner = world.folder("Games/renamed by hand");
        world.write(&inner.join(name), &text);

        world.assert_not_the_game_folder(&shared).await;
    }
}

/// A subfolder that cannot be listed may hold anything, and so may one whose GOG places cannot.
#[cfg(unix)]
#[tokio::test]
async fn a_folder_with_a_subfolder_that_cannot_be_read_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let set = |path: &Path, mode| {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap()
    };
    for locked in ["closed", "open/game"] {
        let mut world = world();
        world.seed_build("windows");
        let folder = world.folder("Games");
        world.mark(&folder, APP);
        let locked = world.folder(&format!("Games/{locked}"));
        set(&locked, 0o000);
        // A privileged user lists it all the same, and then there is nothing to test.
        let listed = std::fs::read_dir(&locked).is_ok();
        let answer = world.change(&folder).await;
        set(&locked, 0o700);

        assert!(
            listed || answer == rejected("not-the-game-folder"),
            "{}: {answer:?}",
            locked.display()
        );
    }
}

/// A DLC's own GOG file lies beside the game's in a real install: it names the game as its root.
#[tokio::test]
async fn a_folder_with_the_games_file_and_its_dlcs_is_recorded() {
    let mut world = world();
    world.seed_build("windows");
    let game = world.folder("disk/My copy");
    world.mark(&game, APP);
    world.mark_dlc(&game, DLC_APP, APP);
    world.mark_dlc(&game, "1666666666", APP);
    world.folder("disk/My copy/data");

    world.assert_recorded(&game).await;
}

/// A DLC's file is no evidence of its own.
#[tokio::test]
async fn a_folder_with_only_a_dlcs_file_is_refused() {
    let mut world = world();
    world.seed_build("windows");
    let folder = world.folder(&format!("disk/{WIN_FOLDER}"));
    world.mark_dlc(&folder, DLC_APP, APP);

    world.assert_not_the_game_folder(&folder).await;
}

/// Real games have an inner folder with their own name: with this game's file in the picked folder it is no reason to
/// refuse.
#[tokio::test]
async fn a_marked_game_with_an_inner_folder_of_its_own_name_is_recorded() {
    let mut world = world();
    world.seed_build("windows");
    let game = world.folder(&format!("disk/{WIN_FOLDER}"));
    world.mark(&game, APP);
    world.folder(&format!("disk/{WIN_FOLDER}/{WIN_FOLDER}"));

    world.assert_recorded(&game).await;
}

/// With no GOG file that names the game, a Windows or a Mac folder is refused, whatever it is called.
#[tokio::test]
async fn an_unmarked_windows_or_mac_folder_is_refused() {
    for (platform, name) in [("windows", WIN_FOLDER), ("osx", WIN_FOLDER)] {
        let mut world = world();
        world.seed_build(platform);
        let folder = world.folder(&format!("disk/{name}"));
        world.assert_not_the_game_folder(&folder).await;
        // The short `gameinfo` is a Linux build's form only.
        world.gameinfo(&folder, None);
        world.assert_not_the_game_folder(&folder).await;
    }
}

/// With no GOG file that names the game, a Linux build's folder is taken on its short `gameinfo` and the library's folder
/// name together, and only when nothing in it looks like the game below it.
#[tokio::test]
async fn an_unmarked_linux_folder_needs_a_gameinfo_the_name_and_no_game_below_it() {
    let mut world = world();
    world.seed_build("linux");

    let bare = world.folder(&format!("bare/{WIN_FOLDER}"));
    world.assert_not_the_game_folder(&bare).await;

    let renamed = world.folder("disk/My copy");
    world.gameinfo(&renamed, None);
    world.assert_not_the_game_folder(&renamed).await;

    let outer = world.folder(&format!("outer/{WIN_FOLDER}"));
    world.gameinfo(&outer, None);
    world.folder(&format!("outer/{WIN_FOLDER}/{WIN_FOLDER}"));
    world.assert_not_the_game_folder(&outer).await;

    let game = world.folder(&format!("good/{WIN_FOLDER}"));
    world.gameinfo(&game, None);
    world.folder(&format!("good/{WIN_FOLDER}/game"));
    world.folder(&format!("good/{WIN_FOLDER}/support"));
    world.assert_recorded(&game).await;
}

/// A whole Linux install: `gameinfo` in the folder, the game's and a DLC's files in `game`.
#[tokio::test]
async fn a_linux_install_is_recorded_under_any_name() {
    let mut world = world();
    world.seed_build("linux");
    let root = world.folder("disk/My copy");
    world.gameinfo(&root, Some(APP));
    let inner = world.folder("disk/My copy/game");
    world.mark(&inner, APP);
    world.mark_dlc(&inner, DLC_APP, APP);
    world.folder("disk/My copy/support");

    world.assert_recorded(&root).await;
}

/// The `game` folder of a Linux install is part of it, never the install, although this game's file is in it.
#[tokio::test]
async fn the_game_folder_of_a_linux_install_is_refused() {
    for id in [Some(APP), None] {
        let mut world = world();
        world.seed_build("linux");
        let root = world.folder(&format!("disk/{WIN_FOLDER}"));
        world.gameinfo(&root, id);
        let inner = world.folder(&format!("disk/{WIN_FOLDER}/game"));
        world.mark(&inner, APP);

        world.assert_not_the_game_folder(&inner).await;
        world.assert_recorded(&root).await;
    }
}

/// The `game` folder of a Linux install, moved out on its own, does not make the folder it lies in the install: that one has
/// neither of the installer's files. With either of them beside `game`, it is the install.
#[tokio::test]
async fn a_folder_with_only_the_game_folder_of_a_linux_install_is_refused() {
    let mut world = world();
    world.seed_build("linux");
    let shared = world.folder("Games");
    std::fs::write(shared.join("precious.txt"), "keep").unwrap();
    let inner = world.folder("Games/game");
    world.mark(&inner, APP);
    world.assert_not_the_game_folder(&shared).await;

    let root = world.folder("disk/My copy");
    std::fs::write(root.join("start.sh"), "#!/bin/sh").unwrap();
    let inner = world.folder("disk/My copy/game");
    world.mark(&inner, APP);
    world.assert_recorded(&root).await;
}

/// A picked path that is itself a link is refused, with and without a trailing separator: uninstall would only unlink it,
/// and the kept saves would be looked for in what it points at. A link further up the path is followed.
#[cfg(unix)]
#[tokio::test]
async fn a_picked_link_is_refused_and_a_link_above_the_folder_is_not() {
    use std::os::unix::fs::symlink;
    for platform in ["windows", "linux"] {
        let mut world = world();
        world.seed_build(platform);
        let game = world.folder(&format!("disk/{WIN_FOLDER}"));
        world.mark(&game, APP);
        let link = world.home.root().join("link to it");
        symlink(&game, &link).unwrap();

        world.assert_not_the_game_folder(&link).await;
        let trailing = PathBuf::from(format!("{}/", link.display()));
        world.assert_not_the_game_folder(&trailing).await;

        let above = world.home.root().join("disk link");
        symlink(world.home.root().join("disk"), &above).unwrap();
        world.assert_recorded(&above.join(WIN_FOLDER)).await;
    }
}

/// A Mac folder that differs from GOG's name in case only is not completed with the name again.
#[tokio::test]
async fn a_mac_folder_that_differs_in_case_only_is_not_completed_again() {
    let world = world();
    world.seed_record(None);
    let game = world.folder(&format!("moved/{}", FOLDER.to_lowercase()));
    world.mark(&game.join("Contents").join("Resources"), APP);

    world.assert_recorded(&game).await;
}
