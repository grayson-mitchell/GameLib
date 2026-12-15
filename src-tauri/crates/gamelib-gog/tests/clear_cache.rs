//! `gog_clear_cache` (92.1-02, D-12, the 92-20 `clearCache` owed line): the four gog caches emptied in one op, the installed games'
//! library entries written back when asked, idempotent, strict in its argument, and counted by the refresh's clear generation (that
//! last contract is held where the refresh seam lives: `refresh_flight.rs`).
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::sync::Arc;

use common::{launch_ctx_timed, RecordingLog};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::testing::FixedClock;
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::library::clear_cache::clear_cache;
use gamelib_gog::stores::{cache, store, GogCache, GogStore};
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_store::json::Json;
use gamelib_testutil::FakeHome;
use serde_json::{json, Value};

/// 2026-12-12T00:00:00Z.
const START_MS: u64 = 1_796_947_200_000;

struct Fixture {
    /// Held so the sandbox lives as long as the fixture; read only by the unix permission test below.
    #[cfg_attr(not(unix), allow(dead_code))]
    home: FakeHome,
    log: Arc<RecordingLog>,
    ctx: GogCtx,
}

fn fixture() -> Fixture {
    let home = FakeHome::new("gog-clear-cache-");
    let root = home.root().to_path_buf();
    let log = Arc::new(RecordingLog::default());
    let sink: Arc<dyn LaunchLogSink> = log.clone();
    let launch = launch_ctx_timed(
        &root,
        &root,
        Shutdown::new(),
        Some(sink),
        None,
        Arc::new(FixedClock::new(START_MS)),
    );
    let ctx = GogCtx::new(
        launch,
        GogPaths::derive(&root, &root, &root.join("tools")),
        Platform::Linux,
    );
    Fixture { home, log, ctx }
}

fn game(app: &str) -> Value {
    json!({ "app_name": app, "title": format!("Title {app}"), "runner": "gog" })
}

fn set(ctx: &GogCtx, which: GogCache, key: &str, value: Value) {
    cache(ctx, which)
        .expect("the cache opens")
        .set(key, Json::from(value))
        .expect("the write");
}

/// Every cache holds something, the library holds `games` and `installed.json` names `installed`.
fn seed(ctx: &GogCtx, games: &[&str], installed: &[&str]) {
    set(ctx, GogCache::ApiInfo, "1", json!({ "x": 1 }));
    set(
        ctx,
        GogCache::Library,
        "games",
        Value::Array(games.iter().map(|app| game(app)).collect()),
    );
    set(ctx, GogCache::InstallInfo, "1", json!({ "y": 2 }));
    set(ctx, GogCache::Achievements, "1", json!([{ "z": 3 }]));
    set(ctx, GogCache::PlaytimeSyncQueue, "queued", json!([1]));
    let records: Vec<Value> = installed
        .iter()
        .map(|app| json!({ "appName": app, "install_path": "/games/x", "platform": "windows" }))
        .collect();
    store(ctx, GogStore::Installed)
        .expect("the installed store")
        .set("installed", Json::from(Value::Array(records)))
        .expect("the write");
}

fn entries(ctx: &GogCtx, which: GogCache) -> usize {
    cache(ctx, which).expect("the cache opens").entries().len()
}

fn stored_apps(ctx: &GogCtx) -> Vec<String> {
    match cache(ctx, GogCache::Library).unwrap().get_opt("games") {
        Some(Json::Arr(games)) => games
            .iter()
            .filter_map(|g| g.get("app_name").and_then(Json::as_str).map(str::to_string))
            .collect(),
        _ => Vec::new(),
    }
}

fn the_four_are_empty(ctx: &GogCtx) {
    for which in [
        GogCache::ApiInfo,
        GogCache::Library,
        GogCache::InstallInfo,
        GogCache::Achievements,
    ] {
        assert_eq!(entries(ctx, which), 0, "{:?} is empty", which);
    }
}

#[test]
fn clear_leaves_the_four_caches_empty_and_the_playtime_queue_alone() {
    let fx = fixture();
    seed(&fx.ctx, &["A", "B"], &["A"]);
    clear_cache(&fx.ctx, false).expect("the clear");
    the_four_are_empty(&fx.ctx);
    assert_eq!(
        entries(&fx.ctx, GogCache::PlaytimeSyncQueue),
        1,
        "the playtime queue is not one of the four"
    );
    // The installed list is a store, not a cache: it is not touched.
    let installed = store(&fx.ctx, GogStore::Installed).unwrap();
    assert!(installed.get("installed").is_some());
}

