//! The scaffold contract of `gamelib-gog` (Phase 92-03): the op slices, their route arms, the dispatch contract, the
//! derived layout, the context's port slots and state cells, the environment-read scan, the harness helpers and the
//! `gamelib-gog-stub` binary. Later 92 Rust plans add ops to their own slice and keep this file green.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use gamelib_core::clock::SystemClock;
use gamelib_core::login_window::{
    CookieRead, LoginFuture, LoginWindow, LoginWindowError, NavEvent, StorageClearReport,
};
use gamelib_core::process::Pipe;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::http::{Http, HttpError, HttpFuture, Request};
use gamelib_gog::runner::{GogRunner, SeamFuture};
use gamelib_gog::testing::{
    assert_floor, fragment, golden_cases_in, manifest_of, Chunk, Fragmentation, Pipe as TestPipe,
};
use gamelib_gog::{
    cli_only_ops, dispatch, dispatch_sync, guarded, ops, runner_host_ops, OpSlice, SLICES, TEST_OPS,
};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{
    ExecResult, RunnerCallArgs, RunnerHost, RunnerProps, SpawnClassArg,
};
use gamelib_launch::runner::stream::OutputSink;
use gamelib_launch::runner::RunnerName;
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

fn ctx_with(root: &Path, shutdown: Shutdown) -> GogCtx {
    GogCtx::new(
        launch_ctx(root, shutdown),
        GogPaths::derive(root, root, &root.join("tools")),
        Platform::Linux,
    )
}

fn ctx(home: &FakeHome) -> GogCtx {
    ctx_with(home.root(), Shutdown::new())
}

// ---------------------------------------------------------------------------------------------------------
// The slices
// ---------------------------------------------------------------------------------------------------------

/// The eight slice modules and the source file each one's `route` lives in.
const SLICE_SOURCES: [(&str, &str); 8] = [
    ("auth", include_str!("../src/auth/mod.rs")),
    ("boot", include_str!("../src/boot/mod.rs")),
    ("game", include_str!("../src/game/mod.rs")),
    ("launch", include_str!("../src/launch/mod.rs")),
    ("library", include_str!("../src/library/mod.rs")),
    ("presence", include_str!("../src/presence.rs")),
    ("saves", include_str!("../src/saves/mod.rs")),
    ("setup", include_str!("../src/setup.rs")),
];

const LIB_SOURCE: &str = include_str!("../src/lib.rs");

fn sorted_unique(list: &[&str]) -> bool {
    list.windows(2).all(|w| w[0] < w[1])
}

#[test]
fn slice_tables_are_sorted_unique_disjoint_and_prefixed() {
    let mut seen: Vec<&str> = Vec::new();
    for slice in SLICES {
        for (what, list) in [
            ("ops", slice.ops),
            ("cli_only_ops", slice.cli_only_ops),
            ("runner_host_ops", slice.runner_host_ops),
        ] {
            assert!(sorted_unique(list), "{} {what}: {list:?}", slice.module);
            assert!(
                list.iter().all(|op| op.starts_with("gog_")),
                "{} {what}: {list:?}",
                slice.module
            );
        }
        // `ops` and `cli_only_ops` are disjoint, and no name is in two slices.
        for op in slice.ops.iter().chain(slice.cli_only_ops) {
            assert!(
                !seen.contains(op),
                "{op} is listed twice ({})",
                slice.module
            );
            seen.push(op);
        }
    }
    // The merged tables are the sorted unions.
    let mut all_ops: Vec<&str> = SLICES.iter().flat_map(|s| s.ops.iter().copied()).collect();
    all_ops.sort_unstable();
    assert_eq!(ops(), all_ops);
    assert!(sorted_unique(&cli_only_ops()));
    assert!(sorted_unique(&runner_host_ops()));
}

#[test]
fn every_slice_op_is_in_ops_or_cli_only_ops_once_and_host_ops_are_a_subset() {
    // D-20, relaxed by 92.1 (92-03 owed line): an op that gains an app channel moves from `cli_only_ops` to `ops`, so `ops` is no
    // longer empty. Each list is sorted (the first test), `ops` and `cli_only_ops` are disjoint, and a runner host op is in
    // exactly one of the two.
    for slice in SLICES {
        for op in slice.ops {
            assert!(
                !slice.cli_only_ops.contains(op),
                "{op} is in both lists of {}",
                slice.module
            );
        }
        for op in slice.runner_host_ops {
            let listed = slice
                .ops
                .iter()
                .chain(slice.cli_only_ops)
                .filter(|o| *o == op)
                .count();
            assert_eq!(
                listed, 1,
                "{op} is a runner host op of {} but is in {listed} of its op lists",
                slice.module
            );
        }
    }
    // The merged tables hold every op once: `ops` and `cli_only_ops` are disjoint across the slices.
    let (app, cli) = (ops(), cli_only_ops());
    assert!(app.iter().all(|op| !cli.contains(op)));
}

