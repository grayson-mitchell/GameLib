//! The Rust replay of `golden/library_runner` (91-08 recorded 34 cases (91.1-06 added a 35th) from the real `LegendaryLibraryManager` over
//! a scripted runner and seeded legendary config trees, D-13): the reads that run legendary, `refresh`,
//! `getInstallInfo`, `listUpdateableGames` and (91.1-13) the uncached `getLaunchOptions`.
//!
//! A case names a seed, `golden/library_runner/seed/<seed>/`, a synthetic config tree. The replay copies it under a
//! disposable profile and builds a context over it with a `ScriptedRunner` (91-13's port of the TS scripted runner:
//! it spawns nothing and answers each call from the committed transcript the oracle scripted, recording the call in
//! the normalised shape the golden holds), a scripted Epic status and a recording log sink, then runs the one call
//! the golden lists through `dispatch_sync`. Per case it compares what the TS recorded: the call's result or thrown
//! error, every runner call (argv, runner, env, abort id, log message prefix, log writers, observes), how often the
//! Epic status was asked, the writes to the two stores, the log lines, the in-memory state (as the store crate's
//! ordered JSON, so key order and number text count), how many `info` runs one call made and the abort ids.
//!
//! 91.1-19 / 91.1-20 (`info-runs-four-times-for-a-manifest-less-answer`): a manifest-less answer is asked for up to four times, as the TS did,
//! and the error that ends the call is worded once (`RETRIES_CASE` replays with that one wrapper in place of the TS's four).
//!
//! The four `changeGameInstallPath` cases of the slice belong to 91-15 (they replay with the flows) and are not
//! replayed here; the count constants below say so, and the manifest's count is the sum.
//!
//! `golden/library_runner/deltas.json` names the differences (Prohibition 1): a log line or a thrown error that the
//! TS ended with a JavaScript error object ends here in a fixed category, and a line names a file, not its path.
//! Each comparison is proved able to fail by editing a copy of a case (82 D-05).

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_info::cache_view::CacheView;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::runner::{LegendaryRunner, SeamFuture};
use gamelib_legendary::testing::{
    golden_dir, load_transcript_named, manifest_of, state_snapshot, Chunk, Fragmentation, Pipe,
    RunnerScriptStep, ScriptedEpicStatus, ScriptedRunner, Transcript,
};
use gamelib_legendary::{dispatch_sync, library, stores};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_store::json::{self, Json};
use gamelib_testutil::{copy_tree, FakeHome};
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

const SLICE: &str = "library_runner";
/// The cases the committed `MANIFEST.json` counts: the ones replayed here and the ones 91-15 replays.
const MANIFEST_COUNT: usize = 35;
/// The cases this file replays.
const REPLAYED_FLOOR: usize = 31;
/// The title of the `account-broken-metadata` seed whose metadata has no `metadata` key (the one `loadAll` threw at).
const LOAD_ALL_BROKEN_APP: &str = "OracleNoMetadataKey";
/// The case that recorded the TS's retries of a manifest-less answer: four `info` runs and the error wrapped at every level. Rust runs
/// the same four and words the error once (`info-runs-four-times-for-a-manifest-less-answer`).
const RETRIES_CASE: &str =
    "library_runner--getinstallinfo--manifest-less-answer-retries-then-throws";
/// How many times the TS wrapped the thrown error of the retries case (`Failed to parse install info for <app> with: Error: ` each).
const RECORDED_WRAPPERS: usize = 4;

/// The golden the retries case replays against: the recorded one with the error worded once. Only the thrown text differs; every run, ask,
/// log line and write is as recorded. A golden that is not as the TS recorded it (a planted edit) is returned as it is, so the edit is
/// still seen as a mismatch.
fn error_worded_once(id: &str, golden: &Json) -> Json {
    if id != RETRIES_CASE {
        return golden.clone();
    }
    let Some(call) = golden
        .get("calls")
        .and_then(Json::as_array)
        .and_then(|calls| calls.first())
    else {
        return golden.clone();
    };
    let label = call.get("call").and_then(Json::as_str).unwrap_or_default();
    let app = label.split('"').nth(1).unwrap_or_default();
    let wrapper = format!("Failed to parse install info for {app} with: Error: ");
    let leaf = format!("Install info for {app} does not include manifest data after 3 retries.");
    let recorded = format!("Error: {}{leaf}", wrapper.repeat(RECORDED_WRAPPERS));
    if call.get("threw").and_then(Json::as_str) != Some(recorded.as_str()) {
        return golden.clone();
    }
    let answer = Json::from(json!({
        "call": label,
        "threw": format!("Error: {wrapper}{leaf}"),
    }));
    planted(golden, &["calls", "0"], answer)
}

/// The cases of `changeGameInstallPath`, replayed with the flows (91-15).
const DEFERRED_PREFIX: &str = "library_runner--changegameinstallpath--";
const DEFERRED_COUNT: usize = 4;

// ---------------------------------------------------------------------------------------------------------
// The rig
// ---------------------------------------------------------------------------------------------------------

#[derive(Default)]
struct Recorder {
    lines: Mutex<Vec<(Level, Prefix, String)>>,
}

impl LaunchLogSink for Recorder {
    fn stamp(&self) -> (u64, i32) {
        (0, 0)
    }
    fn submit(&self, _batches: Vec<TargetBatch>) {}
    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        self.lines
            .lock()
            .unwrap()
            .push((level, prefix, msg.to_string()));
    }
}

