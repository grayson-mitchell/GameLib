//! The scaffold contract of `gamelib-nile` (Phase 92.2-02): the op slices, their route arms, the dispatch contract, the
//! derived layout, the context's port slots and state cells, the environment-read scan and the `gamelib-nile-stub`
//! binary. Later 92.2 Rust plans add ops to their own slice and keep this file green.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::stream::OutputSink;
use gamelib_nile::ctx::{NileCtx, NilePaths, Platform};
use gamelib_nile::http::{Http, HttpError, HttpFuture, Request};
use gamelib_nile::runner::{NileRunner, SeamFuture};
use gamelib_nile::testing::{assert_floor, host_form, plain_root};
use gamelib_nile::{
    cli_only_ops, dispatch, dispatch_sync, guarded, ops, runner_host_ops, OpSlice, SLICES, TEST_OPS,
};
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

fn ctx_with(root: &Path, shutdown: Shutdown) -> NileCtx {
    NileCtx::new(
        launch_ctx(root, shutdown),
        NilePaths::derive(root, root, &root.join("tools")),
        Platform::Linux,
    )
}

fn ctx(home: &FakeHome) -> NileCtx {
    ctx_with(home.root(), Shutdown::new())
}

// ---------------------------------------------------------------------------------------------------------
// The slices
// ---------------------------------------------------------------------------------------------------------

/// The six slice modules and the source file each one's `route` lives in.
const SLICE_SOURCES: [(&str, &str); 6] = [
    ("auth", include_str!("../src/auth/mod.rs")),
    ("game", include_str!("../src/game/mod.rs")),
    ("launch", include_str!("../src/launch/mod.rs")),
    ("library", include_str!("../src/library/mod.rs")),
    ("runner", include_str!("../src/runner.rs")),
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
                list.iter().all(|op| op.starts_with("nile_")),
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
    assert_eq!(TEST_OPS, ["nile_test_echo", "nile_test_panic"]);
    let release: Vec<&str> = ops().into_iter().chain(cli_only_ops()).collect();
    for op in TEST_OPS {
        assert!(!release.contains(op), "{op}");
    }
}