#[test]
fn test_ops_never_reach_a_slice() {
    assert_eq!(TEST_OPS, ["gog_test_echo", "gog_test_panic"]);
    let release: Vec<&str> = ops().into_iter().chain(cli_only_ops()).collect();
    for op in TEST_OPS {
        assert!(!release.contains(op), "{op}");
    }
}

#[test]
fn the_eight_slices_are_listed_once_in_lib_rs_sorted_by_module() {
    let modules: Vec<&str> = SLICES.iter().map(|s| s.module).collect();
    let expected: Vec<&str> = SLICE_SOURCES.iter().map(|(m, _)| *m).collect();
    assert_eq!(modules, expected);
    assert!(sorted_unique(&modules));
    let lib = strip_comments(LIB_SOURCE);
    for module in &modules {
        assert_eq!(
            lib.matches(&format!("{module}::SLICE,")).count(),
            1,
            "{module}::SLICE is not listed exactly once in lib.rs"
        );
    }
}

/// Source text with the `//` comments dropped, so a name in a comment is not read as code. A `//` inside a string
/// literal stays. (Block comments, raw strings and character literals holding a quote are not handled: the scanned
/// files use none.)
fn strip_comments(source: &str) -> String {
    let mut out = String::new();
    for line in source.lines() {
        let mut in_string = false;
        let mut escaped = false;
        let mut prev = '\0';
        let mut kept = String::new();
        for c in line.chars() {
            if in_string {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    in_string = false;
                }
            } else if c == '"' {
                in_string = true;
            } else if c == '/' && prev == '/' {
                kept.pop();
                break;
            }
            kept.push(c);
            prev = c;
        }
        out.push_str(&kept);
        out.push('\n');
    }
    out
}

/// The `"gog_..."` string literals of comment-stripped source.
fn op_literals(source: &str) -> Vec<String> {
    let text = strip_comments(source);
    let mut found = Vec::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find("\"gog_") {
        let after = &rest[start + 1..];
        let Some(end) = after.find('"') else { break };
        let name = &after[..end];
        if name.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            found.push(name.to_string());
        }
        rest = &after[end + 1..];
    }
    found
}

/// The route arms of one slice file: `(name, decodes a RunnerHost)`. An arm opens with a line holding only
/// `"gog_..." => {`; it decodes a host when `RunnerHost` appears before the first `(op, args)` of its text, so rustfmt
/// wrapping a long decode type does not matter.
fn route_arms(source: &str) -> Vec<(String, bool)> {
    let text = strip_comments(source);
    let mut arms: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("\"gog_") && trimmed.ends_with("\" => {") {
            let name = trimmed
                .trim_end_matches(" => {")
                .trim_matches('"')
                .to_string();
            arms.push((name, String::new()));
        } else if let Some((_, body)) = arms.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    arms.into_iter()
        .map(|(name, body)| {
            let call = body
                .find("(op, args)")
                .unwrap_or_else(|| panic!("the scan broke: arm {name} has no `(op, args)`"));
            let host = body[..call].contains("RunnerHost");
            (name, host)
        })
        .collect()
}

/// The slice's lists against its route arms: the arms are exactly `ops` and `cli_only_ops`, and an arm decodes a
/// `RunnerHost` exactly when it is in `runner_host_ops`.
fn check_slice(
    source: &str,
    ops: &[&str],
    cli_only: &[&str],
    host_ops: &[&str],
) -> Result<(), String> {
    let arms = route_arms(source);
    let mut names: Vec<&str> = arms.iter().map(|(n, _)| n.as_str()).collect();
    names.sort_unstable();
    let mut listed: Vec<&str> = ops.iter().chain(cli_only).copied().collect();
    listed.sort_unstable();
    if names != listed {
        return Err(format!("arms {names:?} differ from the lists {listed:?}"));
    }
    let mut takers: Vec<&str> = arms
        .iter()
        .filter(|(_, host)| *host)
        .map(|(n, _)| n.as_str())
        .collect();
    takers.sort_unstable();
    if takers != host_ops {
        return Err(format!(
            "runner host ops {host_ops:?} differ from the arms that decode a host {takers:?}"
        ));
    }
    Ok(())
}