fn launch_ctx(root: &Path, recorder: Arc<Recorder>, online: bool) -> Arc<LaunchCtx> {
    let engine = Arc::new(
        EngineCtx::new(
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
        .with_online(online),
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
    Arc::new(LaunchCtx::new(engine, knownfix, wine, info).with_log_sink(recorder))
}

struct Rig {
    _home: FakeHome,
    ctx: LegendaryCtx,
    recorder: Arc<Recorder>,
    runner: Arc<ScriptedRunner>,
    epic: Arc<ScriptedEpicStatus>,
}

/// What the TS rig was given for a case (`libraryRunner.oracle.test.ts`).
struct Plan {
    seed: &'static str,
    script: Vec<RunnerScriptStep>,
    /// What `launch_epic_service_offline` answers; `None` means the case never asks.
    epic_offline: Option<bool>,
    online: bool,
    /// The transcript whose `--json` stdout seeds `legendary_install_info` for the case's app name.
    cached_install_info: Option<&'static str>,
}

fn rig(plan: &Plan) -> Rig {
    let home = FakeHome::new("legendary-library-runner-");
    let root = home.root().to_path_buf();
    // The user's alternative binary: the scripted runner never runs it, but the crate resolves it as it does the real one.
    std::fs::write(
        root.join("config.json"),
        json!({ "version": "v0", "defaultSettings": { "altLegendaryBin": "/opt/legendary/legendary" } })
            .to_string(),
    )
    .unwrap();
    let recorder = Arc::new(Recorder::default());
    let paths = LegendaryPaths::derive(&root, &root.join("tools"), None);
    let runner = ScriptedRunner::new(
        plan.script.clone(),
        vec![(
            paths.config_dir.to_string_lossy().into_owned(),
            "<CONFIG>".to_string(),
        )],
    );
    let epic = ScriptedEpicStatus::new(plan.epic_offline.unwrap_or(false));
    let ctx = LegendaryCtx::new(
        launch_ctx(&root, recorder.clone(), plan.online),
        paths,
        Platform::Mac,
        false,
    )
    .with_runner(runner.clone())
    .with_epic_status(epic.clone());
    let seed_dir = golden_dir(SLICE).join("seed").join(plan.seed);
    assert!(seed_dir.is_dir(), "no seed {}", plan.seed);
    copy_tree(&seed_dir, &ctx.paths.config_dir);
    Rig {
        _home: home,
        ctx,
        recorder,
        runner,
        epic,
    }
}

// ---------------------------------------------------------------------------------------------------------
// A case's plan: what the golden does not record
// ---------------------------------------------------------------------------------------------------------

const CAPTURE_APP: &str = "a65a0afe57db4cd1ae1d3f38e5c536a2";
const CAPTURE_INFO: &str = "info-json-a65a0afe57db4cd1ae1d3f38e5c536a2";

fn list(transcript: &str) -> RunnerScriptStep {
    RunnerScriptStep::new(&["list", "--third-party"], transcript)
}

fn info(app: &str, platform: &str, transcript: &str) -> RunnerScriptStep {
    RunnerScriptStep::new(&["info", app, "--json", "--platform", platform], transcript)
}

fn info_offline(app: &str, platform: &str, transcript: &str) -> RunnerScriptStep {
    RunnerScriptStep::new(
        &["info", app, "--json", "--platform", platform, "--offline"],
        transcript,
    )
}

fn plan(seed: &'static str, script: Vec<RunnerScriptStep>, epic_offline: Option<bool>) -> Plan {
    Plan {
        seed,
        script,
        epic_offline,
        online: true,
        cached_install_info: None,
    }
}

/// `infoWithLaunchOptions` of `libraryRunner.oracle.test.ts`: the Iris `info --json` answer with the ARK answer's
/// `game.launch_options` in its place.
fn info_with_launch_options(case_id: &str) -> Transcript {
    let mut answer = stdout_json("info-json-Iris");
    let ark = stdout_json("info-json-aafc587fbf654758802c8e41e4fb3255");
    let options = ark
        .get("game")
        .and_then(|game| game.get("launch_options"))
        .expect("the ARK answer has launch options")
        .clone();
    let Json::Obj(top) = &mut answer else {
        panic!("the Iris answer is not an object")
    };
    let Some(Json::Obj(game)) = top.get_mut("game") else {
        panic!("the Iris answer has no game")
    };
    game.insert_js("launch_options", options);
    let mut text = String::from_utf8(json::to_compact_bytes(&answer)).unwrap();
    text.push('\n');
    Transcript {
        case_id: case_id.to_string(),
        chunks: vec![Chunk {
            pipe: Pipe::Stdout,
            text,
        }],
        meta: json!({ "source": "synthetic", "exit": { "code": 0, "signal": null } }),
    }
}

/// `libraryRunner.oracle.test.ts`'s CASES, the options each was given.
fn plan_of(id: &str) -> Plan {
    let Some(rest) = id.strip_prefix("library_runner--") else {
        panic!("{id} is not a library_runner case")
    };
    let (function, branch) = rest.split_once("--").expect("a branch");
    match (function, branch) {
        ("refresh", "not-logged-in-runs-nothing") => plan("logged-out", vec![], None),
        ("refresh", "epic-offline-skips-the-list-and-reloads-from-disk") => {
            plan("account", vec![], Some(true))
        }
        ("refresh", "list-third-party-real-transcript") => {
            plan("account", vec![list("list-third-party")], Some(false))
        }
        ("refresh", "list-expired-token-logs-and-still-reloads") => plan(
            "account",
            vec![list("list-third-party-expired-token")],
            Some(false),
        ),
        ("refresh", "list-network-down-synthetic-logs-and-still-reloads") => {
            plan("account", vec![list("list-network-down")], Some(false))
        }
        ("refresh", "list-empty-config-traceback-logs-and-still-reloads") => {
            plan("account", vec![list("list-empty-config")], Some(false))
        }
        ("refresh", "load-all-throws-is-logged-and-the-partial-library-stored") => plan(
            "account-broken-metadata",
            vec![list("list-third-party")],
            Some(false),
        ),

        ("getinstallinfo", "cached-with-manifest-asks-nothing") => Plan {
            cached_install_info: Some("info-json-installed"),
            ..plan("account", vec![], Some(false))
        },
        ("getinstallinfo", "cache-without-manifest-asks-legendary") => Plan {
            cached_install_info: Some("info-json-unknown-app"),
            ..plan(
                "account",
                vec![info(CAPTURE_APP, "Windows", CAPTURE_INFO)],
                Some(false),
            )
        },
        ("getinstallinfo", "real-info-windows") => plan(
            "account",
            vec![info(CAPTURE_APP, "Windows", CAPTURE_INFO)],
            Some(false),
        ),
        ("getinstallinfo", "real-info-mac") => plan(
            "account",
            vec![info("Iris", "Mac", "info-json-Iris")],
            Some(false),
        ),
        ("getinstallinfo", "real-info-of-a-title-with-dlc") => plan(
            "account",
            vec![info("IrisContent", "Mac", "info-json-IrisContent")],
            Some(false),
        ),
        ("getinstallinfo", "epic-offline-adds-the-offline-flag") => plan(
            "account",
            vec![info_offline(CAPTURE_APP, "Windows", CAPTURE_INFO)],
            Some(true),
        ),
        ("getinstallinfo", "manifest-less-answer-retries-then-throws") => plan(
            "account",
            vec![info("gamelibunknownapp", "Windows", "info-json-unknown-app").repeating()],
            Some(false),
        ),
        ("getinstallinfo", "manifest-less-answer-then-a-manifest-succeeds") => plan(
            "account",
            vec![
                info(CAPTURE_APP, "Windows", "info-json-unknown-app"),
                info(CAPTURE_APP, "Windows", CAPTURE_INFO),
            ],
            Some(false),
        ),
        ("getinstallinfo", "unparsable-answer-throws") => plan(
            "account",
            vec![info(CAPTURE_APP, "Windows", "list-third-party")],
            Some(false),
        ),
        ("getinstallinfo", "error-exit-with-empty-stdout-logs-and-throws") => plan(
            "account",
            vec![info(CAPTURE_APP, "Windows", "list-empty-config")],
            Some(false),
        ),

        ("listupdateablegames", "not-logged-in-is-empty") => plan("logged-out", vec![], None),
        ("listupdateablegames", "app-offline-is-empty") => Plan {
            online: false,
            ..plan("updates-available", vec![], None)
        },
        ("listupdateablegames", "epic-offline-is-empty-and-warns") => {
            plan("updates-available", vec![], Some(true))
        }
        ("listupdateablegames", "legendary-error-is-empty-and-logged") => plan(
            "updates-available",
            vec![list("list-third-party-expired-token")],
            Some(false),
        ),
        ("listupdateablegames", "update-available-by-platform") => plan(
            "updates-available",
            vec![list("list-third-party")],
            Some(false),
        ),
        ("listupdateablegames", "nothing-to-update") => {
            plan("updates-none", vec![list("list-third-party")], Some(false))
        }
        ("listupdateablegames", "one-game-to-update") => {
            plan("updates-one", vec![list("list-third-party")], Some(false))
        }
        ("listupdateablegames", "installed-app-missing-from-assets-warns") => plan(
            "updates-missing-from-assets",
            vec![list("list-third-party")],
            Some(false),
        ),
        ("listupdateablegames", "assets-lacking-the-installed-platform-never-update") => plan(
            "updates-assets-lack-the-platform",
            vec![list("list-third-party")],
            Some(false),
        ),
        ("listupdateablegames", "installed-json-unparsable-warns") => plan(
            "updates-installed-unparsable",
            vec![list("list-third-party")],
            Some(false),
        ),
        ("listupdateablegames", "assets-json-unparsable-warns") => plan(
            "updates-assets-unparsable",
            vec![list("list-third-party")],
            Some(false),
        ),
        ("listupdateablegames", "both-files-missing-warns-twice") => plan(
            "updates-files-missing",
            vec![list("list-third-party")],
            Some(false),
        ),
        ("listupdateablegames", "aborted-run-is-empty") => plan(
            "updates-available",
            vec![list("list-third-party")
                .fragmented(Fragmentation::Line)
                .held_after_first_piece()],
            Some(false),
        ),
        // A synthetic answer (the oracle labels it so): the real Iris `info` answer with the real ARK
        // `launch_options` laid into it, delivered as the answer for `OracleNormal`.
        ("getlaunchoptions", "uncached-runs-info") => plan(
            "account",
            vec![info("OracleNormal", "Mac", "info-json-Iris")
                .with_inline(info_with_launch_options("info-with-launch-options"))],
            Some(false),
        ),
        other => panic!("no plan for {other:?}"),
    }
}

// ---------------------------------------------------------------------------------------------------------
// Running the call a case lists
// ---------------------------------------------------------------------------------------------------------

/// The runner host the shell would append: nothing of the process environment, as the scripted runner runs no child.
fn host() -> Value {
    json!({ "env": {}, "path": "" })
}

enum Action {
    Refresh,
    ListUpdateable,
    /// `listUpdateableGames()` aborted (by `legendary-check-updates`) while legendary runs.
    ListUpdateableAborted,
    InstallInfo {
        app: String,
        platform: String,
    },
    LaunchOptions {
        app: String,
    },
}

fn parse_label(label: &str) -> Result<Action, String> {
    if label == "refresh()" {
        return Ok(Action::Refresh);
    }
    if label == "listUpdateableGames()" {
        return Ok(Action::ListUpdateable);
    }
    if label == "listUpdateableGames() aborted while legendary runs" {
        return Ok(Action::ListUpdateableAborted);
    }
    if let Some(app) = label
        .strip_prefix("getLaunchOptions(")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        let app: String = serde_json::from_str(app).map_err(|e| format!("{label:?}: {e}"))?;
        return Ok(Action::LaunchOptions { app });
    }
    let inner = label
        .strip_prefix("getInstallInfo(")
        .and_then(|rest| rest.strip_suffix(')'))
        .ok_or_else(|| format!("no action for {label:?}"))?;
    // `"<app>", <Platform>`
    let (app, platform) = inner
        .split_once(", ")
        .ok_or_else(|| format!("no arguments in {label:?}"))?;
    let app: String = serde_json::from_str(app).map_err(|e| format!("{label:?}: {e}"))?;
    Ok(Action::InstallInfo {
        app,
        platform: platform.to_string(),
    })
}

/// What a call answered: its result, or the error text the op answered.
enum Outcome {
    Result(Value),
    Threw(String),
}

fn run_action(rig: &Rig, action: &Action) -> Outcome {
    let answered = match action {
        Action::Refresh => dispatch_sync("legendary_refresh", &[host()], &rig.ctx),
        Action::ListUpdateable => dispatch_sync("legendary_list_updateable", &[host()], &rig.ctx),
        Action::ListUpdateableAborted => std::thread::scope(|scope| {
            let call =
                scope.spawn(|| dispatch_sync("legendary_list_updateable", &[host()], &rig.ctx));
            // The runner records the call as the run starts; abort it then, as the TS registry's `call(id)` did.
            let started = Instant::now();
            while rig.runner.calls().is_empty() {
                assert!(
                    started.elapsed() < Duration::from_secs(30),
                    "the run never started"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            rig.runner.abort("legendary-check-updates");
            call.join().expect("the op panicked")
        }),
        Action::LaunchOptions { app } => {
            // `rig.boot()` of the TS case: the library is loaded before the call.
            dispatch_sync("legendary_library_init", &[], &rig.ctx).expect("the library boots");
            dispatch_sync(
                "legendary_launch_options",
                &[json!({ "appName": app }), host()],
                &rig.ctx,
            )
        }
        Action::InstallInfo { app, platform } => dispatch_sync(
            "legendary_get_install_info",
            &[
                json!({ "appName": app, "installPlatform": platform }),
                host(),
            ],
            &rig.ctx,
        ),
    };
    match answered {
        Ok(value) => Outcome::Result(match action {
            Action::ListUpdateable | Action::ListUpdateableAborted => names_of(value),
            _ => value,
        }),
        Err(error) => Outcome::Threw(error),
    }
}

/// Delta `legendary-update-list-names-the-version-on-offer`: the names of the update list's entries, which is what the
/// recording holds. An entry whose keys are not exactly `appName` and `target` fails the case.
fn names_of(answer: Value) -> Value {
    let names = answer
        .as_array()
        .unwrap_or_else(|| panic!("the update list is not a list: {answer}"))
        .iter()
        .map(|entry| {
            let mut keys: Vec<&str> = entry
                .as_object()
                .map(|object| object.keys().map(String::as_str).collect())
                .unwrap_or_default();
            keys.sort_unstable();
            assert_eq!(
                keys,
                ["appName", "target"],
                "not an update list entry: {entry}"
            );
            entry["appName"].clone()
        })
        .collect();
    Value::Array(names)
}

// ---------------------------------------------------------------------------------------------------------
// The comparison
// ---------------------------------------------------------------------------------------------------------

fn check(condition: bool, what: impl FnOnce() -> String) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(what())
    }
}

fn text_of<'a>(value: Option<&'a Json>, what: &str) -> Result<&'a str, String> {
    value
        .and_then(Json::as_str)
        .ok_or_else(|| format!("{what} is not text"))
}

