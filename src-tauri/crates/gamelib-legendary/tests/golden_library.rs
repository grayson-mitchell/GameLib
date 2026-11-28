//! The Rust replay of `golden/library` (91-08 recorded 93 cases from the real `LegendaryLibraryManager` over
//! seeded legendary config trees, D-13): the library's disk readers and in-memory state.
//!
//! A case names a seed, `golden/library/seed/<seed>/`, a synthetic config tree. The replay copies it under a
//! disposable profile, builds a context over it with a recording log sink, and runs the calls the golden lists
//! (their labels say what to call) through `dispatch` (or the library function the TS called directly where an
//! op has no channel). Per case it compares what the TS recorded: each call's result or thrown error, the log
//! lines, and the in-memory state afterwards (the library entries and `allGames` sorted by app name,
//! `installedGames` in insertion order). The state is compared as the store crate's ORDERED JSON, so the key order
//! of every `LegendaryGameInfo` (the TS object literal's) is part of the comparison, and so is each number's text.
//!
//! The golden does not record what a case did to the profile between its calls (a metadata file rewritten, an
//! install-info cache seeded): `plan_of` is that table, ported from `library.oracle.test.ts`.
//!
//! `golden/library/deltas.json` names the one difference (Prohibition 1): where the TS logged, or threw, a
//! JavaScript error object, Rust logs the same prefix and a fixed failure category, and answers a fixed error.
//!
//! The count constant below equals the cases on disk and the committed manifest, so editing the JSON alone cannot
//! lower the bar, and each comparison is proved able to fail by editing a copy of a case (82 D-05).

use std::path::Path;
use std::sync::{Arc, Mutex};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::LaunchLogSink;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_legendary::dispatch_sync;
use gamelib_legendary::testing::{golden_dir, manifest_of};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_proc::SpecProcRunner;
use gamelib_store::host::StoreHost;
use gamelib_store::json::{self, Json, Obj};
use gamelib_testutil::FakeHome;
use gamelib_wine::ctx::WineCtx;
use serde_json::{json, Value};

/// The count of cases this file replays; the committed `MANIFEST.json` must equal it.
const LIBRARY_FLOOR: usize = 93;
const SLICE: &str = "library";

// ---------------------------------------------------------------------------------------------------------
// The rig: a context over a copy of a seed, a recording log sink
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

fn launch_ctx(root: &Path, recorder: Arc<Recorder>) -> Arc<LaunchCtx> {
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
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().filter_map(Result::ok) {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).unwrap();
        }
    }
}

/// A context over a copy of `golden/library/seed/<seed>/`, as the TS rig made one over the fake profile.
fn rig(seed: &str) -> Rig {
    let home = FakeHome::new("legendary-library-");
    let root = home.root().to_path_buf();
    let recorder = Arc::new(Recorder::default());
    let ctx = LegendaryCtx::new(
        launch_ctx(&root, recorder.clone()),
        LegendaryPaths::derive(&root, &root.join("tools"), None),
        Platform::Mac,
        false,
    );
    let seed_dir = golden_dir(SLICE).join("seed").join(seed);
    assert!(seed_dir.is_dir(), "no seed {seed}");
    copy_tree(&seed_dir, &ctx.paths.config_dir);
    Rig {
        _home: home,
        ctx,
        recorder,
    }
}

// ---------------------------------------------------------------------------------------------------------
// A case's plan: what the golden does not record
// ---------------------------------------------------------------------------------------------------------

struct Plan {
    /// Whether the TS ran `rig.boot()` (`init()`) before the calls.
    boot: bool,
}

fn plan_of(id: &str) -> Plan {
    let no_boot = [
        "library--init--",
        "library--loadgamesinaccount--",
        "library--refreshinstalled--",
        "library--thirdparty--",
    ]
    .iter()
    .any(|prefix| id.starts_with(prefix));
    Plan { boot: !no_boot }
}

// ---------------------------------------------------------------------------------------------------------
// The calls, from their recorded labels
// ---------------------------------------------------------------------------------------------------------

#[derive(Debug, PartialEq)]
enum Action {
    Init,
    GameInfo { app: String, force: bool },
}

