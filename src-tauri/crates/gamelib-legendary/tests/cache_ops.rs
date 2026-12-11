//! The Epic cache clear and `legendary cleanup` ops (91.2-10, research gap 2), through the crate's dispatch over the stand-in
//! legendary binary.
//!
//! `legendary_clear_cache [scope]` empties the three Epic cache stores (install info, library, game info) for scope `all` and
//! the game info alone for `gameinfo`; any other scope is refused with a fixed text and touches nothing. It must never reach a
//! file outside those stores (`user.json`, `installed.json`, a game folder, the games-override store). `legendary_cleanup [host]`
//! runs `legendary cleanup` under the logout's abort id with the D-51 idle bound.
#![cfg(feature = "harness")]

#[allow(dead_code)]
mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use common::*;
use gamelib_legendary::auth::logout::CLEANUP_ABORT_ID;
use gamelib_legendary::dispatch;
use gamelib_legendary::library::{self, ReadBounds};
use gamelib_legendary::stores;
use gamelib_store::json::Json;
use serde_json::json;

/// The outer limit on a test: far above the bounds it passes.
const OUTER: Duration = Duration::from_secs(30);

async fn within<T>(what: &str, future: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(OUTER, future)
        .await
        .unwrap_or_else(|_| panic!("{what} did not answer within {OUTER:?}"))
}

/// A case the stub replays with no output and a clean exit.
fn quiet_case(dir: &Path) -> PathBuf {
    let case = dir.join("quiet");
    std::fs::create_dir_all(&case).unwrap();
    std::fs::write(case.join("chunks.json"), "[]").unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "exit": { "code": 0, "signal": null } }).to_string(),
    )
    .unwrap();
    case
}

/// A case the stub replays with no output at all and then holds until it is killed: a wedged child.
fn silent_case(dir: &Path) -> PathBuf {
    let case = dir.join("silent-hold");
    std::fs::create_dir_all(&case).unwrap();
    std::fs::write(case.join("chunks.json"), "[]").unwrap();
    std::fs::write(
        case.join("meta.json"),
        json!({ "hold": true, "exit": { "code": 0, "signal": null } }).to_string(),
    )
    .unwrap();
    case
}

/// Runs the stub once outside the crate so the first exec of a freshly built binary (the OS scans it) is not counted against a
/// test's idle bound. It names no spawn file, so it is not counted.
fn warm_up_the_stub(dir: &Path) {
    let case = quiet_case(&dir.join("warm-up"));
    let status = std::process::Command::new(STUB)
        .env_clear()
        .env("GAMELIB_LEGENDARY_STUB_CASE", &case)
        .status()
        .expect("the stub did not start");
    assert!(status.success());
}

/// Fills the three cache stores, and the files and the store a cache clear must not touch.
struct Seeded {
    user_json: PathBuf,
    installed_json: PathBuf,
    game_file: PathBuf,
}

const USER_JSON: &str = "{\"account_id\":\"cache-ops\"}\n";
const INSTALLED_JSON: &str = "{\"A\":{\"title\":\"T\"}}\n";
const GAME_FILE: &str = "game bytes";

fn seed(rig: &Rig) -> Seeded {
    let ctx = &rig.ctx;
    stores::set_install_info(ctx, APP, Json::from(json!({ "game": { "title": "T" } }))).unwrap();
    stores::set_library(ctx, vec![Json::from(json!({ "app_name": APP }))]).unwrap();
    stores::set_game_info(ctx, "ns", Json::from(json!({ "about": "x" }))).unwrap();
    stores::set_games_override(ctx, Json::from(json!({ "kept": true }))).unwrap();
    std::fs::create_dir_all(&ctx.paths.config_dir).unwrap();
    std::fs::write(&ctx.paths.user_json, USER_JSON).unwrap();
    std::fs::write(&ctx.paths.installed_json, INSTALLED_JSON).unwrap();
    let game_dir = rig.home.root().join("Games").join("Demo");
    std::fs::create_dir_all(&game_dir).unwrap();
    let game_file = game_dir.join("save.dat");
    std::fs::write(&game_file, GAME_FILE).unwrap();
    Seeded {
        user_json: ctx.paths.user_json.clone(),
        installed_json: ctx.paths.installed_json.clone(),
        game_file,
    }
}