fn level_name(level: Level) -> &'static str {
    match level {
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warning => "warning",
        Level::Error => "error",
    }
}

/// Where the TS ended a line with a JavaScript error object: the prefix before it, and the category Rust ends the
/// line with (`golden/library_runner/deltas.json`, `legendary-log-fixed-text`).
fn js_error_split(golden: &str) -> Option<(&str, &'static str)> {
    [
        (" Error: ", "unreadable"),
        (" SyntaxError: ", "invalid-json"),
        (" TypeError: ", "unexpected-shape"),
    ]
    .into_iter()
    .filter_map(|(marker, category)| golden.find(marker).map(|at| (at, category)))
    .min_by_key(|(at, _)| *at)
    .map(|(at, category)| (&golden[..at], category))
}

/// The text Rust logs for a golden log line: the golden's with the delta applied.
fn expected_log(golden: &str) -> String {
    // The refresh's `loadAll` failure: the TS logged the bare error object and stopped; Rust skips the title with the line a
    // file it cannot parse gets (`load-file-throws-on-metadata-missing-keys`, 91.1-19).
    if golden.starts_with("TypeError: ") {
        return format!("Failed to parse metadata for {LOAD_ALL_BROKEN_APP}: unexpected-shape");
    }
    // A line names the file, never its path.
    let named = golden.replace("<CONFIG>/", "");
    match js_error_split(&named) {
        None => named,
        Some((prefix, category)) => format!("{prefix} {category}"),
    }
}

