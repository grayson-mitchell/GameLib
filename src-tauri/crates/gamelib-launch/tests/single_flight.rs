//! The Rust replay of `golden/single_flight` (88.3-02 recorded it from the real TypeScript): every case over
//! [`LaunchFlights`], and the launcher cases through `run_launch` with recorders, so the joiner line, its notice and
//! the absence of a second log are compared. Then the Rust-only tests of what the TS table could not be asked: a
//! leader that never answers, a panicking leader, a cancelled joiner, a joiner whose title never answers, two keys,
//! and two pairs that join to one text.
//!
//! A case is a step list (`begin`, `settle`, `reject`, `await`, `probe`, and for the launcher family `call` and
//! `finish`). The driver runs each step, then lets every task run until the tape stops changing (a flush), then
//! reports a caller's result once, in caller order, on the tape: the order the TS recorder wrote them in.
//!
//! **Documented differences** (this file's copy of what `deltas.json` of the funnel documents, plus the ones
//! only this slice meets; `golden/single_flight/deltas.json` holds two, the last two in the list):
//! - `events-bus-emit`: the Rust funnel emits the frontend message only; `bus` events are dropped.
//! - `open-game-log`: the TS driver recorded the moment its log writer was created. The Rust funnel owns the
//!   writer and has no such call; what the event proved (a joiner opens no second log) is compared through the
//!   one `rotate: true` frame, the one `launch` and the one `Launching` line the golden holds.
//! - `onjoin-notifier-is-the-callers`: the TS table called a notifier on a join; `LaunchFlights::enter` answers
//!   `Join` and the caller notifies (the funnel writes the WR-03 line and, since quick 261128-dtf, shows the
//!   already-starting notice, and the Steam dispatch of 88.3-11 shows its own). A notifier that throws or rejects therefore cannot reach the table; the driver writes the recorded
//!   `onJoin` event itself and the joiner still receives the leader's value.
//! - `same-promise-identity`: the TS joiner received the owner's own promise object. A Rust joiner receives the
//!   leader's value through a watch channel; the identity has no counterpart, so `samePromiseAsOwner` is
//!   recorded as `true` for every join and the equal `received` values are what the case proves.
//! - `redundant-store-write`: a write of the value a store already holds is a no-op in the Rust store host (no
//!   change event), where the TS fake recorded every `set`; a `tsStore` event that repeats an earlier
//!   (key, value) of the same case is dropped from the golden.
//! - `recent-game-warning-text`: the TS warning printed its two arguments (`Recording recent game failed:`,
//!   `Error: <reason>`); the Rust line is one string with the fixed reason (`Recording recent game failed:
//!   <reason>`).
//! - `save-upload-sends-no-first-done` (the funnel's `deltas.json`, quick 261128-dtb): the funnel announces the save
//!   upload with `syncing-saves` alone, so the `done` right before it is dropped from the one launcher case with
//!   cloud saves.
//! - `flight-key-is-the-runner-and-app-name-pair` (`golden/single_flight/deltas.json`, quick 261128-dte): the table
//!   keys by the pair, so the colon case's second caller leads and stays pending, and the event `key` stays the
//!   recorded text as a label.
//! - `non-steam-join-shows-the-already-starting-notice` (`golden/single_flight/deltas.json`, quick 261128-dtf): the
//!   launcher replay's context writes its UI calls to the tape, and the joiner's notice follows its WR-03 line.
//!
//! A count floor lives here next to the replay, so editing the JSON alone cannot lower the bar.

mod common;

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::Platform;
use gamelib_engine::sinks::EngineUi;
use gamelib_engine::testing::{RecordingUi, UiEvent};
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::funnel::flights::{Begin, Enter, FlightGuard, FlightId, LaunchFlights};
use gamelib_launch::funnel::shell::testing::RecordingShell;
use gamelib_launch::funnel::steps::testing::RecordingSteps;
use gamelib_launch::funnel::testing::Tape;
use gamelib_launch::funnel::{run::run_launch, FunnelHost, LaunchParams, LaunchStatus};
use gamelib_launch::hooks::testing::RecordingHooks;
use gamelib_launch::hooks::{
    HookError, LaunchFacts, LaunchHookArgs, LaunchHookReply, ManagerHooks, SyncSavesArgs,
};
use gamelib_launch::runner::RunnerName;
use serde_json::{json, Value};
use tokio::sync::oneshot;

use common::funnel_rig::{FunnelRig, TapeUi};
use common::{fixtures, lock, read_json};

/// The cases this file compares: every case of the golden (its MANIFEST count). 88.3-04 compared 23 of the 24
/// (the CR-41 case with cloud saves needed the branch 88.3-05 ports). A later edit may raise this, never lower it.
const SINGLE_FLIGHT_FLOOR: usize = 24;

/// This test's own copy of the delta's name in `golden/single_flight/deltas.json`, as `GALAXY_DUMMY_SKIP_DELTA` is of
/// the prepare_wine one.
const PAIR_KEY_DELTA: &str = "flight-key-is-the-runner-and-app-name-pair";
/// The one case whose recording holds the collision of two pairs that join to one text.
const COLON_CASE: &str = "single-flight--the-key-is-runner-and-app-name-joined-by-a-colon";
/// This test's own copy of the second delta's name in `golden/single_flight/deltas.json`.
const JOIN_NOTICE_DELTA: &str = "non-steam-join-shows-the-already-starting-notice";
/// The one case whose recording holds a WR-03 joiner line: the only place the notice is owed.
const JOIN_CASE: &str = "launcher_launchSingleFlight--launcheventcallback-single-flight-wr-03-runs-the-body-once-for-two-concurrent-calls-and-shares-the-result";
/// This test's own copy of the notice's default text, the Steam dispatch's (`gamelib:steam.bridge.alreadyLaunching`).
const ALREADY_STARTING_TEXT: &str = "This game is already starting. Wait for its window to open.";

/// The TS key text `<runner>:<appName>`, which the golden's events carry as their `key` label. The table keys by the
/// pair (quick 261128-dte), so this is a label only.
fn recorded_key(runner: &str, app: &str) -> String {
    format!("{runner}:{app}")
}

fn golden_dir() -> std::path::PathBuf {
    fixtures().join("golden/single_flight")
}

fn cases() -> Vec<Value> {
    match read_json(&golden_dir().join("cases.json")) {
        Value::Array(cases) => cases,
        other => panic!("cases.json is not a list: {other}"),
    }
}

fn case_id(case: &Value) -> String {
    case["id"].as_str().expect("a case has an id").to_string()
}

fn expected(id: &str, file: &str) -> Value {
    read_json(&golden_dir().join("expected").join(id).join(file))
}

fn runtime() -> tokio::runtime::Runtime {
    common::runtime()
}

// ---------------------------------------------------------------------------------------------
// The managers of the launcher cases
// ---------------------------------------------------------------------------------------------

/// Manager hooks whose `launch` waits for the test to say how the game ended, one gate per launch in the order
/// the launches began.
struct GateHooks {
    settings: Value,
    gates: Mutex<Vec<Option<oneshot::Sender<bool>>>>,
    launches: AtomicUsize,
    tape: Option<Tape>,
    /// The launch hook panics when its game ends: a leader that dies mid-launch.
    panics: bool,
    /// What `game_title` answers.
    title: TitleAnswer,
}

