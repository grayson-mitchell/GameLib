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
use gamelib_legendary::{dispatch, dispatch_sync, CLI_ONLY_OPS, OPS, RUNNER_HOST_OPS, TEST_OPS};
use gamelib_proc::SpecProcRunner;
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

/// A `LaunchCtx` rooted in `root`, built the way `gamelib-launch-cli` builds one: nothing reads the real profile.
fn launch_ctx(root: &Path, shutdown: Shutdown) -> Arc<LaunchCtx> {
    let engine = Arc::new(
        EngineCtx::new(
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
        )
        .with_proc(Arc::new(SpecProcRunner)),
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
    assert_eq!(
        OPS,
        [
            "legendary_apply_mac_arch",
            "legendary_change_install_path",
            "legendary_cleanup",
            "legendary_clear_cache",
            "legendary_extra_info",
            "legendary_force_uninstall",
            "legendary_game_info",
            "legendary_games_list",
            "legendary_get_install_info",
            "legendary_import",
            "legendary_install",
            "legendary_is_logged_in",
            "legendary_launch_options",
            "legendary_library_init",
            "legendary_library_snapshot",
            "legendary_list_updateable",
            "legendary_move_install",
            "legendary_probe",
            "legendary_refresh",
            "legendary_refresh_installed",
            "legendary_repair",
            "legendary_sync_saves",
            "legendary_uninstall",
            "legendary_update"
        ]
    );
    assert_eq!(
        CLI_ONLY_OPS,
        [
            "legendary_default_save_path",
            "legendary_egl_sync",
            "legendary_eos_disable",
            "legendary_eos_enable",
            "legendary_eos_install",
            "legendary_eos_is_enabled",
            "legendary_eos_latest_version",
            "legendary_eos_remove",
            "legendary_eos_status",
            "legendary_eos_update_info",
            "legendary_game_override",
            "legendary_game_sdl",
            "legendary_login",
            "legendary_logout",
            "legendary_user_info",
            "legendary_version"
        ]
    );
}

#[test]
fn runner_host_ops_are_sorted_listed_ops_with_the_expected_members() {
    assert!(
        RUNNER_HOST_OPS.windows(2).all(|w| w[0] < w[1]),
        "{RUNNER_HOST_OPS:?}"
    );
    for op in RUNNER_HOST_OPS {
        assert!(
            OPS.contains(op) || CLI_ONLY_OPS.contains(op),
            "{op} is not an op"
        );
    }
    // 98.1-11 (2026-12-19): 26 -> 27, `legendary_version`.
    assert_eq!(RUNNER_HOST_OPS.len(), 27);
    for op in [
        "legendary_move_install",
        "legendary_eos_enable",
        "legendary_launch_options",
    ] {
        assert!(RUNNER_HOST_OPS.contains(&op), "{op}");
    }
    assert!(
        !RUNNER_HOST_OPS.contains(&"legendary_eos_status"),
        "legendary_eos_status"
    );
}

/// Scan the source of `route`: the arm names, and which arms decode a `RunnerHost` before their `(op, args)`
/// call finishes naming the decode type. rustfmt wrapping a long decode type does not matter: only the text
/// before the first `(op, args)` is looked at.
#[test]
fn runner_host_ops_are_exactly_the_route_arms_that_decode_a_host() {
    let source = include_str!("../src/lib.rs");
    let start = source
        .find("async fn route(")
        .expect("lib.rs has an `async fn route(`");
    let body = &source[start..];
    let end = body
        .find("\n}\n")
        .expect("route closes with a brace at column 0");
    let body = &body[..end];

    // (name, text of the arm up to the next arm header)
    let mut arms: Vec<(String, String)> = Vec::new();
    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("\"legendary_") && trimmed.ends_with("\" => {") {
            let name = trimmed
                .trim_end_matches(" => {")
                .trim_matches('"')
                .to_string();
            arms.push((name, String::new()));
        } else if let Some((_, text)) = arms.last_mut() {
            text.push_str(line);
            text.push('\n');
        }
    }

    let mut names: Vec<&str> = Vec::new();
    let mut host_takers: Vec<&str> = Vec::new();
    for (name, text) in &arms {
        let call = text
            .find("(op, args)")
            .unwrap_or_else(|| panic!("the scan broke: arm {name} has no `(op, args)`"));
        names.push(name);
        if text[..call].contains("RunnerHost") {
            host_takers.push(name);
        }
    }

    let mut listed: Vec<&str> = OPS.iter().chain(CLI_ONLY_OPS).copied().collect();
    listed.sort_unstable();
    names.sort_unstable();
    assert_eq!(
        names, listed,
        "the route arms differ from OPS + CLI_ONLY_OPS"
    );
    host_takers.sort_unstable();
    assert_eq!(
        host_takers, RUNNER_HOST_OPS,
        "RUNNER_HOST_OPS differs from the route arms that decode a RunnerHost"
    );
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

/// The stub binary replayed through the real runner (`call_runner` over a `SpawnClass::Helper` child).
#[cfg(feature = "harness")]
mod stub {
    use super::*;
    use gamelib_core::process::Pipe;
    use gamelib_launch::runner::call_runner::{
        call_runner, run_abort, ExecResult, RunnerCallArgs, RunnerHost, RunnerProps, SpawnClassArg,
    };
    use gamelib_launch::runner::stream::OutputSink;
    use gamelib_launch::runner::RunnerName;
    use std::collections::BTreeMap;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    const STUB: &str = env!("CARGO_BIN_EXE_gamelib-legendary-stub");

    fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Records what the observer sees, per pipe.
    #[derive(Default)]
    struct Recorder {
        chunks: Mutex<Vec<(Pipe, String)>>,
    }

    impl Recorder {
        fn text(&self, pipe: Pipe) -> String {
            lock(&self.chunks)
                .iter()
                .filter(|(p, _)| *p == pipe)
                .map(|(_, t)| t.as_str())
                .collect()
        }
    }

    impl OutputSink for Recorder {
        fn chunk(&self, pipe: Pipe, text: &str) {
            lock(&self.chunks).push((pipe, text.to_string()));
        }
    }

    fn write_case(dir: &Path, chunks: &Value, meta: &Value) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("chunks.json"), chunks.to_string()).unwrap();
        std::fs::write(dir.join("meta.json"), meta.to_string()).unwrap();
    }

    fn host(home: &FakeHome) -> RunnerHost {
        let mut env: BTreeMap<String, String> = home
            .env()
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned()))
            .collect();
        // What a child needs to start at all; nothing of the real profile.
        for key in ["PATH", "SystemRoot"] {
            if let Ok(value) = std::env::var(key) {
                env.insert(key.to_string(), value);
            }
        }
        RunnerHost {
            env,
            path: String::new(),
        }
    }

    fn call_args(case: &Path, record: &Path, config: &Path, abort_id: &str) -> RunnerCallArgs {
        let env = [
            ("GAMELIB_LEGENDARY_STUB_CASE", case),
            ("GAMELIB_LEGENDARY_STUB_RECORD", record),
            ("LEGENDARY_CONFIG_PATH", config),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned()))
        .collect();
        RunnerCallArgs {
            stream_id: String::new(),
            command_parts: vec!["list".into(), "--json".into()],
            runner: RunnerProps {
                name: RunnerName::Legendary,
                bin: STUB.into(),
                dir: None,
                log_prefix: "Legendary".into(),
            },
            env: gamelib_launch::runner::call_runner::EnvList(env),
            wrappers: Vec::new(),
            log_message_prefix: None,
            log_targets: Vec::new(),
            log_sanitizer: None,
            abort_id: Some(abort_id.into()),
            track_key: None,
            cwd: None,
            skip_error_handler: true,
            observe: true,
            spawn_class: SpawnClassArg::Helper,
            game_program: None,
        }
    }

    async fn run(
        ctx: &LegendaryCtx,
        args: RunnerCallArgs,
        home: &FakeHome,
        sink: Arc<Recorder>,
    ) -> ExecResult {
        call_runner(&ctx.launch, args, &host(home), sink).await
    }

    #[tokio::test]
    async fn a_case_is_replayed_to_each_pipe_with_its_exit_code_and_a_record() {
        let home = FakeHome::new("legendary-stub-");
        let ctx = ctx(&home);
        let tmp = tempfile::tempdir().unwrap();
        let case = tmp.path().join("case");
        let chunks = json!([
            { "pipe": "stdout", "text": "[cli] INFO: first line\n", "delayMs": 1 },
            { "pipe": "stderr", "text": "[Core] WARN: a warning\n", "delayMs": 0 },
            { "pipe": "stdout", "text": "Progress: 50.00%\r\n", "delayMs": 1000 },
        ]);
        write_case(
            &case,
            &chunks,
            &json!({ "source": "synthetic", "exit": { "code": 3, "signal": null } }),
        );
        let record = tmp.path().join("record.json");
        let config = home.root().join("legendaryConfig").join("legendary");
        let sink = Arc::new(Recorder::default());
        let started = Instant::now();
        let result = run(
            &ctx,
            call_args(&case, &record, &config, "stub-replay"),
            &home,
            sink.clone(),
        )
        .await;

        // A recorded delay is capped, so a long one costs nothing.
        assert!(started.elapsed() < Duration::from_secs(20));
        // Each pipe's text is the in-order concatenation of that pipe's chunks, CRLF included.
        assert_eq!(
            sink.text(Pipe::Stdout),
            "[cli] INFO: first line\nProgress: 50.00%\r\n"
        );
        assert_eq!(sink.text(Pipe::Stderr), "[Core] WARN: a warning\n");
        assert_eq!(result.error.as_deref(), Some("Process exited with code 3"));
        assert_eq!(result.abort, None);

        let recorded: Value =
            serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
        assert_eq!(recorded["argv"], json!(["list", "--json"]));
        assert_eq!(
            recorded["legendaryConfigPath"],
            json!(config.to_string_lossy())
        );
    }

    #[tokio::test]
    async fn a_zero_exit_is_a_clean_result() {
        let home = FakeHome::new("legendary-stub-");
        let ctx = ctx(&home);
        let tmp = tempfile::tempdir().unwrap();
        let case = tmp.path().join("case");
        write_case(
            &case,
            &json!([{ "pipe": "stdout", "text": "done\n", "delayMs": 0 }]),
            &json!({ "exit": { "code": 0, "signal": null } }),
        );
        let record = tmp.path().join("record.json");
        let config = home.root().join("cfg");
        let sink = Arc::new(Recorder::default());
        let result = run(
            &ctx,
            call_args(&case, &record, &config, "stub-clean"),
            &home,
            sink.clone(),
        )
        .await;
        assert_eq!(result.error, None, "{result:?}");
        assert_eq!(sink.text(Pipe::Stdout), "done\n");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_recorded_signal_is_raised_on_the_stub() {
        let home = FakeHome::new("legendary-stub-");
        let ctx = ctx(&home);
        let tmp = tempfile::tempdir().unwrap();
        let case = tmp.path().join("case");
        write_case(
            &case,
            &json!([{ "pipe": "stderr", "text": "dying\n", "delayMs": 0 }]),
            &json!({ "exit": { "code": null, "signal": "SIGTERM" } }),
        );
        let record = tmp.path().join("record.json");
        let config = home.root().join("cfg");
        let result = run(
            &ctx,
            call_args(&case, &record, &config, "stub-signal"),
            &home,
            Arc::new(Recorder::default()),
        )
        .await;
        assert_eq!(
            result.error.as_deref(),
            Some("Process terminated with signal SIGTERM")
        );
    }

    #[tokio::test]
    async fn a_held_stub_is_ended_by_run_abort() {
        let home = FakeHome::new("legendary-stub-");
        let ctx = ctx(&home);
        let tmp = tempfile::tempdir().unwrap();
        let case = tmp.path().join("case");
        write_case(
            &case,
            &json!([{ "pipe": "stdout", "text": "working\n", "delayMs": 0 }]),
            &json!({ "hold": true, "exit": { "code": 0, "signal": null } }),
        );
        let record = tmp.path().join("record.json");
        let config = home.root().join("cfg");
        let args = call_args(&case, &record, &config, "stub-hold");
        let launch = ctx.launch.clone();
        let home_ref = &home;
        let sink = Arc::new(Recorder::default());
        let call = run(&ctx, args, home_ref, sink.clone());
        let abort = async {
            // The stub writes its record first, so the file shows the child is running and the abort
            // table holds the call's entry.
            for _ in 0..400 {
                if record.exists() && !sink.text(Pipe::Stdout).is_empty() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            assert!(
                run_abort(&launch, "stub-hold"),
                "the call was not registered"
            );
        };
        let started = Instant::now();
        let (result, ()) = tokio::join!(call, abort);
        assert_eq!(result.abort, Some(true), "{result:?}");
        assert_eq!(result.error, None);
        assert!(started.elapsed() < Duration::from_secs(20));
        assert_eq!(sink.text(Pipe::Stdout), "working\n");
    }
}

/// Boot's reconcile forgets the stored `userInfo` and nothing else (98.4-11): the other keys of the same store stay, and a second
/// call over a store without the key still answers `true`.
#[test]
fn forget_stored_user_info_removes_the_key_and_only_the_key() {
    use gamelib_legendary::auth::user_info::forget_stored_user_info;
    use gamelib_store::json::Json;
    use gamelib_store::table::row_for_key;

    let home = FakeHome::new("legendary-forget-user-info-");
    let ctx = ctx(&home);
    let engine = &ctx.launch.engine;
    let store = engine
        .host
        .open_row(
            row_for_key("store/config").expect("the config row"),
            engine.paths.user_data.join("store").join("config.json"),
        )
        .unwrap();
    store.set("userInfo", Json::Str("account".into())).unwrap();
    store.set("language", Json::Str("de".into())).unwrap();

    assert!(forget_stored_user_info(&ctx));
    assert!(store.get("userInfo").is_none(), "the account is forgotten");
    assert!(store.get("language").is_some(), "no other key is touched");
    assert!(
        forget_stored_user_info(&ctx),
        "forgetting what is not there holds"
    );
}
