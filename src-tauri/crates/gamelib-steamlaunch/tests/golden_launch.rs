//! The `launch` golden family (90.2-02) replayed through `gamelib_steamlaunch::play` (90.2-17).
//!
//! The oracle (`steamLaunchPlay.oracle.test.ts`) drove the real `dispatchSteamLaunch` with its
//! hand-offs stubbed at their entry and named in `result.terminals`: the adoption gate, the launch
//! watch, the direct-launch verdict and launch, and (on the bridge cases) the bridge update gate and
//! `launchBridgeGame`. This replay stubs the same hand-offs through [`PlayTerminals`] and records them
//! the same way, so each step's `result` (`{ answer | answers, terminals, dialogs }`) is compared whole.
//!
//! Everything else runs for real over the scripted ports (`tests/common`): every `rust` entry is
//! answered in order and any call the recording does not hold fails, and `spawns`, `opens` and `emits`
//! are compared.
//!
//! The bridge route (97.3-08, D-13): the Rust runs the bridge head in process through
//! [`PlayTerminals::bridge_launch`] inside its own flight, so the recorded `bridge-launch` terminal is the
//! stub's and the recent game and the flight's end are the Rust Play's own. The recorded `bridge-update-gate`
//! terminal is the shell's pre-step in front of the play op (93-19: `downloads_launch_gate`): the replay records it
//! before the Play ([`Replay::press`]) and an aborted gate never calls the Rust. Both bridge cases are named in
//! `launch/deltas.json` ([`DELTAS`]). The same file also names the hand-edited 90.5-06 cases (todos 21, 22 and
//! 23): those are replayed as they are, and the guard only checks that each names a recorded case.
//!
//! The multi-press steps (`play-concurrent`, `play-during-restart`) run their presses on real threads over
//! the production `FunnelFlights` (a real `LaunchFlights` table), so a joiner truly waits for its leader.
//! The oracle's ids and its event-loop interleaving cannot be reproduced across threads, so those steps
//! compare the flight channels by shape (how many begins led and joined, what each wait answered, what
//! each end settled) and the notices as a list; every other channel is the lead's own and is still
//! compared in order. The lead's adoption gate waits until every recorded join has happened, which is
//! what the oracle's microtask order guaranteed.
//!
//! The catalog: the oracle's i18next was never initialised, so a lookup answered its key. The replay
//! loads a catalog that maps each key Play uses to its own key text, so the recorded notice body is the
//! proof that Play looked up that key.

mod common;

use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use common::{
    build_ctx, golden_root, load_family_in, report, FakeHome, GoldenCase, GoldenStep, RustCall,
    Scripted,
};
use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::Catalog;
use gamelib_launch::funnel::flights::LaunchFlights;
use gamelib_steamlaunch::adoption::PlayGate;
use gamelib_steamlaunch::direct::{
    DirectLaunchKind, DirectLaunchOutcome, DirectLaunchVerdict, KnownFixDrm, LaunchPlan, Reason,
    SteamBottle, Verdict, Warning,
};
use gamelib_steamlaunch::enrich::{Enricher, KnownFixMacArch, MetadataWrite};
use gamelib_steamlaunch::play::{self, BridgeOutcome, PlayHost, PlayTerminals};
use gamelib_steamlaunch::ports::{FlightBegin, Flights, LaunchCtx, Notifier};
use gamelib_steamlaunch::prod::FunnelFlights;
use gamelib_steamlaunch::route::{
    AuthLease, BottleMonitors, LeaseRelease, RouteHost, SteamBottleFacts,
};
use gamelib_steamlaunch::steam_log::SteamLaunchLog;
use serde_json::{json, Value};

/// Cases the oracle ran as an Intel Mac (`appleSilicon: false`), not recorded in their seed.
const INTEL_CASES: [&str; 1] = ["launch--mac-native-rungameid-intel"];

/// The catalog keys Play looks up.
const CATALOG_KEYS: [(&str, &str); 1] = [("steam.bridge.alreadyLaunching", "gamelib")];

/// The flight channels, compared by shape on a multi-press step.
const FLIGHT_CHANNELS: [&str; 3] = [
    "launch_flight_begin",
    "launch_flight_wait",
    "launch_flight_end",
];
/// The joiner's notice, compared as a list on a multi-press step.
const NOTICE_CHANNEL: &str = "notification_show";
/// The ops whose presses run on threads over a real flight table.
const THREADED_OPS: [&str; 3] = [
    "play-concurrent",
    "play-during-restart",
    "play-concurrent-with-once",
];
/// How long a press may take to begin, or a lead to see its joiners, before the replay gives up.
const SETTLE_LIMIT: Duration = Duration::from_secs(10);

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------------------------
// The stubbed hand-offs
// ---------------------------------------------------------------------------------------------

/// The oracle's `stubHandOffs`: each hand-off records `{ name, args: { appId } }` and answers what the
/// step's `input.handOffs` scripted.
struct Terminals {
    hand_offs: Value,
    seen: Mutex<Vec<Value>>,
    /// On a threaded step: the lead's gate waits for this many joins on this table.
    barrier: Option<(Arc<RecordingFlights>, usize)>,
    barrier_missed: Mutex<bool>,
}

impl Terminals {
    fn new(hand_offs: &Value) -> Arc<Terminals> {
        Terminals::with_barrier(hand_offs, None)
    }

    fn with_barrier(
        hand_offs: &Value,
        barrier: Option<(Arc<RecordingFlights>, usize)>,
    ) -> Arc<Terminals> {
        Arc::new(Terminals {
            hand_offs: hand_offs.clone(),
            seen: Mutex::new(Vec::new()),
            barrier,
            barrier_missed: Mutex::new(false),
        })
    }