/// How a [`GateHooks`] answers `game_title`.
enum TitleAnswer {
    /// The app name, at once.
    AppName,
    /// The given answer, at once.
    Given(Result<String, HookError>),
    /// Never: a title hook that hangs.
    Never,
}

impl GateHooks {
    fn new(settings: Value, tape: Option<Tape>) -> GateHooks {
        GateHooks {
            settings,
            gates: Mutex::new(Vec::new()),
            launches: AtomicUsize::new(0),
            tape,
            panics: false,
            title: TitleAnswer::AppName,
        }
    }

    /// `finish { launch: n, value }`: the nth launch's game ends, launched or not.
    fn finish(&self, launch: usize, launched: bool) {
        let sender = lock(&self.gates)
            .get_mut(launch)
            .and_then(Option::take)
            .unwrap_or_else(|| panic!("launch {launch} has not started or already finished"));
        let _ = sender.send(launched);
    }
}

impl ManagerHooks for GateHooks {
    fn game_title(
        &self,
        _runner: RunnerName,
        app_name: &str,
    ) -> BoxFuture<Result<String, HookError>> {
        let answer = match &self.title {
            TitleAnswer::AppName => Some(Ok(app_name.to_string())),
            TitleAnswer::Given(answer) => Some(answer.clone()),
            TitleAnswer::Never => None,
        };
        Box::pin(async move {
            match answer {
                Some(answer) => answer,
                None => std::future::pending().await,
            }
        })
    }

    fn force_uninstall(
        &self,
        _runner: RunnerName,
        _app_name: &str,
    ) -> BoxFuture<Result<(), HookError>> {
        Box::pin(async { Ok(()) })
    }

    fn launch_facts(
        &self,
        _runner: RunnerName,
        app_name: &str,
    ) -> BoxFuture<Result<LaunchFacts, HookError>> {
        let facts: LaunchFacts = serde_json::from_value(json!({
            "gameInfo": { "title": app_name, "install": {} },
            "settings": self.settings,
            "isNative": true,
        }))
        .expect("scenario settings read as launch facts");
        Box::pin(async move { Ok(facts) })
    }

    fn update_gog_playtime(
        &self,
        _app_name: &str,
        _start_iso: &str,
        _end_iso: &str,
    ) -> BoxFuture<Result<(), HookError>> {
        Box::pin(async { Ok(()) })
    }

    fn sync_saves(
        &self,
        _runner: RunnerName,
        app_name: &str,
        args: SyncSavesArgs,
    ) -> BoxFuture<Result<(), HookError>> {
        if let Some(tape) = &self.tape {
            tape(json!({
                "event": "syncSaves",
                "app": app_name,
                "args": [args.direction.flag(), args.saves_path, args.gog_saves],
            }));
        }
        Box::pin(async { Ok(()) })
    }

    fn launch(
        &self,
        _runner: RunnerName,
        app_name: &str,
        args: LaunchHookArgs,
    ) -> BoxFuture<Result<LaunchHookReply, HookError>> {
        let (tx, rx) = oneshot::channel();
        lock(&self.gates).push(Some(tx));
        self.launches.fetch_add(1, Ordering::SeqCst);
        if let Some(tape) = &self.tape {
            tape(json!({
                "event": "launch",
                "app": app_name,
                "args": [
                    args.launch_arguments.clone().unwrap_or(Value::Null),
                    args.args.clone().map_or(Value::Null, |a| json!(a)),
                    args.skip_version_check.map_or(Value::Null, |b| json!(b)),
                ],
            }));
        }
        let panics = self.panics;
        Box::pin(async move {
            let ended = rx.await;
            assert!(!panics, "the leader dies in the launch hook");
            match ended {
                Ok(launched) => Ok(LaunchHookReply {
                    launched,
                    rotated: false,
                }),
                Err(_) => Err(HookError("gone")),
            }
        })
    }
}

// ---------------------------------------------------------------------------------------------
// The driver
// ---------------------------------------------------------------------------------------------

struct Caller {
    name: String,
    state: Arc<Mutex<Option<Value>>>,
    reported: bool,
}

struct LauncherSide {
    ctx: LaunchCtx,
    hooks: Arc<GateHooks>,
}

struct Driver<'a> {
    rig: &'a FunnelRig,
    shutdown: Shutdown,
    tables: HashMap<String, LaunchFlights>,
    callers: Vec<Caller>,
    leaders: HashMap<String, FlightGuard>,
    launcher: Option<LauncherSide>,
}

fn event(kind: &str, fields: Value) -> Value {
    let mut out = fields;
    out["event"] = json!(kind);
    out
}

impl<'a> Driver<'a> {
    fn new(rig: &'a FunnelRig, launcher: Option<LauncherSide>) -> Driver<'a> {
        Driver {
            rig,
            shutdown: Shutdown::new(),
            tables: HashMap::new(),
            callers: Vec::new(),
            leaders: HashMap::new(),
            launcher,
        }
    }

    fn push(&self, value: Value) {
        (self.rig.tape)(value);
    }

    fn new_caller(&mut self, name: &str) -> Arc<Mutex<Option<Value>>> {
        let state = Arc::new(Mutex::new(None));
        self.callers.push(Caller {
            name: name.to_string(),
            state: Arc::clone(&state),
            reported: false,
        });
        state
    }

    fn caller_state(&self, name: &str) -> Arc<Mutex<Option<Value>>> {
        let caller = self
            .callers
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("no caller {name}"));
        Arc::clone(&caller.state)
    }

    /// Lets every task run until nothing on the tape or in a caller's result changes for a while.
    async fn flush(&self) {
        let mut quiet = 0;
        let mut last = (0, 0);
        while quiet < 40 {
            tokio::task::yield_now().await;
            let done = self
                .callers
                .iter()
                .filter(|c| lock(&c.state).is_some())
                .count();
            let now = (self.rig.events().len(), done);
            if now == last {
                quiet += 1;
            } else {
                quiet = 0;
                last = now;
            }
        }
    }

    /// Reports each caller whose result arrived, once, in caller order.
    fn report_received(&mut self) {
        let mut reports = Vec::new();
        for caller in &mut self.callers {
            if caller.reported {
                continue;
            }
            if let Some(payload) = lock(&caller.state).clone() {
                caller.reported = true;
                let mut report = payload;
                report["caller"] = json!(caller.name);
                reports.push(report);
            }
        }
        for report in reports {
            self.push(event("received", report));
        }
    }

    fn table(&mut self, name: Option<&str>) -> LaunchFlights {
        self.tables
            .entry(name.unwrap_or("main").to_string())
            .or_default()
            .clone()
    }

    fn settle_leader(&mut self, caller: &str, payload: Value) {
        let guard = self
            .leaders
            .remove(caller)
            .unwrap_or_else(|| panic!("{caller} is not leading a flight"));
        guard.settle(payload.clone());
        *lock(&self.caller_state(caller)) = Some(payload);
    }