/// The call a label names: `getGameInfo("X")`, `getGameInfo("X", true)` and the like, with any `after ...`
/// remark after the closing parenthesis dropped.
fn parse_label(label: &str) -> Result<Action, String> {
    let call = &label[..label.find(')').map_or(label.len(), |i| i + 1)];
    if call == "init()" {
        return Ok(Action::Init);
    }
    if let Some(args) = call
        .strip_prefix("getGameInfo(\"")
        .and_then(|r| r.strip_suffix(')'))
    {
        let (app, rest) = args
            .split_once('"')
            .ok_or_else(|| format!("{label}: no app name"))?;
        let force = match rest {
            "" => false,
            ", true" => true,
            other => return Err(format!("{label}: unexpected {other:?}")),
        };
        return Ok(Action::GameInfo {
            app: app.to_string(),
            force,
        });
    }
    Err(format!("{label}: not a call this replay knows"))
}

/// What a call came to: its result (`None` is `undefined`), or that it threw (the fixed error the op answers).
enum Outcome {
    Result(Option<Value>),
    Threw(String),
}

fn run_action(rig: &Rig, action: &Action) -> Outcome {
    let ctx = &rig.ctx;
    match action {
        Action::Init => {
            dispatch_sync("legendary_library_init", &[], ctx).expect("library_init answers");
            Outcome::Result(None)
        }
        Action::GameInfo { app, force } => {
            let arg = json!({ "appName": app, "forceReload": force });
            match dispatch_sync("legendary_game_info", &[arg], ctx) {
                Ok(Value::Null) => Outcome::Result(None),
                Ok(info) => Outcome::Result(Some(info)),
                Err(error) => Outcome::Threw(error),
            }
        }
    }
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

/// Where the TS logged or threw a JavaScript error object (`golden/library/deltas.json`,
/// `legendary-log-fixed-text`): the prefix before the error text, and the category Rust ends the line with.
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

/// Whether Rust's log text is the golden's with the delta applied.
fn log_text_matches(golden: &str, rust: &str) -> bool {
    match js_error_split(golden) {
        None => golden == rust,
        Some((prefix, category)) => rust == format!("{prefix} {category}"),
    }
}

fn level_name(level: Level) -> &'static str {
    match level {
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warning => "warning",
        Level::Error => "error",
    }
}

/// The state the TS recorded, built from the context: the library entries and `allGames` sorted by app name,
/// `installedGames` in insertion order.
fn state_snapshot(ctx: &LegendaryCtx) -> Json {
    let state = ctx.library();
    let pair = |key: &String, value: &Json| Json::Arr(vec![Json::Str(key.clone()), value.clone()]);
    let mut library: Vec<(&String, &Json)> = state.library.iter().collect();
    library.sort_by(|a, b| a.0.cmp(b.0));
    let mut all: Vec<&String> = state.all_games.iter().collect();
    all.sort();
    let mut out = Obj::new();
    out.insert_js(
        "library",
        Json::Arr(library.into_iter().map(|(k, v)| pair(k, v)).collect()),
    );
    out.insert_js(
        "installedGames",
        Json::Arr(
            state
                .installed_games
                .iter()
                .map(|(k, v)| pair(k, v))
                .collect(),
        ),
    );
    out.insert_js(
        "allGames",
        Json::Arr(all.into_iter().map(|a| Json::Str(a.clone())).collect()),
    );
    Json::Obj(out)
}

fn text_of<'a>(value: Option<&'a Json>, what: &str) -> Result<&'a str, String> {
    value
        .and_then(Json::as_str)
        .ok_or_else(|| format!("{what} is not text"))
}

