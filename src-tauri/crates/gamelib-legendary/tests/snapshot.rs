//! The Epic library's revision and snapshot (91.1-14): every write that changes the library state moves `rev` by one, a
//! write that changes nothing moves none, and `legendary_library_snapshot` answers the whole state in `LibraryState` order.
//! Also the Mac arch sweep's bounds.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::testing::{ScriptedEpicStatus, ScriptedRunner};
use gamelib_legendary::{dispatch_sync, library};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_proc::SpecProcRunner;
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

/// A log sink that keeps nothing.
struct QuietLog;

impl LaunchLogSink for QuietLog {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }
    fn submit(&self, _batches: Vec<TargetBatch>) {}
    fn general(&self, _prefix: Prefix, _level: Level, _msg: &str) {}
}

fn launch_ctx(root: &Path) -> Arc<LaunchCtx> {
    let engine = EngineCtx::new(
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
    )
    .with_proc(Arc::new(SpecProcRunner));
    let engine = Arc::new(engine);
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
            public_dir: None,
        },
        "0.0.0".to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(Arc::new(QuietLog)))
}

struct Rig {
    _home: FakeHome,
    ctx: LegendaryCtx,
}

fn rig() -> Rig {
    let home = FakeHome::new("legendary-snapshot-");
    let ctx = LegendaryCtx::new(
        launch_ctx(home.root()),
        LegendaryPaths::derive(home.root(), &home.root().join("tools"), None),
        Platform::Mac,
        false,
    );
    std::fs::create_dir_all(&ctx.paths.config_dir).unwrap();
    Rig { _home: home, ctx }
}

/// `installed.json` over these `(app, install_path)` pairs, in order.
fn write_installed(rig: &Rig, entries: &[(&str, &str)]) {
    // Written by hand, in order: a `serde_json::Map` would sort the keys.
    let mut parts = Vec::new();
    for (app, path) in entries {
        let entry = json!({
                "app_name": app,
                "base_urls": [],
                "can_run_offline": true,
                "egl_guid": format!("{app}-guid"),
                "executable": format!("{app}.app"),
                "install_path": path,
                "install_size": 1234,
                "install_tags": [],
                "is_dlc": false,
                "launch_parameters": "",
                "needs_verification": false,
                "platform": "Mac",
                "prereq_info": null,
                "requires_ot": false,
                "save_path": null,
                "title": app,
                "version": "1.0.0",
                "an_unknown_key": "legendary may add one"
        });
        parts.push(format!("{}: {entry}", serde_json::to_string(app).unwrap()));
    }
    std::fs::write(
        &rig.ctx.paths.installed_json,
        format!("{{{}}}", parts.join(",")),
    )
    .unwrap();
}

/// `metadata/<app>.json`: the least a Mac release needs for `loadFile` to make an entry.
fn write_metadata(rig: &Rig, app: &str) {
    let dir = &rig.ctx.paths.metadata_dir;
    std::fs::create_dir_all(dir).unwrap();
    let body = json!({
        "app_name": app,
        "app_title": app,
        "asset_infos": {},
        "base_urls": [],
        "metadata": {
            "ageGatings": {},
            "applicationId": app,
            "categories": [{ "path": "games" }, { "path": "applications" }],
            "creationDate": "2020-01-01T00:00:00.000Z",
            "customAttributes": {},
            "description": "made up",
            "developer": "Oracle Studio",
            "developerId": "oracle-studio",
            "endOfSupport": false,
            "entitlementName": app,
            "entitlementType": "EXECUTABLE",
            "eulaIds": ["egstore"],
            "id": format!("{app}-catalog-id"),
            "keyImages": [],
            "lastModifiedDate": "2020-01-01T00:00:00.000Z",
            "namespace": "oracle-namespace",
            "releaseInfo": [{ "appId": app, "id": format!("{app}-release-id"), "platform": ["Mac", "Windows"] }],
            "status": "ACTIVE",
            "title": app,
            "unsearchable": false
        }
    });
    std::fs::write(
        dir.join(format!("{app}.json")),
        serde_json::to_string_pretty(&body).unwrap(),
    )
    .unwrap();
}