    /// The oracle's microtask order: every press joined before the lead's body reached a hand-off.
    fn hold_for_joiners(&self) {
        if let Some((flights, joins)) = &self.barrier {
            if !flights.wait_for(|log| log.joins() >= *joins) {
                *locked(&self.barrier_missed) = true;
            }
        }
    }

    fn len(&self) -> usize {
        locked(&self.seen).len()
    }

    fn record(&self, name: &str, app_id: &str) {
        locked(&self.seen).push(json!({ "name": name, "args": { "appId": app_id } }));
    }

    fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *locked(&self.seen))
    }

    fn scripted(&self, key: &str) -> Option<&Value> {
        self.hand_offs.get(key)
    }
}

impl PlayTerminals for Terminals {
    fn adoption_gate(&self, _ctx: &LaunchCtx, app_id: &str) -> Result<PlayGate, String> {
        self.hold_for_joiners();
        self.record("adoption-gate", app_id);
        match self.scripted("adoption").and_then(Value::as_str) {
            None | Some("proceed") => Ok(PlayGate::Proceed),
            Some("launched") => Ok(PlayGate::Launched),
            Some("opened-steam") => Ok(PlayGate::OpenedSteam),
            Some("refused") => Ok(PlayGate::Refused),
            Some("throw") => Err("oracle: adoption gate failed".to_string()),
            Some(other) => panic!("handOffs.adoption {other} is not scripted"),
        }
    }

    fn adoption_gate_without_steam(
        &self,
        _ctx: &LaunchCtx,
        app_id: &str,
    ) -> Result<PlayGate, String> {
        // 90.5-14: no recording scripts it, so an unscripted gate records nothing and proceeds; only the tests
        // below script `handOffs.withoutSteamGate`.
        let Some(word) = self.scripted("withoutSteamGate").and_then(Value::as_str) else {
            return Ok(PlayGate::Proceed);
        };
        self.record("adoption-gate-without-steam", app_id);
        match word {
            "proceed" => Ok(PlayGate::Proceed),
            "launched" => Ok(PlayGate::Launched),
            "opened-steam" => Ok(PlayGate::OpenedSteam),
            "refused" => Ok(PlayGate::Refused),
            "throw" => Err("scripted: gate failed".to_string()),
            other => panic!("handOffs.withoutSteamGate {other} is not scripted"),
        }
    }

    fn launch_watch(&self, _ctx: &LaunchCtx, app_id: &str, _log: Option<SteamLaunchLog>) {
        // The oracle's stub was handed `(deps, appId)` and recorded the appId.
        self.record("launch-watch", app_id);
    }

    fn direct_verdict(&self, _ctx: &LaunchCtx, app_id: &str) -> DirectLaunchVerdict {
        self.hold_for_joiners();
        self.record("direct-verdict", app_id);
        DirectLaunchVerdict::Answered(
            if self.scripted("directApplies") == Some(&Value::Bool(false)) {
                Verdict::No(Reason::SteamDrm)
            } else {
                Verdict::Applies {
                    kind: DirectLaunchKind::MacNative,
                    warning: Warning::None,
                    launch: LaunchPlan::default(),
                }
            },
        )
    }

    fn launch_without_steam(&self, _ctx: &LaunchCtx, app_id: &str) -> DirectLaunchOutcome {
        self.record("direct-launch", app_id);
        if self.scripted("direct") == Some(&Value::Bool(false)) {
            DirectLaunchOutcome::NotStarted
        } else {
            DirectLaunchOutcome::Started
        }
    }

    fn bottled_steam(&self, _ctx: &LaunchCtx, app_id: &str) -> Result<bool, String> {
        // The TS oracle handed a bottled-Steam route on; 96.3-03 runs it in Rust, so no recording scripts it. Only the
        // tests below script `handOffs.bottled` (a boolean, or `"throw"`); anything else is not scripted.
        self.record("bottled-steam", app_id);
        match self.scripted("bottled") {
            Some(Value::Bool(launched)) => Ok(*launched),
            Some(Value::String(word)) if word == "throw" => Err("scripted: bottled failed".into()),
            _ => Err("not-scripted".to_string()),
        }
    }

    fn crossover_required(&self, _ctx: &LaunchCtx, app_id: &str, preflight: &Value) {
        self.record("crossover-required", app_id);
        locked(&self.seen).push(json!({ "name": "crossover-preflight", "args": preflight }));
    }