/// The text Rust answers for a call the TS threw `golden` from: the golden's chain without its leading `Error: `, the
/// engine's JSON wording replaced by the category (`legendary-install-info-thrown-leaf`).
fn expected_thrown(golden: &str) -> Option<String> {
    golden
        .strip_prefix("Error: ")
        .map(|message| message.replace("SyntaxError: <JSON parse error>", "invalid-json"))
}

/// A store's entries by key, the timestamp bookkeeping removed (`CacheStore.entries`).
fn store_entries(rig: &Rig, params: gamelib_info::cache_view::CacheParams) -> Vec<(String, Json)> {
    let engine = &rig.ctx.launch.engine;
    CacheView::open(
        &engine.host,
        &engine.paths.user_data,
        params,
        engine.clock.clone(),
    )
    .unwrap()
    .entries()
}

/// The `library` array as the TS recorded it: sorted by app name (the order follows `readdir`).
fn sorted_by_app_name(value: Json) -> Json {
    let Json::Arr(mut items) = value else {
        return value;
    };
    let name = |game: &Json| match game {
        Json::Obj(fields) => fields
            .get("app_name")
            .and_then(Json::as_str)
            .map(str::to_string),
        _ => None,
    };
    items.sort_by_key(name);
    Json::Arr(items)
}

fn stdout_json(transcript: &str) -> Json {
    let text: String = load_transcript_named(transcript)
        .chunks
        .iter()
        .filter(|c| c.pipe == Pipe::Stdout)
        .map(|c| c.text.as_str())
        .collect();
    json::parse(text.as_bytes()).unwrap()
}