fn rev(ctx: &LegendaryCtx) -> u64 {
    library::snapshot(ctx).rev
}

#[test]
fn every_writer_moves_rev_by_one_per_call_that_changed_state_and_none_otherwise() {
    let rig = rig();
    let ctx = &rig.ctx;
    write_metadata(&rig, "Alpha");
    write_metadata(&rig, "Beta");
    write_installed(&rig, &[("Alpha", "/Games/Alpha")]);

    // load_games_in_account: the account set moved; a second call changes nothing.
    library::load_games_in_account(ctx);
    assert_eq!(rev(ctx), 1);
    assert_eq!(library::snapshot(ctx).all_games, vec!["Alpha", "Beta"]);
    library::load_games_in_account(ctx);
    assert_eq!(rev(ctx), 1);

    // refresh_installed: one entry added; the same files again change nothing.
    library::refresh_installed(ctx);
    assert_eq!(rev(ctx), 2);
    library::refresh_installed(ctx);
    assert_eq!(rev(ctx), 2);

    // game_info loads a title the first time and not again.
    library::game_info(ctx, "Beta", false).unwrap().unwrap();
    assert_eq!(rev(ctx), 3);
    library::game_info(ctx, "Beta", false).unwrap();
    assert_eq!(rev(ctx), 3);
    // A forced reload of an unchanged file changes nothing either.
    library::game_info(ctx, "Beta", true).unwrap();
    assert_eq!(rev(ctx), 3);

    // install_state(true) loads Alpha, now with its installed record; install_state(false) clears it.
    library::install_state(ctx, "Alpha", true).unwrap();
    assert_eq!(rev(ctx), 4);
    library::install_state(ctx, "Alpha", false).unwrap();
    assert_eq!(rev(ctx), 5);
    assert!(library::snapshot(ctx).installed.is_empty());
    // Marking an already-uninstalled, loaded title uninstalled again changes nothing.
    library::install_state(ctx, "Alpha", false).unwrap();
    assert_eq!(rev(ctx), 5);
}

#[test]
fn a_changed_install_path_moves_rev_once_and_the_same_path_does_not() {
    let rig = rig();
    write_metadata(&rig, "Alpha");
    write_installed(&rig, &[("Alpha", "/Games/Alpha")]);
    library::load_games_in_account(&rig.ctx);
    library::refresh_installed(&rig.ctx);
    library::game_info(&rig.ctx, "Alpha", false).unwrap();
    let before = rev(&rig.ctx);

    // The runner call that follows the in-memory change is scripted to nothing: its answer is not under test.
    std::fs::write(
        rig._home.root().join("config.json"),
        json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/opt/legendary/legendary" } })
            .to_string(),
    )
    .unwrap();
    let runner = ScriptedRunner::new(vec![], vec![]);
    let ctx = rig
        .ctx
        .clone()
        .with_runner(runner)
        .with_epic_status(ScriptedEpicStatus::new(false));
    let host = json!({ "env": {}, "path": "" });
    let moved = |path: &str| {
        let _ = dispatch_sync(
            "legendary_change_install_path",
            &[json!({ "appName": "Alpha", "newPath": path }), host.clone()],
            &ctx,
        );
    };
    moved("/Games/Moved/Alpha");
    let snap = library::snapshot(&ctx);
    assert_eq!(snap.rev, before + 1);
    let snap = snap.to_value();
    assert_eq!(
        snap["installed"][0]["info"]["install_path"],
        "/Games/Moved/Alpha"
    );
    assert_eq!(
        snap["games"][0]["install"]["install_path"],
        "/Games/Moved/Alpha"
    );
    moved("/Games/Moved/Alpha");
    assert_eq!(rev(&ctx), before + 1);
}