#[test]
fn the_six_slices_are_listed_once_in_lib_rs_sorted_by_module() {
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

/// The `"nile_..."` string literals of comment-stripped source.
fn op_literals(source: &str) -> Vec<String> {
    let text = strip_comments(source);
    let mut found = Vec::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find("\"nile_") {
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
/// `"nile_..." => {`; it decodes a host when `RunnerHost` appears before the first `(op, args)` of its text, so rustfmt
/// wrapping a long decode type does not matter.
fn route_arms(source: &str) -> Vec<(String, bool)> {
    let text = strip_comments(source);
    let mut arms: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("\"nile_") && trimmed.ends_with("\" => {") {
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
    let good = "match op {\n    \"nile_a\" => {\n        let x: (u8, RunnerHost) = decode(op, args)?;\n    }\n    \"nile_b\" => {\n        let y = decode_one::<B>(op, args)?;\n    }\n}\n";
    assert_eq!(
        check_slice(good, &[], &["nile_a", "nile_b"], &["nile_a"]),
        Ok(())
    );
    // An arm that is not listed.
    assert!(check_slice(good, &[], &["nile_a"], &["nile_a"]).is_err());
    // A listed op with no arm.
    assert!(check_slice(good, &[], &["nile_a", "nile_b", "nile_c"], &["nile_a"]).is_err());
    // An arm that decodes a host but is not a host op, and a host op whose arm does not decode one.
    assert!(check_slice(good, &[], &["nile_a", "nile_b"], &[]).is_err());
    assert!(check_slice(good, &[], &["nile_a", "nile_b"], &["nile_a", "nile_b"]).is_err());
    // An arm in a comment is not an arm.
    let commented = "// \"nile_a\" => {\n//     decode(op, args)\n";
    assert!(check_slice(commented, &[], &["nile_a"], &[]).is_err());
    assert_eq!(check_slice(commented, &[], &[], &[]), Ok(()));
    // Op literals: found in code, not in a comment.
    assert_eq!(
        op_literals("let a = \"nile_x\"; // \"nile_y\"\n"),
        ["nile_x".to_string()]
    );
    // A `//` inside a string literal is not a comment.
    assert_eq!(
        op_literals("let a = \"http://x\"; let b = \"nile_z\";\n"),
        ["nile_z".to_string()]
    );
}

#[tokio::test]
async fn every_slice_route_answers_the_fixed_unrouted_text() {
    let home = FakeHome::new("nile-scaffold-");
    let ctx = ctx(&home);
    for OpSlice { module, route, .. } in SLICES {
        let got = route("nile_nothing", &[json!("/Users/someone/secret")], &ctx).await;
        assert_eq!(got, Err("nile_nothing:unrouted".to_string()), "{module}");
    }
}

// ---------------------------------------------------------------------------------------------------------
// The dispatch contract
// ---------------------------------------------------------------------------------------------------------

#[tokio::test]
async fn an_unknown_op_is_named() {
    let home = FakeHome::new("nile-scaffold-");
    let got = dispatch("nile_nope", &[], &ctx(&home)).await;
    assert_eq!(got, Err("unknown op: nile_nope".to_string()));
}

#[tokio::test]
async fn bad_args_answer_the_fixed_text_and_never_echo_the_input() {
    let home = FakeHome::new("nile-scaffold-");
    let ctx = ctx(&home);
    let secret = "/Users/someone/secret-profile-path";
    let op = "nile_test_echo";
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
    let home = FakeHome::new("nile-scaffold-");
    let got = dispatch("nile_test_panic", &[], &ctx(&home)).await;
    assert_eq!(got, Err("nile_test_panic:panic".to_string()));
}

#[tokio::test]
async fn a_cancelled_token_answers_shutdown_and_starts_no_work() {
    let home = FakeHome::new("nile-scaffold-");
    let shutdown = Shutdown::new();
    // `drain` cancels the token; nothing is registered yet, so it returns at once.
    assert!(shutdown.drain(std::time::Duration::ZERO).is_empty());
    let ctx = ctx_with(home.root(), shutdown);
    let got = dispatch("nile_test_echo", &[json!({ "n": 1 })], &ctx).await;
    assert_eq!(got, Err("nile_test_echo:shutdown".to_string()));
    // The work future itself is never polled once the token is cancelled.
    let started = Arc::new(AtomicBool::new(false));
    let flag = started.clone();
    let got = guarded("nile_probe", &ctx, async move {
        flag.store(true, Ordering::SeqCst);
        Ok(json!(null))
    })
    .await;
    assert_eq!(got, Err("nile_probe:shutdown".to_string()));
    assert!(!started.load(Ordering::SeqCst), "the work was started");
}

#[tokio::test]
async fn a_running_op_holds_a_nile_registrant_until_it_ends() {
    let home = FakeHome::new("nile-scaffold-");
    let ctx = ctx(&home);
    let seen = guarded("nile_probe", &ctx, async {
        // `drain` with a zero budget cancels the token and reports who is still registered: this op, as `nile`.
        Ok(json!(ctx.shutdown().drain(std::time::Duration::ZERO)))
    })
    .await;
    assert_eq!(seen, Ok(json!(["nile"])));
    // The registrant is released with the op: nothing is left to drain afterwards.
    assert!(ctx.shutdown().drain(std::time::Duration::ZERO).is_empty());
}

#[test]
fn the_synchronous_entry_point_refuses_to_run_inside_a_runtime() {
    let home = FakeHome::new("nile-scaffold-");
    let ctx = ctx(&home);
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let got = rt.block_on(async { dispatch_sync("nile_test_echo", &[json!({ "n": 1 })], &ctx) });
    assert_eq!(got, Err("nile_test_echo:wrong-thread".to_string()));
    // On a plain thread it runs.
    assert_eq!(
        dispatch_sync("nile_test_echo", &[json!({ "n": 1 })], &ctx),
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
    let p = NilePaths::derive(app, user, tools);
    // `deriveNilePaths`: nileConfigPath = join(appFolder, 'nile_config', 'nile'), the three JSON files under it.
    assert_eq!(p.nile_config, Path::new("/app/nile_config/nile"));
    assert_eq!(
        p.installed_json,
        Path::new("/app/nile_config/nile/installed.json")
    );
    assert_eq!(
        p.library_json,
        Path::new("/app/nile_config/nile/library.json")
    );
    assert_eq!(
        p.user_json,
        Path::new("/app/nile_config/nile/current_user.json")
    );
    // `runRunnerCommand` sets NILE_CONFIG_PATH to `dirname(nileConfigPath)` (D-02).
    assert_eq!(p.config_dir, Path::new("/app/nile_config"));
    assert_eq!(p.config_dir.as_path(), p.nile_config.parent().unwrap());
    assert_eq!(p.app_folder, app);
    assert_eq!(p.user_data, user);
    assert_eq!(p.tools_path, tools);
}

#[test]
fn ops_and_cli_only_ops_are_disjoint_and_sorted_and_host_ops_are_listed() {
    // D-20, relaxed by 92.3-01: an op that gains an app channel moves from `cli_only_ops` to `ops` (the shell's `nile_dispatch`
    // arms), so `ops` is no longer empty. Both merged lists are sorted and disjoint, and an op that takes the runner host is
    // in one of the two (the shell appends the host for the ops with a channel, the CLI for every one).
    let (app, cli) = (ops(), cli_only_ops());
    assert!(sorted_unique(&app), "{app:?}");
    assert!(sorted_unique(&cli), "{cli:?}");
    for op in &app {
        assert!(!cli.contains(op), "{op} is in both lists");
    }
    for op in runner_host_ops() {
        assert!(
            app.contains(&op) || cli.contains(&op),
            "{op} is a runner host op but in neither list"
        );
    }
}

#[test]
fn the_context_is_send_sync_and_clone() {
    fn assert_traits<T: Send + Sync + Clone>() {}
    assert_traits::<NileCtx>();
}

#[test]
fn building_a_context_spawns_and_waits_on_nothing() {
    // No runtime exists on this thread and the build returns at once (D-17).
    let home = FakeHome::new("nile-scaffold-");
    let started = std::time::Instant::now();
    let ctx = ctx(&home);
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    assert_eq!(ctx.platform, Platform::Linux);
}

/// A scripted runner: answers one fixed reply and spawns nothing.
struct Scripted;

impl NileRunner for Scripted {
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

#[test]
fn each_with_builder_replaces_its_slot_and_the_defaults_are_the_launch_ones() {
    let home = FakeHome::new("nile-scaffold-");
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
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    // The default runner is the production seam; a replacement is a different object and answers instead.
    let default_runner: *const dyn NileRunner = base.runner();
    let scripted = base.clone().with_runner(Arc::new(Scripted));
    assert!(!std::ptr::addr_eq(
        scripted.runner() as *const dyn NileRunner,
        default_runner
    ));
    let host = RunnerHost::default();
    let sink: Arc<dyn OutputSink> = Arc::new(gamelib_launch::runner::stream::NullSink);
    // A context with no nile binary (no alternative, no public directory) refuses to build a call, with the fixed
    // text and before any runner is asked.
    let refused = gamelib_nile::runner::call_args(
        &scripted,
        &gamelib_nile::command::NileCommand::Version,
        gamelib_nile::runner::RunOptions::default(),
    );
    assert_eq!(refused.unwrap_err().text(), "runner binary not found");
    let args: RunnerCallArgs = serde_json::from_value(json!({
        "commandParts": [],
        "runner": { "name": "nile", "bin": "nile", "logPrefix": "Nile" }
    }))
    .unwrap();
    let result = rt.block_on(scripted.runner().run(args, &host, sink));
    assert_eq!(result.stdout, "scripted");
    // The original is untouched by a builder on a clone.
    assert!(std::ptr::addr_eq(
        base.runner() as *const dyn NileRunner,
        default_runner
    ));
}

#[test]
fn clones_share_the_state_cells_and_a_new_context_has_its_own() {
    let home = FakeHome::new("nile-scaffold-");
    let a = ctx(&home);
    let b = a.clone();
    assert!(std::ptr::eq(a.auth(), b.auth()));
    assert!(std::ptr::eq(a.library(), b.library()));
    assert!(std::ptr::eq(a.mirror(), b.mirror()));
    let other = ctx(&home);
    assert!(!std::ptr::eq(a.auth(), other.auth()));
    assert!(!std::ptr::eq(a.library(), other.library()));
}

#[test]
fn the_accessors_read_the_launch_context() {
    let home = FakeHome::new("nile-scaffold-");
    let shutdown = Shutdown::new();
    let ctx = ctx_with(home.root(), shutdown.clone());
    // Headless: no UI, no dialogs. The emitter is a null one and accepts a push.
    assert!(ctx.ui().is_none());
    assert!(ctx.dialogs().is_none());
    ctx.emitter().emit("nile_test_channel", Vec::new());
    assert!(ctx.clock().now_ms() > 0);
    assert!(Arc::ptr_eq(ctx.launch(), &ctx.launch));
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
    assert!(files.len() >= 12, "{} files", files.len());
    let stub = src.join("bin").join("nile_stub.rs");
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
// The harness helpers and the stub binary
// ---------------------------------------------------------------------------------------------------------

#[test]
fn assert_floor_passes_at_the_floor_and_fails_below_it() {
    assert_floor("scaffold", 3, 3);
    let below = std::panic::catch_unwind(|| assert_floor("scaffold", 2, 3));
    assert!(below.is_err());
}

#[test]
fn host_form_is_the_identity_off_windows_and_slashes_a_path_tail_on_it() {
    let text = "<HOME>/nile_config\\nile\\installed.json\nreg C:\\keep";
    assert_eq!(host_form(text, &["<HOME>"], false), text);
    assert_eq!(
        host_form(text, &["<HOME>"], true),
        "<HOME>/nile_config/nile/installed.json\nreg C:\\keep"
    );
    assert_eq!(plain_root("\\\\?\\C:\\tmp"), "C:\\tmp");
    assert_eq!(plain_root("/tmp/x"), "/tmp/x");
}

#[test]
fn the_stub_replays_its_script_and_records_the_config_path() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("script.json");
    std::fs::write(
        &script,
        r#"{"stdout":"out-text","stderr":"err-text","code":3}"#,
    )
    .unwrap();
    let record = dir.path().join("record.json");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_gamelib-nile-stub"))
        .env_clear()
        .env("NILE_STUB_SCRIPT", &script)
        .env("NILE_STUB_RECORD", &record)
        .env("NILE_CONFIG_PATH", "/cfg")
        .args(["version", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "out-text");
    assert_eq!(String::from_utf8_lossy(&out.stderr), "err-text");
    let recorded: Value = serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
    assert_eq!(
        recorded,
        json!({ "argv": ["version", "--json"], "nileConfigPath": "/cfg" })
    );
}

#[test]
fn the_stub_without_a_script_fails_with_70() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_gamelib-nile-stub"))
        .env_clear()
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(70));
}
