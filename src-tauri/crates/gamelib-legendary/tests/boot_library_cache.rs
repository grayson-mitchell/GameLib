//! Boot and the Epic library (debug/epic-at-boot, the 2026-12-11 todos "Could not get game info for installed titles" and "the
//! mirror's full frame at READY carries games=0").
//!
//! Two questions, answered over the `account` seed of `golden/library_runner` (three titles the library loads: `OracleNormal`,
//! which is installed, `OracleSecond` and `OracleManaged`; two it skips on purpose: `OracleMod` and `UeNamespace`):
//!
//! - Which lookups miss at boot? None for a title the library loads: the init fills the account's names and `game_info` loads the
//!   file on a miss, so no refresh has to run first. The one expected miss is a title the account holds and the library skips, and a
//!   title the account does not hold is a miss with its own warning (and `getGameInfo` answers `null` before the lookup).
//! - Does a boot that cannot refresh still show the cached Epic titles? The renderer's Epic list is the `legendary_library` store
//!   (never the old mirror, which is gone), so the question is whether anything on a boot path empties that store. The init writes
//!   nothing to it, a skipped list (Epic offline) and a list that failed still rewrite it from the metadata files, and a run that could
//!   not start or a signed-out profile return before it is touched.
#![cfg(feature = "harness")]

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::game::game_view;
use gamelib_legendary::library;
use gamelib_legendary::runner::RunError;
use gamelib_legendary::stores;
use gamelib_legendary::testing::{
    golden_dir, RunnerScriptStep, ScriptedEpicStatus, ScriptedRunner,
};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use gamelib_testutil::{copy_tree, FakeHome};
use gamelib_wine::ctx::WineCtx;
use serde_json::json;

const LOADED: [&str; 3] = ["OracleNormal", "OracleSecond", "OracleManaged"];
const SKIPPED: [&str; 2] = ["OracleMod", "UeNamespace"];
const MISS_LINE: &str = "Could not get game info for";

#[derive(Default)]
struct Recorder {
    lines: Mutex<Vec<(Level, String)>>,
}

impl Recorder {
    fn lines(&self) -> Vec<(Level, String)> {
        self.lines.lock().unwrap().clone()
    }

    fn with(&self, needle: &str) -> Vec<String> {
        self.lines()
            .into_iter()
            .map(|(_, text)| text)
            .filter(|text| text.contains(needle))
            .collect()
    }
}

impl LaunchLogSink for Recorder {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }
    fn submit(&self, _batches: Vec<TargetBatch>) {}
    fn general(&self, _prefix: Prefix, level: Level, msg: &str) {
        self.lines.lock().unwrap().push((level, msg.to_string()));
    }
}

fn launch_ctx(root: &Path, recorder: Arc<Recorder>) -> Arc<LaunchCtx> {
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            EnginePlatform::Linux,
            EnginePaths {
                app_folder: root.to_path_buf(),
                user_data: root.join("userData"),
                tools_path: root.join("tools"),
                user_home: root.join("home"),
                temp: root.join("temp"),
            },
            Shutdown::new(),
        )
        .with_online(true),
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
        InfoPlatform::Linux,
        InfoPaths {
            app_folder: root.to_path_buf(),
            user_data: root.join("userData"),
            temp: root.join("temp"),
            public_dir: None,
        },
        "0.0.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(recorder))
}

struct Rig {
    _home: FakeHome,
    ctx: LegendaryCtx,
    recorder: Arc<Recorder>,
    runner: Arc<ScriptedRunner>,
}

/// A profile seeded from `golden/library_runner/seed/<seed>`, with the user's alternative binary set when `resolvable` (the scripted
/// runner never runs it, but the crate resolves it as it does the real one) and Epic's status page up or down.
fn rig(seed: &str, script: Vec<RunnerScriptStep>, epic_offline: bool, resolvable: bool) -> Rig {
    let home = FakeHome::new("legendary-boot-library-");
    let root = home.root().to_path_buf();
    if resolvable {
        std::fs::write(
            root.join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/opt/legendary/legendary" } })
                .to_string(),
        )
        .unwrap();
    }
    let recorder = Arc::new(Recorder::default());
    let paths = LegendaryPaths::derive(&root, &root.join("tools"), None);
    let runner = ScriptedRunner::new(script, Vec::new());
    let ctx = LegendaryCtx::new(
        launch_ctx(&root, recorder.clone()),
        paths,
        Platform::Linux,
        false,
    )
    .with_runner(runner.clone())
    .with_epic_status(ScriptedEpicStatus::new(epic_offline));
    let seed_dir = golden_dir("library_runner").join("seed").join(seed);
    assert!(seed_dir.is_dir(), "no seed {seed}");
    copy_tree(&seed_dir, &ctx.paths.config_dir);
    Rig {
        _home: home,
        ctx,
        recorder,
        runner,
    }
}