#[test]
fn the_snapshot_lists_games_and_installed_entries_in_library_state_order_at_the_current_rev() {
    let rig = rig();
    // Names chosen so that neither byte order nor reverse byte order is the state order.
    for app in ["Zed", "Alpha", "Mid"] {
        write_metadata(&rig, app);
    }
    write_installed(
        &rig,
        &[("Mid", "/G/Mid"), ("Zed", "/G/Zed"), ("Alpha", "/G/Alpha")],
    );
    library::load_games_in_account(&rig.ctx);
    library::refresh_installed(&rig.ctx);
    // Load in a third order: the library map is in load order, not account order.
    for app in ["Mid", "Alpha", "Zed"] {
        library::game_info(&rig.ctx, app, false).unwrap().unwrap();
    }
    let snap = library::snapshot(&rig.ctx);
    assert_eq!(snap.rev, 5);
    assert_eq!(snap.all_games, vec!["Alpha", "Mid", "Zed"]);
    let titles: Vec<&str> = snap
        .games
        .iter()
        .map(|g| g.get("app_name").and_then(|v| v.as_str()).unwrap())
        .collect();
    assert_eq!(titles, vec!["Mid", "Alpha", "Zed"]);
    let installed: Vec<&str> = snap.installed.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(installed, vec!["Mid", "Zed", "Alpha"]);

    // The state's own order is the snapshot's.
    let state = rig.ctx.library();
    assert_eq!(
        state.library.keys().map(String::as_str).collect::<Vec<_>>(),
        titles
    );
    assert_eq!(
        state
            .installed_games
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        installed
    );
    drop(state);

    // The op answers the same thing.
    let value = dispatch_sync("legendary_library_snapshot", &[], &rig.ctx).unwrap();
    assert_eq!(value, snap.to_value());
    assert_eq!(value["rev"], 5);

    // A reordered installed.json is a change.
    write_installed(
        &rig,
        &[("Alpha", "/G/Alpha"), ("Zed", "/G/Zed"), ("Mid", "/G/Mid")],
    );
    library::refresh_installed(&rig.ctx);
    let snap = library::snapshot(&rig.ctx);
    assert_eq!(snap.rev, 6);
    let order: Vec<&str> = snap.installed.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(order, vec!["Alpha", "Zed", "Mid"]);
}

#[test]
fn an_installed_entry_that_is_not_an_object_is_left_out_of_the_snapshot() {
    let rig = rig();
    // An `installed.json` object with one entry that is not an object (legendary never writes it). A file that is not an
    // object at all reads as no installs (91.2-21, `legendary-library-installed-json-is-an-object`).
    std::fs::write(
        &rig.ctx.paths.installed_json,
        "{\"A\": \"x\", \"B\": {\"app_name\": \"B\"}}",
    )
    .unwrap();
    library::refresh_installed(&rig.ctx);
    let snap = library::snapshot(&rig.ctx);
    let names: Vec<&str> = snap.installed.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, vec!["B"]);
    assert_eq!(rig.ctx.library().installed_games.len(), 2);
}

/// Every `null` anywhere in a wire value, by path.
fn null_paths(value: &Value, at: &str, out: &mut Vec<String>) {
    match value {
        Value::Null => out.push(at.to_string()),
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                null_paths(item, &format!("{at}.{i}"), out);
            }
        }
        Value::Object(fields) => {
            for (key, item) in fields {
                null_paths(item, &format!("{at}.{key}"), out);
            }
        }
        _ => {}
    }
}

