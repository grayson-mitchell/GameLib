//! The `enrich` golden family (90.2-04) replayed through `gamelib_steamlaunch::enrich` (90.2-09).
//!
//! Every case's steps run through the scripted ports (`tests/common`): each `rust` entry is answered in
//! order and any call the recording does not hold fails, `emits` are compared, and each step's `result`
//! (`answer`, `metadata`, `pendingFetches`, plus `heldStoreReplies`, `mid`, `captured` and `pollTicks`
//! where the step has them) must equal what the TypeScript recorded. Every store call must be given the
//! 15 s bound.
//!
//! The world around the ports is the oracle's (`steamLaunchEnrich.oracle.test.ts`, `scriptWorld`), and
//! this file models it the same way:
//!
//! - the `steam_metadata` entries the owner reads, seeded from `seed.metadata`, written by the crate
//!   through [`MetadataWrite`], by the owner's known-fix seed (`steamlib_mac_arch` with `saysMac32: true`
//!   seeds `mac_arch: '32'`, source `known-fix`), and by a concurrent Refresh, which writes during each of
//!   the first `seed.bridge.concurrentWrites` store calls (before it answers) and just before each of the
//!   first `seed.bridge.staleMerges` metadata writes. Its n-th write rewrites `art_cover` to
//!   `refresh-<n>.jpg` and sets the unmodelled `refresh: n` on both the metadata and library entries, so a
//!   re-merged entry and the applied game show which write they were built on;
//! - held store replies (`seed.bridge.hold`): the call is made, and answered when a `release` step (or a
//!   poll tick at or past `landsAtMs`) lands it. A held call recorded with no `reply` is answered with the
//!   entry and game the recording shows landing (the step's `metadata` and its apply call), which is the
//!   oracle's `storeReply` for the seeded store kind;
//! - the known-fix layer: the fake HOME's `localFixesPath` (`<appId>-steam.json`).
//!
//! A `fetch-under-held-lock` step with `heldWrites` takes the held section's write from `input.heldEntry`.
//!
//! Threads. A concurrent step starts its fetches one at a time and lets each come to rest (held in its
//! store call, queued for a slot, queued for the capture lock, or done) before the next one starts, and a
//! `release` lands held replies one at a time the same way, so the calls come in the order the TS made
//! them. Rest is exact: every live fetch thread is held, or blocked in a queue the enricher reports.
//!
//! Four stale-path cases are Rust-authored (quick 261205-vgs), not TS recordings:
//! `enrich--merge-stale-once-retries`, `enrich--merge-stale-twice-retries`,
//! `enrich--merge-stale-exhausts-gives-up` and `enrich--fetch-capture-lock-write-makes-stale`. The recorder
//! went with the TS in 90.2, and fetching once removed the second store call they recorded. Their store
//! replies carry `details`, and a re-merged entry is steamcm's real `enrich_entry` output (its shape, not
//! the oracle's stand-in reply's). Quick 261205-u22's `deltas.json` pattern is not used: the call list
//! changed, and the re-merge cannot be derived from a recording.
//!
//! One seed fact is not in the recording: `enrich--capture-known-fix-intel-no-seed` ran with the oracle's
//! `appleSilicon: false`, which no seed member carries, so this replay runs it as `x64`.

mod common;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use common::{build_ctx, golden_root, load_family_in, report, FakeHome, GoldenCase, Scripted};
use gamelib_steamlaunch::enrich::{
    Enricher, Fetch, KnownFixMacArch, MetadataWrite, METADATA_FETCH_TIMEOUT,
};
use gamelib_steamlaunch::ports::{Clock, LaunchCtx, LaunchOwner, StoreEnrich};
use serde_json::{json, Map, Value};

/// The app every single-app case runs on.
const APP: &str = "900300";

/// Cases the oracle ran as an Intel Mac (`appleSilicon: false`), not recorded in their seed.
const INTEL_CASES: [&str; 1] = ["enrich--capture-known-fix-intel-no-seed"];