#[test]
fn each_slices_route_arms_equal_its_lists_and_its_host_ops() {
    for ((module, source), slice) in SLICE_SOURCES.iter().zip(SLICES) {
        assert_eq!(*module, slice.module);
        if let Err(e) = check_slice(source, slice.ops, slice.cli_only_ops, slice.runner_host_ops) {
            panic!("{module}: {e}");
        }
    }
}

#[test]
fn lib_rs_names_no_op_outside_test_ops() {
    let mut found = op_literals(LIB_SOURCE);
    found.sort();
    found.dedup();
    assert_eq!(found, TEST_OPS, "lib.rs names an op beyond TEST_OPS");
}

#[test]
fn the_scans_can_fail_on_planted_text() {
    let good = "match op {\n    \"gog_a\" => {\n        let x: (u8, RunnerHost) = decode(op, args)?;\n    }\n    \"gog_b\" => {\n        let y = decode_one::<B>(op, args)?;\n    }\n}\n";
    assert_eq!(
        check_slice(good, &[], &["gog_a", "gog_b"], &["gog_a"]),
        Ok(())
    );
    // An arm that is not listed.
    assert!(check_slice(good, &[], &["gog_a"], &["gog_a"]).is_err());
    // A listed op with no arm.
    assert!(check_slice(good, &[], &["gog_a", "gog_b", "gog_c"], &["gog_a"]).is_err());
    // An arm that decodes a host but is not a host op, and a host op whose arm does not decode one.
    assert!(check_slice(good, &[], &["gog_a", "gog_b"], &[]).is_err());
    assert!(check_slice(good, &[], &["gog_a", "gog_b"], &["gog_a", "gog_b"]).is_err());
    // An arm in a comment is not an arm.
    let commented = "// \"gog_a\" => {\n//     decode(op, args)\n";
    assert!(check_slice(commented, &[], &["gog_a"], &[]).is_err());
    assert_eq!(check_slice(commented, &[], &[], &[]), Ok(()));
    // Op literals: found in code, not in a comment.
    assert_eq!(
        op_literals("let a = \"gog_x\"; // \"gog_y\"\n"),
        ["gog_x".to_string()]
    );
    // A `//` inside a string literal is not a comment.
    assert_eq!(
        op_literals("let a = \"http://x\"; let b = \"gog_z\";\n"),
        ["gog_z".to_string()]
    );
}

#[tokio::test]
async fn every_slice_route_answers_the_fixed_unrouted_text() {
    let home = FakeHome::new("gog-scaffold-");
    let ctx = ctx(&home);
    for OpSlice { module, route, .. } in SLICES {
        let got = route("gog_nothing", &[json!("/Users/someone/secret")], &ctx).await;
        assert_eq!(got, Err("gog_nothing:unrouted".to_string()), "{module}");
    }
}

// ---------------------------------------------------------------------------------------------------------
// The dispatch contract
// ---------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn an_unknown_op_is_named() {
    let home = FakeHome::new("gog-scaffold-");
    let got = dispatch("gog_nope", &[], &ctx(&home)).await;
    assert_eq!(got, Err("unknown op: gog_nope".to_string()));
}

#[tokio::test]
async fn bad_args_answer_the_fixed_text_and_never_echo_the_input() {
    let home = FakeHome::new("gog-scaffold-");
    let ctx = ctx(&home);
    let secret = "/Users/someone/secret-profile-path";
    let op = "gog_test_echo";
    let want = Err(format!("{op}:bad-args"));
    let bad: Vec<Vec<Value>> = vec![
        vec![json!(secret)],
        vec![json!({ "n": secret })],
        vec![json!({ "n": 1, "extra": secret })],
        vec![json!({}), json!(secret)],
        vec![json!(1), json!(2)],
        vec![],
    ];
    for args in bad {
        assert_eq!(dispatch(op, &args, &ctx).await, want, "{args:?}");
    }
    assert_eq!(dispatch(op, &[json!({ "n": 7 })], &ctx).await, Ok(json!(7)));
}

#[tokio::test]
async fn a_panicking_op_answers_panic() {
    let home = FakeHome::new("gog-scaffold-");
    let got = dispatch("gog_test_panic", &[], &ctx(&home)).await;
    assert_eq!(got, Err("gog_test_panic:panic".to_string()));
}

