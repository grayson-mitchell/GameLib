//! The dispatch contract of `gamelib-legendary` (README section 2) and the one tracer op,
//! `legendary_is_logged_in`, end to end through `dispatch`.

use std::path::Path;
use std::sync::Arc;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::{dispatch, dispatch_sync, CLI_ONLY_OPS, OPS, TEST_OPS};
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

/// A `LaunchCtx` rooted in `root`, built the way `gamelib-launch-cli` builds one: nothing reads the real profile.
fn launch_ctx(root: &Path, shutdown: Shutdown) -> Arc<LaunchCtx> {
    let engine = Arc::new(EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        EnginePlatform::Linux,
        EnginePaths {
            app_folder: root.to_path_buf(),
            user_data: root.to_path_buf(),
            tools_path: root.join("tools"),
            user_home: root.join("home"),
            temp: root.join("temp"),
        },
        shutdown,
    ));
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
            user_data: root.to_path_buf(),
            temp: root.join("temp"),
            public_dir: None,
        },
        "0.0.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info))
}

fn ctx_with(root: &Path, shutdown: Shutdown) -> LegendaryCtx {
    LegendaryCtx::new(
        launch_ctx(root, shutdown),
        LegendaryPaths::derive(root, &root.join("tools"), None),
        Platform::Linux,
        false,
    )
}

fn ctx(home: &FakeHome) -> LegendaryCtx {
    ctx_with(home.root(), Shutdown::new())
}

#[test]
fn op_lists_are_sorted_unique_disjoint_and_prefixed() {
    for list in [OPS, CLI_ONLY_OPS] {
        assert!(list.windows(2).all(|w| w[0] < w[1]), "{list:?}");
        assert!(
            list.iter().all(|op| op.starts_with("legendary_")),
            "{list:?}"
        );
    }
    for op in CLI_ONLY_OPS {
        assert!(!OPS.contains(op), "{op} is in both lists");
    }
    assert!(OPS.is_empty());
    assert_eq!(CLI_ONLY_OPS, ["legendary_is_logged_in"]);
}

#[test]
fn test_ops_never_reach_a_release_list() {
    for op in TEST_OPS {
        assert!(!OPS.contains(op) && !CLI_ONLY_OPS.contains(op), "{op}");
    }
}

#[tokio::test]
async fn an_unknown_op_is_named() {
    let home = FakeHome::new("legendary-scaffold-");
    let got = dispatch("legendary_nope", &[], &ctx(&home)).await;
    assert_eq!(got, Err("unknown op: legendary_nope".to_string()));
}

#[tokio::test]
async fn bad_args_answer_the_fixed_text_and_never_echo_the_input() {
    let home = FakeHome::new("legendary-scaffold-");
    let ctx = ctx(&home);
    let secret = "/Users/someone/secret-profile-path";
    for op in ["legendary_is_logged_in", "legendary_test_echo"] {
        let want = Err(format!("{op}:bad-args"));
        let bad: Vec<Vec<Value>> = vec![
            vec![json!(secret)],
            vec![json!({ "n": secret })],
            vec![json!({ "n": 1, "extra": secret })],
            vec![json!({}), json!(secret)],
            vec![json!(1), json!(2)],
        ];
        for args in bad {
            assert_eq!(dispatch(op, &args, &ctx).await, want, "{op} {args:?}");
        }
    }
    // The echo op needs its one argument; the tracer op takes none.
    assert_eq!(
        dispatch("legendary_test_echo", &[], &ctx).await,
        Err("legendary_test_echo:bad-args".to_string())
    );
    assert_eq!(
        dispatch("legendary_test_echo", &[json!({ "n": 7 })], &ctx).await,
        Ok(json!(7))
    );
}

#[tokio::test]
async fn a_panicking_op_answers_panic() {
    let home = FakeHome::new("legendary-scaffold-");
    let got = dispatch("legendary_test_panic", &[], &ctx(&home)).await;
    assert_eq!(got, Err("legendary_test_panic:panic".to_string()));
}

#[tokio::test]
async fn a_cancelled_token_answers_shutdown_and_starts_no_work() {
    let home = FakeHome::new("legendary-scaffold-");
    let shutdown = Shutdown::new();
    // `drain` cancels the token; nothing is registered yet, so it returns at once.
    assert!(shutdown.drain(std::time::Duration::ZERO).is_empty());
    let ctx = ctx_with(home.root(), shutdown);
    let got = dispatch("legendary_test_echo", &[json!({ "n": 1 })], &ctx).await;
    assert_eq!(got, Err("legendary_test_echo:shutdown".to_string()));
}

#[test]
fn the_synchronous_entry_point_refuses_to_run_inside_a_runtime() {
    let home = FakeHome::new("legendary-scaffold-");
    let ctx = ctx(&home);
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let got = rt.block_on(async { dispatch_sync("legendary_is_logged_in", &[], &ctx) });
    assert_eq!(got, Err("legendary_is_logged_in:wrong-thread".to_string()));
}

#[test]
fn the_derived_layout_matches_the_typescript_one() {
    let app = Path::new("/app");
    let tools = Path::new("/app/tools");
    let p = LegendaryPaths::derive(app, tools, None);
    let config = Path::new("/app/legendaryConfig/legendary");
    assert_eq!(p.config_dir, config);
    assert_eq!(p.user_json, config.join("user.json"));
    assert_eq!(p.installed_json, config.join("installed.json"));
    assert_eq!(
        p.third_party_installed_json,
        config.join("third-party-installed.json")
    );
    assert_eq!(p.metadata_dir, config.join("metadata"));
    assert_eq!(p.assets_json, config.join("assets.json"));
    assert_eq!(p.overlay_version_json, config.join("overlay_version.json"));
    assert_eq!(p.overlay_install_json, config.join("overlay_install.json"));
    assert_eq!(p.redist_dir, Path::new("/app/tools/redist/legendary"));
    assert_eq!(
        p.default_eos_overlay_dir,
        Path::new("/app/tools/eos_overlay")
    );

    // Under snap the config directory is `<XDG_CONFIG_HOME>/legendary`; the tools paths do not move.
    let snap = LegendaryPaths::derive(app, tools, Some("/snap/xdg".into()));
    assert_eq!(snap.config_dir, Path::new("/snap/xdg/legendary"));
    assert_eq!(snap.user_json, Path::new("/snap/xdg/legendary/user.json"));
    assert_eq!(snap.redist_dir, p.redist_dir);
    assert_eq!(snap.default_eos_overlay_dir, p.default_eos_overlay_dir);
}

#[tokio::test]
async fn is_logged_in_follows_the_user_json_file() {
    let home = FakeHome::new("legendary-scaffold-");
    let ctx = ctx(&home);
    let op = "legendary_is_logged_in";
    assert_eq!(dispatch(op, &[], &ctx).await, Ok(json!(false)));
    std::fs::create_dir_all(&ctx.paths.config_dir).unwrap();
    std::fs::write(&ctx.paths.user_json, "{}").unwrap();
    assert_eq!(dispatch(op, &[], &ctx).await, Ok(json!(true)));
    std::fs::remove_file(&ctx.paths.user_json).unwrap();
    assert_eq!(dispatch(op, &[], &ctx).await, Ok(json!(false)));
}

#[test]
fn building_a_context_spawns_and_waits_on_nothing() {
    // No runtime exists on this thread and the build returns at once (D-17).
    let home = FakeHome::new("legendary-scaffold-");
    let started = std::time::Instant::now();
    let ctx = ctx(&home);
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    assert!(!ctx.snap);
    assert_eq!(ctx.platform, Platform::Linux);
}