/// One golden case against the Rust ops.
fn replay_case(id: &str, golden: &Json) -> Result<(), String> {
    let golden = &error_worded_once(id, golden);
    let top = golden.as_object().ok_or("the case is not an object")?;
    check(text_of(top.get("case"), "case")? == id, || {
        "the case field is not its id".to_string()
    })?;
    const KNOWN_KEYS: [&str; 13] = [
        "case",
        "fn",
        "seed",
        "calls",
        "runnerCalls",
        "rustInvocations",
        "storeWrites",
        "frontend",
        "logs",
        "state",
        "infoRunnerCalls",
        "synthetic",
        "installPlatform",
    ];
    for (key, _) in top.iter() {
        check(
            KNOWN_KEYS.contains(&key.as_str()) || key == "abortCalls",
            || format!("the golden has a facet this replay does not compare: {key}"),
        )?;
    }
    // The ops send the renderer nothing in this slice: the TS refresh pushes no frontend message either.
    check(
        top.get("frontend")
            .and_then(Json::as_array)
            .is_some_and(<[Json]>::is_empty),
        || "frontend is not empty in the golden".to_string(),
    )?;

    let plan = plan_of(id);
    check(text_of(top.get("seed"), "seed")? == plan.seed, || {
        "the plan's seed is not the golden's".to_string()
    })?;
    let rig = rig(&plan);
    if let Some(transcript) = plan.cached_install_info {
        // `installStore.set(app, info)` before the case; a write the case did not make.
        stores::set_install_info(&rig.ctx, CAPTURE_APP, stdout_json(transcript))
            .map_err(|_| "could not seed the install info cache".to_string())?;
    }

    let calls = top
        .get("calls")
        .and_then(Json::as_array)
        .ok_or("no calls")?;
    check(calls.len() == 1, || {
        format!("{} calls, the replay runs one", calls.len())
    })?;
    let expected = &calls[0];
    let label = text_of(expected.get("call"), "call")?;
    match (
        run_action(&rig, &parse_label(label)?),
        expected.get("threw"),
    ) {
        (Outcome::Threw(error), Some(golden_text)) => {
            let golden_text = text_of(Some(golden_text), "threw")?;
            let want = expected_thrown(golden_text).ok_or_else(|| {
                format!("{label}: the golden's error is not an Error: {golden_text}")
            })?;
            check(error == want, || {
                format!("{label}: Rust answered {error:?}, golden {golden_text:?} ({want:?})")
            })?;
        }
        (Outcome::Threw(error), None) => {
            return Err(format!("{label}: the TS answered, Rust threw {error:?}"))
        }
        (Outcome::Result(_), Some(_)) => {
            return Err(format!("{label}: the TS threw, Rust answered"))
        }
        (Outcome::Result(got), None) => {
            let want = expected.get("result").map(Json::to_value);
            check(Some(&got) == want.as_ref(), || {
                format!("{label}: result {got:?}, golden {want:?}")
            })?;
        }
    }

    // Every call the runner saw, in order, in the shape the TS recorded.
    check(rig.runner.misses().is_empty(), || {
        format!("unscripted runner calls: {:?}", rig.runner.misses())
    })?;
    check(rig.runner.unconsumed().is_empty(), || {
        format!("unconsumed script steps: {:?}", rig.runner.unconsumed())
    })?;
    let want_calls = top
        .get("runnerCalls")
        .map(Json::to_value)
        .ok_or("no runnerCalls")?;
    let got_calls = Value::Array(rig.runner.calls());
    check(got_calls == want_calls, || {
        format!("runner calls differ.\nRust:   {got_calls}\ngolden: {want_calls}")
    })?;

    // `launch_epic_service_offline`: asked as often as the TS asked it, and never when the TS never did.
    let want_asks = match top.get("rustInvocations") {
        Some(Json::Arr(asks)) => {
            for ask in asks {
                check(
                    ask.to_value() == json!(["launch_epic_service_offline", [null]]),
                    || format!("the golden asks {ask:?}"),
                )?;
            }
            asks.len()
        }
        _ => 0,
    };
    check(rig.epic.asks() == want_asks, || {
        format!(
            "the Epic status was asked {} times, golden {want_asks}",
            rig.epic.asks()
        )
    })?;

    // The two stores: every key the TS wrote holds the written value (ordered), and nothing else was written.
    let writes = top
        .get("storeWrites")
        .and_then(Json::as_array)
        .ok_or("no storeWrites")?;
    let mut want_install: Vec<(String, Json)> = Vec::new();
    let mut want_library: Vec<(String, Json)> = Vec::new();
    if let Some(transcript) = plan.cached_install_info {
        want_install.push((CAPTURE_APP.to_string(), stdout_json(transcript)));
    }
    for write in writes {
        let key = text_of(write.get("key"), "write key")?.to_string();
        let value = write.get("value").cloned().ok_or("a write has no value")?;
        let list = match text_of(write.get("store"), "write store")? {
            "install" => &mut want_install,
            "library" => &mut want_library,
            other => return Err(format!("a write to the {other} store")),
        };
        list.retain(|(k, _)| *k != key);
        list.push((key, value));
    }
    for (name, params, want) in [
        ("install", stores::INSTALL_INFO, want_install),
        ("library", stores::LIBRARY, want_library),
    ] {
        let mut got = store_entries(&rig, params);
        for (key, value) in &mut got {
            if name == "library" && key == "library" {
                *value = sorted_by_app_name(value.clone());
            }
        }
        let mut want = want;
        got.sort_by(|a, b| a.0.cmp(&b.0));
        want.sort_by(|a, b| a.0.cmp(&b.0));
        check(got == want, || {
            format!("the {name} store holds {got:?}, golden wrote {want:?}")
        })?;
    }

    // The log lines, in order.
    let want_logs = top.get("logs").and_then(Json::as_array).ok_or("no logs")?;
    let got_logs = rig.recorder.lines.lock().unwrap().clone();
    check(want_logs.len() == got_logs.len(), || {
        format!(
            "{} log lines, golden has {}: {got_logs:?}",
            got_logs.len(),
            want_logs.len()
        )
    })?;
    for (want, (level, prefix, text)) in want_logs.iter().zip(&got_logs) {
        let want_text = text_of(want.get("text"), "log text")?;
        // A line the TS logged without a prefix has none (the General prefix is the empty text).
        let want_prefix = want.get("prefix").and_then(Json::as_str).unwrap_or("");
        check(
            text_of(want.get("level"), "log level")? == level_name(*level)
                && want_prefix == prefix.as_str()
                && *text == expected_log(want_text),
            || format!("log {text:?} at {level:?} ({prefix:?}), golden {want_text:?}"),
        )?;
        // Prohibition 1: no path in a line.
        check(!text.contains('/') && !text.contains('\\'), || {
            format!("log line carries a path: {text:?}")
        })?;
    }

    // The state, ordered: keys and number text count.
    let want_state = top.get("state").ok_or("no state")?;
    let got_state = state_snapshot(&rig.ctx);
    check(&got_state == want_state, || {
        format!(
            "state differs.\nRust:   {}\ngolden: {}",
            String::from_utf8_lossy(&json::to_compact_bytes(&got_state)),
            String::from_utf8_lossy(&json::to_compact_bytes(want_state))
        )
    })?;

    // The facets only some cases record.
    if let Some(want) = top.get("infoRunnerCalls") {
        let got = rig.runner.calls().len();
        check(want.to_value() == json!(got), || {
            format!("{got} `info` runs, golden {want:?}")
        })?;
    }
    // The facets of the synthetic `getLaunchOptions` case: the answer is the oracle's own labelled one, and the
    // platform `getInstallInfo` was asked about is the one the call carried to `legendary info`.
    if let Some(want) = top.get("synthetic") {
        check(want.to_value() == json!(true), || {
            format!("synthetic is {want:?}")
        })?;
    }
    if let Some(want) = top.get("installPlatform") {
        let want = text_of(Some(want), "installPlatform")?;
        let calls = rig.runner.calls();
        check(
            calls.len() == 1
                && calls[0]["commandParts"]
                    .as_array()
                    .is_some_and(|parts| parts.iter().any(|p| p == want)),
            || format!("`info` was not asked about {want}: {calls:?}"),
        )?;
    }
    if let Some(want) = top.get("abortCalls") {
        let got = json!(rig.runner.aborted_ids());
        check(want.to_value() == got, || {
            format!("abort calls {got}, golden {want:?}")
        })?;
    }
    Ok(())
}

fn golden_of(id: &str) -> Json {
    let path = golden_dir(SLICE).join(format!("{id}.json"));
    let bytes =
        std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    json::parse(&bytes).unwrap_or_else(|e| panic!("{} is not JSON: {e}", path.display()))
}