#[test]
fn keep_installed_writes_back_exactly_the_installed_games_read_before_the_clear() {
    let fx = fixture();
    seed(&fx.ctx, &["A", "B", "C"], &["C", "A", "NotInTheLibrary"]);
    clear_cache(&fx.ctx, true).expect("the clear");
    assert_eq!(
        stored_apps(&fx.ctx),
        ["A", "C"],
        "the library's own order, only the games that are installed, none invented from installed.json"
    );
    for which in [
        GogCache::ApiInfo,
        GogCache::InstallInfo,
        GogCache::Achievements,
    ] {
        assert_eq!(entries(&fx.ctx, which), 0, "{:?} is empty", which);
    }
}

#[test]
fn keep_installed_with_nothing_installed_leaves_the_library_empty() {
    let fx = fixture();
    seed(&fx.ctx, &["A", "B"], &[]);
    clear_cache(&fx.ctx, true).expect("the clear");
    the_four_are_empty(&fx.ctx);
    assert!(cache(&fx.ctx, GogCache::Library)
        .unwrap()
        .get_opt("games")
        .is_none());
}

#[test]
fn a_clear_twice_in_a_row_leaves_the_same_end_state_and_answers_null_both_times() {
    for keep in [false, true] {
        let fx = fixture();
        seed(&fx.ctx, &["A", "B"], &["B"]);
        let args = [json!({ "keepInstalled": keep })];
        let first = gamelib_gog::dispatch_sync("gog_clear_cache", &args, &fx.ctx);
        let after_first = stored_apps(&fx.ctx);
        let second = gamelib_gog::dispatch_sync("gog_clear_cache", &args, &fx.ctx);
        assert_eq!(first, Ok(Value::Null), "keep={keep}");
        assert_eq!(second, Ok(Value::Null), "keep={keep}");
        assert_eq!(stored_apps(&fx.ctx), after_first, "keep={keep}");
        assert_eq!(
            after_first,
            if keep { vec!["B"] } else { Vec::<&str>::new() }
        );
        for which in [
            GogCache::ApiInfo,
            GogCache::InstallInfo,
            GogCache::Achievements,
        ] {
            assert_eq!(entries(&fx.ctx, which), 0);
        }
        assert!(fx.log.all().is_empty(), "a clear that worked logs nothing");
    }
}

#[test]
fn the_op_is_strict_in_its_argument() {
    let fx = fixture();
    seed(&fx.ctx, &["A"], &["A"]);
    for bad in [
        vec![],
        vec![json!("yes")],
        vec![json!({ "keepInstalled": "yes" })],
        vec![json!({ "keepInstalled": 1 })],
        vec![json!({ "extra": true })],
        vec![json!({ "keepInstalled": true, "extra": true })],
        vec![json!({}), json!({})],
    ] {
        assert_eq!(
            gamelib_gog::dispatch_sync("gog_clear_cache", &bad, &fx.ctx),
            Err("gog_clear_cache:bad-args".to_string()),
            "{bad:?}"
        );
    }
    assert_eq!(
        entries(&fx.ctx, GogCache::ApiInfo),
        1,
        "a refused call clears nothing"
    );
    assert_eq!(
        gamelib_gog::dispatch_sync("gog_clear_cache", &[json!({})], &fx.ctx),
        Ok(Value::Null),
        "keepInstalled may be left out"
    );
    the_four_are_empty(&fx.ctx);
}

/// A cache that cannot be written is the fixed `gog_clear_cache:failed`, logged once with no path, and the caches that can be
/// emptied still are.
#[cfg(unix)]
#[test]
fn a_cache_that_cannot_be_emptied_is_the_fixed_failure_logged_once_with_no_path() {
    use std::os::unix::fs::PermissionsExt;

    use gamelib_gog::library::clear_cache::{FAILED, FAILED_LOG};

    let fx = fixture();
    seed(&fx.ctx, &["A", "B"], &["A"]);
    // One cache file the host cannot rewrite: its own file is read-only, the others are not.
    let locked = fx
        .home
        .root()
        .join("store_cache")
        .join(format!("{}.json", GogCache::InstallInfo.params().store));
    assert!(
        locked.exists(),
        "the seeded cache file is where the host keeps it"
    );
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o444)).unwrap();
    std::fs::set_permissions(
        fx.home.root().join("store_cache"),
        std::fs::Permissions::from_mode(0o555),
    )
    .unwrap();
    let answer = clear_cache(&fx.ctx, true);
    // Let the sandbox clean up after the test.
    std::fs::set_permissions(
        fx.home.root().join("store_cache"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(answer, Err(FAILED.to_string()));
    let lines = fx.log.all();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].ends_with(FAILED_LOG), "{lines:?}");
    let root = fx.home.root().to_string_lossy().into_owned();
    assert!(!lines[0].contains(&root), "no path in the line");
}