#[tokio::test]
async fn a_cancelled_token_answers_shutdown_and_starts_no_work() {
    let home = FakeHome::new("gog-scaffold-");
    let shutdown = Shutdown::new();
    // `drain` cancels the token; nothing is registered yet, so it returns at once.
    assert!(shutdown.drain(std::time::Duration::ZERO).is_empty());
    let ctx = ctx_with(home.root(), shutdown);
    let got = dispatch("gog_test_echo", &[json!({ "n": 1 })], &ctx).await;
    assert_eq!(got, Err("gog_test_echo:shutdown".to_string()));
    // The work future itself is never polled once the token is cancelled.
    let started = Arc::new(AtomicBool::new(false));
    let flag = started.clone();
    let got = guarded("gog_probe", &ctx, async move {
        flag.store(true, Ordering::SeqCst);
        Ok(json!(null))
    })
    .await;
    assert_eq!(got, Err("gog_probe:shutdown".to_string()));
    assert!(!started.load(Ordering::SeqCst), "the work was started");
}

#[tokio::test]
async fn a_running_op_holds_a_gog_registrant_until_it_ends() {
    let home = FakeHome::new("gog-scaffold-");
    let ctx = ctx(&home);
    let seen = guarded("gog_probe", &ctx, async {
        // `drain` with a zero budget cancels the token and reports who is still registered: this op, as `gog`.
        Ok(json!(ctx.shutdown().drain(std::time::Duration::ZERO)))
    })
    .await;
    assert_eq!(seen, Ok(json!(["gog"])));
    // The registrant is released with the op: nothing is left to drain afterwards.
    assert!(ctx.shutdown().drain(std::time::Duration::ZERO).is_empty());
}

#[test]
fn the_synchronous_entry_point_refuses_to_run_inside_a_runtime() {
    let home = FakeHome::new("gog-scaffold-");
    let ctx = ctx(&home);
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let got = rt.block_on(async { dispatch_sync("gog_test_echo", &[json!({ "n": 1 })], &ctx) });
    assert_eq!(got, Err("gog_test_echo:wrong-thread".to_string()));
    // On a plain thread it runs.
    assert_eq!(
        dispatch_sync("gog_test_echo", &[json!({ "n": 1 })], &ctx),
        Ok(json!(1))
    );
}

// ---------------------------------------------------------------------------------------------------------
// The layout and the context
// ---------------------------------------------------------------------------------------------------------

#[test]
fn the_derived_layout_matches_the_typescript_one() {
    let app = Path::new("/app");
    let user = Path::new("/user");
    let tools = Path::new("/app/tools");
    let p = GogPaths::derive(app, user, tools);
    // `deriveGogPaths`: gogdlConfigPath = join(appFolder, 'gogdlConfig', 'heroic_gogdl'), gogSupportPath under it,
    // gogRedistPath = join(toolsPath, 'redist', 'gog'), gogdlAuthConfig = join(userData, 'gog_store', 'auth.json').
    assert_eq!(p.gogdl_config_root, Path::new("/app/gogdlConfig"));
    assert_eq!(
        p.gogdl_config_path,
        Path::new("/app/gogdlConfig/heroic_gogdl")
    );
    assert_eq!(
        p.gog_support_path,
        Path::new("/app/gogdlConfig/heroic_gogdl/gog-support")
    );
    assert_eq!(
        p.manifests_dir,
        Path::new("/app/gogdlConfig/heroic_gogdl/manifests")
    );
    assert_eq!(p.gog_redist_path, Path::new("/app/tools/redist/gog"));
    assert_eq!(p.store_dir, Path::new("/user/gog_store"));
    assert_eq!(p.auth_json, Path::new("/user/gog_store/auth.json"));
    assert_eq!(
        p.installed_json,
        Path::new("/user/gog_store/installed.json")
    );
}

#[test]
fn the_context_is_send_sync_and_clone() {
    fn assert_traits<T: Send + Sync + Clone>() {}
    assert_traits::<GogCtx>();
}

#[test]
fn building_a_context_spawns_and_waits_on_nothing() {
    // No runtime exists on this thread and the build returns at once (D-17).
    let home = FakeHome::new("gog-scaffold-");
    let started = std::time::Instant::now();
    let ctx = ctx(&home);
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    assert_eq!(ctx.platform, Platform::Linux);
    assert!(!ctx.has_login_window());
}

/// A scripted runner: answers one fixed result and spawns nothing.
struct Scripted;