    /// One step of a case, then a flush, then the results that arrived.
    async fn step(&mut self, step: &Value) {
        let op = step["op"].as_str().expect("a step has an op");
        self.push(event("step", step.clone()));
        match op {
            "begin" => self.begin(step),
            "settle" => {
                let caller = step["caller"].as_str().unwrap();
                self.settle_leader(caller, json!({ "value": step["value"] }));
            }
            "reject" => {
                let caller = step["caller"].as_str().unwrap();
                self.settle_leader(caller, json!({ "rejected": step["word"] }));
            }
            "await" => {}
            "probe" => self.probe(step),
            "call" => self.call(step),
            "finish" => {
                let launcher = self.launcher.as_ref().expect("a launcher case");
                launcher.hooks.finish(
                    step["launch"].as_u64().unwrap() as usize,
                    step["value"].as_bool().unwrap(),
                );
            }
            other => panic!("unknown step op {other}"),
        }
        self.flush().await;
        self.report_received();
    }

    fn begin(&mut self, step: &Value) {
        let caller = step["caller"].as_str().unwrap();
        let (runner, app) = (
            step["runner"].as_str().unwrap(),
            step["app"].as_str().unwrap(),
        );
        let key = recorded_key(runner, app);
        let table = self.table(step["table"].as_str());
        let state = self.new_caller(caller);
        match table.enter(runner, app) {
            Enter::Lead(guard) => {
                self.push(event("run", json!({ "caller": caller, "key": key })));
                match step.get("body") {
                    // The body runs at once and the flight ends with it.
                    Some(body) => {
                        let payload = match body.get("rejects") {
                            Some(word) => json!({ "rejected": word }),
                            None => json!({ "value": body["resolves"] }),
                        };
                        guard.settle(payload.clone());
                        *lock(&state) = Some(payload);
                    }
                    None => {
                        self.leaders.insert(caller.to_string(), guard);
                    }
                }
            }
            Enter::Join(join) => {
                self.push(event(
                    "joined",
                    json!({ "caller": caller, "key": key, "samePromiseAsOwner": true }),
                ));
                let mut on_join = json!({ "caller": caller, "key": key });
                match step["onJoin"].as_str() {
                    Some("rejects") => on_join["does"] = json!("rejects"),
                    Some("throws") => on_join["does"] = json!("throws"),
                    Some("notify-steam") => on_join["notice"] = json!("already starting"),
                    _ => {}
                }
                self.push(event("onJoin", on_join));
                let shutdown = self.shutdown.clone();
                tokio::spawn(async move {
                    let answer = join.wait(&shutdown).await;
                    *lock(&state) = Some(answer.unwrap_or_else(|word| json!({ "rejected": word })));
                });
            }
        }
    }

    fn probe(&mut self, step: &Value) {
        let caller = step["caller"].as_str().unwrap();
        let (runner, app) = (
            step["runner"].as_str().unwrap(),
            step["app"].as_str().unwrap(),
        );
        let key = recorded_key(runner, app);
        let table = self.table(None);
        let state = self.new_caller(caller);
        match table.enter(runner, app) {
            Enter::Lead(guard) => {
                self.push(event("released", json!({ "key": key })));
                let payload = json!({ "value": "probe" });
                guard.settle(payload.clone());
                *lock(&state) = Some(payload);
            }
            Enter::Join(join) => {
                self.push(event("still-held", json!({ "key": key })));
                let shutdown = self.shutdown.clone();
                tokio::spawn(async move {
                    let answer = join.wait(&shutdown).await;
                    *lock(&state) = Some(answer.unwrap_or_else(|word| json!({ "rejected": word })));
                });
            }
        }
    }

    fn call(&mut self, step: &Value) {
        let caller = step["caller"].as_str().unwrap();
        let app = step["app"].as_str().unwrap().to_string();
        let state = self.new_caller(caller);
        let ctx = self.launcher.as_ref().expect("a launcher case").ctx.clone();
        tokio::spawn(async move {
            let params = LaunchParams {
                app_name: app,
                runner: RunnerName::Legendary,
                launch_arguments: None,
                skip_version_check: None,
                args: None,
            };
            let answer = match run_launch(&ctx, params, &FunnelHost::default()).await {
                Ok(status) => status.to_value(),
                Err(text) => json!({ "rejected": text }),
            };
            *lock(&state) = Some(answer);
        });
    }

    /// `{ received, pending }`: each caller's result, and the callers still waiting, in caller order.
    fn result(&self) -> Value {
        let mut received = serde_json::Map::new();
        let mut pending = Vec::new();
        for caller in &self.callers {
            match lock(&caller.state).clone() {
                Some(payload) => {
                    received.insert(caller.name.clone(), payload);
                }
                None => pending.push(json!(caller.name)),
            }
        }
        json!({ "received": received, "pending": pending })
    }
}

/// A launcher case's context and managers, from its scenario.
fn launcher_side(rig: &FunnelRig, scenario: &Value) -> LauncherSide {
    let hooks = Arc::new(GateHooks::new(
        scenario["gameSettings"].clone(),
        Some(rig.tape.clone()),
    ));
    let mut steps = RecordingSteps::new().with_tape(rig.tape.clone());
    if let Some(reason) = scenario["recentAddRejects"].as_str() {
        steps = steps.with_recent_add(Err(reason.to_string()));
    }
    let ctx = rig.ctx_with(
        Platform::Linux,
        scenario["online"].as_bool().unwrap(),
        hooks.clone(),
        Arc::new(steps),
        Arc::new(RecordingShell::new().with_tape(rig.tape.clone())),
        |engine| engine.with_ui(Arc::new(TapeUi(rig.tape.clone()))),
    );
    LauncherSide { ctx, hooks }
}

/// The tape of a launcher case in the golden's vocabulary: the funnel's `kind` events renamed `event`, with the
/// fields the golden's driver left out taken out.
fn to_driver_vocabulary(events: Vec<Value>) -> Vec<Value> {
    events
        .into_iter()
        .map(|mut e| {
            let Some(kind) = e.get("kind").and_then(Value::as_str).map(str::to_string) else {
                return e;
            };
            let object = e.as_object_mut().unwrap();
            object.remove("kind");
            object.insert("event".into(), json!(kind));
            match kind.as_str() {
                "appState" => {
                    object.remove("args");
                }
                "tsStore" => {
                    object.remove("op");
                }
                _ => {}
            }
            e
        })
        .collect()
}

/// The golden's events with what the documented differences drop or reshape.
fn expected_events(id: &str) -> Vec<Value> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let kept: Vec<Value> = expected(id, "events.json")
        .as_array()
        .expect("events.json is a list")
        .iter()
        .filter_map(|event| {
            let kind = event["event"].as_str().unwrap_or_default();
            match kind {
                // `events-bus-emit`, `open-game-log`.
                "bus" | "openGameLog" => None,
                // `redundant-store-write`.
                "tsStore" => {
                    let identity = format!("{}={}", event["key"], event["value"]);
                    seen.insert(identity).then(|| event.clone())
                }
                // `recent-game-warning-text`.
                "log" if event["text"].is_array() => {
                    let parts: Vec<&str> = event["text"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter_map(Value::as_str)
                        .collect();
                    let mut joined = event.clone();
                    joined["text"] = json!(parts.join(" ").replace("Error: ", ""));
                    Some(joined)
                }
                _ => Some(event.clone()),
            }
        })
        .collect();
    // `save-upload-sends-no-first-done` (quick 261128-dtb): the funnel announces the save upload with `syncing-saves`
    // alone, so the `done` the TS sent right before it is dropped.
    let is_status = |event: &Value, status: &str| {
        event["event"] == "frontend"
            && event["channel"] == "gameStatusUpdate"
            && event["args"][0]["status"] == status
    };
    kept.iter()
        .enumerate()
        .filter(|(at, event)| {
            !(is_status(event, "done")
                && kept
                    .get(at + 1)
                    .is_some_and(|next| is_status(next, "syncing-saves")))
        })
        .map(|(_, event)| event.clone())
        .collect()
}