fn host() -> RunnerHost {
    serde_json::from_value(json!({ "env": {}, "path": "" })).unwrap()
}

/// `legendary list --third-party` the run would make; nothing scripts it, so a run of it is a miss of the scripted runner.
fn no_script() -> Vec<RunnerScriptStep> {
    Vec::new()
}

fn entry(app_name: &str) -> Json {
    Json::from(
        json!({ "app_name": app_name, "title": format!("{app_name} (cached)"), "runner": "legendary" }),
    )
}

fn names(games: &[Json]) -> BTreeSet<String> {
    games
        .iter()
        .filter_map(|game| match game {
            Json::Obj(fields) => match fields.get("app_name") {
                Some(Json::Str(name)) => Some(name.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn set_of(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_string()).collect()
}

/// The cached list a previous run left: the three titles the library loads, as a renderer would read them offline.
fn seed_cache(rig: &Rig) -> Vec<Json> {
    let cached: Vec<Json> = LOADED.iter().map(|name| entry(name)).collect();
    stores::set_library(&rig.ctx, cached.clone()).unwrap();
    cached
}

// ---------------------------------------------------------------------------------------------------------
// B: which lookups miss at boot
// ---------------------------------------------------------------------------------------------------------

#[test]
fn a_boot_without_a_refresh_finds_every_title_the_library_loads_and_writes_no_miss_line() {
    let rig = rig("account", no_script(), false, true);
    library::init(&rig.ctx);
    for app in LOADED {
        let info = library::game_info(&rig.ctx, app, false)
            .unwrap_or_else(|_| panic!("{app}: the file was read"));
        assert!(
            info.is_some(),
            "{app}: a title the library loads is found at boot"
        );
        let view = game_view(&rig.ctx, app).unwrap();
        assert_eq!(
            view.app_name, app,
            "{app}: the view is the entry, not the empty fallback"
        );
    }
    assert!(
        rig.recorder.with(MISS_LINE).is_empty(),
        "{:?}",
        rig.recorder.lines()
    );
    assert!(
        rig.recorder.with("was not found in library").is_empty(),
        "{:?}",
        rig.recorder.lines()
    );
}

#[test]
fn the_installed_title_is_found_with_its_install_path_before_any_refresh() {
    let rig = rig("account", no_script(), false, true);
    library::init(&rig.ctx);
    let view = game_view(&rig.ctx, "OracleNormal").unwrap();
    assert_eq!(view.app_name, "OracleNormal");
    assert!(
        view.install_path
            .as_deref()
            .is_some_and(|path| !path.is_empty()),
        "an installed title carries its path at boot: {:?}",
        view.install_path
    );
    assert!(rig.recorder.with(MISS_LINE).is_empty());
}

#[test]
fn a_title_the_account_holds_and_the_library_skips_is_the_one_expected_miss() {
    let rig = rig("account", no_script(), false, true);
    library::init(&rig.ctx);
    for app in SKIPPED {
        assert!(
            library::game_info(&rig.ctx, app, false).unwrap().is_none(),
            "{app}: skipped on purpose (a mod, an Unreal Engine namespace)"
        );
        let view = game_view(&rig.ctx, app).unwrap();
        assert_eq!(view.app_name, "", "{app}: the empty fallback");
        let lines = rig.recorder.with(&format!("{MISS_LINE} {app},"));
        assert_eq!(lines.len(), 1, "{app}: exactly one miss line: {lines:?}");
    }
    // The account holds both names, so the lookup is not the "not in the account" miss.
    assert!(rig.recorder.with("was not found in library").is_empty());
}

#[test]
fn a_title_the_account_does_not_hold_is_the_other_miss_and_says_so() {
    let rig = rig("account", no_script(), false, true);
    library::init(&rig.ctx);
    assert!(library::game_info(&rig.ctx, "NotInTheAccount", false)
        .unwrap()
        .is_none());
    assert_eq!(
        rig.recorder
            .with("Requested game NotInTheAccount was not found in library")
            .len(),
        1
    );
}

#[test]
fn a_lookup_before_the_init_has_read_the_account_misses_and_one_after_it_hits() {
    // The boot order the 2026-12-11 log showed: a lookup that runs before `load_games_in_account` has filled the names. The
    // native `getGameInfo` answers `null` for it (its `has_game` fast path, no line); here the crate's own lookup is shown to hit as
    // soon as the init has run, with no refresh in between.
    let rig = rig("account", no_script(), false, true);
    assert!(library::game_info(&rig.ctx, "OracleNormal", false)
        .unwrap()
        .is_none());
    library::init(&rig.ctx);
    assert!(library::game_info(&rig.ctx, "OracleNormal", false)
        .unwrap()
        .is_some());
}

// ---------------------------------------------------------------------------------------------------------
// C: a boot that cannot refresh still shows the cached Epic titles
// ---------------------------------------------------------------------------------------------------------

#[test]
fn an_offline_boot_init_leaves_the_cached_library_untouched() {
    let rig = rig("account", no_script(), true, true);
    let cached = seed_cache(&rig);
    library::init(&rig.ctx);
    assert_eq!(stores::get_library(&rig.ctx), cached);
    // The state a refresh would have filled is empty, which is why the old mirror's frame said games=0: the list a renderer shows is
    // the store, and the init did not touch it.
    assert!(library::games_list(&rig.ctx).is_empty());
}

#[tokio::test]
async fn an_offline_refresh_runs_no_list_and_keeps_every_cached_title() {
    let rig = rig("account", no_script(), true, true);
    seed_cache(&rig);
    library::refresh(&rig.ctx, &host()).await.unwrap();
    assert!(
        rig.runner.calls().is_empty(),
        "Epic is offline: no `legendary list`"
    );
    assert_eq!(names(&stores::get_library(&rig.ctx)), set_of(&LOADED));
    assert_eq!(
        rig.recorder
            .with("Epic is Offline right now, cannot update game list!")
            .len(),
        1
    );
}

#[tokio::test]
async fn a_list_that_failed_still_leaves_the_cached_titles_in_the_store() {
    // Online, but the list run fails (here: the scripted runner has no answer for it, as an expired token or a dead network would).
    let rig = rig("account", no_script(), false, true);
    seed_cache(&rig);
    library::refresh(&rig.ctx, &host()).await.unwrap();
    assert_eq!(
        rig.runner.misses().len(),
        1,
        "the list run was made and failed"
    );
    assert_eq!(names(&stores::get_library(&rig.ctx)), set_of(&LOADED));
    assert!(!rig.recorder.with("Failed to refresh library").is_empty());
}

#[tokio::test]
async fn an_offline_refresh_fills_an_empty_or_stale_cache_from_the_metadata_files() {
    // A cache the refresh has to change: empty (a first boot after a cache clear), and one holding a title the account no longer has. The
    // set that ends up in the store is what the metadata files say, offline as well as online, so an offline boot is never left
    // with fewer titles than the disk holds.
    for stale in [Vec::new(), vec![entry("GoneFromTheAccount")]] {
        let rig = rig("account", no_script(), true, true);
        if !stale.is_empty() {
            stores::set_library(&rig.ctx, stale).unwrap();
        }
        assert_ne!(names(&stores::get_library(&rig.ctx)), set_of(&LOADED));
        library::refresh(&rig.ctx, &host()).await.unwrap();
        assert!(
            rig.runner.calls().is_empty(),
            "Epic is offline: no `legendary list`"
        );
        assert_eq!(names(&stores::get_library(&rig.ctx)), set_of(&LOADED));
    }
}

#[tokio::test]
async fn a_signed_out_refresh_returns_before_the_store_is_touched() {
    let rig = rig("logged-out", no_script(), false, true);
    let cached = seed_cache(&rig);
    library::refresh(&rig.ctx, &host()).await.unwrap();
    assert!(rig.runner.calls().is_empty());
    assert_eq!(stores::get_library(&rig.ctx), cached);
}

#[tokio::test]
async fn a_run_that_cannot_start_ends_the_refresh_before_the_store_is_touched() {
    // No `altLegendaryBin` and no bundled binary under the fake profile: the runner cannot be resolved.
    let rig = rig("account", no_script(), false, false);
    let cached = seed_cache(&rig);
    let err = library::refresh(&rig.ctx, &host()).await.unwrap_err();
    assert!(matches!(err, RunError::Binary(_)), "{err:?}");
    assert_eq!(stores::get_library(&rig.ctx), cached);
}