    fn bridge_launch(
        &self,
        _ctx: &LaunchCtx,
        app_id: &str,
        without_steam: Option<Vec<String>>,
    ) -> Result<BridgeOutcome, String> {
        // The oracle's `launchBridgeGame` stub recorded `bridge-launch` and answered `handOffs.bridge`; since 97.3-08
        // the Rust Play runs it in process through this terminal. The oracle's route launches never carried
        // without-Steam arguments.
        assert_eq!(without_steam, None, "a route launch carries no arguments");
        self.record("bridge-launch", app_id);
        match self.scripted("bridge") {
            Some(Value::Bool(true)) => Ok(BridgeOutcome::Started),
            Some(Value::Bool(false)) => Ok(BridgeOutcome::NotStarted),
            _ => Err("not-scripted".to_string()),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The real flight table of a multi-press step
// ---------------------------------------------------------------------------------------------

/// What the flight channels did, by shape.
#[derive(Default)]
struct FlightLog {
    /// `lead` or `join`, per begin.
    begins: Vec<&'static str>,
    /// What each wait answered (an `Err` as its word).
    waits: Vec<Value>,
    /// What each end settled.
    ends: Vec<Value>,
}

impl FlightLog {
    fn joins(&self) -> usize {
        self.begins.iter().filter(|b| **b == "join").count()
    }

    /// Each channel's entries as sorted JSON text: the shape, without ids or thread order.
    fn shape(&self) -> Value {
        let sorted = |items: Vec<String>| {
            let mut items = items;
            items.sort();
            json!(items)
        };
        json!({
            "begins": sorted(self.begins.iter().map(|b| b.to_string()).collect()),
            "waits": sorted(self.waits.iter().map(Value::to_string).collect()),
            "ends": sorted(self.ends.iter().map(Value::to_string).collect()),
        })
    }

    /// The same shape from a recording.
    fn recorded(rust: &[RustCall]) -> FlightLog {
        let mut log = FlightLog::default();
        for call in rust {
            match call.channel.as_str() {
                "launch_flight_begin" => log.begins.push(if call.reply.get("lead").is_some() {
                    "lead"
                } else {
                    "join"
                }),
                "launch_flight_wait" => log.waits.push(match call.answer() {
                    Ok(value) => value,
                    Err(word) => json!(word),
                }),
                "launch_flight_end" => log.ends.push(call.args[0]["result"].clone()),
                _ => {}
            }
        }
        log
    }
}

/// The production `FunnelFlights` over a fresh `LaunchFlights` table, recording every call's shape.
struct RecordingFlights {
    inner: FunnelFlights,
    log: Mutex<FlightLog>,
    changed: Condvar,
}

impl RecordingFlights {
    fn new() -> Arc<RecordingFlights> {
        Arc::new(RecordingFlights {
            inner: FunnelFlights::new(LaunchFlights::new(), Shutdown::new()),
            log: Mutex::new(FlightLog::default()),
            changed: Condvar::new(),
        })
    }

    fn note(&self, f: impl FnOnce(&mut FlightLog)) {
        f(&mut locked(&self.log));
        self.changed.notify_all();
    }

    /// Waits until `ready` holds for the log; `false` past [`SETTLE_LIMIT`].
    fn wait_for(&self, ready: impl Fn(&FlightLog) -> bool) -> bool {
        let deadline = Instant::now() + SETTLE_LIMIT;
        let mut log = locked(&self.log);
        while !ready(&log) {
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            log = self
                .changed
                .wait_timeout(log, deadline - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        true
    }

    fn shape(&self) -> Value {
        locked(&self.log).shape()
    }
}

impl Flights for RecordingFlights {
    fn begin(&self, runner: &str, app_name: &str) -> Result<FlightBegin, String> {
        let begun = self.inner.begin(runner, app_name);
        let kind = match &begun {
            Ok(FlightBegin::Lead(_)) => "lead",
            Ok(FlightBegin::Join(_)) => "join",
            Err(_) => "refused",
        };
        self.note(|log| log.begins.push(kind));
        begun
    }

    fn wait(&self, join_id: &str) -> Result<Value, String> {
        let answer = self.inner.wait(join_id);
        let seen = match &answer {
            Ok(value) => value.clone(),
            Err(word) => json!(word),
        };
        self.note(|log| log.waits.push(seen));
        answer
    }

    fn end(&self, flight_id: &str, result: Value) -> bool {
        self.note(|log| log.ends.push(result.clone()));
        self.inner.end(flight_id, result)
    }
}

/// The joiners' OS notices, as `notification_show` recorded them.
#[derive(Default)]
struct Notices(Mutex<Vec<Value>>);

impl Notifier for Notices {
    fn show(&self, title: &str, body: &str) -> Result<Value, String> {
        locked(&self.0).push(json!({ "title": title, "body": body }));
        Ok(json!("plugin"))
    }
}

// ---------------------------------------------------------------------------------------------
// The world around the route
// ---------------------------------------------------------------------------------------------

/// No known fix (the oracle's profile carries none) and no metadata write (every case's platforms are
/// captured, so nothing is fetched).
struct NoFixes;

impl KnownFixMacArch for NoFixes {
    fn mac_arch(&self, _app_id: &str) -> Result<Option<Value>, String> {
        Ok(None)
    }
}

impl KnownFixDrm for NoFixes {
    fn drm(&self, _app_id: &str) -> Result<Option<Value>, String> {
        Ok(None)
    }
}

impl MetadataWrite for NoFixes {
    fn set_if_unchanged(
        &self,
        app_id: &str,
        _expected: Option<&Value>,
        _entry: Value,
        _now_ms: u64,
    ) -> Result<bool, String> {
        panic!("no launch case fetches metadata, but appId {app_id} was written");
    }
}

impl SteamBottle for NoFixes {
    fn stored_name(&self) -> Option<String> {
        None
    }
}

/// The oracle's `steamBottle`: ready as seeded, CrossOver installed, no stored row; no live monitor.
struct Bottle {
    ready: bool,
}

impl SteamBottleFacts for Bottle {
    fn is_ready(&self, _ctx: &LaunchCtx) -> bool {
        self.ready
    }

    fn crossover_installed(&self, _ctx: &LaunchCtx) -> bool {
        true
    }

    fn wine_bin_hints(&self) -> Vec<String> {
        Vec::new()
    }

    fn wine_version(&self) -> Option<Value> {
        None
    }
}

impl BottleMonitors for Bottle {
    fn phase(&self, _app_id: &str) -> Option<String> {
        None
    }
}

impl AuthLease for Bottle {
    fn acquire(&self, _reason: &str, _app_id: &str) -> Result<LeaseRelease, String> {
        Ok(Box::new(|| {}))
    }
}

/// A catalog whose every Play key renders as itself (`<ns>:<key>`), as the oracle's i18next did.
fn key_echo_catalog(home: &FakeHome) -> Catalog {
    let locales = home.path().join("locales");
    let mut namespaces = serde_json::Map::new();
    for (key, ns) in CATALOG_KEYS {
        let doc = namespaces
            .entry(ns.to_string())
            .or_insert_with(|| json!({}));
        let mut node = doc;
        let parts: Vec<&str> = key.split('.').collect();
        for part in &parts[..parts.len() - 1] {
            node = node
                .as_object_mut()
                .expect("a namespace node")
                .entry(part.to_string())
                .or_insert_with(|| json!({}));
        }
        node[parts[parts.len() - 1]] = json!(format!("{ns}:{key}"));
    }
    let en = locales.join("en");
    std::fs::create_dir_all(&en).expect("create the catalog dir");
    for (ns, doc) in namespaces {
        std::fs::write(en.join(format!("{ns}.json")), doc.to_string()).expect("write a catalog");
    }
    Catalog::load(Path::new(&locales), "en")
}

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

/// One case's ctx and hosts.
struct Replay {
    scripted: Arc<Scripted>,
    ctx: LaunchCtx,
    enricher: Arc<Enricher>,
    route: Arc<RouteHost>,
    home: FakeHome,
}

impl Replay {
    fn new(case: &GoldenCase) -> Replay {
        let home = FakeHome::for_case(case);
        let scripted = Scripted::new(case, &home);
        let mut ctx = build_ctx(case, &scripted, &home);
        ctx.catalog = Arc::new(key_echo_catalog(&home));
        if INTEL_CASES.contains(&case.case.as_str()) {
            ctx.arch = "x64";
        }
        let enricher = Arc::new(Enricher::new(Arc::new(NoFixes), Arc::new(NoFixes)));
        let bottle = Arc::new(Bottle {
            ready: scripted.bridge()["bottleReady"] != Value::Bool(false),
        });
        let route = Arc::new(RouteHost {
            known_fix_drm: Arc::new(NoFixes),
            steam_bottle: Arc::new(NoFixes),
            bottle: bottle.clone(),
            monitors: bottle.clone(),
            lease: bottle,
            shim64_path: ctx.paths.built_bridge_shim64.clone(),
        });
        Replay {
            scripted,
            ctx,
            enricher,
            route,
            home,
        }
    }

    fn host(&self, terminals: &Arc<Terminals>) -> PlayHost {
        PlayHost {
            enricher: self.enricher.clone(),
            route: self.route.clone(),
            terminals: terminals.clone(),
        }
    }

    /// One press on `ctx`, its answer as the oracle's `answerOf` recorded it. A bridge-route case first plays the
    /// shell's pre-step (93-19: `downloads_launch_gate`, the update gate) as the oracle's `bridge-update-gate`
    /// stub recorded it: an aborted gate answers `false` and Rust's Play is never called.
    fn press(
        &self,
        ctx: &LaunchCtx,
        host: &PlayHost,
        terminals: &Terminals,
        app_id: &str,
    ) -> Value {
        if terminals.scripted("bridge").is_some() {
            terminals.record("bridge-update-gate", app_id);
            if terminals.scripted("updateGate").and_then(Value::as_str) == Some("abort") {
                return json!(false);
            }
        }
        match play::play(ctx, host, app_id) {
            Ok(answer) => json!(answer),
            Err(error) => json!({ "error": error }),
        }
    }

    /// One press of the refused-restart notice's "Launch without Steam".
    fn press_once(ctx: &LaunchCtx, host: &PlayHost, app_id: &str) -> Value {
        match play::launch_without_steam_once(ctx, host, app_id) {
            Ok(answer) => json!(answer),
            Err(error) => json!({ "error": error }),
        }
    }

    /// Runs one step's op; the step's `result` as the oracle recorded it.
    fn run(&self, step: &GoldenStep, problems: &mut Vec<String>) -> Value {
        let input = &step.input;
        let app_id = input["appId"].as_str().unwrap_or_default();
        if THREADED_OPS.contains(&step.op.as_str()) {
            return self.run_threaded(step, app_id, problems);
        }
        let terminals = Terminals::new(&input["handOffs"]);
        let host = self.host(&terminals);
        let ctx = &self.ctx;
        let mut result = match step.op.as_str() {
            "play" => {
                json!({ "answer": self.press(ctx, &host, &terminals, app_id) })
            }
            "play-once-without-steam" => {
                json!({ "answer": Replay::press_once(ctx, &host, app_id) })
            }
            "play-sequential" => {
                let presses = input["presses"].as_u64().unwrap_or(1);
                let answers: Vec<Value> = (0..presses)
                    .map(|_| self.press(ctx, &host, &terminals, app_id))
                    .collect();
                json!({ "answers": answers })
            }
            other => panic!("op {other} is not a launch op"),
        };
        result["terminals"] = Value::Array(terminals.take());
        // No Play path shows a message box (ruling 8: the native route asks no update prompt).
        result["dialogs"] = json!([]);
        result
    }

    /// A multi-press step over a real flight table: every press on its own thread, begun in press order.
    fn run_threaded(&self, step: &GoldenStep, app_id: &str, problems: &mut Vec<String>) -> Value {
        let input = &step.input;
        // `play-concurrent-with-once`: a Play press, then the one-shot in the same turn.
        let once_presses: Vec<bool> = if step.op == "play-concurrent-with-once" {
            vec![false, true]
        } else {
            vec![false; input["presses"].as_u64().unwrap_or(1) as usize]
        };
        let presses = once_presses.len();
        let recorded = FlightLog::recorded(&step.rust);
        let flights = RecordingFlights::new();
        let notices = Arc::new(Notices::default());
        let terminals = Terminals::with_barrier(
            &input["handOffs"],
            Some((flights.clone(), recorded.joins())),
        );
        let host = self.host(&terminals);
        let mut ctx = self.ctx.clone();
        ctx.flights = flights.clone();
        ctx.notifier = notices.clone();

        let during_restart = step.op == "play-during-restart";
        let restart_answer = input["restartAnswer"].clone();
        // A Restart Steam now leader holds the Steam flight for the app.
        let restart_id = if during_restart {
            match flights.begin(play::STEAM_RUNNER, app_id) {
                Ok(FlightBegin::Lead(id)) => Some(id),
                _ => {
                    problems.push("the restart leader did not lead".to_string());
                    None
                }
            }
        } else {
            None
        };
        let first_begins = usize::from(during_restart);
        let mut before_restart_settled = 0;
        let answers: Vec<Value> = std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for (press, once) in once_presses.iter().copied().enumerate() {
                let (ctx, host) = (&ctx, &host);
                handles.push(scope.spawn(move || {
                    if once {
                        return Replay::press_once(ctx, host, app_id);
                    }
                    match play::play(ctx, host, app_id) {
                        Ok(answer) => json!(answer),
                        Err(error) => json!({ "error": error }),
                    }
                }));
                if !flights.wait_for(|log| log.begins.len() > first_begins + press) {
                    problems.push(format!("press {press} never began"));
                }
            }
            if let Some(restart_id) = &restart_id {
                if !flights.wait_for(|log| log.joins() >= presses) {
                    problems.push("the presses never joined the restart".to_string());
                }
                before_restart_settled = terminals.len();
                flights.end(restart_id, restart_answer.clone());
            }
            handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .unwrap_or_else(|_| json!({ "error": "the press panicked" }))
                })
                .collect()
        });
        if *locked(&terminals.barrier_missed) {
            problems.push(format!(
                "the lead's body ran before all {} recorded joins",
                recorded.joins()
            ));
        }
        let (want, got) = (recorded.shape(), flights.shape());
        if want != got {
            problems.push(format!(
                "flight channels: recorded {want}, the Rust made {got}"
            ));
        }
        let want_notices: Vec<Value> = step
            .rust
            .iter()
            .filter(|c| c.channel == NOTICE_CHANNEL)
            .map(|c| c.args[0].clone())
            .collect();
        let got_notices = locked(&notices.0).clone();
        if want_notices != got_notices {
            problems.push(format!(
                "notices: recorded {}, the Rust showed {}",
                json!(want_notices),
                json!(got_notices)
            ));
        }
        let mut result = json!({ "answers": answers });
        if during_restart {
            result["restart"] = restart_answer;
            result["handOffsBeforeRestartSettled"] = json!(before_restart_settled);
        }
        result["terminals"] = Value::Array(terminals.take());
        result["dialogs"] = json!([]);
        result
    }
}

/// The part of a step the scripted ports answer: a threaded step's flight channels and notices are
/// compared by [`Replay::run_threaded`] instead.
fn scripted_part(step: &GoldenStep) -> GoldenStep {
    let mut part = step.clone();
    if THREADED_OPS.contains(&step.op.as_str()) {
        part.rust.retain(|c| {
            !FLIGHT_CHANNELS.contains(&c.channel.as_str()) && c.channel != NOTICE_CHANNEL
        });
    }
    part
}

/// The cases replayed against a documented difference from the recording (`launch/deltas.json`, 97.3-08). No
/// golden is re-recorded (the oracle recorders are deleted): the recorded `result` is compared as it is, and only
/// the Rust calls the case expects are changed where the delta says so.
const DELTAS: [&str; 2] = [
    "launch--bridge-route-stubbed",
    "launch--bridge-update-gate-aborts",
];

/// The step as the Rust now replays it. An aborted update gate (the router's pre-step) answers before any Rust
/// call, so the recorded flight begin, auth trigger, arch seed and flight end are not made.
fn delta_step(case: &GoldenCase, step: &GoldenStep) -> GoldenStep {
    let mut step = step.clone();
    if case.case == "launch--bridge-update-gate-aborts" {
        step.rust.clear();
    }
    step
}

/// `launch/deltas.json` holds the 97.3-08 entries, which must be exactly [`DELTAS`] (the cases this replay
/// derives a different step for), and the 90.5-06 entries, which describe hand-edited fixtures replayed as they
/// are: each reason starts `90.5-06 (todo ` and names a recorded case. No other key is allowed.
#[test]
fn the_documented_bridge_deltas_are_exactly_the_cases_this_replay_treats_differently() {
    let path = golden_root().join("launch").join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("launch/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut keys: Vec<&str> = deltas
        .iter()
        .filter(|(_, why)| why.as_str().is_some_and(|why| why.starts_with("97.3-08:")))
        .map(|(id, _)| id.as_str())
        .collect();
    keys.sort_unstable();
    let mut wanted = DELTAS.to_vec();
    wanted.sort_unstable();
    assert_eq!(keys, wanted, "deltas.json names the replay's delta cases");
    let (cases, _) = load_family_in(&golden_root(), "launch");
    for (id, why) in deltas {
        let why = why.as_str().unwrap_or_default();
        if why.starts_with("97.3-08:") {
            continue;
        }
        assert!(
            why.starts_with("90.5-06 (todo "),
            "{id}: the reason names neither 97.3-08 nor 90.5-06: {why}"
        );
        assert!(
            cases.iter().any(|c| &c.case == id),
            "{id}: no recorded launch case has this id"
        );
    }
}

fn replay(case: &GoldenCase) -> Vec<String> {
    let world = Replay::new(case);
    let mut problems = Vec::new();
    for (index, step) in case.steps.iter().enumerate() {
        let at = format!("{} step {index} ({})", case.case, step.op);
        let delta = DELTAS.contains(&case.case.as_str());
        let expected = if delta {
            delta_step(case, step)
        } else {
            step.clone()
        };
        world.scripted.begin(&scripted_part(&expected));
        let mut step_problems = Vec::new();
        let result = world.home.normalise(&world.run(step, &mut step_problems));
        problems.extend(step_problems.into_iter().map(|l| format!("{at}: {l}")));
        if result != step.result {
            problems.push(format!(
                "{at}: result recorded {}, the Rust answered {result}",
                step.result
            ));
        }
        if let Err(lines) = world.scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
    }
    problems
}

fn one(case_id: &str) {
    let (cases, _) = load_family_in(&golden_root(), "launch");
    let case = cases
        .iter()
        .find(|c| c.case == case_id)
        .unwrap_or_else(|| panic!("no launch case {case_id}"));
    let problems = replay(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The tracer: a macOS native Play leads the flight, notes the auth trigger, seeds the known-fix arch,
/// passes the adoption gate, opens `steam://rungameid/<id>` through a detached `open -g` helper, waits
/// the watch, writes the recent game and settles the flight with `true`.
#[test]
fn mac_native_rungameid() {
    one("launch--mac-native-rungameid");
}

/// 90.5-06 todo 21: a macOS native Play whose background `open -g` exits non-zero (with no stderr) launches
/// nothing: the `done` frame goes out, no watch starts, the recent game is not written and the Play answers
/// `false`. No TypeScript recording; the case is a hand-edited copy of the tracer.
#[test]
fn a_failed_background_open_answers_false_and_starts_no_watch() {
    one("launch--mac-native-rungameid-open-fails");
}

/// The tracer with `launcherArgs` set to `text`, and its step.
fn native_with_arguments(text: &str) -> GoldenCase {
    let (cases, _) = load_family_in(&golden_root(), "launch");
    let mut case = cases
        .into_iter()
        .find(|c| c.case == "launch--mac-native-rungameid")
        .expect("the tracer");
    case.seed.config["gameSettings"] = json!({ "launcherArgs": text });
    case
}

/// Quick 261230-vqa: the user's launch arguments go in the link, which is opened in front because Steam may ask
/// about them. Blank ones leave the launch as it was.
#[test]
fn a_native_play_sends_the_users_arguments_in_the_link() {
    let mut case = native_with_arguments("-windowed 'a b'");
    case.steps[0].spawns[0].argv = vec![
        "/usr/bin/open".to_string(),
        "steam://run/900200//-windowed%20%22a%20b%22/".to_string(),
    ];
    let problems = replay(&case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let problems = replay(&native_with_arguments("  "));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Quick 261230-vqa: arguments that do not split start nothing. The user is told, `done` goes out, and the notice
/// does not repeat the text.
#[test]
fn a_play_whose_arguments_do_not_split_is_refused_with_a_notice() {
    for text in ["-a \"secret", "-a secret\\"] {
        let mut case = native_with_arguments(text);
        let step = &mut case.steps[0];
        step.spawns.clear();
        step.result["answer"] = json!(false);
        step.result["terminals"] = json!([]);
        let mut end = step.rust.pop().expect("the flight's end");
        end.args[0]["result"] = json!(false);
        step.rust.truncate(1);
        step.rust.push(RustCall {
            channel: "notification_show".to_string(),
            args: vec![json!({
                "title": "Oracle Game 900200",
                "body": gamelib_steamlaunch::user_args::UNREADABLE_DEFAULT,
            })],
            reply: Value::Null,
            reject: None,
        });
        step.rust.push(end);
        let done = json!({ "appName": "900200", "runner": "steam", "status": "done" });
        step.emits.push(common::Emit {
            channel: "gameStatusUpdate".to_string(),
            args: json!([done.clone()]),
        });
        step.bus.push(common::BusEvent {
            event: "gameStatusUpdate".to_string(),
            payload: done,
        });
        let problems = replay(&case);
        assert!(problems.is_empty(), "{text}: {}", problems.join("\n"));
    }
}

/// Probe STM-02-p3d: a second Play joins the first (one launch, one notice).
#[test]
fn second_press_joins_and_is_told_once() {
    one("launch--second-press-joins-notifies-once");
}

/// Probe STM-02-p3d: a Play during Restart Steam now waits it out and then launches once.
#[test]
fn restart_flight_play_launches_once() {
    one("launch--restart-flight-waits-then-launches-once");
    one("launch--restart-flight-two-presses-launch-once");
}

/// Ruling 8 at parity: an update pending on a native install asks no prompt.
#[test]
fn native_update_pending_asks_no_prompt() {
    one("launch--native-update-pending-no-prompt");
}

/// 97.3-08: the bridge route runs the head in process inside the Play's own flight.
#[test]
fn bridge_route_runs_the_head_in_process() {
    one("launch--bridge-route-stubbed");
    one("launch--bridge-update-gate-aborts");
}

/// 97.3-08: the bridge-route case with the head's terminal answering `hand_off` (a boolean, or `"throw"`). The
/// recorded Rust calls end differently by answer: a started launch writes the recent game and settles `true`, one
/// that did not start settles `false`, and a failed head rejects the flight.
fn bridge_play(hand_off: Value) -> (Result<bool, String>, Vec<Value>) {
    let (cases, _) = load_family_in(&golden_root(), "launch");
    let case = cases
        .iter()
        .find(|c| c.case == "launch--bridge-route-stubbed")
        .expect("the bridge case");
    let world = Replay::new(case);
    let mut step = case.steps[0].clone();
    let tail = step.rust.len() - 2;
    step.rust.truncate(tail);
    let flight_end = |result: Value| RustCall {
        channel: "launch_flight_end".to_string(),
        args: vec![json!({ "flightId": "00000000000000000000000000000001", "result": result })],
        reply: json!(true),
        reject: None,
    };
    match hand_off {
        Value::Bool(true) => {
            step.rust = case.steps[0].rust.clone();
        }
        Value::Bool(false) => step.rust.push(flight_end(json!(false))),
        // The failed head's own message rides on the settled flight (90.5-06 todo 23).
        _ => step.rust.push(flight_end(
            json!({ "rejected": true, "error": "not-scripted" }),
        )),
    }
    world.scripted.begin(&step);
    let terminals = Terminals::new(&json!({ "bridge": hand_off }));
    let host = world.host(&terminals);
    let answer = play::play(&world.ctx, &host, "900200");
    let seen = terminals.take();
    if let Err(lines) = world.scripted.finish() {
        panic!("{}", lines.join("\n"));
    }
    (answer, seen)
}

/// 97.3-08: a bridge-route Play answers the head's boolean and settles its flight with it; a failed head fails the
/// Play and rejects the flight. The head is called once and without launch arguments.
#[test]
fn a_bridge_route_runs_the_head_and_answers_its_boolean() {
    let called = vec![json!({ "name": "bridge-launch", "args": { "appId": "900200" } })];
    let (answer, seen) = bridge_play(json!(true));
    assert!(answer == Ok(true), "{answer:?}");
    assert_eq!(seen, called);
    let (answer, seen) = bridge_play(json!(false));
    assert!(answer == Ok(false), "{answer:?}");
    assert_eq!(seen, called);
    let (answer, seen) = bridge_play(json!("throw"));
    assert!(answer == Err("not-scripted".to_string()), "{answer:?}");
    assert_eq!(seen, called);
}

/// 96.3-03 (D-04): a Play whose route answers `BottledSteam` runs the bottled launch inside its own flight and answers
/// its boolean; nothing is handed to the TS. The case is the recorded "bottle not ready" one with the bottle ready: a
/// Windows-native title on macOS, no bridge install, the CrossOver pre-flight healthy.
fn bottled_play(hand_off: Value) -> (Result<bool, String>, Vec<Value>) {
    routed_play(hand_off, json!({ "kind": "healthy" }))
}

/// [`bottled_play`] over the pre-flight the engine answers: `healthy` routes to bottled Steam, any other kind of the
/// closed set to CrossOver-required.
fn routed_play(hand_off: Value, preflight: Value) -> (Result<bool, String>, Vec<Value>) {
    let (cases, _) = load_family_in(&golden_root(), "launch");
    let mut case = cases
        .iter()
        .find(|c| c.case == "launch--bottle-not-ready-no-launch")
        .expect("the not-ready case")
        .clone();
    case.seed.bridge["bottleReady"] = json!(true);
    let world = Replay::new(&case);
    let recorded = &case.steps[0].rust;
    let call = |channel: &str, args: Value, reply: Value| RustCall {
        channel: channel.to_string(),
        args: vec![args],
        reply,
        reject: None,
    };
    let flight_end = |result: Value| {
        call(
            "launch_flight_end",
            json!({ "flightId": "00000000000000000000000000000001", "result": result }),
            json!(true),
        )
    };
    let mut rust: Vec<RustCall> = recorded[..3].to_vec();
    rust.push(call(
        "engine_preflight_crossover",
        json!({ "bottleName": "GameLibSteam", "hintWineBins": [] }),
        preflight.clone(),
    ));
    let crossover = preflight["kind"] != json!("healthy");
    match hand_off {
        _ if crossover => rust.push(flight_end(json!(false))),
        Value::Bool(true) => {
            rust.push(call(
                "info_recent_add",
                json!({ "appName": "900200", "title": "Oracle Game 900200", "runner": "steam" }),
                Value::Null,
            ));
            rust.push(flight_end(json!(true)));
        }
        Value::Bool(false) => rust.push(flight_end(json!(false))),
        _ => rust.push(flight_end(
            json!({ "rejected": true, "error": "scripted: bottled failed" }),
        )),
    }
    let mut step = case.steps[0].clone();
    step.rust = rust;
    // The recorded case ended in the setup request, which a ready bottle never sends.
    step.emits.clear();
    if crossover {
        // The `done` frame of a launch that will not start (`sendLaunchDone`), on the frontend and the bus.
        let done = json!({ "appName": "900200", "runner": "steam", "status": "done" });
        step.emits.push(common::Emit {
            channel: "gameStatusUpdate".to_string(),
            args: json!([done.clone()]),
        });
        step.bus.push(common::BusEvent {
            event: "gameStatusUpdate".to_string(),
            payload: done,
        });
    }
    world.scripted.begin(&step);
    let terminals = Terminals::new(&json!({ "bottled": hand_off }));
    let host = world.host(&terminals);
    let answer = play::play(&world.ctx, &host, "900200");
    let seen = terminals.take();
    if let Err(lines) = world.scripted.finish() {
        panic!("{}", lines.join("\n"));
    }
    (answer, seen)
}

#[test]
fn a_bottled_steam_route_runs_in_rust_and_answers_the_terminals_boolean() {
    let called = vec![json!({ "name": "bottled-steam", "args": { "appId": "900200" } })];
    let (answer, seen) = bottled_play(json!(true));
    assert!(answer == Ok(true), "{answer:?}");
    assert_eq!(seen, called);
    let (answer, seen) = bottled_play(json!(false));
    assert!(answer == Ok(false), "{answer:?}");
    assert_eq!(seen, called);
}

/// 96.3-03: a CrossOver-required route shows the dialog, sends `done` and answers `false`, in Rust: nothing is handed to
/// the TS and nothing launches.
#[test]
fn a_crossover_required_route_notifies_sends_done_and_answers_false() {
    for kind in ["expired", "broken", "missing"] {
        let preflight = json!({ "kind": kind });
        let (answer, seen) = routed_play(json!("unused"), preflight.clone());
        assert!(answer == Ok(false), "{kind}: {answer:?}");
        assert_eq!(
            seen,
            vec![
                json!({ "name": "crossover-required", "args": { "appId": "900200" } }),
                json!({ "name": "crossover-preflight", "args": preflight }),
            ],
            "{kind}"
        );
    }
}

#[test]
fn a_failed_bottled_launch_fails_the_play_and_rejects_its_flight() {
    let (answer, seen) = bottled_play(json!("throw"));
    assert!(
        answer == Err("scripted: bottled failed".to_string()),
        "{answer:?}"
    );
    assert_eq!(seen.len(), 1);
}

/// The one-shot "Launch without Steam" re-derives the verdict: a qualifying game launches once and is
/// a recent game, one that does not qualify launches nothing.
#[test]
fn once_without_steam_launches_only_when_the_verdict_applies() {
    one("launch--once-without-steam-applies");
    one("launch--once-without-steam-not-qualified");
}

/// The one-shot shares the Steam flight with Play: pressed while a Play leads, it joins and is told once.
#[test]
fn once_without_steam_joins_a_play_in_flight() {
    one("launch--once-without-steam-joins-play");
}

/// The per-game setting's direct launch takes the same flight and writes the recent game only after a
/// launch that started.
#[test]
fn without_steam_setting_launches_direct() {
    one("launch--without-steam-setting-direct");
    one("launch--without-steam-setting-direct-fails");
}

/// 90.5-14 (G-90.5-1): the recorded without-Steam case with the adoption step answering `gate` (`proceed`,
/// `launched`, `opened-steam`, `refused` or `throw`). `proceed` and `launched` keep the recorded Rust calls
/// (the recent game, the flight ended true), `opened-steam` and `refused` end the flight false, and a failed
/// gate ends it rejected with the gate's message.
fn without_steam_play(gate: &str) -> (Result<bool, String>, Vec<Value>) {
    let (cases, _) = load_family_in(&golden_root(), "launch");
    let case = cases
        .iter()
        .find(|c| c.case == "launch--without-steam-setting-direct")
        .expect("the without-Steam case");
    let world = Replay::new(case);
    let mut step = case.steps[0].clone();
    let flight_end = |result: Value| RustCall {
        channel: "launch_flight_end".to_string(),
        args: vec![json!({ "flightId": "00000000000000000000000000000001", "result": result })],
        reply: json!(true),
        reject: None,
    };
    match gate {
        "proceed" | "launched" => {}
        "opened-steam" | "refused" => {
            step.rust.truncate(1);
            step.rust.push(flight_end(json!(false)));
        }
        _ => {
            step.rust.truncate(1);
            step.rust.push(flight_end(
                json!({ "rejected": true, "error": "scripted: gate failed" }),
            ));
        }
    }
    world.scripted.begin(&step);
    let terminals = Terminals::new(&json!({ "withoutSteamGate": gate }));
    let host = world.host(&terminals);
    let answer = play::play(&world.ctx, &host, "900200");
    let seen = terminals.take();
    if let Err(lines) = world.scripted.finish() {
        panic!("{}", lines.join("\n"));
    }
    (answer, seen)
}

fn gate_call() -> Value {
    json!({ "name": "adoption-gate-without-steam", "args": { "appId": "900200" } })
}

fn direct_call() -> Value {
    json!({ "name": "direct-launch", "args": { "appId": "900200" } })
}

/// 90.5-14: a refused adoption step launches nothing: the direct launch is never called, the flight ends false
/// and no recent game is written.
#[test]
fn a_pending_adoption_gate_that_refuses_launches_nothing_without_steam() {
    let (answer, seen) = without_steam_play("refused");
    assert!(answer == Ok(false), "{answer:?}");
    assert_eq!(seen, vec![gate_call()]);
}

/// 90.5-14: a gate that restarted Steam and relaunched the game answers true with no direct launch; the recent
/// game is written and the flight ends true, as recorded.
#[test]
fn a_gate_that_relaunched_through_steam_answers_true_without_a_direct_launch() {
    let (answer, seen) = without_steam_play("launched");
    assert!(answer == Ok(true), "{answer:?}");
    assert_eq!(seen, vec![gate_call()]);
}

/// 90.5-14: an opened Steam and a refused restart both launch nothing and end the flight false.
#[test]
fn a_gate_that_opened_steam_launches_nothing() {
    for gate in ["opened-steam", "refused"] {
        let (answer, seen) = without_steam_play(gate);
        assert!(answer == Ok(false), "{gate}: {answer:?}");
        assert_eq!(seen, vec![gate_call()], "{gate}");
    }
}

/// 90.5-14: a gate that proceeds goes on to the direct launch exactly as recorded.
#[test]
fn a_gate_that_proceeds_launches_direct_as_recorded() {
    let (answer, seen) = without_steam_play("proceed");
    assert!(answer == Ok(true), "{answer:?}");
    assert_eq!(seen, vec![gate_call(), direct_call()]);
}

/// 90.5-14: a failed gate fails the Play with its own message and rejects the flight with it.
#[test]
fn a_failed_gate_rejects_the_play_with_its_message() {
    let (answer, seen) = without_steam_play("throw");
    assert!(
        answer == Err("scripted: gate failed".to_string()),
        "{answer:?}"
    );
    assert_eq!(seen, vec![gate_call()]);
}

/// Every recorded case, every op.
#[test]
fn every_launch_case_does_what_the_typescript_did() {
    let (cases, manifest) = load_family_in(&golden_root(), "launch");
    let only = std::env::var("GOLDEN_CASE").ok();
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        if only.as_deref().is_some_and(|c| c != case.case) {
            continue;
        }
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    if only.is_none() {
        assert_eq!(compared, manifest.count, "every manifest case ran");
    }
    report("launch", compared, manifest.floor);
}
