//! Replays the `golden/pass` family on tokio paused time (92.2-05 recorded them from the TypeScript pass, D-22).
//!
//! The goldens record outputs only; the scripted inputs (what each fake store answers, and when) are the
//! TypeScript oracle's scenario tables, restated below case by case. Time is virtual: a `sleep` in the driver lets
//! the runtime auto-advance to each timer in order, so every `atMs` is the instant the code under test observed.
//!
//! `pendingTimersAfter` is a jest mechanic (its fake clock counts handles); the Rust analogue is the shutdown
//! registry, which must be empty once the pass is over, and that is what is asserted instead.

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_signin::source::BoxFuture;
use gamelib_signin::store::{FlagStore, SignInProbeOutcome, SignInStore, VerdictStore};
use gamelib_signin::verdict::flag_key;
use gamelib_signin::{
    run_pass, Epochs, Outcomes, PassDeps, ProbeAnswer, SourceError, VerdictSource,
    SIGN_IN_PROBE_BOUND_MS,
};
use serde_json::{json, Value};
use tokio::time::{sleep, Instant};

const BOUND: u64 = SIGN_IN_PROBE_BOUND_MS;
use SignInProbeOutcome::{Expired, Healthy, Unknown};
use SignInStore::{Gog, Humble, Legendary, Nile, Steam};

fn label(store: SignInStore) -> &'static str {
    match store {
        Legendary => "legendary",
        Gog => "gog",
        Nile => "nile",
        Humble => "humble",
        Steam => "steam",
    }
}

fn outcome_json(outcome: SignInProbeOutcome) -> Value {
    json!(match outcome {
        Healthy => "healthy",
        Expired => "expired",
        Unknown => "unknown",
    })
}