/// The callers the TS joined only through the joined text: a `begin` or `probe` whose `<runner>:<appName>` text, on
/// the same table, an earlier step from a different (runner, app) pair already gave.
fn pair_key_callers(case: &Value) -> Vec<String> {
    let mut first: HashMap<(String, String), (String, String)> = HashMap::new();
    let mut callers = Vec::new();
    for step in case["steps"].as_array().unwrap() {
        if !matches!(step["op"].as_str(), Some("begin" | "probe")) {
            continue;
        }
        let (runner, app) = (
            step["runner"].as_str().unwrap().to_string(),
            step["app"].as_str().unwrap().to_string(),
        );
        let table = step["table"].as_str().unwrap_or("main").to_string();
        let text = (table, recorded_key(&runner, &app));
        match first.get(&text) {
            Some(pair) if *pair != (runner.clone(), app.clone()) => {
                callers.push(step["caller"].as_str().unwrap().to_string());
            }
            Some(_) => {}
            None => {
                first.insert(text, (runner, app));
            }
        }
    }
    callers
}

/// `flight-key-is-the-runner-and-app-name-pair`: a listed caller leads instead of joining, so its `joined` event is
/// a `run` event with the same key label, its `onJoin` and `received` events are gone, and it moves from
/// `received` to `pending`.
fn pair_key_reshape(
    callers: &[String],
    events: Vec<Value>,
    mut result: Value,
) -> (Vec<Value>, Value) {
    let listed = |event: &Value| {
        event["caller"]
            .as_str()
            .is_some_and(|caller| callers.iter().any(|c| c == caller))
    };
    let events = events
        .into_iter()
        .filter_map(|event| match event["event"].as_str() {
            Some("joined") if listed(&event) => {
                Some(json!({ "event": "run", "caller": event["caller"], "key": event["key"] }))
            }
            Some("onJoin" | "received") if listed(&event) => None,
            _ => Some(event),
        })
        .collect();
    for caller in callers {
        if let Some(received) = result["received"].as_object_mut() {
            received.remove(caller);
        }
        if let Some(pending) = result["pending"].as_array_mut() {
            pending.push(json!(caller));
        }
    }
    (events, result)
}

/// `non-steam-join-shows-the-already-starting-notice`: after each WR-03 joiner line a `notify` event is inserted, with
/// the app of the latest `call` step as its title. The joiner's notice that the TS never showed. Answers the events
/// and whether anything was inserted.
fn join_notice_reshape(events: Vec<Value>) -> (Vec<Value>, bool) {
    let mut app = Value::Null;
    let mut inserted = false;
    let mut out = Vec::with_capacity(events.len() + 1);
    for event in events {
        if event["event"] == "step" && event["op"] == "call" {
            app = event["app"].clone();
        }
        let joins = event["event"] == "log"
            && event["text"]
                .as_str()
                .is_some_and(|text| text.ends_with("already in progress; joining it (WR-03)"));
        out.push(event);
        if joins {
            out.push(json!({ "event": "notify", "title": app, "body": ALREADY_STARTING_TEXT }));
            inserted = true;
        }
    }
    (out, inserted)
}