fn all_ids() -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(golden_dir(SLICE))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter_map(|n| n.strip_suffix(".json").map(str::to_string))
        .filter(|n| n.starts_with("library_runner--"))
        .collect();
    ids.sort();
    ids
}

/// The cases this file replays: every case of the slice but the `changeGameInstallPath` ones.
fn replayed_ids() -> Vec<String> {
    all_ids()
        .into_iter()
        .filter(|id| !id.starts_with(DEFERRED_PREFIX))
        .collect()
}

// ---------------------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------------------

const TRACER: &str = "library_runner--refresh--list-third-party-real-transcript";

#[test]
fn tracer_replays_a_refresh_over_the_real_list_transcript() {
    replay_case(TRACER, &golden_of(TRACER)).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn the_floors_equal_the_manifest_and_the_cases_on_disk() {
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(count, MANIFEST_COUNT, "MANIFEST count");
    assert_eq!(floor, MANIFEST_COUNT, "MANIFEST floor");
    assert_eq!(all_ids().len(), MANIFEST_COUNT, "case files on disk");
    assert_eq!(
        MANIFEST_COUNT,
        REPLAYED_FLOOR + DEFERRED_COUNT,
        "replayed plus deferred"
    );
    assert_eq!(replayed_ids().len(), REPLAYED_FLOOR, "cases replayed");
    let deferred = all_ids()
        .into_iter()
        .filter(|id| id.starts_with(DEFERRED_PREFIX))
        .count();
    assert_eq!(deferred, DEFERRED_COUNT, "cases left to 91-15");
}

/// Replaces the value at `path` in a copy of `golden`. A path segment is an object key or an array index.
fn planted(golden: &Json, path: &[&str], with: Json) -> Json {
    fn walk(node: &mut Json, path: &[&str], with: Json) {
        let Some((head, rest)) = path.split_first() else {
            *node = with;
            return;
        };
        let child = match node {
            Json::Obj(fields) => fields.get_mut(head),
            Json::Arr(items) => head.parse::<usize>().ok().and_then(|i| items.get_mut(i)),
            _ => None,
        };
        walk(
            child.unwrap_or_else(|| panic!("no {head} on the way")),
            rest,
            with,
        );
    }
    let mut copy = golden.clone();
    walk(&mut copy, path, with);
    copy
}

fn text(value: &str) -> Json {
    Json::Str(value.to_string())
}

/// Every comparison must be able to fail: each edit below is a copy of a case that Rust must refuse.
#[test]
fn a_planted_mismatch_in_any_part_of_a_case_fails_the_replay() {
    let refresh = golden_of(TRACER);
    assert!(
        replay_case(TRACER, &refresh).is_ok(),
        "the unedited case replays"
    );
    for (what, path, with) in [
        (
            "a call's result",
            vec!["calls", "0", "result", "stdout"],
            text("x"),
        ),
        (
            "the argv",
            vec!["runnerCalls", "0", "commandParts", "0"],
            text("status"),
        ),
        (
            "the abort id",
            vec!["runnerCalls", "0", "abortId"],
            text("other"),
        ),
        (
            "the config path of the env",
            vec!["runnerCalls", "0", "env", "LEGENDARY_CONFIG_PATH"],
            text("/elsewhere"),
        ),
        (
            "whether the call observes",
            vec!["runnerCalls", "0", "observes"],
            Json::Bool(true),
        ),
        (
            "the log message prefix",
            vec!["runnerCalls", "0", "logMessagePrefix"],
            text("Checking"),
        ),
        (
            "a log line's text",
            vec!["logs", "0", "text"],
            text("Refreshing..."),
        ),
        (
            "a log line's level",
            vec!["logs", "0", "level"],
            text("debug"),
        ),
        (
            "a log line's prefix",
            vec!["logs", "0", "prefix"],
            text("Backend"),
        ),
        (
            "a store write's value",
            vec!["storeWrites", "0", "value", "0", "title"],
            text("x"),
        ),
        (
            "a store write's key",
            vec!["storeWrites", "0", "key"],
            text("other"),
        ),
        (
            "the library state",
            vec!["state", "library", "0", "1", "title"],
            text("x"),
        ),
        (
            "the all-games state",
            vec!["state", "allGames", "0"],
            text("Zed"),
        ),
    ] {
        let edited = planted(&refresh, &path, with);
        assert!(
            replay_case(TRACER, &edited).is_err(),
            "a planted mismatch in {what} was not seen"
        );
    }
    // An Epic status ask the TS never made, and one it made that Rust did not.
    let extra_ask = planted(
        &refresh,
        &["rustInvocations"],
        Json::from(json!([
            ["launch_epic_service_offline", [null]],
            ["launch_epic_service_offline", [null]]
        ])),
    );
    assert!(
        replay_case(TRACER, &extra_ask).is_err(),
        "an extra Epic ask"
    );
    let no_ask = planted(&refresh, &["rustInvocations"], Json::from(json!([])));
    assert!(replay_case(TRACER, &no_ask).is_err(), "a missing Epic ask");
}

/// The retries case differs from the TS only in the error's wording: the golden holds four wrappers, the replay expects one, and a
/// manifest-less answer is asked for four times (T-91.1-60: legendary info is local and cheap).
#[test]
fn the_retries_case_differs_from_what_the_ts_recorded_only_in_the_error_wording() {
    let golden = golden_of(RETRIES_CASE);
    assert_eq!(
        golden.get("infoRunnerCalls").map(Json::to_value),
        Some(json!(4)),
        "the TS ran `info` four times"
    );
    let replayed = error_worded_once(RETRIES_CASE, &golden);
    assert_ne!(replayed, golden, "the golden was not reworded");
    replay_case(RETRIES_CASE, &golden).unwrap_or_else(|e| panic!("{e}"));
    // Four runs, then the error, with one wrapper, whatever the first answer is: the count is the runner's, not the golden's.
    let plan = plan(
        "account",
        vec![info("gamelibunknownapp", "Windows", "info-json-unknown-app").repeating()],
        Some(false),
    );
    let rig = rig(&plan);
    let Outcome::Threw(error) = run_action(
        &rig,
        &parse_label("getInstallInfo(\"gamelibunknownapp\", Windows)").unwrap(),
    ) else {
        panic!("a manifest-less answer did not throw")
    };
    assert_eq!(
        rig.runner.calls().len(),
        4,
        "`legendary info` did not run four times"
    );
    assert_eq!(
        error,
        "Failed to parse install info for gamelibunknownapp with: Error: Install info for gamelibunknownapp does not include manifest data after 3 retries."
    );
    assert_eq!(
        error.matches("Failed to parse install info").count(),
        1,
        "the error is wrapped once"
    );
    // A retry that succeeds is as recorded, with no rewording.
    let succeeds =
        golden_of("library_runner--getinstallinfo--manifest-less-answer-then-a-manifest-succeeds");
    assert_eq!(
        error_worded_once(
            "library_runner--getinstallinfo--manifest-less-answer-then-a-manifest-succeeds",
            &succeeds
        ),
        succeeds
    );
}

#[test]
fn a_planted_mismatch_in_the_other_facets_fails_the_replay() {
    // A thrown chain, with the retry count, and its engine leaf.
    let retries = "library_runner--getinstallinfo--manifest-less-answer-retries-then-throws";
    let golden = golden_of(retries);
    replay_case(retries, &golden).unwrap_or_else(|e| panic!("{e}"));
    assert!(replay_case(
        retries,
        &planted(&golden, &["infoRunnerCalls"], Json::from(json!(3)))
    )
    .is_err());
    assert!(
        replay_case(
            retries,
            &planted(
                &golden,
                &["calls", "0", "threw"],
                text("Error: Failed to parse install info")
            )
        )
        .is_err(),
        "a different thrown text"
    );
    assert!(
        replay_case(retries, &planted(&golden, &["calls", "0"], Json::from(json!({ "call": "getInstallInfo(\"gamelibunknownapp\", Windows)", "result": {} })))).is_err(),
        "a result where the TS threw"
    );

    // The abort ids of an aborted run.
    let aborted = "library_runner--listupdateablegames--aborted-run-is-empty";
    let golden = golden_of(aborted);
    replay_case(aborted, &golden).unwrap_or_else(|e| panic!("{e}"));
    assert!(replay_case(
        aborted,
        &planted(&golden, &["abortCalls"], Json::from(json!(["other"])))
    )
    .is_err());

    // The not-logged-in refresh makes no runner call (asserted on the scripted runner's call list too).
    let signed_out = "library_runner--refresh--not-logged-in-runs-nothing";
    let golden = golden_of(signed_out);
    replay_case(signed_out, &golden).unwrap_or_else(|e| panic!("{e}"));
    let plan = plan_of(signed_out);
    let rig = rig(&plan);
    assert!(matches!(
        run_action(&rig, &Action::Refresh),
        Outcome::Result(_)
    ));
    assert!(
        rig.runner.calls().is_empty(),
        "a signed-out refresh ran legendary"
    );
    assert_eq!(
        rig.epic.asks(),
        0,
        "a signed-out refresh asked the Epic status"
    );
    assert!(replay_case(
        signed_out,
        &planted(
            &golden,
            &["runnerCalls"],
            Json::from(json!([{ "commandParts": ["list"] }]))
        )
    )
    .is_err());

    // The cached install info answers without a run and without a write.
    let cached = "library_runner--getinstallinfo--cached-with-manifest-asks-nothing";
    let golden = golden_of(cached);
    replay_case(cached, &golden).unwrap_or_else(|e| panic!("{e}"));
    assert!(replay_case(
        cached,
        &planted(
            &golden,
            &["storeWrites"],
            Json::from(json!([{ "store": "install", "key": CAPTURE_APP, "value": {} }]))
        )
    )
    .is_err());
}

/// Every golden/library_runner case but 91-15's replays; the count is the manifest's less theirs.
#[test]
fn every_golden_library_runner_case_replays() {
    let ids = replayed_ids();
    let mut failures = Vec::new();
    for id in &ids {
        if let Err(error) = replay_case(id, &golden_of(id)) {
            failures.push(format!("{id}: {error}"));
        }
    }
    println!(
        "golden library_runner: compared {} floor {REPLAYED_FLOOR}",
        ids.len()
    );
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n{}",
        failures.len(),
        ids.len(),
        failures.join("\n\n")
    );
    assert!(ids.len() >= REPLAYED_FLOOR, "fewer cases than the floor");
    assert_eq!(ids.len() + DEFERRED_COUNT, MANIFEST_COUNT);
}