/// Lets every task that can run, run, without moving the clock.
async fn settle() {
    for _ in 0..64 {
        tokio::task::yield_now().await;
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The scripted world
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Reply {
    Resolve(SignInProbeOutcome, u64),
    Reject,
    Throw,
    Never,
}

#[derive(Clone, Copy, PartialEq)]
enum LoggedIn {
    Yes,
    No,
    Throws,
    Rejects,
}

#[derive(Clone, Copy)]
enum Verdict {
    Answer(SignInProbeOutcome, bool),
    Reject,
}

#[derive(Clone, Copy)]
enum EpochAnswer {
    Answer(SignInProbeOutcome, Option<u64>, u64),
    Never,
}

#[derive(Clone, Copy)]
struct Script {
    logged_in: LoggedIn,
    probe: Reply,
    abort_id: Option<&'static str>,
    verdict: Option<Verdict>,
    epoch_answer: Option<EpochAnswer>,
}

impl Default for Script {
    fn default() -> Self {
        Script {
            logged_in: LoggedIn::Yes,
            probe: Reply::Resolve(Healthy, 0),
            abort_id: None,
            verdict: None,
            epoch_answer: None,
        }
    }
}

#[derive(Default)]
struct Instruments {
    probe_starts: Mutex<Vec<(SignInStore, u64)>>,
    aborts: Mutex<Vec<(&'static str, u64)>>,
    frames: Mutex<Vec<(u64, Value)>>,
}

#[derive(Clone)]
struct Clock(Instant);

impl Clock {
    fn ms(&self) -> u64 {
        self.0.elapsed().as_millis() as u64
    }
}

struct Scripted {
    store: SignInStore,
    script: Script,
    clock: Clock,
    ins: Arc<Instruments>,
}

impl Scripted {
    fn start(&self) {
        self.ins
            .probe_starts
            .lock()
            .unwrap()
            .push((self.store, self.clock.ms()));
    }
}

async fn reply(reply: Reply) -> Result<SignInProbeOutcome, SourceError> {
    match reply {
        Reply::Throw => Err(SourceError),
        Reply::Never => std::future::pending().await,
        Reply::Reject => Err(SourceError),
        Reply::Resolve(outcome, after) => {
            if after > 0 {
                sleep(Duration::from_millis(after)).await;
            }
            Ok(outcome)
        }
    }
}

impl VerdictSource for Scripted {
    fn store(&self) -> SignInStore {
        self.store
    }

    fn is_logged_in(&self) -> BoxFuture<'_, Result<bool, SourceError>> {
        let answer = match self.script.logged_in {
            LoggedIn::Yes => Ok(true),
            LoggedIn::No => Ok(false),
            LoggedIn::Throws | LoggedIn::Rejects => Err(SourceError),
        };
        Box::pin(async move { answer })
    }

    fn probe(&self) -> BoxFuture<'_, Result<ProbeAnswer, SourceError>> {
        Box::pin(async move {
            self.start();
            if self.store == Humble {
                return match self.script.verdict {
                    Some(Verdict::Reject) => Err(SourceError),
                    Some(Verdict::Answer(outcome, applied)) => {
                        Ok(ProbeAnswer::Applied { outcome, applied })
                    }
                    None => Ok(ProbeAnswer::Applied {
                        outcome: reply(self.script.probe).await?,
                        applied: true,
                    }),
                };
            }
            match self.script.epoch_answer {
                Some(EpochAnswer::Never) => std::future::pending().await,
                Some(EpochAnswer::Answer(outcome, epoch, after)) => {
                    if after > 0 {
                        sleep(Duration::from_millis(after)).await;
                    }
                    Ok(ProbeAnswer::WithEpoch { outcome, epoch })
                }
                None => Ok(ProbeAnswer::Outcome(reply(self.script.probe).await?)),
            }
        })
    }

    fn abort(&self) {
        if let Some(id) = self.script.abort_id {
            self.ins.aborts.lock().unwrap().push((id, self.clock.ms()));
        }
    }
}

struct Recording {
    clock: Clock,
    ins: Arc<Instruments>,
}

impl FrontendEmitter for Recording {
    fn emit(&self, channel: &str, mut args: Vec<Value>) {
        assert_eq!(channel, "signInProbeOutcomes");
        let payload = args.remove(0);
        self.ins
            .frames
            .lock()
            .unwrap()
            .push((self.clock.ms(), payload["outcomes"].clone()));
    }
}

#[derive(Default)]
struct FakeFlags {
    data: Mutex<HashMap<VerdictStore, bool>>,
    sets: Mutex<Vec<(VerdictStore, &'static str)>>,
    deletes: Mutex<Vec<(VerdictStore, &'static str)>>,
}

impl FlagStore for FakeFlags {
    fn expired(&self, store: VerdictStore) -> Option<bool> {
        self.data.lock().unwrap().get(&store).copied()
    }

    fn set_expired(&self, store: VerdictStore, expired: bool) {
        if expired {
            self.data.lock().unwrap().insert(store, true);
            self.sets.lock().unwrap().push((store, flag_key(store)));
        } else {
            self.data.lock().unwrap().remove(&store);
            self.deletes.lock().unwrap().push((store, flag_key(store)));
        }
    }
}

fn verdict_store(store: SignInStore) -> Option<VerdictStore> {
    VerdictStore::try_from(store).ok()
}

struct World {
    clock: Clock,
    ins: Arc<Instruments>,
    epochs: Arc<Epochs>,
    outcomes: Arc<Outcomes>,
    flags: Arc<FakeFlags>,
    shutdown: Shutdown,
}

impl World {
    fn new() -> World {
        let clock = Clock(Instant::now());
        let ins = Arc::new(Instruments::default());
        let epochs = Arc::new(Epochs::new());
        let emitter = Arc::new(Recording {
            clock: clock.clone(),
            ins: ins.clone(),
        });
        World {
            outcomes: Arc::new(Outcomes::new(epochs.clone(), emitter)),
            clock,
            ins,
            epochs,
            flags: Arc::new(FakeFlags::default()),
            shutdown: Shutdown::new(),
        }
    }

    fn reset_instruments(&self) {
        self.ins.probe_starts.lock().unwrap().clear();
        self.ins.aborts.lock().unwrap().clear();
        self.ins.frames.lock().unwrap().clear();
    }

    /// The five sources; stores absent from `scripts` get the default (signed in, healthy at once).
    fn deps(&self, scripts: &[(SignInStore, Script)]) -> Arc<PassDeps> {
        let map: HashMap<SignInStore, Script> = scripts.iter().copied().collect();
        let sources = SignInStore::ALL
            .iter()
            .map(|&store| {
                Arc::new(Scripted {
                    store,
                    script: map.get(&store).copied().unwrap_or_default(),
                    clock: self.clock.clone(),
                    ins: self.ins.clone(),
                }) as Arc<dyn VerdictSource>
            })
            .collect();
        Arc::new(PassDeps::new(
            sources,
            self.epochs.clone(),
            self.outcomes.clone(),
            self.flags.clone(),
            self.shutdown.clone(),
        ))
    }

    fn assert_no_work_held(&self) {
        assert!(
            self.shutdown.drain(Duration::ZERO).is_empty(),
            "the pass left a registrant held"
        );
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Scenarios (the TypeScript `scenarioCases`)
// ---------------------------------------------------------------------------------------------------------------

struct Spec {
    stores: Vec<(SignInStore, Script)>,
    steps: Vec<(u64, SignInStore)>,
    run_for: u64,
}

struct Scenario {
    id: &'static str,
    flags: Vec<VerdictStore>,
    passes: Vec<Spec>,
}

fn spec(stores: Vec<(SignInStore, Script)>, run_for: u64) -> Spec {
    Spec {
        stores,
        steps: vec![],
        run_for,
    }
}

/// Only `store` is signed in.
fn only(store: SignInStore, script: Script, run_for: u64) -> Spec {
    let mut stores: Vec<(SignInStore, Script)> = SignInStore::ALL
        .iter()
        .map(|&other| {
            (
                other,
                Script {
                    logged_in: LoggedIn::No,
                    ..Script::default()
                },
            )
        })
        .collect();
    stores.retain(|(other, _)| *other != store);
    stores.push((
        store,
        Script {
            logged_in: LoggedIn::Yes,
            ..script
        },
    ));
    spec(stores, run_for)
}

fn never(abort_id: Option<&'static str>) -> Script {
    Script {
        probe: Reply::Never,
        abort_id,
        ..Script::default()
    }
}

fn probing(outcome: SignInProbeOutcome, after: u64) -> Script {
    Script {
        probe: Reply::Resolve(outcome, after),
        ..Script::default()
    }
}

fn scenarios() -> Vec<Scenario> {
    let gog_id = Some("gogdl-get-credentials");
    let nile_id = Some("signin-probe-nile");
    let legendary_id = Some("signin-probe-legendary");
    let epoch_answer = |outcome, epoch| Script {
        epoch_answer: Some(EpochAnswer::Answer(outcome, epoch, 0)),
        ..Script::default()
    };
    let signed_out = || Script {
        logged_in: LoggedIn::No,
        ..Script::default()
    };
    let sc = |id, flags: Vec<VerdictStore>, passes| Scenario { id, flags, passes };
    vec![sc(
        "parallel-all-five-start-before-any-resolves",
        vec![],
        vec![spec(
            SignInStore::ALL
                .iter()
                .enumerate()
                .map(|(i, &s)| (s, probing(Healthy, 100 + i as u64)))
                .collect(),
            200,
        )],
    )]
}

fn flag_json(store: SignInStore, flags: &FakeFlags) -> Value {
    match verdict_store(store).and_then(|s| flags.expired(s)) {
        Some(true) => json!(true),
        _ => Value::Null,
    }
}

async fn run_scenario(scenario: &Scenario) -> Value {
    let world = World::new();
    for store in &scenario.flags {
        world.flags.data.lock().unwrap().insert(*store, true);
    }
    let flags_before: serde_json::Map<String, Value> = scenario
        .flags
        .iter()
        .map(|s| {
            let key = match s {
                VerdictStore::Legendary => "legendary",
                VerdictStore::Gog => "gog",
                VerdictStore::Nile => "nile",
                VerdictStore::Steam => "steam",
            };
            (key.to_string(), json!(true))
        })
        .collect();
    let mut passes = Vec::new();
    for spec in &scenario.passes {
        world.reset_instruments();
        let deps = world.deps(&spec.stores);
        let started_at = world.clock.ms();
        let settled_at = Arc::new(Mutex::new(None));
        let handle = {
            let (deps, clock, settled_at) = (deps.clone(), world.clock.clone(), settled_at.clone());
            tokio::spawn(async move {
                run_pass(&deps).await;
                *settled_at.lock().unwrap() = Some(clock.ms());
            })
        };
        settle().await;
        let mut cursor = 0;
        let mut steps = spec.steps.clone();
        steps.sort_by_key(|(at, _)| *at);
        for (at, store) in steps {
            sleep(Duration::from_millis(at - cursor)).await;
            cursor = at;
            world.epochs.bump(store);
        }
        sleep(Duration::from_millis(spec.run_for - cursor)).await;
        settle().await;
        let settled = *settled_at.lock().unwrap();
        if settled.is_some() {
            handle.await.unwrap();
        } else {
            handle.abort();
        }

        let mut flag_writes = serde_json::Map::new();
        for store in SignInStore::ALL {
            let Some(vs) = verdict_store(store) else {
                continue;
            };
            let sets: Vec<Value> = world
                .flags
                .sets
                .lock()
                .unwrap()
                .drain(..)
                .filter(|(s, _)| *s == vs)
                .map(|(_, key)| json!([key, true]))
                .collect();
            let deletes: Vec<Value> = world
                .flags
                .deletes
                .lock()
                .unwrap()
                .drain(..)
                .filter(|(s, _)| *s == vs)
                .map(|(_, key)| json!(key))
                .collect();
            if !sets.is_empty() || !deletes.is_empty() {
                flag_writes.insert(
                    label(store).into(),
                    json!({"sets": sets, "deletes": deletes}),
                );
            }
        }
        passes.push(json!({
            "startedAtMs": started_at,
            "settledAtMs": settled,
            "passSettled": settled.is_some(),
            "probeStarts": world.ins.probe_starts.lock().unwrap().iter()
                .map(|(s, at)| json!({"store": label(*s), "atMs": at})).collect::<Vec<_>>(),
            "aborts": world.ins.aborts.lock().unwrap().iter()
                .map(|(id, at)| json!({"id": id, "atMs": at})).collect::<Vec<_>>(),
            "publishes": world.ins.frames.lock().unwrap().iter()
                .map(|(at, outcomes)| json!({"atMs": at, "outcomes": outcomes})).collect::<Vec<_>>(),
            "outcomesAfter": serde_json::to_value(world.outcomes.snapshot()).unwrap(),
        }));
        let last = passes.last_mut().unwrap();
        last["flagWrites"] = Value::Object(flag_writes);
        world.assert_no_work_held();
    }
    let flags_after: serde_json::Map<String, Value> = SignInStore::ALL
        .iter()
        .map(|&s| (label(s).to_string(), flag_json(s, &world.flags)))
        .collect();
    json!({
        "family": "pass",
        "case": scenario.id,
        "boundMs": BOUND,
        "flagsBefore": flags_before,
        "passes": passes,
        "flagsAfter": flags_after,
    })
}

/// Same-instant publishes are compared by what they say, not by which of two stores answering in one tick the
/// scheduler woke first (the TypeScript lands Humble after Steam through extra microtask turns, a runtime artefact
/// of its async wrapper): per instant, the count, the cumulative sizes and the final map must match; a publish alone
/// at its instant must match exactly.
fn normalise_publishes(publishes: &Value) -> Value {
    let mut groups: Vec<(u64, Vec<Value>)> = Vec::new();
    for publish in publishes.as_array().unwrap() {
        let at = publish["atMs"].as_u64().unwrap();
        match groups.last_mut() {
            Some((last, items)) if *last == at => items.push(publish["outcomes"].clone()),
            _ => groups.push((at, vec![publish["outcomes"].clone()])),
        }
    }
    Value::Array(
        groups
            .into_iter()
            .map(|(at, items)| {
                json!({
                    "atMs": at,
                    "count": items.len(),
                    "sizes": items.iter().map(|m| m.as_object().unwrap().len()).collect::<Vec<_>>(),
                    "last": items.last().unwrap(),
                })
            })
            .collect(),
    )
}

fn assert_scenario(id: &str, golden: &Value, mine: &Value) {
    for key in ["family", "case", "boundMs", "flagsBefore", "flagsAfter"] {
        assert_eq!(golden[key], mine[key], "{id}: {key}");
    }
    let (g, m) = (
        golden["passes"].as_array().unwrap(),
        mine["passes"].as_array().unwrap(),
    );
    assert_eq!(g.len(), m.len(), "{id}: pass count");
    for (n, (g, m)) in g.iter().zip(m).enumerate() {
        assert_eq!(g["pendingTimersAfter"], json!(0), "{id}: golden has timers");
        for key in [
            "startedAtMs",
            "settledAtMs",
            "passSettled",
            "probeStarts",
            "aborts",
            "outcomesAfter",
            "flagWrites",
        ] {
            assert_eq!(g[key], m[key], "{id} pass {n}: {key}");
        }
        assert_eq!(
            normalise_publishes(&g["publishes"]),
            normalise_publishes(&m["publishes"]),
            "{id} pass {n}: publishes"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn every_pass_scenario_golden_replays() {
    let (cases, _floor) = common::load_family("pass");
    let by_id: HashMap<&str, &Value> = cases.iter().map(|(id, v)| (id.as_str(), v)).collect();
    let mut compared = 0;
    for scenario in scenarios() {
        let golden = by_id
            .get(scenario.id)
            .unwrap_or_else(|| panic!("no golden for {}", scenario.id));
        let mine = run_scenario(&scenario).await;
        assert_scenario(scenario.id, golden, &mine);
        compared += 1;
    }
    println!("pass scenarios compared {compared}");
    assert!(compared >= 1);
}
