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
use gamelib_signin::source::{
    narrow_gog_answer, narrow_legendary_answer, probe_abort_id, GOG_PROBE_COMMAND,
    LEGENDARY_PROBE_COMMAND,
};
use gamelib_signin::store::{FlagStore, SignInProbeOutcome, SignInStore, VerdictStore};
use gamelib_signin::verdict::flag_key;
use gamelib_signin::{
    run_pass, Epochs, Outcomes, Pass, PassDeps, ProbeAnswer, SourceError, VerdictSource,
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

fn outcome_str(outcome: SignInProbeOutcome) -> &'static str {
    match outcome {
        Healthy => "healthy",
        Expired => "expired",
        Unknown => "unknown",
    }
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
    let sc = |id, flags: Vec<VerdictStore>, passes| Scenario { id, flags, passes };
    let humble_only = |script: Script, run_for| only(Humble, script, run_for);
    vec![
        sc(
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
        ),
        sc(
            "logged-out-stores-are-not-probed",
            vec![],
            vec![spec(vec![(Humble, signed_out()), (Steam, signed_out())], 0)],
        ),
        sc(
            "is-logged-in-throws-counts-as-signed-out",
            vec![],
            vec![spec(
                vec![(
                    Nile,
                    Script {
                        logged_in: LoggedIn::Throws,
                        ..Script::default()
                    },
                )],
                0,
            )],
        ),
        sc(
            "async-is-logged-in-true-probes-false-skips",
            vec![],
            vec![spec(
                vec![
                    (Legendary, Script::default()),
                    (Gog, signed_out()),
                    (Nile, signed_out()),
                    (Humble, signed_out()),
                    (Steam, signed_out()),
                ],
                0,
            )],
        ),
        sc(
            "is-logged-in-rejects-skips-one-store-others-probe",
            vec![],
            vec![spec(
                vec![
                    (
                        Legendary,
                        Script {
                            logged_in: LoggedIn::Rejects,
                            ..Script::default()
                        },
                    ),
                    (Humble, signed_out()),
                    (Steam, signed_out()),
                ],
                0,
            )],
        ),
        sc(
            "bound-aborts-the-spawn-probe-by-id-and-records-unknown",
            vec![],
            vec![spec(
                vec![
                    (Gog, signed_out()),
                    (Nile, signed_out()),
                    (Humble, signed_out()),
                    (Legendary, never(legendary_id)),
                    (Steam, never(None)),
                ],
                BOUND,
            )],
        ),
        sc(
            "bound-writes-nothing-for-a-bounded-probe",
            vec![],
            vec![only(Gog, never(gog_id), BOUND)],
        ),
        sc(
            "bound-one-millisecond-inside-latches-expired",
            vec![],
            vec![only(Gog, probing(Expired, BOUND - 1), BOUND - 1)],
        ),
        sc(
            "bound-exactly-at-the-bound-is-unknown-and-aborts",
            vec![],
            vec![only(
                Gog,
                Script {
                    abort_id: gog_id,
                    ..probing(Expired, BOUND)
                },
                BOUND,
            )],
        ),
        sc(
            "bound-probe-that-answers-after-the-bound-is-unknown",
            vec![],
            vec![only(
                Nile,
                Script {
                    abort_id: nile_id,
                    ..probing(Expired, BOUND + 500)
                },
                BOUND + 500,
            )],
        ),
        sc(
            "bound-clears-no-flag-for-a-bounded-healthy-store",
            vec![VerdictStore::Gog],
            vec![only(Gog, never(gog_id), BOUND)],
        ),
        sc(
            "rejected-probe-is-unknown-recorded-no-write",
            vec![],
            vec![only(
                Nile,
                Script {
                    probe: Reply::Reject,
                    ..Script::default()
                },
                0,
            )],
        ),
        sc(
            "synchronously-throwing-probe-is-unknown",
            vec![],
            vec![only(
                Legendary,
                Script {
                    probe: Reply::Throw,
                    ..Script::default()
                },
                0,
            )],
        ),
        sc(
            "expired-latches-unknown-steam-writes-nothing",
            vec![],
            vec![spec(
                vec![(Gog, probing(Expired, 0)), (Steam, probing(Unknown, 0))],
                0,
            )],
        ),
        sc(
            "healthy-clears-a-latched-flag-per-store",
            vec![
                VerdictStore::Legendary,
                VerdictStore::Gog,
                VerdictStore::Nile,
                VerdictStore::Steam,
            ],
            vec![spec(vec![], 0)],
        ),
        sc(
            "steam-presence-healthy-clears-credentials-missing",
            vec![VerdictStore::Steam],
            vec![only(Steam, probing(Healthy, 0), 0)],
        ),
        sc(
            "steam-presence-expired-latches-credentials-missing",
            vec![],
            vec![only(Steam, probing(Expired, 0), 0)],
        ),
        sc(
            "fast-store-publishes-without-waiting-for-a-slow-sibling",
            vec![],
            vec![spec(vec![(Gog, probing(Healthy, 30_000))], 30_000)],
        ),
        sc(
            "staggered-probes-publish-in-completion-order",
            vec![],
            vec![spec(
                vec![
                    (Legendary, probing(Healthy, 50)),
                    (Gog, probing(Expired, 20)),
                    (Nile, probing(Unknown, 10)),
                    (Humble, probing(Healthy, 40)),
                    (Steam, probing(Healthy, 30)),
                ],
                100,
            )],
        ),
        sc(
            "sign-in-landing-mid-probe-makes-the-verdict-stale",
            vec![],
            vec![Spec {
                steps: vec![(50, Gog)],
                ..only(Gog, probing(Expired, 100), 200)
            }],
        ),
        sc(
            "stale-healthy-does-not-clear-a-latched-flag",
            vec![VerdictStore::Nile],
            vec![Spec {
                steps: vec![(10, Nile)],
                ..only(Nile, probing(Healthy, 100), 200)
            }],
        ),
        sc(
            "stale-one-store-others-still-record-and-publish",
            vec![],
            vec![Spec {
                steps: vec![(50, Gog)],
                ..spec(vec![(Gog, probing(Expired, 100))], 200)
            }],
        ),
        sc(
            "humble-records-the-outcome-rust-answered-and-writes-nothing",
            vec![],
            vec![humble_only(humble_answer(Expired, true), 0)],
        ),
        sc(
            "humble-applied-false-is-stale-nothing-recorded",
            vec![],
            vec![humble_only(humble_answer(Expired, false), 0)],
        ),
        sc(
            "humble-moved-ts-epoch-is-stale-even-when-applied",
            vec![],
            vec![Spec {
                steps: vec![(40, Humble)],
                ..humble_only(probing(Expired, 100), 200)
            }],
        ),
        sc(
            "humble-rejected-rust-probe-is-unknown-and-recorded",
            vec![],
            vec![humble_only(
                Script {
                    verdict: Some(Verdict::Reject),
                    ..Script::default()
                },
                0,
            )],
        ),
        sc(
            "humble-bounded-probe-is-unknown-recorded",
            vec![],
            vec![humble_only(never(None), BOUND)],
        ),
        sc(
            "gog-answers-record-the-verdict-rust-answered",
            vec![],
            [Healthy, Expired, Unknown]
                .into_iter()
                .map(|o| only(Gog, epoch_answer(o, Some(0), 0), 0))
                .collect(),
        ),
        sc(
            "gog-expired-latches-then-healthy-clears",
            vec![],
            vec![
                only(Gog, epoch_answer(Expired, Some(0), 0), 0),
                only(Gog, epoch_answer(Healthy, Some(0), 0), 0),
            ],
        ),
        sc(
            "gog-older-rust-epoch-is-dropped-equal-and-newer-are-current",
            vec![],
            vec![
                only(Gog, epoch_answer(Healthy, Some(5), 0), 0),
                only(Gog, epoch_answer(Expired, Some(3), 0), 0),
                only(Gog, epoch_answer(Expired, Some(5), 0), 0),
                only(Gog, epoch_answer(Healthy, Some(6), 0), 0),
            ],
        ),
        sc(
            "gog-sign-in-frame-mid-probe-still-makes-the-verdict-stale",
            vec![],
            vec![Spec {
                steps: vec![(30, Gog)],
                ..only(Gog, epoch_answer(Expired, Some(0), 100), 200)
            }],
        ),
        sc(
            "gog-epoch-absent-leaves-the-rust-fence-out-and-keeps-the-verdict",
            vec![],
            vec![only(Gog, epoch_answer(Healthy, None, 0), 0)],
        ),
        sc(
            "gog-op-that-never-answers-ends-at-the-bound-and-aborts-gogdl",
            vec![],
            vec![only(Gog, gog_never_answers(gog_id), BOUND)],
        ),
        sc(
            "gog-bounded-then-a-later-pass-uses-a-fresh-fence",
            vec![],
            vec![
                only(Gog, gog_never_answers(gog_id), BOUND),
                only(Gog, epoch_answer(Expired, Some(1), 0), 0),
            ],
        ),
        sc(
            "two-passes-publish-once-per-store-each",
            vec![],
            vec![spec(vec![], 0), spec(vec![], 0)],
        ),
        sc(
            "sign-in-between-passes-moves-the-epoch-and-the-next-pass-is-current",
            vec![VerdictStore::Legendary],
            vec![
                only(Legendary, probing(Expired, 0), 0),
                only(Legendary, probing(Healthy, 0), 0),
            ],
        ),
    ]
}