fn pretty(events: &[Value]) -> String {
    events
        .iter()
        .map(|e| serde_json::to_string(e).unwrap())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Replays one case; `(events, result)`.
fn replay(case: &Value) -> (Vec<Value>, Value) {
    let id = case_id(case);
    let rig = FunnelRig::new();
    let launcher = (case["kind"] == "launcher").then(|| {
        // The TS driver's store already held the game, so no `firstPlayed` is written.
        for step in case["steps"].as_array().unwrap() {
            if let Some(app) = step["app"].as_str() {
                rig.seed_first_played(app);
            }
        }
        rig.listen_to_play_time();
        launcher_side(&rig, &case["scenario"])
    });
    let rt = runtime();
    let result = rt.block_on(async {
        let mut driver = Driver::new(&rig, launcher);
        for step in case["steps"].as_array().unwrap() {
            driver.step(step).await;
        }
        let result = driver.result();
        // A leader the case left open is dropped here, unsettled; its joiners were reported above.
        drop(driver);
        result
    });
    let mut events = rig.events();
    if case["kind"] == "launcher" {
        events = to_driver_vocabulary(events);
    }
    let _ = id;
    (events, result)
}

#[test]
fn golden_single_flight_compared_at_its_floor() {
    let all = cases();
    let mut compared = 0;
    let mut applied: BTreeSet<String> = BTreeSet::new();
    for case in &all {
        let id = case_id(case);
        let (events, result) = replay(case);
        let mut want = expected_events(&id);
        let mut want_result = expected(&id, "result.json");
        let callers = pair_key_callers(case);
        if !callers.is_empty() {
            (want, want_result) = pair_key_reshape(&callers, want, want_result);
            applied.insert(PAIR_KEY_DELTA.to_string());
        }
        let (noticed, inserted) = join_notice_reshape(want);
        want = noticed;
        if inserted {
            applied.insert(JOIN_NOTICE_DELTA.to_string());
        }
        assert_eq!(
            events,
            want,
            "{id}\n--- got\n{}\n--- want\n{}",
            pretty(&events),
            pretty(&want)
        );
        assert_eq!(result, want_result, "{id}: result");
        compared += 1;
    }
    let documented: BTreeSet<String> = read_json(&golden_dir().join("deltas.json"))
        .as_object()
        .expect("deltas.json is an object")
        .keys()
        .cloned()
        .collect();
    assert_eq!(applied, documented, "applied deltas against deltas.json");
    println!("golden single_flight: compared {compared} floor {SINGLE_FLIGHT_FLOOR}");
    assert!(
        compared >= SINGLE_FLIGHT_FLOOR,
        "golden single_flight: compared {compared}, below the floor of {SINGLE_FLIGHT_FLOOR}"
    );
    assert_eq!(
        compared,
        read_json(&golden_dir().join("MANIFEST.json"))["count"]
            .as_u64()
            .unwrap() as usize,
        "every case of the manifest is compared"
    );
}

// ---------------------------------------------------------------------------------------------
// Pitfall 8: no leader or joiner can hang
// ---------------------------------------------------------------------------------------------

fn facts_json() -> Value {
    json!({ "verboseLogs": true })
}

fn params(runner: RunnerName, app: &str) -> LaunchParams {
    LaunchParams {
        app_name: app.to_string(),
        runner,
        launch_arguments: None,
        skip_version_check: None,
        args: None,
    }
}

fn ctx_over(rig: &FunnelRig, hooks: Arc<dyn ManagerHooks>) -> LaunchCtx {
    rig.ctx(
        Platform::Linux,
        true,
        hooks,
        Arc::new(RecordingSteps::new()),
        Arc::new(RecordingShell::new()),
    )
}

async fn settle_tasks() {
    for _ in 0..40 {
        tokio::task::yield_now().await;
    }
}

#[test]
fn a_leader_whose_launch_hook_never_answers_releases_on_shutdown() {
    let rig = FunnelRig::new();
    let hooks = RecordingHooks::new()
        .with_launch_facts(Ok(serde_json::from_value(json!({
            "gameInfo": { "title": "Alpha", "install": {} },
            "settings": facts_json(),
            "isNative": true,
        }))
        .unwrap()))
        .with_launch_pending();
    let ctx = ctx_over(&rig, Arc::new(hooks));
    runtime().block_on(async {
        let leader = tokio::spawn({
            let ctx = ctx.clone();
            async move {
                run_launch(
                    &ctx,
                    params(RunnerName::Legendary, "alpha"),
                    &FunnelHost::default(),
                )
                .await
            }
        });
        let joiner = tokio::spawn({
            let ctx = ctx.clone();
            async move {
                run_launch(
                    &ctx,
                    params(RunnerName::Legendary, "alpha"),
                    &FunnelHost::default(),
                )
                .await
            }
        });
        settle_tasks().await;
        assert_eq!(
            ctx.flights.len(),
            1,
            "the leader holds the key and the joiner shares it"
        );
        assert!(!leader.is_finished() && !joiner.is_finished());

        ctx.engine.shutdown.token().cancel();
        assert_eq!(
            leader.await.unwrap(),
            Err("launch:shutdown".to_string()),
            "the leader ends when the app shuts down"
        );
        assert_eq!(
            joiner.await.unwrap(),
            Err("launch:shutdown".to_string()),
            "and so does its joiner"
        );
        assert!(ctx.flights.is_empty(), "the key is given back");
    });
}

#[test]
fn a_panicking_leader_releases_and_its_joiner_answers_abandoned() {
    let rig = FunnelRig::new();
    let mut hooks = GateHooks::new(facts_json(), None);
    hooks.panics = true;
    let hooks = Arc::new(hooks);
    let ctx = ctx_over(&rig, hooks.clone());
    runtime().block_on(async {
        let play = |ctx: LaunchCtx| {
            tokio::spawn(async move {
                run_launch(
                    &ctx,
                    params(RunnerName::Legendary, "alpha"),
                    &FunnelHost::default(),
                )
                .await
            })
        };
        let leader = play(ctx.clone());
        settle_tasks().await;
        let joiner = play(ctx.clone());
        settle_tasks().await;
        assert_eq!(ctx.flights.len(), 1, "the leader holds the key");

        // The game ends and the launch hook panics: the guard is dropped by the unwind.
        hooks.finish(0, true);
        assert_eq!(joiner.await.unwrap(), Err("launch:abandoned".to_string()));
        assert_eq!(leader.await.unwrap(), Err("launch:panic".to_string()));
        assert!(
            ctx.flights.is_empty(),
            "the key is given back after a panic"
        );
        // A later Play is a new launch, not a join of a dead one.
        assert!(matches!(
            ctx.flights.enter("legendary", "alpha"),
            Enter::Lead(_)
        ));
    });
}

/// A second Play of a game whose launch is in flight shows the notice the Steam dispatch shows: the manager's title,
/// or the app name when the hook fails or answers an empty string, and the catalog's text. The leader shows none.
#[test]
fn a_joiner_is_told_the_game_is_already_starting() {
    let answers: [(Result<String, HookError>, &str); 3] = [
        (Ok("Quail Deluxe".to_string()), "Quail Deluxe"),
        (Ok(String::new()), "alpha"),
        (Err(HookError("gone")), "alpha"),
    ];
    for (answer, title) in answers {
        let rig = FunnelRig::new();
        let locales = rig.home.root().join("locales").join("en");
        std::fs::create_dir_all(&locales).unwrap();
        std::fs::write(
            locales.join("gamelib.json"),
            r#"{ "steam": { "bridge": { "alreadyLaunching": "Already on its way." } } }"#,
        )
        .unwrap();
        let catalog = Arc::new(gamelib_i18n::Catalog::load(
            &rig.home.root().join("locales"),
            "en",
        ));
        let mut hooks = GateHooks::new(facts_json(), None);
        hooks.title = TitleAnswer::Given(answer);
        let hooks = Arc::new(hooks);
        let ui = Arc::new(RecordingUi::new());
        let ctx = rig.ctx_with(
            Platform::Linux,
            true,
            hooks.clone(),
            Arc::new(RecordingSteps::new()),
            Arc::new(RecordingShell::new()),
            |engine| {
                engine
                    .with_ui(ui.clone() as Arc<dyn EngineUi>)
                    .with_i18n(catalog)
            },
        );
        runtime().block_on(async {
            let play = |ctx: LaunchCtx| {
                tokio::spawn(async move {
                    run_launch(
                        &ctx,
                        params(RunnerName::Legendary, "alpha"),
                        &FunnelHost::default(),
                    )
                    .await
                })
            };
            let leader = play(ctx.clone());
            settle_tasks().await;
            assert_eq!(ui.events(), vec![], "the leader shows no notice");
            let joiner = play(ctx.clone());
            settle_tasks().await;
            assert_eq!(
                ui.events(),
                vec![UiEvent::Notify {
                    title: title.to_string(),
                    body: "Already on its way.".to_string(),
                }],
                "the joiner is told once"
            );

            hooks.finish(0, true);
            assert_eq!(leader.await.unwrap(), Ok(LaunchStatus::Done));
            assert_eq!(joiner.await.unwrap(), Ok(LaunchStatus::Done));
            assert_eq!(ui.events().len(), 1, "no second notice");
            assert!(ctx.flights.is_empty());
        });
    }
}

/// The notice never holds the joiner past its leader: a title hook that never answers still lets the joiner end with
/// the leader's status. No timer is involved, an implementation that awaits the title first fails the
/// `is_finished` assertion.
#[test]
fn a_joiner_whose_title_never_answers_still_ends_with_its_leader() {
    let rig = FunnelRig::new();
    let mut hooks = GateHooks::new(facts_json(), None);
    hooks.title = TitleAnswer::Never;
    let hooks = Arc::new(hooks);
    let ui = Arc::new(RecordingUi::new());
    let ctx = rig.ctx_with(
        Platform::Linux,
        true,
        hooks.clone(),
        Arc::new(RecordingSteps::new()),
        Arc::new(RecordingShell::new()),
        |engine| engine.with_ui(ui.clone() as Arc<dyn EngineUi>),
    );
    runtime().block_on(async {
        let play = |ctx: LaunchCtx| {
            tokio::spawn(async move {
                run_launch(
                    &ctx,
                    params(RunnerName::Legendary, "alpha"),
                    &FunnelHost::default(),
                )
                .await
            })
        };
        let leader = play(ctx.clone());
        settle_tasks().await;
        let joiner = play(ctx.clone());
        settle_tasks().await;
        assert_eq!(ctx.flights.len(), 1);
        assert!(!joiner.is_finished(), "the joiner waits for its leader");

        hooks.finish(0, true);
        assert_eq!(leader.await.unwrap(), Ok(LaunchStatus::Done));
        settle_tasks().await;
        assert!(
            joiner.is_finished(),
            "the joiner ends with its leader, though its title never answered"
        );
        assert_eq!(joiner.await.unwrap(), Ok(LaunchStatus::Done));
        assert_eq!(ui.events(), vec![], "no title, so no notice");
        assert!(ctx.flights.is_empty());
    });
}

#[test]
fn a_cancelled_joiner_leaves_the_leader_running() {
    let rig = FunnelRig::new();
    let hooks = Arc::new(GateHooks::new(facts_json(), None));
    let ctx = ctx_over(&rig, hooks.clone());
    runtime().block_on(async {
        let leader = tokio::spawn({
            let ctx = ctx.clone();
            async move {
                run_launch(
                    &ctx,
                    params(RunnerName::Legendary, "alpha"),
                    &FunnelHost::default(),
                )
                .await
            }
        });
        settle_tasks().await;
        let joiner = tokio::spawn({
            let ctx = ctx.clone();
            async move {
                run_launch(
                    &ctx,
                    params(RunnerName::Legendary, "alpha"),
                    &FunnelHost::default(),
                )
                .await
            }
        });
        settle_tasks().await;
        joiner.abort();
        assert!(joiner.await.unwrap_err().is_cancelled());
        settle_tasks().await;
        assert!(!leader.is_finished(), "the leader is still in its game");
        assert_eq!(ctx.flights.len(), 1);

        hooks.finish(0, true);
        assert_eq!(leader.await.unwrap(), Ok(LaunchStatus::Done));
        assert!(ctx.flights.is_empty());
    });
}

#[test]
fn a_caller_that_drops_its_future_neither_stops_the_launch_nor_strands_a_joiner() {
    let rig = FunnelRig::new();
    let hooks = Arc::new(GateHooks::new(facts_json(), None));
    let ctx = ctx_over(&rig, hooks.clone());
    runtime().block_on(async {
        let leader_caller = tokio::spawn({
            let ctx = ctx.clone();
            async move {
                run_launch(
                    &ctx,
                    params(RunnerName::Legendary, "alpha"),
                    &FunnelHost::default(),
                )
                .await
            }
        });
        settle_tasks().await;
        let joiner = tokio::spawn({
            let ctx = ctx.clone();
            async move {
                run_launch(
                    &ctx,
                    params(RunnerName::Legendary, "alpha"),
                    &FunnelHost::default(),
                )
                .await
            }
        });
        settle_tasks().await;
        // The caller that led goes away; the launch is its own task.
        leader_caller.abort();
        let _ = leader_caller.await;
        settle_tasks().await;
        assert_eq!(ctx.flights.len(), 1, "the launch is still in flight");
        hooks.finish(0, true);
        assert_eq!(joiner.await.unwrap(), Ok(LaunchStatus::Done));
        assert!(ctx.flights.is_empty());
    });
}

#[test]
fn two_keys_never_join() {
    let rig = FunnelRig::new();
    let hooks = Arc::new(GateHooks::new(facts_json(), None));
    let ctx = ctx_over(&rig, hooks.clone());
    runtime().block_on(async {
        // The same app name under two runners, and two app names under one runner: three keys, three launches.
        let launches: Vec<_> = [
            (RunnerName::Legendary, "alpha"),
            (RunnerName::Gog, "alpha"),
            (RunnerName::Legendary, "beta"),
        ]
        .into_iter()
        .map(|(runner, app)| {
            let ctx = ctx.clone();
            tokio::spawn(async move {
                run_launch(&ctx, params(runner, app), &FunnelHost::default()).await
            })
        })
        .collect();
        settle_tasks().await;
        assert_eq!(
            ctx.flights.len(),
            3,
            "legendary:alpha, gog:alpha and legendary:beta are in flight"
        );
        assert_eq!(hooks.launches.load(Ordering::SeqCst), 3);
        for launch in 0..3 {
            hooks.finish(launch, true);
        }
        let mut answers = Vec::new();
        for launch in launches {
            answers.push(launch.await.unwrap());
        }
        assert_eq!(answers[0], Ok(LaunchStatus::Done));
        assert_eq!(answers[1], Ok(LaunchStatus::Done));
        assert_eq!(answers[2], Ok(LaunchStatus::Done));
        assert!(ctx.flights.is_empty());
    });
}

// ---- sidecar-led flights (88.3-11, D-04): a leader outside the funnel in the same table ----

fn sidecar_lead(ctx: &LaunchCtx, runner: &str, app: &str) -> FlightId {
    match ctx.flights.begin_owned(runner, app) {
        Begin::Lead(id) => id,
        Begin::Join => panic!("expected to lead {runner}:{app}"),
    }
}

#[test]
fn a_sidecar_leader_is_joined_by_a_funnel_play_and_both_get_its_result() {
    let rig = FunnelRig::new();
    let hooks = Arc::new(GateHooks::new(facts_json(), None));
    let ctx = ctx_over(&rig, hooks.clone());
    runtime().block_on(async {
        let id = sidecar_lead(&ctx, "legendary", "alpha");
        assert_eq!(ctx.flights.len(), 1);

        // A funnel Play of the same key joins the flight the sidecar leads: no second launch starts.
        let play = tokio::spawn({
            let ctx = ctx.clone();
            async move {
                run_launch(
                    &ctx,
                    params(RunnerName::Legendary, "alpha"),
                    &FunnelHost::default(),
                )
                .await
            }
        });
        // And a sidecar joiner waits for the same flight.
        let waiter = tokio::spawn({
            let ctx = ctx.clone();
            async move {
                ctx.flights
                    .wait("legendary", "alpha", &ctx.engine.shutdown)
                    .await
            }
        });
        settle_tasks().await;
        assert_eq!(
            hooks.launches.load(Ordering::SeqCst),
            0,
            "the funnel joined"
        );
        assert!(!play.is_finished() && !waiter.is_finished());

        assert!(ctx.flights.end(&id, LaunchStatus::Done.to_value()));
        assert_eq!(play.await.unwrap(), Ok(LaunchStatus::Done));
        assert_eq!(
            waiter.await.unwrap(),
            Ok(json!({ "status": "done" })),
            "the sidecar joiner gets the value the leader ended with"
        );
        assert!(ctx.flights.is_empty());
    });
}

#[test]
fn a_funnel_leader_is_joined_by_a_sidecar_wait() {
    let rig = FunnelRig::new();
    let hooks = Arc::new(GateHooks::new(facts_json(), None));
    let ctx = ctx_over(&rig, hooks.clone());
    runtime().block_on(async {
        let leader = tokio::spawn({
            let ctx = ctx.clone();
            async move {
                run_launch(
                    &ctx,
                    params(RunnerName::Legendary, "alpha"),
                    &FunnelHost::default(),
                )
                .await
            }
        });
        settle_tasks().await;
        assert_eq!(ctx.flights.len(), 1);
        // A sidecar begin of the funnel's key joins; it does not lead a second launch.
        assert_eq!(ctx.flights.begin_owned("legendary", "alpha"), Begin::Join);
        let waiter = tokio::spawn({
            let ctx = ctx.clone();
            async move {
                ctx.flights
                    .wait("legendary", "alpha", &ctx.engine.shutdown)
                    .await
            }
        });
        settle_tasks().await;
        hooks.finish(0, true);
        assert_eq!(leader.await.unwrap(), Ok(LaunchStatus::Done));
        assert_eq!(waiter.await.unwrap(), Ok(json!({ "status": "done" })));
        assert!(ctx.flights.is_empty());
    });
}

#[test]
fn a_forged_flight_id_releases_nothing() {
    let rig = FunnelRig::new();
    let ctx = ctx_over(&rig, Arc::new(GateHooks::new(facts_json(), None)));
    runtime().block_on(async {
        let real = sidecar_lead(&ctx, "steam", "480");
        // A shape the table would accept that it never minted, a made-up one, and a wrong-shaped one.
        let forged = FlightId::parse(&"0".repeat(32)).expect("the shape is valid");
        assert_ne!(forged, real);
        assert!(!ctx.flights.end(&forged, json!(true)));
        assert!(FlightId::parse("steam:480").is_none());
        assert_eq!(ctx.flights.len(), 1, "the real flight is still held");
        assert_eq!(ctx.flights.begin_owned("steam", "480"), Begin::Join);

        // Ending it once releases it; the id is then stale and releases nothing, a successor's flight included.
        assert!(ctx.flights.end(&real, json!(true)));
        let successor = sidecar_lead(&ctx, "steam", "480");
        assert!(!ctx.flights.end(&real, json!(false)), "a stale id");
        assert_eq!(ctx.flights.len(), 1, "the successor is untouched");
        assert!(ctx.flights.end(&successor, json!(true)));
    });
}

#[test]
fn releasing_sidecar_flights_answers_their_joiners_abandoned() {
    let rig = FunnelRig::new();
    let ctx = ctx_over(&rig, Arc::new(GateHooks::new(facts_json(), None)));
    runtime().block_on(async {
        let first = sidecar_lead(&ctx, "steam", "480");
        let second = sidecar_lead(&ctx, "steam", "570");
        // A flight the funnel's table holds that no sidecar leads is not the sidecar's to release.
        let funnel_led = match ctx.flights.enter("legendary", "alpha") {
            Enter::Lead(guard) => guard,
            Enter::Join(_) => panic!("expected to lead"),
        };
        let waiters: Vec<_> = ["480", "570", "480"]
            .into_iter()
            .map(|app| {
                let ctx = ctx.clone();
                tokio::spawn(
                    async move { ctx.flights.wait("steam", app, &ctx.engine.shutdown).await },
                )
            })
            .collect();
        let other = tokio::spawn({
            let ctx = ctx.clone();
            async move {
                ctx.flights
                    .wait("legendary", "alpha", &ctx.engine.shutdown)
                    .await
            }
        });
        settle_tasks().await;

        assert_eq!(ctx.flights.release_owned_by_sidecar(), 2);
        for waiter in waiters {
            assert_eq!(waiter.await.unwrap(), Err("abandoned"));
        }
        assert_eq!(ctx.flights.len(), 1, "only the funnel-led key is left");
        // A flight id of a released flight settles nothing, and its key is free to lead again.
        assert!(!ctx.flights.end(&first, json!(true)));
        assert!(!ctx.flights.end(&second, json!(true)));
        let _again = sidecar_lead(&ctx, "steam", "480");
        // Releasing again finds nothing but the one just taken.
        assert_eq!(ctx.flights.release_owned_by_sidecar(), 1);
        assert_eq!(ctx.flights.release_owned_by_sidecar(), 0);

        assert!(
            !other.is_finished(),
            "the funnel's own flight is still waited on"
        );
        funnel_led.settle(json!({ "status": "done" }));
        assert_eq!(other.await.unwrap(), Ok(json!({ "status": "done" })));
    });
}

#[test]
fn steam_and_runner_keys_never_join() {
    let rig = FunnelRig::new();
    let hooks = Arc::new(GateHooks::new(facts_json(), None));
    let ctx = ctx_over(&rig, hooks.clone());
    runtime().block_on(async {
        // `steam:480` and `legendary:480` are two keys: a sidecar leader of one never absorbs the other.
        let steam = sidecar_lead(&ctx, "steam", "480");
        let other = sidecar_lead(&ctx, "legendary", "480");
        assert_eq!(ctx.flights.len(), 2);
        assert_eq!(ctx.flights.begin_owned("steam", "480"), Begin::Join);
        assert!(ctx.flights.end(&other, json!(1)));
        assert_eq!(ctx.flights.len(), 1, "ending one key leaves the other");
        assert!(ctx.flights.end(&steam, json!(2)));

        // A sidecar-led `legendary:alpha` is not joined by a funnel Play of `gog:alpha`.
        let held = sidecar_lead(&ctx, "legendary", "alpha");
        let play = tokio::spawn({
            let ctx = ctx.clone();
            async move {
                run_launch(
                    &ctx,
                    params(RunnerName::Gog, "alpha"),
                    &FunnelHost::default(),
                )
                .await
            }
        });
        settle_tasks().await;
        assert_eq!(
            hooks.launches.load(Ordering::SeqCst),
            1,
            "gog:alpha led its own launch"
        );
        hooks.finish(0, true);
        assert_eq!(play.await.unwrap(), Ok(LaunchStatus::Done));
        assert_eq!(
            ctx.flights.len(),
            1,
            "legendary:alpha is still the sidecar's"
        );
        assert!(ctx.flights.end(&held, json!(null)));
    });
}

/// The delta of the one case that recorded the collision: `deltas.json` names it with a reason that opens with the
/// quick id, exactly the colon case needs it, and the reshape gives the events and result written out here.
#[test]
fn the_single_flight_deltas_file_records_the_pair_key() {
    let deltas = read_json(&golden_dir().join("deltas.json"));
    let deltas = deltas.as_object().expect("deltas.json is an object");
    assert_eq!(
        deltas.keys().cloned().collect::<BTreeSet<_>>(),
        BTreeSet::from([PAIR_KEY_DELTA.to_string(), JOIN_NOTICE_DELTA.to_string()])
    );
    let reason = deltas[PAIR_KEY_DELTA]
        .as_str()
        .expect("the reason is a string");
    assert!(reason.starts_with("quick 261128-dte:"), "{reason}");

    let needing: Vec<(String, Vec<String>)> = cases()
        .iter()
        .map(|case| (case_id(case), pair_key_callers(case)))
        .filter(|(_, callers)| !callers.is_empty())
        .collect();
    assert_eq!(
        needing,
        [(COLON_CASE.to_string(), vec!["second".to_string()])]
    );

    let recorded = expected(COLON_CASE, "events.json");
    assert!(
        recorded
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["event"] == "joined" && e["caller"] == "second"),
        "the recording still holds the joined event the delta replaces"
    );
    let begin = |caller: &str, runner: &str, app: &str| json!({ "event": "step", "op": "begin", "caller": caller, "runner": runner, "app": app, "onJoin": "notify" });
    let (events, result) = pair_key_reshape(
        &["second".to_string()],
        recorded.as_array().unwrap().clone(),
        expected(COLON_CASE, "result.json"),
    );
    assert_eq!(
        events,
        vec![
            begin("first", "a", "b:c"),
            json!({ "event": "run", "caller": "first", "key": "a:b:c" }),
            begin("second", "a:b", "c"),
            json!({ "event": "run", "caller": "second", "key": "a:b:c" }),
            json!({ "event": "step", "op": "settle", "caller": "first", "value": 1 }),
            json!({ "event": "received", "caller": "first", "value": 1 }),
        ]
    );
    assert_eq!(
        result,
        json!({ "received": { "first": { "value": 1 } }, "pending": ["second"] })
    );
}