#[test]
fn a_null_legendary_writes_in_installed_json_is_left_out_of_the_snapshot() {
    // 91.2-32 (the live gate's item 1 on v0.15.4): legendary writes `"manifest_path": null` for an install made without
    // an override manifest, and `null` for `save_path`, `prereq_info` and `uninstaller` when it has none. The strict TS
    // schema took `manifest_path` as a string only, so the whole snapshot carrying such an entry was
    // refused and the Library showed no Epic titles. A `null` there means "unset", the same as an absent key: the wire
    // carries neither.
    let rig = rig();
    // The key set and value types of a real `installed.json` entry (legendary 0.20.x, two installs), written by hand.
    let body = r#"{"Emu": {"app_name": "Emu", "base_urls": [], "can_run_offline": true, "egl_guid": "", "executable": "Emu.app", "install_path": "/G/Emu", "install_size": 1234, "install_tags": [], "is_dlc": false, "is_preloaded": false, "launch_parameters": "", "manifest_path": null, "needs_verification": false, "platform": "Mac", "prereq_info": null, "requires_ot": false, "save_path": null, "title": "Emu", "uninstaller": null, "version": "1.0"}}"#;
    std::fs::write(&rig.ctx.paths.installed_json, body).unwrap();
    library::refresh_installed(&rig.ctx);

    let value = dispatch_sync("legendary_library_snapshot", &[], &rig.ctx).unwrap();
    let mut nulls = Vec::new();
    null_paths(&value, "snapshot", &mut nulls);
    assert!(nulls.is_empty(), "the snapshot carries no null: {nulls:?}");
    assert_eq!(value["installed"][0]["appName"], "Emu");
    let info = value["installed"][0]["info"].as_object().unwrap();
    for key in ["manifest_path", "save_path", "prereq_info"] {
        assert!(!info.contains_key(key), "{key} is absent, not null");
    }
    // The set keys ride as they are.
    assert_eq!(info["install_path"], "/G/Emu");
    assert_eq!(info["egl_guid"], "");
    // The state keeps the file as it is: only the wire leaves the nulls out.
    let state = rig.ctx.library();
    let Some(gamelib_store::json::Json::Obj(kept)) = state.installed_games.get("Emu") else {
        panic!("the entry is kept");
    };
    assert!(matches!(
        kept.get("manifest_path"),
        Some(gamelib_store::json::Json::Null)
    ));
}

#[test]
fn applying_a_mac_arch_verdict_to_a_loaded_title_moves_rev_once_and_to_nothing_does_not() {
    use gamelib_legendary::ctx::MacArchVerdict;
    let rig = rig();
    write_metadata(&rig, "Alpha");
    library::load_games_in_account(&rig.ctx);
    library::game_info(&rig.ctx, "Alpha", false)
        .unwrap()
        .unwrap();
    let before = rev(&rig.ctx);

    library::apply_mac_arch(&rig.ctx, "Alpha", MacArchVerdict::Bits32);
    assert_eq!(rev(&rig.ctx), before + 1);
    assert_eq!(
        library::snapshot(&rig.ctx).to_value()["games"][0]["mac_arch"],
        "32"
    );
    // The same verdict again changes nothing; a title that is not loaded is not a library write.
    library::apply_mac_arch(&rig.ctx, "Alpha", MacArchVerdict::Bits32);
    library::apply_mac_arch(&rig.ctx, "Nowhere", MacArchVerdict::Bits64);
    assert_eq!(rev(&rig.ctx), before + 1);

    // The op refuses a verdict that is neither 32 nor 64.
    for verdict in ["", "16", "64-bit", "x86_64"] {
        let answer = dispatch_sync(
            "legendary_apply_mac_arch",
            &[json!({ "appName": "Alpha", "verdict": verdict })],
            &rig.ctx,
        );
        assert_eq!(
            answer,
            Err("legendary_apply_mac_arch:bad-args".to_string()),
            "{verdict:?}"
        );
    }
}