fn humble_answer(outcome: SignInProbeOutcome, applied: bool) -> Script {
    Script {
        verdict: Some(Verdict::Answer(outcome, applied)),
        ..Script::default()
    }
}

fn epoch_answer(outcome: SignInProbeOutcome, epoch: Option<u64>, after: u64) -> Script {
    Script {
        epoch_answer: Some(EpochAnswer::Answer(outcome, epoch, after)),
        ..Script::default()
    }
}

fn gog_never_answers(abort_id: Option<&'static str>) -> Script {
    Script {
        abort_id,
        epoch_answer: Some(EpochAnswer::Never),
        ..Script::default()
    }
}

fn signed_out() -> Script {
    Script {
        logged_in: LoggedIn::No,
        ..Script::default()
    }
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
        let all_sets: Vec<_> = world.flags.sets.lock().unwrap().drain(..).collect();
        let all_deletes: Vec<_> = world.flags.deletes.lock().unwrap().drain(..).collect();
        for store in SignInStore::ALL {
            let Some(vs) = verdict_store(store) else {
                continue;
            };
            let sets: Vec<Value> = all_sets
                .iter()
                .filter(|(s, _)| *s == vs)
                .map(|(_, key)| json!([key, true]))
                .collect();
            let deletes: Vec<Value> = all_deletes
                .iter()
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
    }
    // `drain` also cancels the token, so the registry is checked once, after the last pass.
    world.assert_no_work_held();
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
    for key in ["family", "case", "boundMs", "flagsBefore"] {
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
    assert_eq!(golden["flagsAfter"], mine["flagsAfter"], "{id}: flagsAfter");
}

// ---------------------------------------------------------------------------------------------------------------
// The pass owner (the TypeScript `edgeCases`): single-flight, edge-gated, held by `when_ready`
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Seed {
    None,
    Resolved,
    Deferred,
}

enum Action {
    Fire(&'static [&'static str]),
    ResolveSeed,
    RejectSeed,
    Request,
    RequestOther,
}

