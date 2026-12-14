//! The folder ops of the GOG lifecycle over the real guard (92-23, D-13, D-17): `gog_uninstall` removes through the production
//! seam (`LaunchMover` over `gamelib-safety`, no scripted answer), so what these tests prove is that the install folder, the
//! support folder and the manifest really leave the disk, that a refusal changes nothing, and that a null census refuses.
//!
//! The tracer is the 92-07 layout of a real capture (`layouts/uninstall-capture-title.json`): the tests seed the layout's `before`
//! under a fake profile, uninstall, and compare the disk with the layout's `after`.
//!
//! Repair, import and move run beside them: a repair over the real stub process (the branch password appears in its argv only
//! after `--password`, and an abort id ends a held run), an import over a scripted runner (another product's folder is refused
//! before any write; a re-import keeps what the previous record held), and the record of a new install path.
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
    join_path, run_abort, ExecResult, RunnerCallArgs, RunnerHost,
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
struct Lines(std::sync::Mutex<Vec<String>>);

impl LaunchLogSink for Lines {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }

    fn submit(&self, _batches: Vec<TargetBatch>) {}

    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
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