#[test]
fn deltas_names_the_log_and_the_thrown_leaf_differences() {
    let bytes = std::fs::read(golden_dir(SLICE).join("deltas.json")).unwrap();
    let Json::Obj(deltas) = json::parse(&bytes).unwrap() else {
        panic!("deltas.json is not an object")
    };
    let keys: Vec<&str> = deltas.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        keys,
        [
            "legendary-log-fixed-text",
            "legendary-install-info-thrown-leaf",
            "load-file-throws-on-metadata-missing-keys",
            "info-runs-four-times-for-a-manifest-less-answer",
            "legendary-long-reads-end-after-an-idle-bound",
            "legendary-update-list-names-the-version-on-offer"
        ]
    );
    assert!(deltas
        .get(keys[0])
        .and_then(Json::as_str)
        .unwrap()
        .contains("Prohibition 1"));

    // The rules the replay applies.
    assert_eq!(
        expected_log("Failed to parse games from <CONFIG>/installed.json with: Error: ENOENT: no such file or directory, open '<CONFIG>/installed.json'"),
        "Failed to parse games from installed.json with: unreadable"
    );
    assert_eq!(
        expected_log(
            "Failed to parse games from <CONFIG>/assets.json with: SyntaxError: <JSON parse error>"
        ),
        "Failed to parse games from assets.json with: invalid-json"
    );
    assert_eq!(
        expected_log(
            "TypeError: Cannot destructure property 'namespace' of 'metadata' as it is undefined."
        ),
        "Failed to parse metadata for OracleNoMetadataKey: unexpected-shape"
    );
    assert_eq!(
        expected_log("Failed to get more details: Process exited with code 1"),
        "Failed to get more details: Process exited with code 1"
    );
    assert_eq!(
        expected_thrown(
            "Error: Failed to parse install info for A with: SyntaxError: <JSON parse error>"
        )
        .as_deref(),
        Some("Failed to parse install info for A with: invalid-json")
    );
    assert_eq!(expected_thrown("TypeError: x"), None);
}