impl GogRunner for Scripted {
    fn run<'a>(
        &'a self,
        _args: RunnerCallArgs,
        _host: &'a RunnerHost,
        _sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async {
            ExecResult {
                stdout: "scripted".into(),
                stderr: String::new(),
                full_command: String::new(),
                error: None,
                abort: None,
            }
        })
    }
}

/// An `Http` that refuses every request.
struct RefusingHttp;

impl Http for RefusingHttp {
    fn send(&self, _request: Request) -> HttpFuture<'_> {
        Box::pin(async { Err(HttpError::Cancelled) })
    }
}

fn refuse<T: Send + 'static>() -> LoginFuture<T> {
    Box::pin(async { Err(LoginWindowError("test-refusal")) })
}

/// A login window that opens one window and refuses everything else.
struct OneWindow;

impl LoginWindow for OneWindow {
    fn open(&self, _url: String, _visible: bool, _user_agent: String) -> LoginFuture<String> {
        Box::pin(async { Ok("w1".to_string()) })
    }

    fn cookies(&self, _l: String, _h: String, _n: Vec<String>) -> LoginFuture<CookieRead> {
        refuse()
    }

    fn cookies_for_domain(
        &self,
        _l: String,
        _d: String,
        _n: Vec<String>,
    ) -> LoginFuture<CookieRead> {
        refuse()
    }

    fn take_events(&self, _label: String) -> LoginFuture<Vec<NavEvent>> {
        refuse()
    }

    fn close(&self, _label: String) -> LoginFuture<bool> {
        refuse()
    }

    fn clear_cookies(&self, _label: String, _domain: String) -> LoginFuture<u64> {
        refuse()
    }

    fn clear_storage(
        &self,
        _origin: String,
        _user_agent: String,
    ) -> LoginFuture<StorageClearReport> {
        refuse()
    }
}

fn runner_args(bin: &str, env: Vec<(String, String)>, abort_id: &str) -> RunnerCallArgs {
    RunnerCallArgs {
        stream_id: String::new(),
        command_parts: vec!["auth".into(), "--code".into()],
        runner: RunnerProps {
            name: RunnerName::Gog,
            bin: bin.into(),
            dir: None,
            log_prefix: "Gog".into(),
        },
        env: gamelib_launch::runner::call_runner::EnvList(env.into_iter().collect()),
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
    }
}

/// Records what the observer sees, per pipe.
#[derive(Default)]
struct Recorder {
    chunks: std::sync::Mutex<Vec<(Pipe, String)>>,
}

impl Recorder {
    fn text(&self, pipe: Pipe) -> String {
        self.chunks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|(p, _)| *p == pipe)
            .map(|(_, t)| t.as_str())
            .collect()
    }
}

impl OutputSink for Recorder {
    fn chunk(&self, pipe: Pipe, text: &str) {
        self.chunks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((pipe, text.to_string()));
    }
}

#[test]
fn each_with_builder_replaces_its_slot_and_the_defaults_are_the_launch_ones() {
    let home = FakeHome::new("gog-scaffold-");
    let base = ctx(&home);
    // The default HTTP seam is the information context's own.
    let launch_http: *const dyn Http = base.launch.info.http.as_ref();
    assert!(std::ptr::addr_eq(
        base.http() as *const dyn Http,
        launch_http
    ));
    let replaced = base.clone().with_http(Arc::new(RefusingHttp));
    assert!(!std::ptr::addr_eq(
        replaced.http() as *const dyn Http,
        launch_http
    ));
    // The default login window answers `no-window` and is not "installed"; a replacement is.
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    assert!(!base.has_login_window());
    let got = rt.block_on(
        base.login_window()
            .open("https://x.test".into(), false, String::new()),
    );
    assert_eq!(got, Err(LoginWindowError("no-window")));
    let windowed = base.clone().with_login_window(Arc::new(OneWindow));
    assert!(windowed.has_login_window());
    let got = rt.block_on(windowed.login_window().open(
        "https://x.test".into(),
        false,
        String::new(),
    ));
    assert_eq!(got, Ok("w1".to_string()));
    // A replaced runner answers instead of the production one.
    let scripted = base.clone().with_runner(Arc::new(Scripted));
    let host = RunnerHost::default();
    let sink = Arc::new(Recorder::default());
    let result = rt.block_on(scripted.runner().run(
        runner_args("/no/such/gogdl", Vec::new(), "x"),
        &host,
        sink,
    ));
    assert_eq!(result.stdout, "scripted");
    // The original is untouched by a builder on a clone.
    assert!(!base.has_login_window());
}