/// The second delta: `deltas.json` names it with a reason that opens with the quick id, exactly the WR-03 case needs
/// it, and the reshape inserts the one notice event right after the recorded joiner line.
#[test]
fn the_single_flight_deltas_file_records_the_join_notice() {
    let deltas = read_json(&golden_dir().join("deltas.json"));
    let reason = deltas[JOIN_NOTICE_DELTA]
        .as_str()
        .expect("the reason is a string");
    assert!(reason.starts_with("quick 261128-dtf:"), "{reason}");

    let needing: Vec<String> = cases()
        .iter()
        .map(case_id)
        .filter(|id| join_notice_reshape(expected_events(id)).1)
        .collect();
    assert_eq!(needing, [JOIN_CASE.to_string()]);

    let recorded = expected_events(JOIN_CASE);
    assert!(
        recorded.iter().all(|e| e["event"] != "notify"),
        "the recording holds no notify event, so the delta is still needed"
    );
    let wr03 = json!({
        "event": "log",
        "level": "info",
        "prefix": "Backend",
        "text": "Launch of Quail (legendary) already in progress; joining it (WR-03)"
    });
    let finish = json!({ "event": "step", "op": "finish", "launch": 0, "value": true });
    let (reshaped, inserted) = join_notice_reshape(recorded.clone());
    assert!(inserted);
    let notice = json!({ "event": "notify", "title": "Quail", "body": ALREADY_STARTING_TEXT });
    let at = reshaped
        .iter()
        .position(|e| *e == notice)
        .expect("the notice is inserted");
    assert_eq!(reshaped[at - 1], wr03, "right after the WR-03 line");
    assert_eq!(reshaped[at + 1], finish, "right before the finish step");
    let mut without = reshaped.clone();
    without.remove(at);
    assert_eq!(without, recorded, "exactly one event is inserted");
}