struct Edge {
    id: &'static str,
    online: bool,
    probe: Reply,
    seed: Seed,
    request_before_start: bool,
    start_twice: bool,
    actions: Vec<(u64, Action)>,
    run_for: u64,
}

fn edge(
    id: &'static str,
    online: bool,
    probe: Reply,
    seed: Seed,
    actions: Vec<(u64, Action)>,
    run_for: u64,
) -> Edge {
    Edge {
        id,
        online,
        probe,
        seed,
        request_before_start: false,
        start_twice: false,
        actions,
        run_for,
    }
}

fn edges() -> Vec<Edge> {
    let healthy = Reply::Resolve(Healthy, 0);
    let slow = Reply::Resolve(Healthy, 100);
    let none = Seed::None;
    vec![
        edge(
            "owner-first-run-when-already-online",
            true,
            healthy,
            none,
            vec![],
            10,
        ),
        edge(
            "owner-offline-starts-nothing-until-the-first-online-edge",
            false,
            healthy,
            none,
            vec![
                (10, Action::Fire(&["check-online"])),
                (20, Action::Fire(&["online"])),
            ],
            50,
        ),
        edge(
            "owner-edges-repeat-offline-check-online",
            true,
            healthy,
            none,
            vec![
                (10, Action::Fire(&["online", "online"])),
                (20, Action::Fire(&["offline", "online"])),
                (30, Action::Fire(&["check-online", "online"])),
                (40, Action::Fire(&["online"])),
            ],
            60,
        ),
        edge(
            "owner-does-not-re-run-on-a-timer",
            true,
            healthy,
            none,
            vec![],
            24 * 60 * 60 * 1000,
        ),
        Edge {
            start_twice: true,
            ..edge(
                "owner-start-twice-registers-one-listener",
                true,
                healthy,
                none,
                vec![],
                10,
            )
        },
        edge(
            "owner-when-ready-holds-the-first-pass-until-the-seed-settles",
            true,
            healthy,
            Seed::Deferred,
            vec![(100, Action::ResolveSeed)],
            200,
        ),
        edge(
            "owner-when-ready-rejecting-seed-still-releases-the-pass",
            true,
            healthy,
            Seed::Deferred,
            vec![(100, Action::RejectSeed)],
            200,
        ),
        edge(
            "owner-when-ready-settled-then-an-online-edge-starts-at-once",
            false,
            healthy,
            Seed::Resolved,
            vec![(50, Action::Fire(&["online"]))],
            100,
        ),
        edge(
            "owner-requests-during-a-pass-coalesce-into-one-more",
            false,
            slow,
            none,
            vec![
                (0, Action::Request),
                (0, Action::Request),
                (10, Action::Request),
                (20, Action::Request),
            ],
            500,
        ),
        edge(
            "owner-request-after-the-pass-settled-runs-a-fresh-pass",
            false,
            slow,
            none,
            vec![(0, Action::Request), (300, Action::Request)],
            600,
        ),
        Edge {
            request_before_start: true,
            ..edge(
                "owner-request-before-start-runs-nothing",
                false,
                healthy,
                none,
                vec![],
                50,
            )
        },
        edge(
            "owner-two-owners-never-share-a-single-flight-latch",
            false,
            slow,
            none,
            vec![(0, Action::Request), (0, Action::RequestOther)],
            500,
        ),
        edge(
            "owner-bounded-probe-then-a-coalesced-re-run",
            false,
            Reply::Never,
            none,
            vec![(0, Action::Request), (100, Action::Request)],
            BOUND * 2,
        ),
    ]
}