#[test]
fn clones_share_the_state_cells_and_a_new_context_has_its_own() {
    let home = FakeHome::new("gog-scaffold-");
    let a = ctx(&home);
    let b = a.clone();
    assert!(std::ptr::eq(a.auth(), b.auth()));
    assert!(std::ptr::eq(a.library(), b.library()));
    assert!(std::ptr::eq(a.mirror(), b.mirror()));
    assert!(std::ptr::eq(a.presence(), b.presence()));
    let other = ctx(&home);
    assert!(!std::ptr::eq(a.auth(), other.auth()));
    assert!(!std::ptr::eq(a.library(), other.library()));
}

#[test]
fn the_accessors_read_the_launch_context() {
    let home = FakeHome::new("gog-scaffold-");
    let shutdown = Shutdown::new();
    let ctx = ctx_with(home.root(), shutdown.clone());
    // Headless: no UI, no dialogs. The emitter is a null one and accepts a push.
    assert!(ctx.ui().is_none());
    assert!(ctx.dialogs().is_none());
    ctx.emitter().emit("gog_test_channel", Vec::new());
    assert!(ctx.clock().now_ms() > 0);
    // The shutdown handle is the engine's: cancelling the one given in cancels it here.
    assert!(!ctx.shutdown().token().is_cancelled());
    assert!(shutdown.drain(std::time::Duration::ZERO).is_empty());
    assert!(ctx.shutdown().token().is_cancelled());
}

// ---------------------------------------------------------------------------------------------------------
// No environment reads
// ---------------------------------------------------------------------------------------------------------

/// Whether comment-stripped source reads the process environment or a profile path of its own. `env!(...)` (a compile
/// time constant) is not a read.
fn reads_environment(source: &str) -> Option<&'static str> {
    let text = strip_comments(source);
    [
        "std::env",
        "env::var",
        "env::args",
        "env::current_dir",
        "env::temp_dir",
        "home_dir",
        "var_os",
    ]
    .into_iter()
    .find(|needle| text.contains(needle))
}

fn rust_sources(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn nothing_under_src_reads_the_environment_except_the_stub() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_sources(&src, &mut files);
    // The scan walked the tree: the scaffold's own modules are in it.
    assert!(files.len() >= 23, "{} files", files.len());
    let stub = src.join("bin").join("gogdl_stub.rs");
    assert!(files.contains(&stub));
    for file in files.iter().filter(|f| **f != stub) {
        let text = std::fs::read_to_string(file).unwrap();
        assert_eq!(reads_environment(&text), None, "{}", file.display());
    }
    // The stub is the one reader, so the scan is not blind.
    let stub_text = std::fs::read_to_string(&stub).unwrap();
    assert!(reads_environment(&stub_text).is_some());
}

#[test]
fn the_environment_scan_can_fail_on_planted_text() {
    for planted in [
        "let a = std::env::var(\"HOME\");",
        "use std::env;\nlet a = env::var(\"X\");",
        "let a = std::env::vars_os();",
        "let h = dirs::home_dir();",
    ] {
        assert!(reads_environment(planted).is_some(), "{planted}");
    }
    assert_eq!(
        reads_environment("// std::env::var is not called here\nlet a = env!(\"CARGO_PKG_NAME\");"),
        None
    );
}

// ---------------------------------------------------------------------------------------------------------
// The harness helpers
// ---------------------------------------------------------------------------------------------------------

#[test]
fn manifest_of_reads_count_and_floor() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("MANIFEST.json"),
        r#"{"count": 12, "floor": 10}"#,
    )
    .unwrap();
    assert_eq!(manifest_of(dir.path()), (12, 10));
}