#[test]
fn the_sweep_probes_at_most_twenty_mac_installs_one_at_a_time_and_only_on_a_mac_with_a_probe() {
    use gamelib_legendary::ctx::MacArchVerdict;
    use gamelib_legendary::testing::ScriptedMacArchProbe;

    let installs: Vec<(String, String)> = (0..25)
        .map(|i| (format!("App{i:02}"), format!("/G/App{i:02}")))
        .collect();
    let refs: Vec<(&str, &str)> = installs
        .iter()
        .map(|(a, p)| (a.as_str(), p.as_str()))
        .collect();
    let block_on = |ctx: &LegendaryCtx| {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(library::mac_arch_sweep(ctx))
    };

    // No probe installed: nothing is asked and nothing is applied.
    let rig = rig();
    write_installed(&rig, &refs);
    library::refresh_installed(&rig.ctx);
    assert!(block_on(&rig.ctx).is_empty());

    // A probe on a Mac: the first twenty, in installed order, each applied.
    let probe = Arc::new(ScriptedMacArchProbe::new());
    let mut probe_builder = ScriptedMacArchProbe::new();
    for (app, _) in &installs {
        probe_builder = probe_builder.with(app, MacArchVerdict::Bits64);
    }
    let probe_with_verdicts = Arc::new(probe_builder);
    let ctx = rig
        .ctx
        .clone()
        .with_mac_arch_probe(probe_with_verdicts.clone());
    let applied = block_on(&ctx);
    assert_eq!(applied.len(), 20);
    let asked: Vec<String> = probe_with_verdicts
        .asked()
        .into_iter()
        .map(|(app, _, _)| app)
        .collect();
    let want: Vec<String> = installs.iter().take(20).map(|(a, _)| a.clone()).collect();
    assert_eq!(asked, want);
    // The verdicts are recorded, so a second sweep probes the five that were left.
    let second = block_on(&ctx);
    assert_eq!(second.len(), 5);

    // The same installs on a host that is not a Mac are never probed.
    let home = FakeHome::new("legendary-snapshot-sweep-linux-");
    let linux = LegendaryCtx::new(
        launch_ctx(home.root()),
        LegendaryPaths::derive(home.root(), &home.root().join("tools"), None),
        Platform::Linux,
        false,
    )
    .with_mac_arch_probe(probe.clone());
    std::fs::create_dir_all(&linux.paths.config_dir).unwrap();
    std::fs::write(
        &linux.paths.installed_json,
        r#"{"A": {"app_name": "A", "platform": "Mac", "install_path": "/G/A"}}"#,
    )
    .unwrap();
    library::refresh_installed(&linux);
    assert!(block_on(&linux).is_empty());
    assert!(probe.asked().is_empty());
}

/// A Mac arch probe that never answers: every ask is counted and then waits forever.
struct HangingMacArchProbe {
    asked: std::sync::atomic::AtomicUsize,
}

impl HangingMacArchProbe {
    fn new() -> HangingMacArchProbe {
        HangingMacArchProbe {
            asked: std::sync::atomic::AtomicUsize::new(0),
        }
    }

    fn asked(&self) -> usize {
        self.asked.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl gamelib_legendary::ctx::MacArchProbe for HangingMacArchProbe {
    fn verdict<'a>(
        &'a self,
        _app_name: &'a str,
        _install_path: &'a str,
        _executable: Option<&'a str>,
    ) -> gamelib_legendary::runner::SeamFuture<'a, Option<gamelib_legendary::ctx::MacArchVerdict>>
    {
        self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(std::future::pending())
    }
}

/// G-91.1-4 (WR-04 of the 91.1 review): the sidecar-reachable `legendary_library_init` op runs its init and Mac arch
/// sweep under `LIBRARY_INIT_TIMEOUT`, as the shell boot does, so a probe that never answers cannot hold it forever.
/// The clock is paused because a real 45 s wait would make this file slow; with the probe pending forever the runtime
/// is idle, so the paused clock jumps to the next timer (the bound's).
#[tokio::test(start_paused = true)]
async fn the_library_init_op_answers_inside_its_bound_when_a_probe_never_answers() {
    let rig = rig();
    write_installed(&rig, &[("Alpha", "/G/Alpha")]);
    let probe = Arc::new(HangingMacArchProbe::new());
    let ctx = rig.ctx.clone().with_mac_arch_probe(probe.clone());

    let started = tokio::time::Instant::now();
    let answer = tokio::time::timeout(
        library::LIBRARY_INIT_TIMEOUT + Duration::from_secs(5),
        gamelib_legendary::dispatch("legendary_library_init", &[], &ctx),
    )
    .await
    .expect("legendary_library_init answered inside its bound");
    let waited = started.elapsed();

    assert_eq!(answer, Ok(Value::Null));
    assert!(
        waited >= library::LIBRARY_INIT_TIMEOUT,
        "the bound ended a real wait, not an early return: {waited:?}"
    );
    assert_eq!(probe.asked(), 1, "the sweep asked the probe exactly once");
    assert!(
        ctx.library().installed_games.contains_key("Alpha"),
        "the init half ran before the cut"
    );
}