fn assert_untouched(rig: &Rig, seeded: &Seeded) {
    assert_eq!(
        std::fs::read_to_string(&seeded.user_json).unwrap(),
        USER_JSON
    );
    assert_eq!(
        std::fs::read_to_string(&seeded.installed_json).unwrap(),
        INSTALLED_JSON
    );
    assert_eq!(
        std::fs::read_to_string(&seeded.game_file).unwrap(),
        GAME_FILE
    );
    assert_eq!(
        stores::get_games_override(&rig.ctx).map(|j| j.to_value()),
        Some(json!({ "kept": true })),
        "the games-override store is not one of the three caches"
    );
}

async fn clear(rig: &Rig, scope: &str) -> Result<serde_json::Value, String> {
    within(
        "clear_cache",
        dispatch("legendary_clear_cache", &[json!(scope)], &rig.ctx),
    )
    .await
}

#[tokio::test]
async fn clear_cache_all_empties_the_three_caches_and_nothing_else() {
    let rig = Rig::new();
    let seeded = seed(&rig);

    let answer = clear(&rig, "all").await.unwrap();

    assert_eq!(answer, json!(null));
    assert!(stores::get_install_info(&rig.ctx, APP).is_none());
    assert!(stores::get_library(&rig.ctx).is_empty());
    assert!(stores::get_game_info(&rig.ctx, "ns").is_none());
    assert_untouched(&rig, &seeded);
}

#[tokio::test]
async fn clear_cache_gameinfo_empties_game_info_only() {
    let rig = Rig::new();
    let seeded = seed(&rig);

    clear(&rig, "gameinfo").await.unwrap();

    assert!(stores::get_game_info(&rig.ctx, "ns").is_none());
    assert!(
        stores::get_install_info(&rig.ctx, APP).is_some(),
        "install info stays"
    );
    assert_eq!(stores::get_library(&rig.ctx).len(), 1, "the library stays");
    assert_untouched(&rig, &seeded);
}

#[tokio::test]
async fn clear_cache_refuses_any_other_scope_with_a_fixed_text_and_touches_nothing() {
    let rig = Rig::new();
    let seeded = seed(&rig);

    for scope in ["", "ALL", "everything", "../../etc", "gameinfo "] {
        let error = clear(&rig, scope).await.unwrap_err();
        assert_eq!(error, "legendary_clear_cache:bad-args", "{scope:?}");
    }
    // A non-string scope and a call with no scope are the same fixed text.
    for args in [vec![json!(1)], vec![], vec![json!("all"), json!("all")]] {
        let error = dispatch("legendary_clear_cache", &args, &rig.ctx)
            .await
            .unwrap_err();
        assert_eq!(error, "legendary_clear_cache:bad-args", "{args:?}");
    }
    assert!(stores::get_install_info(&rig.ctx, APP).is_some());
    assert_eq!(stores::get_library(&rig.ctx).len(), 1);
    assert!(stores::get_game_info(&rig.ctx, "ns").is_some());
    assert_untouched(&rig, &seeded);
}

/// PROBE EDGE (idempotency): clearing an already-empty cache answers success, twice over, and leaves it empty.
#[tokio::test]
async fn clear_cache_over_empty_caches_answers_success() {
    let rig = Rig::new();
    let seeded = seed(&rig);
    clear(&rig, "all").await.unwrap();

    assert_eq!(clear(&rig, "all").await, Ok(json!(null)));
    assert_eq!(clear(&rig, "gameinfo").await, Ok(json!(null)));

    assert!(stores::get_install_info(&rig.ctx, APP).is_none());
    assert!(stores::get_library(&rig.ctx).is_empty());
    assert!(stores::get_game_info(&rig.ctx, "ns").is_none());
    assert_untouched(&rig, &seeded);
}

/// PROBE EDGE (concurrency, backstop): a clear does not stop a later write. After `gameinfo` is cleared the game-info store takes
/// the next write exactly as a refresh makes it (`extra_info` writes through `stores::set_game_info`), so the cache refills.
#[tokio::test]
async fn a_refresh_repopulates_game_info_after_a_clear() {
    let rig = Rig::new();
    seed(&rig);
    clear(&rig, "gameinfo").await.unwrap();
    assert!(stores::get_game_info(&rig.ctx, "ns").is_none());

    stores::set_game_info(&rig.ctx, "ns", Json::from(json!({ "about": "again" }))).unwrap();

    assert_eq!(
        stores::get_game_info(&rig.ctx, "ns").map(|j| j.to_value()),
        Some(json!({ "about": "again" }))
    );
}