#[test]
fn golden_cases_are_sorted_and_skip_the_manifest_and_deltas() {
    let dir = tempfile::tempdir().unwrap();
    for (name, body) in [
        ("b.json", r#"{"input": {"n": 2}}"#),
        ("a.json", r#"{"input": {"n": 1}}"#),
        ("MANIFEST.json", r#"{"count": 2, "floor": 2}"#),
        ("deltas.json", "[]"),
        ("notes.txt", "not a case"),
    ] {
        std::fs::write(dir.path().join(name), body).unwrap();
    }
    let cases = golden_cases_in(dir.path());
    let names: Vec<&str> = cases.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["a", "b"]);
    assert_eq!(cases[0].1["input"]["n"], 1);
}

fn pipe_text(chunks: &[Chunk], pipe: TestPipe) -> String {
    chunks
        .iter()
        .filter(|c| c.pipe == pipe)
        .map(|c| c.text.as_str())
        .collect()
}

#[test]
fn fragment_keeps_the_joined_text_of_each_pipe_at_every_mode() {
    let recorded = vec![
        Chunk {
            pipe: TestPipe::Stdout,
            text: "first li".into(),
        },
        Chunk {
            pipe: TestPipe::Stderr,
            text: "warn: caf\u{e9}\n".into(),
        },
        Chunk {
            pipe: TestPipe::Stdout,
            text: "ne\nsecond line\nPro".into(),
        },
        Chunk {
            pipe: TestPipe::Stdout,
            text: "gress: 50%\r\n".into(),
        },
    ];
    for crlf in [false, true] {
        for mode in Fragmentation::ALL {
            let cut = fragment(&recorded, mode, crlf);
            let convert = |text: String| {
                if crlf {
                    text.replace("\r\n", "\n").replace('\n', "\r\n")
                } else {
                    text
                }
            };
            for pipe in [TestPipe::Stdout, TestPipe::Stderr] {
                assert_eq!(
                    pipe_text(&cut, pipe),
                    convert(pipe_text(&recorded, pipe)),
                    "{mode:?} crlf={crlf} {pipe:?}"
                );
            }
        }
    }
    // Line mode cuts at line ends: the three stdout lines are three pieces.
    let lines = fragment(&recorded, Fragmentation::Line, false);
    let stdout_pieces = lines.iter().filter(|c| c.pipe == TestPipe::Stdout).count();
    assert_eq!(stdout_pieces, 3);
    // Whole mode is one piece per pipe.
    assert_eq!(fragment(&recorded, Fragmentation::Whole, false).len(), 2);
}

#[test]
fn assert_floor_passes_at_the_floor_and_fails_below_it() {
    assert_floor("scaffold", 5, 5);
    assert_floor("scaffold", 6, 5);
    let below = std::panic::catch_unwind(|| assert_floor("scaffold", 4, 5));
    assert!(below.is_err());
}

// ---------------------------------------------------------------------------------------------------------
// The stub binary replayed through the real runner
// ---------------------------------------------------------------------------------------------------------

#[cfg(feature = "harness")]
mod stub {
    use super::*;
    use std::time::{Duration, Instant};

    const STUB: &str = env!("CARGO_BIN_EXE_gamelib-gog-stub");

    fn write_case(dir: &Path, chunks: &Value, meta: &Value) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("chunks.json"), chunks.to_string()).unwrap();
        std::fs::write(dir.join("meta.json"), meta.to_string()).unwrap();
    }

    fn host(home: &FakeHome) -> RunnerHost {
        let mut env: std::collections::BTreeMap<String, String> = home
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

    fn call_args(
        case: &Path,
        record: &Path,
        spawns: &Path,
        config: &Path,
        abort_id: &str,
    ) -> RunnerCallArgs {
        let env = [
            ("GAMELIB_GOG_STUB_CASE", case),
            ("GAMELIB_GOG_STUB_RECORD", record),
            ("GAMELIB_GOG_STUB_SPAWNS", spawns),
            ("GOGDL_CONFIG_PATH", config),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string_lossy().into_owned()))
        .collect();
        runner_args(STUB, env, abort_id)
    }

    #[tokio::test]
    async fn a_case_is_replayed_to_each_pipe_with_its_exit_code_a_record_and_a_spawn_line() {
        let home = FakeHome::new("gog-stub-");
        // The production runner, through the context's default slot.
        let ctx = ctx(&home);
        let tmp = tempfile::tempdir().unwrap();
        let case = tmp.path().join("case");
        let chunks = json!([
            { "pipe": "stdout", "text": "[gogdl] INFO: first line\n", "delayMs": 1 },
            { "pipe": "stderr", "text": "[Core] WARN: a warning\n", "delayMs": 0 },
            { "pipe": "stdout", "text": "Progress: 50.00%\r\n", "delayMs": 1000 },
        ]);
        write_case(
            &case,
            &chunks,
            &json!({ "source": "synthetic", "exit": { "code": 3, "signal": null } }),
        );
        let record = tmp.path().join("record.json");
        let spawns = tmp.path().join("spawns.txt");
        let config = home.root().join("gogdlConfig");
        let sink = Arc::new(Recorder::default());
        let started = Instant::now();
        let result = ctx
            .runner()
            .run(
                call_args(&case, &record, &spawns, &config, "stub-replay"),
                &host(&home),
                sink.clone(),
            )
            .await;

        // A recorded delay is capped, so a long one costs nothing.
        assert!(started.elapsed() < Duration::from_secs(20));
        // Each pipe's text is the in-order concatenation of that pipe's chunks, CRLF included.
        assert_eq!(
            sink.text(Pipe::Stdout),
            "[gogdl] INFO: first line\nProgress: 50.00%\r\n"
        );
        assert_eq!(sink.text(Pipe::Stderr), "[Core] WARN: a warning\n");
        assert_eq!(result.error.as_deref(), Some("Process exited with code 3"));
        assert_eq!(result.abort, None);

        let recorded: Value =
            serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
        assert_eq!(recorded["argv"], json!(["auth", "--code"]));
        assert_eq!(recorded["gogdlConfigPath"], json!(config.to_string_lossy()));
        // One spawn, one line: the stub's own process id.
        let pids = std::fs::read_to_string(&spawns).unwrap();
        let lines: Vec<&str> = pids.lines().collect();
        assert_eq!(lines.len(), 1, "{pids}");
        assert!(lines[0].parse::<u32>().is_ok(), "{pids}");
    }

    #[tokio::test]
    async fn a_zero_exit_is_a_clean_result_and_each_spawn_appends_a_line() {
        let home = FakeHome::new("gog-stub-");
        let ctx = ctx(&home);
        let tmp = tempfile::tempdir().unwrap();
        let case = tmp.path().join("case");
        write_case(
            &case,
            &json!([{ "pipe": "stdout", "text": "done\n", "delayMs": 0 }]),
            &json!({ "exit": { "code": 0, "signal": null } }),
        );
        let record = tmp.path().join("record.json");
        let spawns = tmp.path().join("spawns.txt");
        let config = home.root().join("cfg");
        for round in 0..2 {
            let sink = Arc::new(Recorder::default());
            let result = ctx
                .runner()
                .run(
                    call_args(
                        &case,
                        &record,
                        &spawns,
                        &config,
                        &format!("stub-clean-{round}"),
                    ),
                    &host(&home),
                    sink.clone(),
                )
                .await;
            assert_eq!(result.error, None, "{result:?}");
            assert_eq!(sink.text(Pipe::Stdout), "done\n");
        }
        let pids = std::fs::read_to_string(&spawns).unwrap();
        assert_eq!(pids.lines().count(), 2, "{pids}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_recorded_signal_is_raised_on_the_stub() {
        let home = FakeHome::new("gog-stub-");
        let ctx = ctx(&home);
        let tmp = tempfile::tempdir().unwrap();
        let case = tmp.path().join("case");
        write_case(
            &case,
            &json!([{ "pipe": "stderr", "text": "dying\n", "delayMs": 0 }]),
            &json!({ "exit": { "code": null, "signal": "SIGTERM" } }),
        );
        let result = ctx
            .runner()
            .run(
                call_args(
                    &case,
                    &tmp.path().join("record.json"),
                    &tmp.path().join("spawns.txt"),
                    &home.root().join("cfg"),
                    "stub-signal",
                ),
                &host(&home),
                Arc::new(Recorder::default()),
            )
            .await;
        assert_eq!(
            result.error.as_deref(),
            Some("Process terminated with signal SIGTERM")
        );
    }

    #[tokio::test]
    async fn a_held_stub_is_ended_by_the_runner_abort() {
        let home = FakeHome::new("gog-stub-");
        let ctx = ctx(&home);
        let tmp = tempfile::tempdir().unwrap();
        let case = tmp.path().join("case");
        write_case(
            &case,
            &json!([{ "pipe": "stdout", "text": "working\n", "delayMs": 0 }]),
            &json!({ "hold": true, "exit": { "code": 0, "signal": null } }),
        );
        let record = tmp.path().join("record.json");
        let args = call_args(
            &case,
            &record,
            &tmp.path().join("spawns.txt"),
            &home.root().join("cfg"),
            "stub-hold",
        );
        let sink = Arc::new(Recorder::default());
        let host = host(&home);
        let call = ctx.runner().run(args, &host, sink.clone());
        let abort = async {
            // The stub writes its record first, so the file shows the child is running and the abort table holds
            // the call's entry.
            for _ in 0..400 {
                if record.exists() && !sink.text(Pipe::Stdout).is_empty() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            assert!(
                ctx.runner().abort_run(&ctx.launch, "stub-hold"),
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
