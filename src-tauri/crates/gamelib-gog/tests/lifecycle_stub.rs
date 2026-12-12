//! The folder ops of the GOG lifecycle over the real guard (92-23, D-13, D-17): `gog_uninstall` removes through the production
//! seam (`LaunchMover` over `gamelib-safety`, no scripted answer), so what these tests prove is that the install folder, the
//! support folder and the manifest really leave the disk, that a refusal changes nothing, and that a null census refuses.
//!
//! The tracer is the 92-07 layout of a real capture (`layouts/uninstall-capture-title.json`): the tests seed the layout's `before`
//! under a fake profile, uninstall, and compare the disk with the layout's `after`.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::testing::RecordingEmitter;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::dispatch;
use gamelib_gog::library::overlay::refresh_installed;
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_gog::testing::fixtures_root;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::LaunchLogSink;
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