/// The scope is decoded once in the crate, so the library function refuses a bad one the same way.
#[test]
fn the_library_function_refuses_a_bad_scope() {
    let rig = Rig::new();
    seed(&rig);
    assert_eq!(
        library::clear_cache(&rig.ctx, "nope"),
        Err(library::CLEAR_CACHE_BAD_SCOPE.to_string())
    );
    assert!(stores::get_install_info(&rig.ctx, APP).is_some());
}

#[tokio::test]
async fn cleanup_runs_legendary_cleanup_once_under_the_logouts_abort_id() {
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    let case = quiet_case(rig.tmp.path());

    let answer = within(
        "cleanup",
        dispatch("legendary_cleanup", &[rig.host(&case)], &rig.ctx),
    )
    .await;

    assert_eq!(answer, Ok(json!(null)));
    assert_eq!(rig.spawn_count(), 1, "one legendary run");
    assert_eq!(rig.recorded()["argv"], json!(["cleanup"]));
    assert_eq!(CLEANUP_ABORT_ID, "legandary-cleanup");
}

#[tokio::test]
async fn cleanup_answers_the_fixed_bad_args_text_before_any_run() {
    let rig = Rig::new();
    for args in [vec![], vec![json!("x")], vec![json!({ "path": 1 })]] {
        let error = dispatch("legendary_cleanup", &args, &rig.ctx)
            .await
            .unwrap_err();
        assert_eq!(error, "legendary_cleanup:bad-args", "{args:?}");
    }
    assert_eq!(rig.spawn_count(), 0);
}

/// A run silent for the idle bound is ended and the op answers the runner's fixed text (no path, no argument).
#[tokio::test]
async fn cleanup_ends_a_silent_run_with_the_idle_timeout_text() {
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    let case = silent_case(rig.tmp.path());
    let host = serde_json::from_value(rig.host(&case)).unwrap();
    let bounds = ReadBounds {
        idle: Duration::from_millis(500),
        request: Duration::from_secs(5),
        overall: Duration::from_secs(10),
    };

    let started = Instant::now();
    let answer = within(
        "cleanup",
        library::cleanup_bounded(&rig.ctx, &host, &bounds),
    )
    .await;

    assert_eq!(answer, Err("legendary_cleanup:idle-timeout".to_string()));
    assert!(started.elapsed() >= Duration::from_millis(300));
    assert_eq!(rig.spawn_count(), 1);
}

/// A binary that cannot be spawned is a failed run the runner logs and reports in its result (not a `RunError`, which is a run that
/// could not be built), and the TS never read the result: the op answers `null`, with no path in the answer.
#[tokio::test]
async fn cleanup_over_a_binary_that_cannot_spawn_answers_null_and_no_path() {
    let rig = Rig::new();
    std::fs::write(
        rig.home.root().join("config.json"),
        json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/nonexistent/legendary-bin" } })
            .to_string(),
    )
    .unwrap();
    let case = quiet_case(rig.tmp.path());

    let answer = within(
        "cleanup",
        dispatch("legendary_cleanup", &[rig.host(&case)], &rig.ctx),
    )
    .await;

    assert_eq!(answer, Ok(json!(null)));
    assert_eq!(rig.spawn_count(), 0, "nothing ran");
}

/// PROBE EDGE (idempotency): running cleanup twice runs legendary twice, and two together share the abort id, so each answers
/// done or the runner's fixed text and both return.
#[tokio::test]
async fn cleanup_twice_runs_legendary_twice() {
    let rig = Rig::new();
    warm_up_the_stub(rig.tmp.path());
    let case = quiet_case(rig.tmp.path());
    let args = [rig.host(&case)];

    assert_eq!(
        within("first", dispatch("legendary_cleanup", &args, &rig.ctx)).await,
        Ok(json!(null))
    );
    assert_eq!(
        within("second", dispatch("legendary_cleanup", &args, &rig.ctx)).await,
        Ok(json!(null))
    );
    assert_eq!(rig.spawn_count(), 2, "legendary ran once per request");

    // Together: both return, each a clean answer or a fixed text.
    let (first, second) = within("together", async {
        tokio::join!(
            dispatch("legendary_cleanup", &args, &rig.ctx),
            dispatch("legendary_cleanup", &args, &rig.ctx)
        )
    })
    .await;
    for answer in [first, second] {
        match answer {
            Ok(value) => assert_eq!(value, json!(null)),
            Err(text) => assert!(text.starts_with("legendary_cleanup:"), "{text}"),
        }
    }
}