fn probe_json(reply: Reply) -> Value {
    match reply {
        Reply::Never => json!({"kind": "never"}),
        Reply::Resolve(outcome, 0) => json!({"kind": "resolve", "outcome": outcome_str(outcome)}),
        Reply::Resolve(outcome, after) => {
            json!({"kind": "resolve", "outcome": outcome_str(outcome), "afterMs": after})
        }
        _ => unreachable!("no edge scenario scripts a rejection"),
    }
}

async fn run_edge(scenario: &Edge) -> Value {
    let world = World::new();
    let only_one = |store: SignInStore| {
        let mut scripts: Vec<(SignInStore, Script)> = SignInStore::ALL
            .iter()
            .map(|&s| (s, signed_out()))
            .collect();
        scripts.retain(|(s, _)| *s != store);
        scripts.push((
            store,
            Script {
                probe: scenario.probe,
                ..Script::default()
            },
        ));
        world.deps(&scripts)
    };
    let gog_deps = only_one(Gog);
    let nile_deps = only_one(Nile);
    let owner = Pass::new();
    let other = Pass::new();

    let (seed_tx, seed_rx) = tokio::sync::oneshot::channel::<()>();
    let mut seed_tx = Some(seed_tx);
    let when_ready: Option<BoxFuture<'static, ()>> = match scenario.seed {
        Seed::None => None,
        Seed::Resolved => Some(Box::pin(async {})),
        // A seed that is sent and one whose sender is dropped both settle it (a failed seed still releases).
        Seed::Deferred => Some(Box::pin(async move {
            let _ = seed_rx.await;
        })),
    };
    if scenario.request_before_start {
        assert!(!owner.request(), "a request before start must be refused");
    }
    let mut listeners = 0;
    if owner.start(gog_deps.clone(), scenario.online, when_ready) {
        listeners += 1;
    }
    if scenario.start_twice && owner.start(gog_deps.clone(), scenario.online, None) {
        listeners += 1;
    }
    settle().await;

    let mut cursor = 0;
    let mut timeline = Vec::new();
    for (at, action) in &scenario.actions {
        sleep(Duration::from_millis(at - cursor)).await;
        cursor = *at;
        let mut entry = serde_json::Map::new();
        entry.insert("atMs".into(), json!(at));
        match action {
            Action::Fire(statuses) => {
                for status in *statuses {
                    owner.on_connectivity(status);
                }
                entry.insert("fire".into(), json!(statuses));
            }
            Action::ResolveSeed => {
                let _ = seed_tx.take().unwrap().send(());
                entry.insert("resolveSeed".into(), json!(true));
            }
            Action::RejectSeed => {
                drop(seed_tx.take());
                entry.insert("rejectSeed".into(), json!(true));
            }
            Action::Request => {
                owner.request_with(gog_deps.clone());
                entry.insert("request".into(), json!(true));
            }
            Action::RequestOther => {
                other.request_with(nile_deps.clone());
                entry.insert("requestOther".into(), json!(true));
            }
        }
        entry.insert(
            "probeStartsSoFar".into(),
            json!(world.ins.probe_starts.lock().unwrap().len()),
        );
        timeline.push(Value::Object(entry));
        settle().await;
    }
    sleep(Duration::from_millis(scenario.run_for - cursor)).await;
    settle().await;
    world.assert_no_work_held();
    json!({
        "family": "pass",
        "case": scenario.id,
        "online": scenario.online,
        "whenReady": match scenario.seed {
            Seed::None => "none",
            Seed::Resolved => "resolved",
            Seed::Deferred => "deferred",
        },
        "probe": probe_json(scenario.probe),
        "listenersRegistered": listeners,
        "timeline": timeline,
        "probeStarts": world.ins.probe_starts.lock().unwrap().iter()
            .map(|(s, at)| json!({"store": label(*s), "atMs": at})).collect::<Vec<_>>(),
        "pendingTimersAfter": 0,
    })
}

