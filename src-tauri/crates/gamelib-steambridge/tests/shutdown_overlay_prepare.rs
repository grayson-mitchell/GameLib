//! A quit during the overlay clone step ends `prepare_tcp` inside the exit budget with no overlay, no registration, nothing said
//! and no registrant left (97.2-09: the exit half of the overlay's preparation, D-09, T-97.2-32, the Rust shutdown convention).
//!
//! The clone is one long `cp` (about 1 GB, up to 900 s). `prepare_tcp` holds a `steambridge-overlay-prepare` registrant on the
//! shutdown it is handed for exactly as long as the clone runs, and hands the clone core that shutdown's token, which cancels the
//! running tool through its cancel id (`overlay-runner-clone:<build>`) and answers `Cancelled` within the clone core's cancel
//! grace. The preparation then answers no overlay and says nothing: no `[bridge-notice]` line, no push, no toast, no wineserver
//! end, no registered runner. The proof is driven the way the shell drives a quit: the recorded `tcp-clone-built` world (the
//! installed CrossOver, Mac Steam's dylibs, the built dylibs) is prepared over its scripted tools, except that the clone's `cp`
//! never answers; once the `cp` is running, `global().drain(Duration::ZERO)` is the cancel (it names what is held at that instant,
//! as `shutdown_head.rs` does), and `prepare_tcp` is expected to end by itself inside `ExitBudget::DEFAULT`'s drain budget.
//!
//! The scripted `cp` never finishes by itself, so the only way the preparation can answer is by racing the token. A registrant
//! left behind would stall every quit until the deadline and be named as an overrun, so the final drain must hold nothing.
//!
//! The preparation starts no process of its own (the clone goes through the clone core's tool port), so there is no stand-in
//! process here. A cancelled `global()` token cannot be reset, so this is the only test of the binary (the `shutdown_head.rs`
//! shape); `golden_overlay_prepare` holds the same quit over a local token.
#![cfg(unix)]

mod common;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::overlay_steps::{
    seed_clone_tree, FixedSource, Recorder, RecordingNotices, RecordingOverlayState,
    ScriptedOverlaySteps, ScriptedTools, StepScript,
};
use common::{load_family_in, FakeHome, BASE_MS};
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::{global, ExitBudget, Shutdown};
use gamelib_i18n::Catalog;
use gamelib_steambridge::clone::flights::RunnerFlights;
use gamelib_steambridge::clone::ports::{RunToolPort, ToolRun};
use gamelib_steambridge::head::ports::SettingsSource;
use gamelib_steambridge::head::settings::RunnerRegistry;
use gamelib_steambridge::overlay::prepare::{
    prepare_overlay_launch, OverlayContext, OverlayEnv, OverlayPrepareCtx, PrepareFailure,
    RegisteredSelection, TcpPrepareInput, PREPARE_REGISTRANT,
};
use gamelib_wine::wine_cmd::env::GameSettingsView;
use serde_json::{json, Value};

const WAIT: Duration = Duration::from_secs(15);
const CASE: &str = "overlay_prepare--tcp-clone-built";

/// The recorded tools, except that the clone's `cp` never answers: only the token can end the call that waits for it.
struct HangingCp {
    inner: Arc<ScriptedTools>,
    cp_started: AtomicBool,
    cancelled: Mutex<Vec<String>>,
}

impl RunToolPort for HangingCp {
    fn run(
        &self,
        tool: &str,
        args: Vec<String>,
        timeout_ms: u64,
        cancel_id: Option<String>,
    ) -> BoxFuture<ToolRun> {
        if tool == "/bin/cp" {
            self.cp_started.store(true, Ordering::SeqCst);
            return Box::pin(std::future::pending());
        }
        self.inner.run(tool, args, timeout_ms, cancel_id)
    }

    fn cancel(&self, cancel_id: &str) {
        self.cancelled
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(cancel_id.to_string());
    }
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key]
        .as_str()
        .unwrap_or_else(|| panic!("member `{key}` is not text"))
}