/// How long a step may take to come to rest before the replay gives up.
const REST_LIMIT: Duration = Duration::from_secs(10);

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// One store call the world is holding.
struct Held {
    app_id: String,
    /// The recorded reply (`Ok(Null)` when the recording holds none).
    recorded: Result<Value, String>,
    tx: mpsc::Sender<Result<Value, String>>,
}

/// The Steam world the oracle scripted, around the scripted ports.
struct World {
    /// The case being replayed (named in a malformed-input panic).
    case: String,
    scripted: Arc<Scripted>,
    home: FakeHome,
    metadata: Mutex<Map<String, Value>>,
    /// The owner's library entries, updated from each owner op's `{ rev, entry }` reply as the owner holds
    /// them (a malformed reply leaves the entry as it was).
    library: Mutex<Map<String, Value>>,
    store_kind: String,
    hold: bool,
    writes_left: Mutex<u64>,
    /// How many more metadata writes a concurrent Refresh write lands just before (`seed.bridge.staleMerges`).
    stale_merges_left: Mutex<u64>,
    refreshes: Mutex<u64>,
    held: Mutex<Vec<Held>>,
    /// The step being replayed (the source of a held call's landing reply).
    step: Mutex<Value>,
    /// The fetch threads a step started, in order; joined by the `release` that lands everything.
    threads: Mutex<Vec<JoinHandle<Fetch>>>,
    enricher: Mutex<Option<Arc<Enricher>>>,
    local_fixes: PathBuf,
}

impl World {
    fn held_ids(&self) -> Vec<String> {
        locked(&self.held)
            .iter()
            .map(|h| h.app_id.clone())
            .collect()
    }

    fn enricher(&self) -> Arc<Enricher> {
        locked(&self.enricher)
            .clone()
            .expect("the enricher is built")
    }

    fn metadata_snapshot(&self) -> Value {
        Value::Object(locked(&self.metadata).clone())
    }

    /// A concurrent Refresh's n-th write: the metadata entry's `art_cover` becomes `refresh-<n>.jpg` (from
    /// `{}` when absent), and the unmodelled `refresh: n` is set on it and on the library entry when one
    /// exists. `enrich_entry` carries the mark (the entry's `rest`, the game's `current`), so a re-merge
    /// shows which write it was built on. Takes each lock in turn; never call it holding `metadata`.
    fn concurrent_write(&self, app_id: &str) {
        let n = {
            let mut refreshes = locked(&self.refreshes);
            *refreshes += 1;
            *refreshes
        };
        {
            let mut metadata = locked(&self.metadata);
            let mut entry = metadata.get(app_id).cloned().unwrap_or_else(|| json!({}));
            entry["art_cover"] = json!(format!("https://oracle.invalid/{app_id}/refresh-{n}.jpg"));
            entry["refresh"] = json!(n);
            metadata.insert(app_id.to_string(), entry);
        }
        if let Some(entry) = locked(&self.library).get_mut(app_id) {
            entry["refresh"] = json!(n);
        }
    }