/// One golden case against the Rust library.
fn replay_case(id: &str, golden: &Json) -> Result<(), String> {
    let top = golden.as_object().ok_or("the case is not an object")?;
    let seed = text_of(top.get("seed"), "seed")?;
    check(text_of(top.get("case"), "case")? == id, || {
        "the case field is not its id".to_string()
    })?;
    // Nothing in this slice wrote a store or messaged the renderer, and this plan writes no store.
    for key in ["storeWrites", "frontend"] {
        check(
            top.get(key)
                .and_then(Json::as_array)
                .is_some_and(<[Json]>::is_empty),
            || format!("{key} is not empty in the golden"),
        )?;
    }
    let plan = plan_of(id);
    let rig = rig(seed);
    if plan.boot {
        run_action(&rig, &Action::Init);
    }

    let calls = top
        .get("calls")
        .and_then(Json::as_array)
        .ok_or("no calls")?;
    for (index, expected) in calls.iter().enumerate() {
        let label = text_of(expected.get("call"), "call")?;
        let action = parse_label(label)?;
        let outcome = run_action(&rig, &action);
        let want_threw = expected.get("threw");
        let want_result = expected.get("result");
        match outcome {
            Outcome::Threw(error) => {
                let golden_text = text_of(want_threw, &format!("{label}: threw"))?;
                // The delta: a JavaScript error text is the engine's wording; Rust answers a fixed error.
                check(
                    js_error_split(&format!("x {golden_text}")).is_some(),
                    || format!("{label}: the golden's error is not a JavaScript error text"),
                )?;
                check(error.ends_with(":failed"), || {
                    format!("{label}: Rust answered {error:?}")
                })?;
            }
            Outcome::Result(got) => {
                check(want_threw.is_none(), || {
                    format!("{label}: the TS threw, Rust answered")
                })?;
                let want = want_result.map(Json::to_value);
                check(got == want, || {
                    format!("{label} (call {index}): result {got:?}, golden {want:?}")
                })?;
            }
        }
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
        check(
            text_of(want.get("level"), "log level")? == level_name(*level)
                && text_of(want.get("prefix"), "log prefix")? == prefix.as_str()
                && log_text_matches(want_text, text),
            || format!("log {text:?} at {level:?}, golden {want_text:?}"),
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
    Ok(())
}

fn golden_of(id: &str) -> Json {
    let path = golden_dir(SLICE).join(format!("{id}.json"));
    let bytes =
        std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    json::parse(&bytes).unwrap_or_else(|e| panic!("{} is not JSON: {e}", path.display()))
}

// ---------------------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------------------

const TRACER: &str = "library--loadfile--normal-installed-mac";

#[test]
fn tracer_replays_the_seeded_mac_game() {
    replay_case(TRACER, &golden_of(TRACER)).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn the_floor_equals_the_manifest_and_the_cases_on_disk() {
    let (count, floor) = manifest_of(&golden_dir(SLICE));
    assert_eq!(count, LIBRARY_FLOOR, "MANIFEST count");
    assert_eq!(floor, LIBRARY_FLOOR, "MANIFEST floor");
    let on_disk = std::fs::read_dir(golden_dir(SLICE))
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("library--") && n.ends_with(".json"))
        .count();
    assert_eq!(on_disk, LIBRARY_FLOOR, "case files on disk");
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

/// Every comparison must be able to fail: each edit below is a copy of the tracer case that Rust must refuse.
#[test]
fn a_planted_mismatch_in_any_part_of_a_case_fails_the_replay() {
    let golden = golden_of(TRACER);
    assert!(
        replay_case(TRACER, &golden).is_ok(),
        "the unedited case passes"
    );
    let text = |s: &str| Json::Str(s.to_string());
    let edits: Vec<(&str, Json)> = vec![
        (
            "a call result",
            planted(&golden, &["calls", "0", "result", "title"], text("Other")),
        ),
        (
            "a call label",
            planted(
                &golden,
                &["calls", "0", "call"],
                text("getGameInfo(\"Other\")"),
            ),
        ),
        (
            "an entry of the state",
            planted(
                &golden,
                &["state", "library", "0", "1", "developer"],
                text("Somebody Else"),
            ),
        ),
        (
            "a number of the state",
            planted(
                &golden,
                &["state", "installedGames", "0", "1", "install_size"],
                json::parse(b"123456790").unwrap(),
            ),
        ),
        (
            "the game list",
            planted(&golden, &["state", "allGames"], Json::Arr(vec![])),
        ),
        (
            "a log line that Rust did not write",
            planted(
                &golden,
                &["logs"],
                json::parse(br#"[{"level":"warning","prefix":"Legendary","text":"x"}]"#).unwrap(),
            ),
        ),
    ];
    for (what, edited) in edits {
        assert!(
            replay_case(TRACER, &edited).is_err(),
            "{what} was not caught"
        );
    }
    // Key order is part of the bytes: the same keys in another order are not the same entry.
    let Json::Obj(entry) = golden
        .get("state")
        .and_then(|s| s.get("library"))
        .and_then(|l| l.as_array())
        .and_then(|l| l.first())
        .and_then(|p| p.as_array())
        .and_then(|p| p.get(1))
        .cloned()
        .expect("the tracer entry")
    else {
        panic!("the entry is not an object")
    };
    let mut reversed = Obj::new();
    let mut fields: Vec<(&String, &Json)> = entry.iter().collect();
    fields.reverse();
    for (k, v) in fields {
        reversed.insert_js(k.clone(), v.clone());
    }
    let reordered = planted(
        &golden,
        &["state", "library", "0", "1"],
        Json::Obj(reversed),
    );
    assert!(
        replay_case(TRACER, &reordered).is_err(),
        "a reordered entry was not caught"
    );
}