/// T-91.1-29: launch options that do not split into words are refused before any run, with a fixed text that
/// is answered as the run error and logged as a fixed line, and that echoes nothing the user typed.
#[test]
fn launch_options_that_do_not_split_are_refused_and_logged_before_a_run() {
    use gamelib_legendary::command::LegendaryCommand;
    use gamelib_legendary::runner::{call_args, RunError, RunOptions};

    let rig = rig(&plan("account", vec![], None));
    for (extra, text, line) in [
        (
            "-a \"my secret",
            "The launch options have an unterminated quote",
            "Not running legendary: the launch options have an unterminated quote",
        ),
        (
            "-a my secret\\",
            "The launch options end in a lone backslash",
            "Not running legendary: the launch options end in a lone backslash",
        ),
    ] {
        let command = LegendaryCommand::launch("OracleNormal").with_extra_arguments(extra);
        let Err(refusal) = call_args(&rig.ctx, &command, RunOptions::default()) else {
            panic!("{extra:?} was not refused")
        };
        assert!(
            matches!(&refusal, RunError::Argv(got) if got == text),
            "{refusal:?}"
        );
        let logs = rig.recorder.lines.lock().unwrap().clone();
        assert!(
            logs.iter()
                .any(|(level, _, got)| *level == Level::Error && got == line),
            "{logs:?}"
        );
        assert!(logs.iter().all(|(_, _, got)| !got.contains("secret")));
        rig.recorder.lines.lock().unwrap().clear();
    }
    assert!(rig.runner.calls().is_empty(), "nothing was run");
}

// ---------------------------------------------------------------------------------------------------------
// The single flight of `getInstallInfo` (quick 261220-gss). These are not golden cases: the TS had no
// coalescing, and the replays above are lone calls.
// ---------------------------------------------------------------------------------------------------------

/// A [`ScriptedRunner`] behind a gate: a run is counted, then waits until the gate is open. The scripted runner
/// answers at once and joins nothing, so two callers only overlap with something in front of it.
struct GatedRunner {
    inner: Arc<ScriptedRunner>,
    calls: AtomicUsize,
    gate: tokio::sync::watch::Sender<bool>,
}

impl GatedRunner {
    fn new(inner: Arc<ScriptedRunner>) -> Arc<GatedRunner> {
        Arc::new(GatedRunner {
            inner,
            calls: AtomicUsize::new(0),
            gate: tokio::sync::watch::Sender::new(false),
        })
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    /// Waits until `count` runs have started, then lets every other caller reach its own wait.
    async fn parked(&self, count: usize) {
        while self.calls() < count {
            tokio::task::yield_now().await;
        }
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }
    }

    /// Opens the gate once `count` runs have started and every caller is parked.
    async fn open_after(&self, count: usize) {
        self.parked(count).await;
        self.gate.send_replace(true);
    }
}

impl LegendaryRunner for GatedRunner {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(async move {
            let mut open = self.gate.subscribe();
            self.calls.fetch_add(1, Ordering::SeqCst);
            open.wait_for(|open| *open).await.expect("the gate is held");
            self.inner.run(args, host, sink).await
        })
    }

    fn abort_run(&self, launch: &LaunchCtx, abort_id: &str) -> bool {
        self.inner.abort_run(launch, abort_id)
    }
}

/// A rig over the capture title whose runs go through a [`GatedRunner`], with one `info` step for each platform
/// given. The `FakeHome` is answered so it lives as long as the test.
fn gated_rig(
    platforms: &[&str],
) -> (
    FakeHome,
    LegendaryCtx,
    Arc<GatedRunner>,
    Arc<Recorder>,
    Arc<ScriptedEpicStatus>,
) {
    let script = platforms
        .iter()
        .map(|platform| info(CAPTURE_APP, platform, CAPTURE_INFO).repeating())
        .collect();
    let Rig {
        _home,
        ctx,
        recorder,
        runner,
        epic,
    } = rig(&plan("account", script, Some(false)));
    let gated = GatedRunner::new(runner);
    let ctx = ctx.with_runner(gated.clone());
    (_home, ctx, gated, recorder, epic)
}

fn assert_has_manifest(answer: &Result<Json, String>) {
    let info = answer.as_ref().expect("install info");
    assert!(
        matches!(info.get("manifest"), Some(manifest) if *manifest != Json::Null),
        "{info:?}"
    );
}

#[tokio::test]
async fn single_flight_concurrent_calls_for_one_title_and_platform_make_one_run() {
    let (_home, ctx, gated, recorder, epic) = gated_rig(&["Windows"]);
    let host: RunnerHost = serde_json::from_value(host()).unwrap();
    let call = || library::get_install_info(&ctx, &host, CAPTURE_APP, "Windows");

    let (first, second, third, ()) = tokio::join!(call(), call(), call(), gated.open_after(1));

    assert_eq!(gated.calls(), 1, "one runner call");
    assert_eq!(epic.asks(), 1, "one Epic status check");
    let asked = recorder
        .lines
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, _, line)| line == "Getting more details with 'legendary info'")
        .count();
    assert_eq!(asked, 1, "one `Getting more details` line");
    assert_has_manifest(&first);
    assert_eq!(first, second);
    assert_eq!(first, third);
}

#[tokio::test]
async fn single_flight_is_keyed_by_platform_too() {
    let (_home, ctx, gated, _recorder, _epic) = gated_rig(&["Windows", "Mac"]);
    let host: RunnerHost = serde_json::from_value(host()).unwrap();

    let (windows, mac, ()) = tokio::join!(
        library::get_install_info(&ctx, &host, CAPTURE_APP, "Windows"),
        library::get_install_info(&ctx, &host, CAPTURE_APP, "Mac"),
        gated.open_after(2),
    );

    assert_eq!(gated.calls(), 2, "one runner call per platform");
    assert_has_manifest(&windows);
    assert_has_manifest(&mac);
}

#[tokio::test]
async fn single_flight_waiter_runs_itself_when_the_leader_is_dropped() {
    let (_home, ctx, gated, _recorder, _epic) = gated_rig(&["Windows"]);
    let host: RunnerHost = serde_json::from_value(host()).unwrap();

    let cancelled = async {
        tokio::select! {
            biased;
            _ = library::get_install_info(&ctx, &host, CAPTURE_APP, "Windows") => {
                panic!("the first caller answered behind a closed gate")
            }
            () = gated.parked(1) => {
                assert_eq!(gated.calls(), 1, "the second caller joined the first one's run");
            }
        }
    };
    let waiter = library::get_install_info(&ctx, &host, CAPTURE_APP, "Windows");

    let ((), answer, ()) = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::join!(cancelled, waiter, gated.open_after(2))
    })
    .await
    .expect("the waiter is not left behind");

    assert_eq!(gated.calls(), 2, "the waiter made its own run");
    assert_has_manifest(&answer);
}