// ---------------------------------------------------------------------------------------------------------------
// The narrowing of Rust's answers (the TypeScript `probeCases`)
// ---------------------------------------------------------------------------------------------------------------

fn gog_epoch_of(epoch: Value) -> Value {
    json!({"credentialsPresent": true, "verdict": "expired", "epoch": epoch})
}

type Inputs = Vec<(&'static str, Result<Value, SourceError>)>;

fn gog_inputs() -> Inputs {
    let verdict = |v: &str| Ok(json!({"credentialsPresent": true, "verdict": v, "epoch": 7}));
    vec![
        ("verdict-healthy-epoch-7", verdict("healthy")),
        ("verdict-expired-epoch-7", verdict("expired")),
        ("verdict-unknown-epoch-7", verdict("unknown")),
        (
            "verdict-outside-the-three",
            Ok(json!({"verdict": "bogus", "epoch": 1})),
        ),
        ("no-verdict", Ok(json!({"epoch": 1}))),
        ("a-string", Ok(json!("healthy"))),
        ("null", Ok(Value::Null)),
        ("epoch-zero-is-kept", Ok(gog_epoch_of(json!(0)))),
        ("epoch-string-is-dropped", Ok(gog_epoch_of(json!("x")))),
        ("epoch-negative-is-dropped", Ok(gog_epoch_of(json!(-1)))),
        ("epoch-fraction-is-dropped", Ok(gog_epoch_of(json!(1.5)))),
        // JSON has no NaN: `json!` (like the shell's serializer) turns it into null.
        ("epoch-nan-is-dropped", Ok(gog_epoch_of(json!(f64::NAN)))),
        // `undefined` is a missing key.
        (
            "epoch-absent-is-dropped",
            Ok(json!({"credentialsPresent": true, "verdict": "expired"})),
        ),
        ("the-call-rejects", Err(SourceError)),
    ]
}

fn legendary_inputs() -> Inputs {
    vec![
        ("verdict-healthy", Ok(json!("healthy"))),
        ("verdict-expired", Ok(json!("expired"))),
        ("verdict-unknown", Ok(json!("unknown"))),
        ("answer-stale", Ok(json!("stale"))),
        ("answer-null", Ok(Value::Null)),
        ("answer-undefined", Ok(Value::Null)),
        ("answer-number", Ok(json!(4))),
        ("answer-object", Ok(json!({"outcome": "expired"}))),
        ("the-call-rejects", Err(SourceError)),
    ]
}

fn probe_replays() -> Vec<(String, Value)> {
    let mut out = vec![(
        "probe-abort-ids".to_string(),
        json!({
            "family": "pass",
            "case": "probe-abort-ids",
            "abortIds": {
                "legendary": probe_abort_id(Legendary),
                "nile": probe_abort_id(Nile),
                "gog": probe_abort_id(Gog),
            },
        }),
    )];
    assert_eq!(probe_abort_id(Humble), None);
    assert_eq!(probe_abort_id(Steam), None);
    for (name, input) in gog_inputs() {
        let id = format!("probe-gog-{name}");
        let (outcome, epoch) = match narrow_gog_answer(input) {
            ProbeAnswer::WithEpoch { outcome, epoch } => (outcome, epoch),
            other => panic!("{id}: narrowed to {other:?}"),
        };
        out.push((
            id.clone(),
            json!({
                "family": "pass",
                "case": id,
                "invokes": [[GOG_PROBE_COMMAND, []]],
                "result": {"outcome": outcome_str(outcome), "epoch": epoch},
            }),
        ));
    }
    for (name, input) in legendary_inputs() {
        let id = format!("probe-legendary-{name}");
        let ProbeAnswer::Outcome(outcome) = narrow_legendary_answer(input) else {
            panic!("{id}: not a bare outcome");
        };
        out.push((
            id.clone(),
            json!({
                "family": "pass",
                "case": id,
                "invokes": [[LEGENDARY_PROBE_COMMAND, []]],
                "result": outcome_str(outcome),
            }),
        ));
    }
    out
}

#[tokio::test(start_paused = true)]
async fn every_pass_golden_replays() {
    let (cases, floor) = common::load_family("pass");
    let by_id: HashMap<&str, &Value> = cases.iter().map(|(id, v)| (id.as_str(), v)).collect();
    let golden_of = |id: &str| -> &Value {
        by_id
            .get(id)
            .unwrap_or_else(|| panic!("no golden for {id}"))
    };
    let mut seen: Vec<String> = Vec::new();

    for scenario in scenarios() {
        let mine = run_scenario(&scenario).await;
        assert_scenario(scenario.id, golden_of(scenario.id), &mine);
        seen.push(scenario.id.to_string());
    }
    for scenario in edges() {
        let mine = run_edge(&scenario).await;
        assert_eq!(golden_of(scenario.id), &mine, "{}", scenario.id);
        seen.push(scenario.id.to_string());
    }
    for (id, mine) in probe_replays() {
        assert_eq!(golden_of(&id), &mine, "{id}");
        seen.push(id);
    }

    seen.sort();
    let mut expected: Vec<String> = by_id.keys().map(|k| k.to_string()).collect();
    expected.sort();
    assert_eq!(
        seen, expected,
        "a golden was not replayed, or one was replayed twice"
    );
    common::assert_floor("pass", seen.len(), floor);
}