    /// Waits until every live fetch thread is held in a store call or queued behind a slot or the
    /// capture lock. Panics past [`REST_LIMIT`].
    fn settle(&self) {
        let start = Instant::now();
        loop {
            let alive = locked(&self.threads)
                .iter()
                .filter(|t| !t.is_finished())
                .count();
            let enricher = self.enricher();
            let parked =
                locked(&self.held).len() + enricher.slot_waiters() + enricher.capture_waiters();
            if alive == parked {
                return;
            }
            assert!(
                start.elapsed() < REST_LIMIT,
                "the step never came to rest: {alive} fetch threads alive, {parked} parked"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// The reply a held call lands with: the recorded one, or the entry and game the step shows landing.
    fn landing_reply(&self, held: &Held) -> Result<Value, String> {
        match &held.recorded {
            Ok(Value::Null) => {}
            other => return other.clone(),
        }
        let step = locked(&self.step).clone();
        let entry = step
            .pointer(&format!("/result/metadata/{}", held.app_id))
            .cloned()
            .unwrap_or_else(|| panic!("no landed entry for held {} in the step", held.app_id));
        let game = step
            .get("rust")
            .and_then(Value::as_array)
            .and_then(|calls| {
                calls.iter().find_map(|call| {
                    let args = call.get("args")?.get(0)?;
                    (call.get("channel")? == "steamlib_apply_enrichment"
                        && args.get("appId")?.as_str()? == held.app_id)
                        .then(|| args.get("game").cloned())
                        .flatten()
                })
            })
            .unwrap_or_else(|| panic!("no landed game for held {} in the step", held.app_id));
        Ok(json!({
            "ok": true,
            "result": { "kind": self.store_kind, "entry": entry, "game": game }
        }))
    }

    /// Lands the first `n` held replies (all when `None`), one at a time, letting each come to rest.
    fn land(&self, n: Option<usize>) -> Vec<String> {
        let count = n.unwrap_or_else(|| locked(&self.held).len());
        let mut landed = Vec::new();
        for _ in 0..count {
            let held = {
                let mut all = locked(&self.held);
                if all.is_empty() {
                    break;
                }
                all.remove(0)
            };
            let reply = self.landing_reply(&held);
            landed.push(held.app_id.clone());
            let _ = held.tx.send(reply);
            self.settle();
        }
        landed
    }
}

/// [`LaunchOwner`] over the scripted owner, with the metadata reads served from the world.
struct WorldOwner(Arc<World>);

impl LaunchOwner for WorldOwner {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        if op == "steamlib_mac_arch" && args.get("saysMac32") == Some(&Value::Bool(true)) {
            // The owner's seed_known_fix: seeds mac_arch '32' (source known-fix) unless already seeded.
            let app_id = args
                .get("appId")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let mut metadata = locked(&self.0.metadata);
            let existing = metadata.get(app_id).cloned();
            let seeded = existing
                .as_ref()
                .is_some_and(|e| e["mac_arch"] == "32" && e["mac_arch_source"] == "known-fix");
            if !seeded {
                let mut entry = existing.unwrap_or_else(
                    || json!({ "art_cover": "", "art_square": "", "extra": { "reqs": [] } }),
                );
                entry["mac_arch"] = json!("32");
                entry["mac_arch_source"] = json!("known-fix");
                metadata.insert(app_id.to_string(), entry);
            }
        }
        let app_id = args
            .get("appId")
            .and_then(Value::as_str)
            .map(str::to_string);
        let reply = self.0.scripted.op(op, args);
        if let (Some(app_id), Ok(reply)) = (app_id, reply.as_ref()) {
            if reply.get("rev").is_some_and(Value::is_u64) {
                if let Some(entry) = reply.get("entry").filter(|e| e.is_object()) {
                    locked(&self.0.library).insert(app_id, entry.clone());
                }
            }
        }
        reply
    }

    fn entry(&self, app_id: &str) -> Option<Value> {
        locked(&self.0.library).get(app_id).cloned()
    }

    fn metadata(&self, app_id: &str) -> Option<Value> {
        locked(&self.0.metadata).get(app_id).cloned()
    }

    fn bridge_failed(&self, app_id: &str) -> bool {
        self.0.scripted.bridge_failed(app_id)
    }

    fn running_bridged_app_id(&self) -> Result<u32, String> {
        self.0.scripted.running_bridged_app_id()
    }
}

/// [`StoreEnrich`]: the recorded call, a concurrent Refresh's write, and the hold.
struct WorldStore(Arc<World>);

impl StoreEnrich for WorldStore {
    fn enrich(&self, args: Value, bound: Duration) -> Result<Value, String> {
        let world = &self.0;
        let app_id = args
            .get("appId")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let recorded = world.scripted.enrich(args, bound);
        let write = {
            let mut left = locked(&world.writes_left);
            let write = *left > 0;
            if write {
                *left -= 1;
            }
            write
        };
        if write {
            world.concurrent_write(&app_id);
        }
        if !world.hold {
            return recorded;
        }
        let (tx, rx) = mpsc::channel();
        locked(&world.held).push(Held {
            app_id,
            recorded,
            tx,
        });
        rx.recv()
            .unwrap_or_else(|_| Err("world:held-dropped".to_string()))
    }
}

impl MetadataWrite for World {
    fn set_if_unchanged(
        &self,
        app_id: &str,
        expected: Option<&Value>,
        entry: Value,
        _now_ms: u64,
    ) -> Result<bool, String> {
        let stale = {
            let mut left = locked(&self.stale_merges_left);
            let stale = *left > 0;
            if stale {
                *left -= 1;
            }
            stale
        };
        if stale {
            // A concurrent Refresh lands just before this write, so the compare-and-set reads stale.
            self.concurrent_write(app_id);
        }
        let mut metadata = locked(&self.metadata);
        if metadata.get(app_id) != expected {
            return Ok(false);
        }
        metadata.insert(app_id.to_string(), entry);
        Ok(true)
    }

    fn roll_back(
        &self,
        app_id: &str,
        written: &Value,
        prior: Option<&Value>,
    ) -> Result<bool, String> {
        let mut metadata = locked(&self.metadata);
        if metadata.get(app_id) != Some(written) {
            return Ok(false);
        }
        match prior {
            Some(prior) => metadata.insert(app_id.to_string(), prior.clone()),
            None => metadata.remove(app_id),
        };
        Ok(true)
    }
}

/// The local known-fix layer of the fake HOME.
struct LocalFixes(Arc<World>);

impl KnownFixMacArch for LocalFixes {
    fn mac_arch(&self, app_id: &str) -> Result<Option<Value>, String> {
        let path = self.0.local_fixes.join(format!("{app_id}-steam.json"));
        let Ok(text) = std::fs::read_to_string(path) else {
            return Ok(None);
        };
        let parsed: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        Ok(parsed.get("macArch").cloned())
    }
}

/// When a held reply lands during a capture wait: on the first tick at or past `lands_at` after `start`.
struct Landing {
    start: u64,
    lands_at: u64,
}

/// [`Clock`] over the scripted one: counts the capture wait's ticks and lands a held reply on a tick.
struct WorldClock {
    world: Arc<World>,
    ticks: AtomicU64,
    landing: Mutex<Option<Landing>>,
}

impl Clock for WorldClock {
    fn now_ms(&self) -> u64 {
        self.world.scripted.now_ms()
    }

    fn sleep(&self, duration: Duration) -> bool {
        let slept = self.world.scripted.sleep(duration);
        self.ticks.fetch_add(1, Ordering::SeqCst);
        let due = locked(&self.landing)
            .as_ref()
            .is_some_and(|l| self.now_ms() - l.start >= l.lands_at);
        if due && !locked(&self.world.held).is_empty() {
            self.world.land(None);
        }
        slept
    }
}

fn str_input<'a>(input: &'a Value, key: &str) -> &'a str {
    input.get(key).and_then(Value::as_str).unwrap_or(APP)
}