#[test]
fn two_pairs_with_one_joined_text_lead_two_flights_through_the_flight_ops() {
    let rig = FunnelRig::new();
    let ctx = ctx_over(&rig, Arc::new(GateHooks::new(facts_json(), None)));
    runtime().block_on(async {
        let first = json!({ "runner": "a", "appName": "b:c" });
        let second = json!({ "runner": "a:b", "appName": "c" });
        let begin = |key: &Value| {
            let ctx = ctx.clone();
            let key = key.clone();
            async move { gamelib_launch::dispatch("launch_flight_begin", &[key], &ctx).await }
        };
        let id1 = begin(&first).await.unwrap()["lead"]
            .as_str()
            .expect("the first leads")
            .to_string();
        let id2 = begin(&second).await.unwrap()["lead"]
            .as_str()
            .expect("the second leads too, it is another pair")
            .to_string();
        assert_ne!(id1, id2);
        assert_eq!(ctx.flights.len(), 2);
        assert_eq!(begin(&first).await.unwrap(), json!({ "join": true }));

        let ended = gamelib_launch::dispatch(
            "launch_flight_end",
            &[json!({ "flightId": id1, "result": 1 })],
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(ended, json!(true));
        assert_eq!(ctx.flights.len(), 1);

        let waiter = tokio::spawn({
            let ctx = ctx.clone();
            let second = second.clone();
            async move { gamelib_launch::dispatch("launch_flight_wait", &[second], &ctx).await }
        });
        settle_tasks().await;
        let ended = gamelib_launch::dispatch(
            "launch_flight_end",
            &[json!({ "flightId": id2, "result": 2 })],
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(ended, json!(true));
        assert_eq!(waiter.await.unwrap().unwrap(), json!(2));
        assert!(ctx.flights.is_empty());
    });
}

#[test]
fn the_flight_ops_drive_the_same_table_with_fixed_replies() {
    let rig = FunnelRig::new();
    let ctx = ctx_over(&rig, Arc::new(GateHooks::new(facts_json(), None)));
    runtime().block_on(async {
        let key = json!({ "runner": "steam", "appName": "480" });
        let led = gamelib_launch::dispatch("launch_flight_begin", std::slice::from_ref(&key), &ctx)
            .await
            .unwrap();
        let id = led["lead"]
            .as_str()
            .expect("a leader gets an id")
            .to_string();
        assert_eq!(id.len(), 32);
        assert_eq!(
            gamelib_launch::dispatch("launch_flight_begin", std::slice::from_ref(&key), &ctx)
                .await
                .unwrap(),
            json!({ "join": true })
        );
        let waiter = tokio::spawn({
            let ctx = ctx.clone();
            let key = key.clone();
            async move { gamelib_launch::dispatch("launch_flight_wait", &[key], &ctx).await }
        });
        settle_tasks().await;
        let ended = gamelib_launch::dispatch(
            "launch_flight_end",
            &[json!({ "flightId": id, "result": true })],
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(ended, json!(true));
        assert_eq!(waiter.await.unwrap().unwrap(), json!(true));

        // Nothing in flight: a wait answers the fixed word, an end of the same id answers false.
        assert_eq!(
            gamelib_launch::dispatch("launch_flight_wait", std::slice::from_ref(&key), &ctx)
                .await
                .unwrap(),
            json!("abandoned")
        );
        assert_eq!(
            gamelib_launch::dispatch(
                "launch_flight_end",
                &[json!({ "flightId": id, "result": true })],
                &ctx
            )
            .await
            .unwrap(),
            json!(false)
        );

        // A flight left held is released with the sidecar, and its waiter answers the fixed word.
        gamelib_launch::dispatch("launch_flight_begin", std::slice::from_ref(&key), &ctx)
            .await
            .unwrap();
        let waiter = tokio::spawn({
            let ctx = ctx.clone();
            async move { gamelib_launch::dispatch("launch_flight_wait", &[key], &ctx).await }
        });
        settle_tasks().await;
        assert_eq!(ctx.flights.release_owned_by_sidecar(), 1);
        assert_eq!(waiter.await.unwrap().unwrap(), json!("abandoned"));

        // Bad shapes are refused with the fixed word and never echo what was sent.
        for (op, args) in [
            (
                "launch_flight_begin",
                json!({ "runner": "a/b", "appName": "x" }),
            ),
            (
                "launch_flight_begin",
                json!({ "runner": "steam", "appName": "" }),
            ),
            ("launch_flight_wait", json!({ "runner": "steam" })),
            (
                "launch_flight_wait",
                json!({ "runner": "steam", "appName": "1", "extra": 1 }),
            ),
            (
                "launch_flight_end",
                json!({ "flightId": "short", "result": true }),
            ),
            (
                "launch_flight_end",
                json!({ "flightId": "A".repeat(32), "result": true }),
            ),
            ("launch_flight_end", json!({ "flightId": "a".repeat(32) })),
        ] {
            assert_eq!(
                gamelib_launch::dispatch(op, &[args], &ctx)
                    .await
                    .unwrap_err(),
                format!("{op}:bad-args")
            );
        }
    });
}

#[test]
fn a_sidecar_wait_ends_on_the_shutdown_token() {
    let rig = FunnelRig::new();
    let ctx = ctx_over(&rig, Arc::new(GateHooks::new(facts_json(), None)));
    runtime().block_on(async {
        let _id = sidecar_lead(&ctx, "steam", "480");
        let waiter = tokio::spawn({
            let ctx = ctx.clone();
            async move {
                gamelib_launch::dispatch(
                    "launch_flight_wait",
                    &[json!({ "runner": "steam", "appName": "480" })],
                    &ctx,
                )
                .await
            }
        });
        settle_tasks().await;
        ctx.engine.shutdown.token().cancel();
        assert_eq!(
            waiter.await.unwrap().unwrap_err(),
            "launch_flight_wait:shutdown"
        );
    });
}
