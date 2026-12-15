//! The bundled legendary binary under a packaged Mac app's layout (91.2-32, the live gate's item 1 on v0.15.4).
//!
//! A signed app holds its public assets in `Contents/Resources/build/` (vite flattens `public/` into it) and has no
//! `Contents/Resources/public/`. The shell hands that `build/` directory in as `InfoPaths::public_dir` (its
//! `bundled_public_dir`, pinned by `info_dispatch.rs`'s own tests), and every runner-backed legendary op (cleanup,
//! `list --third-party` for the update check, the sign-in probe's `status --json`) resolves the binary from it: the
//! PyInstaller onedir tree `bin/<arch>/darwin/legendary/legendary`. On v0.15.4 the shell handed in `<Resources>/public`,
//! so each failed with `runner binary not found` while the sidecar found the binary under `build/`.

use std::path::Path;
use std::sync::Arc;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_legendary::command::LegendaryCommand;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::runner::{call_args, resolve_legendary_bin, RunError, RunOptions};
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;

/// `process.arch` of the build, as the crate's resolver takes it.
fn node_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    }
}

/// A Mac legendary context whose bundled public dir is `public_dir` (no `altLegendaryBin` is set).
fn ctx_with_public_dir(root: &Path, public_dir: &Path) -> LegendaryCtx {
    let engine = Arc::new(EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        EnginePlatform::Mac,
        EnginePaths {
            app_folder: root.to_path_buf(),
            user_data: root.join("userData"),
            tools_path: root.join("tools"),
            user_home: root.join("home"),
            temp: root.join("temp"),
        },
        Shutdown::new(),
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
        InfoPlatform::Mac,
        InfoPaths {
            app_folder: root.to_path_buf(),
            user_data: root.join("userData"),
            temp: root.join("temp"),
            public_dir: Some(public_dir.to_path_buf()),
        },
        "0.0.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    LegendaryCtx::new(
        Arc::new(LaunchCtx::new(engine, knownfix, wine, info)),
        LegendaryPaths::derive(root, &root.join("tools"), None),
        Platform::Mac,
        false,
    )
}

#[test]
fn the_legendary_ops_resolve_the_bundled_binary_under_the_packaged_layout() {
    let home = FakeHome::new("legendary-bundled-bin-");
    let resources = home
        .root()
        .join("GameLib.app")
        .join("Contents")
        .join("Resources");
    let onedir = resources
        .join("build")
        .join("bin")
        .join(node_arch())
        .join("darwin")
        .join("legendary");
    std::fs::create_dir_all(&onedir).unwrap();
    std::fs::write(onedir.join("legendary"), b"").unwrap();

    let ctx = ctx_with_public_dir(home.root(), &resources.join("build"));
    let (dir, bin) = resolve_legendary_bin(&ctx).unwrap();
    assert_eq!(bin, "legendary");
    assert_eq!(dir.as_deref(), Some(onedir.to_string_lossy().as_ref()));

    // What every runner-backed op hands the runner: cleanup, the update check's `list --third-party`, the probe's
    // `status --json` all go through `call_args`.
    for command in [
        LegendaryCommand::plain("cleanup"),
        LegendaryCommand::plain("list").flag("--third-party"),
        LegendaryCommand::plain("status").flag("--json"),
    ] {
        let args = call_args(&ctx, &command, RunOptions::default()).unwrap();
        // Compared as fields, not through `{:?}`, which doubles every Windows backslash.
        assert_eq!(
            (args.runner.dir.as_deref(), args.runner.bin.as_str()),
            (Some(onedir.to_string_lossy().as_ref()), "legendary"),
            "the run names the bundled binary"
        );
    }

    // The public dir v0.15.4 handed in (`<Resources>/public`, which a signed app does not have) finds nothing: that
    // was the `runner binary not found` of the gate's log.
    let ctx = ctx_with_public_dir(home.root(), &resources.join("public"));
    match resolve_legendary_bin(&ctx) {
        Err(RunError::Binary(text)) => assert_eq!(text, "runner binary not found"),
        other => panic!("expected runner binary not found, got {other:?}"),
    }
}