/// Starts one fetch on a thread of its own and lets the world come to rest.
fn start_fetch(world: &Arc<World>, ctx: &LaunchCtx, app_id: &str) {
    let enricher = world.enricher();
    let ctx = ctx.clone();
    let app_id = app_id.to_string();
    let current = ctx.owner.entry(&app_id).unwrap_or(Value::Null);
    let handle =
        std::thread::spawn(move || enricher.fetch_metadata_if_needed(&ctx, &app_id, &current));
    locked(&world.threads).push(handle);
    world.settle();
}

/// Joins every fetch thread the case started (each answers `null`, as the TS fetches resolve `undefined`).
fn join_all(world: &World) -> Value {
    let handles: Vec<_> = locked(&world.threads).drain(..).collect();
    Value::Array(
        handles
            .into_iter()
            .map(|h| {
                h.join().expect("a fetch thread panicked");
                Value::Null
            })
            .collect(),
    )
}

/// Runs one step's op and answers the step's `result` as the replay saw it.
fn run_step(
    world: &Arc<World>,
    ctx: &LaunchCtx,
    clock: &WorldClock,
    op: &str,
    input: &Value,
    want: &Value,
) -> Value {
    let enricher = world.enricher();
    let mut got = Map::new();
    let answer = match op {
        "fetch" => {
            let app_id = str_input(input, "appId");
            let current = ctx.owner.entry(app_id).unwrap_or(Value::Null);
            enricher.fetch_metadata_if_needed(ctx, app_id, &current);
            Value::Null
        }
        "fetch-concurrent" => {
            for id in input["appIds"].as_array().into_iter().flatten() {
                start_fetch(world, ctx, id.as_str().unwrap_or_default());
            }
            Value::Null
        }
        "release" => {
            let n = input["count"].as_u64().map(|n| n as usize);
            let landed = world.land(n);
            let want_ids: Vec<String> = input["appIds"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            assert_eq!(landed, want_ids, "the release landed other held replies");
            if n.is_none() {
                join_all(world)
            } else {
                Value::Null
            }
        }
        "fetch-under-held-lock" => {
            let lock = enricher.lock_capture(ctx).expect("the capture lock");
            start_fetch(world, ctx, APP);
            got.insert(
                "mid".into(),
                json!({ "metadata": world.metadata_snapshot(), "pendingFetches": enricher.pending_fetches() }),
            );
            if input["heldWrites"] == Value::Bool(true) {
                // The held section's write, from the step input (no second store call records it now).
                let write = input
                    .get("heldEntry")
                    .filter(|e| e.is_object())
                    .cloned()
                    .unwrap_or_else(|| {
                        panic!(
                            "{}: a heldWrites step needs input.heldEntry as a JSON object",
                            world.case
                        )
                    });
                locked(&world.metadata).insert(APP.to_string(), write);
            }
            drop(lock);
            join_all(world);
            Value::Null
        }
        "capture" => {
            enricher.ensure_platforms_captured(ctx, str_input(input, "appId"));
            Value::Null
        }
        "capture-with-fetch-in-flight" => {
            let app_id = str_input(input, "appId");
            start_fetch(world, ctx, app_id);
            clock.ticks.store(0, Ordering::SeqCst);
            *locked(&clock.landing) = input["landsAtMs"].as_u64().map(|lands_at| Landing {
                start: clock.now_ms(),
                lands_at,
            });
            enricher.ensure_platforms_captured(ctx, app_id);
            *locked(&clock.landing) = None;
            let captured = ctx
                .owner
                .metadata(app_id)
                .is_some_and(|m| m["platformsCaptured"] == Value::Bool(true));
            got.insert("captured".into(), json!(captured));
            got.insert(
                "pollTicks".into(),
                json!(clock.ticks.load(Ordering::SeqCst)),
            );
            Value::Null
        }
        other => panic!("op {other} is not an enrich op"),
    };
    got.insert("answer".into(), answer);
    if want.get("heldStoreReplies").is_some() {
        got.insert("heldStoreReplies".into(), json!(world.held_ids()));
    }
    got.insert("metadata".into(), world.metadata_snapshot());
    got.insert("pendingFetches".into(), json!(enricher.pending_fetches()));
    Value::Object(got)
}

/// `seed.library` (keyed by appId, or the entry list) as a map by appId.
fn world_library(library: &Value, home: &FakeHome) -> Map<String, Value> {
    match home.expand(library) {
        Value::Object(by_id) => by_id,
        Value::Array(entries) => entries
            .into_iter()
            .filter_map(|e| Some((e.get("app_name")?.as_str()?.to_string(), e)))
            .collect(),
        _ => Map::new(),
    }
}

/// Replays one case; every problem is one line naming the case and step.
fn replay(case: &GoldenCase) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let bridge = scripted.bridge().clone();
    let mut ctx = build_ctx(case, &scripted, &home);
    let world = Arc::new(World {
        case: case.case.clone(),
        scripted: scripted.clone(),
        metadata: Mutex::new(
            home.expand(&case.seed.metadata)
                .as_object()
                .cloned()
                .unwrap_or_default(),
        ),
        library: Mutex::new(world_library(&case.seed.library, &home)),
        store_kind: bridge["store"].as_str().unwrap_or("enriched").to_string(),
        hold: bridge["hold"] == Value::Bool(true),
        writes_left: Mutex::new(bridge["concurrentWrites"].as_u64().unwrap_or(0)),
        stale_merges_left: Mutex::new(bridge["staleMerges"].as_u64().unwrap_or(0)),
        refreshes: Mutex::new(0),
        held: Mutex::new(Vec::new()),
        step: Mutex::new(Value::Null),
        threads: Mutex::new(Vec::new()),
        enricher: Mutex::new(None),
        local_fixes: ctx.paths.local_fixes.clone(),
        home,
    });
    let enricher = Arc::new(Enricher::new(
        world.clone(),
        Arc::new(LocalFixes(world.clone())),
    ));
    *locked(&world.enricher) = Some(enricher);
    let clock = Arc::new(WorldClock {
        world: world.clone(),
        ticks: AtomicU64::new(0),
        landing: Mutex::new(None),
    });
    ctx.owner = Arc::new(WorldOwner(world.clone()));
    ctx.enrich = Arc::new(WorldStore(world.clone()));
    ctx.clock = clock.clone();
    if INTEL_CASES.contains(&case.case.as_str()) {
        ctx.arch = "x64";
    }

    let mut problems = Vec::new();
    for (i, step) in case.steps.iter().enumerate() {
        let at = format!("{} step {i} ({})", case.case, step.op);
        scripted.begin(step);
        *locked(&world.step) = world
            .home
            .expand(&serde_json::to_value(StepView::of(step)).unwrap());
        let want = world.home.expand(&step.result);
        let got = run_step(
            &world,
            &ctx,
            &clock,
            &step.op,
            &world.home.expand(&step.input),
            &want,
        );
        if got != want {
            problems.push(format!(
                "{at}: result recorded {want}, the Rust answered {got}"
            ));
        }
        for bound in scripted.enrich_bounds() {
            if bound != METADATA_FETCH_TIMEOUT {
                problems.push(format!(
                    "{at}: a store call was bounded at {bound:?}, not 15 s"
                ));
            }
        }
        if let Err(lines) = scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
    }
    let alive = locked(&world.threads)
        .iter()
        .filter(|t| !t.is_finished())
        .count();
    if !locked(&world.held).is_empty() || alive > 0 {
        problems.push(format!(
            "{}: the case ended with work still in flight",
            case.case
        ));
        locked(&world.held).clear();
    } else {
        join_all(&world);
    }
    problems
}

/// The parts of a step [`World::landing_reply`] reads, as JSON.
#[derive(serde::Serialize)]
struct StepView {
    rust: Vec<Value>,
    result: Value,
}

impl StepView {
    fn of(step: &common::GoldenStep) -> StepView {
        StepView {
            rust: step
                .rust
                .iter()
                .map(|c| json!({ "channel": c.channel, "args": c.args }))
                .collect(),
            result: step.result.clone(),
        }
    }
}

#[test]
fn every_enrich_case_does_what_the_typescript_did() {
    let (cases, manifest) = load_family_in(&golden_root(), "enrich");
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
    report("enrich", compared, manifest.floor);
}