/// Everything a preparation over the recorded fresh-build world needs, over the shutdown it is handed.
struct World {
    ctx: OverlayPrepareCtx,
    request: TcpPrepareInput,
    recorder: Arc<Recorder>,
    tools: Arc<HangingCp>,
    runners: Arc<RunnerRegistry>,
    app_id: String,
    _home: FakeHome,
}

fn world(shutdown: Shutdown) -> World {
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join(common::GOLDEN_ROOT);
    let (cases, _) = load_family_in(&golden, "overlay_prepare").expect("the family");
    let case = cases
        .iter()
        .find(|c| c.id == CASE)
        .expect("the fresh-build case");
    let home = FakeHome::for_case(case);
    seed_clone_tree(case, &home);
    let steps = case.steps();
    let step = &steps[0];
    let input = home.expand(step.input());
    let calls: Vec<Value> = step.result()["calls"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let app_id = text(&input, "appId").to_string();
    let recorder = Recorder::new();
    let locales: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales");
    let notices = RecordingNotices::new(recorder.clone(), Catalog::load(&locales, "en"));
    let tools = Arc::new(HangingCp {
        inner: ScriptedTools::new(recorder.clone(), &calls, &home),
        cp_started: AtomicBool::new(false),
        cancelled: Mutex::new(Vec::new()),
    });
    let crossover = json!({
        "bin": home.path().join("Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wine").to_string_lossy(),
        "name": "CrossOver",
        "type": "crossover",
        "wineserver": home.path().join("Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wineserver").to_string_lossy(),
    });
    let source: Arc<dyn SettingsSource> = Arc::new(FixedSource {
        global: input["settings"].clone(),
        crossover: Some(crossover),
    });
    let settings: GameSettingsView =
        serde_json::from_value(input["settings"].clone()).expect("the recorded settings read");
    let suffixes: Mutex<VecDeque<String>> = Mutex::new(
        input["suffixes"]
            .as_array()
            .map(|names| {
                names
                    .iter()
                    .filter_map(|n| n.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
    );
    let runners = Arc::new(RunnerRegistry::new());
    let env = &input["env"];
    let opt = |v: &Value| v.as_str().map(str::to_string);
    let ctx = OverlayPrepareCtx {
        context: OverlayContext {
            platform: "darwin".to_string(),
            app_folder: home.path().join("Library/Application Support/GameLib"),
            user_home: home.path().to_path_buf(),
            shim: home.path().join(text(&input["paths"], "shim")),
            input_dylib: home.path().join(text(&input["paths"], "input")),
            probe_dylib: home.path().join(text(&input["paths"], "probe")),
            env: OverlayEnv {
                input_fix: opt(&env["inputFix"]),
                input_probe: opt(&env["probe"]),
                release_experiment: opt(&env["experiment"]),
            },
        },
        steps: ScriptedOverlaySteps::new(recorder.clone(), StepScript::of(&input, &calls, &home)),
        notices: notices.clone(),
        state: RecordingOverlayState::new(recorder.clone(), &calls),
        runners: runners.clone(),
        settings: source,
        tools: tools.clone(),
        flights: Arc::new(RunnerFlights::new()),
        shutdown,
        clock: Arc::new(|| BASE_MS),
        partial_suffix: Some(Arc::new(move || {
            suffixes
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .pop_front()
                .unwrap_or_else(|| "ZzZzZz".to_string())
        })),
    };
    let request = TcpPrepareInput {
        app_id: app_id.clone(),
        settings,
        previous_runner: None,
        selection: input
            .get("selection")
            .filter(|v| !v.is_null())
            .map(|s| RegisteredSelection {
                non_crossover: s["nonCrossover"].as_bool() == Some(true),
                reason: s["reason"].as_str().unwrap_or_default().to_string(),
            }),
        overlay_off: false,
        facts: None,
    };
    World {
        ctx,
        request,
        recorder,
        tools,
        runners,
        app_id,
        _home: home,
    }
}

#[test]
fn a_quit_during_the_overlay_clone_ends_the_preparation_inside_the_budget_with_no_overlay_and_nothing_held(
) {
    let World {
        ctx,
        request,
        recorder,
        tools,
        runners,
        app_id,
        _home,
    } = world(global().clone());

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("build the test runtime");

    // The preparation runs until the clone's `cp`, which never answers: in flight, with its registrant held.
    let task = runtime.spawn(async move { common_prepare(ctx, request).await });
    let began = Instant::now();
    while !tools.cp_started.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(5));
        assert!(began.elapsed() < WAIT, "the clone's cp was never started");
    }
    assert!(!task.is_finished(), "the preparation ended before the quit");

    // The quit begins: the token is cancelled, and the preparation still holds its registrant.
    let held = global().drain(Duration::ZERO);
    assert!(
        held.contains(&PREPARE_REGISTRANT),
        "the preparation in flight is named at the quit: {held:?}"
    );

    // The preparation ends by itself inside the drain budget, with no overlay.
    let bound = ExitBudget::DEFAULT.drain_budget();
    let began = Instant::now();
    let answer = runtime
        .block_on(async { tokio::time::timeout(bound, task).await })
        .expect("the preparation did not end inside the exit budget")
        .expect("the preparation task did not panic");
    let elapsed = began.elapsed();
    assert!(elapsed < bound, "{elapsed:?}");
    assert!(answer.overlay.is_none(), "a quit leaves no overlay");

    // The clone was cancelled by its name, nothing was registered, and nothing was said.
    let cancelled = tools.cancelled.lock().unwrap().clone();
    assert_eq!(
        cancelled,
        vec!["overlay-runner-clone:26.3.0.39832".to_string()],
        "the quit cancels the clone by its cancel id"
    );
    assert!(runners.get(&app_id).is_none(), "nothing was registered");
    for call in recorder.calls() {
        let kind = call["kind"].as_str().unwrap_or_default();
        assert!(
            !["notify", "publish-notice", "stop", "bridge-settings"].contains(&kind),
            "a quit made a `{kind}` call: {call}"
        );
    }
    assert!(
        recorder.logs().iter().all(|l| !l["line"]
            .as_str()
            .unwrap_or_default()
            .starts_with("[bridge-notice]")),
        "a quit raised a notice: {:?}",
        recorder.logs()
    );

    // No registrant is left: the exit waits for nothing.
    let left = global().drain(bound);
    assert!(
        left.is_empty(),
        "still registered at the deadline: {left:?}"
    );
    let still = global().drain(Duration::ZERO);
    assert!(still.is_empty(), "{still:?}");
}

/// `prepare_tcp` over the context, owned by the task (the context is `'static` once moved in).
async fn common_prepare(
    ctx: OverlayPrepareCtx,
    request: TcpPrepareInput,
) -> gamelib_steambridge::head::ports::TcpOverlay {
    gamelib_steambridge::overlay::prepare::prepare_tcp(&ctx, request).await
}

/// 97.2 WR-03: a quit before the preparation's CrossOver locate and detect refuses with nothing run. Over a local shutdown (the
/// binary's one global-quit test is above): the locate port is never asked, no tool runs, and no registrant is left.
#[test]
fn a_quit_before_prepare_runs_no_crossover_locate() {
    let shutdown = Shutdown::new();
    let World {
        ctx,
        recorder,
        tools,
        runners,
        app_id,
        _home,
        ..
    } = world(shutdown.clone());
    let held = shutdown.drain(Duration::ZERO);
    assert!(held.is_empty(), "{held:?}");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the test runtime");
    let answer = runtime.block_on(prepare_overlay_launch(&ctx, &app_id, None, None));
    assert!(
        matches!(answer, Err(PrepareFailure::Cancelled)),
        "a quit before the locate refuses as cancelled"
    );
    assert!(
        recorder
            .calls()
            .iter()
            .all(|call| call["kind"] != "cx-bin-dir"),
        "the CrossOver locate ran after the quit: {:?}",
        recorder.calls()
    );
    assert!(!tools.cp_started.load(Ordering::SeqCst), "a tool ran");
    assert!(tools.cancelled.lock().unwrap().is_empty());
    assert!(runners.get(&app_id).is_none());
    let left = shutdown.drain(Duration::ZERO);
    assert!(left.is_empty(), "a registrant was left: {left:?}");
}
