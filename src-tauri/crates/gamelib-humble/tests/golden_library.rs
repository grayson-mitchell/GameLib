//! The Humble library sync, replayed against the TypeScript's recorded goldens (Phase 94, plan 25, D-06,
//! D-17, D-21).
//!
//! Each case under `golden/library/<case>.json` is `{input, calls, requests, stateAfter}`, with its recorded
//! wire beside it (`recorded/library/<case>/exchanges.json`). A case is split between the two seams the
//! way 94-23 split the adapter's: the GETs are served by a [`Replay`] on `ctx.http`, the Next-Action POSTs by
//! an [`ActionReplay`] on `ctx.action`, and one consumption log pins the order across both. What the
//! TypeScript recorded is never typed here:
//!
//! - every call's result, the three events it pushed (channel, payload and order), and the digest calls it
//!   made (the TypeScript's harness recorded `{keyCount, suppressNotifications}` instead of running the
//!   digest, and so does the [`SyncHooks`] recorder here);
//! - the final bytes of every Humble file (`stateAfter`), and the SET of Humble files on disk;
//! - the recorded requests (the replays fail a request that is not its recorded twin, and a recorded
//!   request never made), and the session truth: one action session per sync that reached the page, each
//!   closed (T-94-71).
//!
//! The Rust-only cases (an open that lands off its origin, a cancel at the first post and between two
//! orders, single flight over a fence, the fence invalidated mid-sync) run over the same recordings.
//!
//! The `advance` the TypeScript harness used between two syncs is not in a golden (a harness call, not
//! a recorded one), so the per-case table here restates it. A wrong entry fails on a `syncedAt`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use gamelib_core::clock::Clock;
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::shutdown::Shutdown;
use gamelib_humble::action::{split_recorded, ActionReplay, HumbleActionTransport};
use gamelib_humble::ctx::{HumbleCtx, HumbleLog, Platform};
use gamelib_humble::expiration_alerts::AlertKey;
use gamelib_humble::http::Replay;
use gamelib_humble::library::keys::{get_keys, get_sync_state};
use gamelib_humble::library::ownership::recompute_ownership;
use gamelib_humble::library::sync::{run_app_id_pass, sync_with, AppIdPass, SyncHooks, SyncStatus};
use gamelib_humble::secrets::{HumbleSecretSource, HumbleSlot};
use gamelib_humble::stores::HumbleStore;
use gamelib_store::host::StoreHost;
use gamelib_store::json::{Json, Obj};
use gamelib_store::table::row_for_key;
use gamelib_testutil::FakeHome;
use serde_json::{json, Value};

/// 2026-11-24T12:00:00Z, the instant the TypeScript harness pinned its clock to.
const BASE_MS: u64 = 1_795_521_600_000;

/// A cookie value no fixture contains: any log line that carries it is a leak (T-94-24).
const LIVE_COOKIE: &str = "ory_session_fake=LIVE-SECRET-COOKIE-VALUE";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn golden(id: &str) -> Value {
    let path = fixtures().join(format!("golden/library/{id}.json"));
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

// ------------------------------------------------------------------------------------------------
// The rig
// ------------------------------------------------------------------------------------------------

struct TestClock(AtomicU64);

impl Clock for TestClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

type EventHook = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Default)]
struct RecordingEmitter {
    events: Mutex<Vec<Value>>,
    hook: Mutex<Option<EventHook>>,
}

impl FrontendEmitter for RecordingEmitter {
    fn emit(&self, channel: &str, args: Vec<Value>) {
        assert_eq!(args.len(), 1, "{channel}: one payload");
        self.events
            .lock()
            .unwrap()
            .push(json!({ "channel": channel, "payload": args[0] }));
        let hook = self.hook.lock().unwrap().clone();
        if let Some(hook) = hook {
            hook(channel);
        }
    }
}

impl RecordingEmitter {
    fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *self.events.lock().unwrap())
    }
}

/// Records the digest call where the TypeScript's harness recorded it.
#[derive(Default)]
struct RecordingHooks(Mutex<Vec<Value>>);

impl SyncHooks for RecordingHooks {
    fn digest(&self, _ctx: &HumbleCtx, keys: &[AlertKey], suppress: bool) {
        self.0
            .lock()
            .unwrap()
            .push(json!({ "keyCount": keys.len(), "suppressNotifications": suppress }));
    }
}

impl RecordingHooks {
    fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

#[derive(Default)]
struct RecordingLog(Mutex<Vec<String>>);

impl HumbleLog for RecordingLog {
    fn info(&self, line: &str) {
        self.0.lock().unwrap().push(format!("info {line}"));
    }
    fn warn(&self, line: &str) {
        self.0.lock().unwrap().push(format!("warn {line}"));
    }
    fn error(&self, line: &str) {
        self.0.lock().unwrap().push(format!("error {line}"));
    }
}

/// A secret source holding the session cookie (or nothing).
struct CookieSource(Option<String>);

impl HumbleSecretSource for CookieSource {
    fn get(&self, slot: HumbleSlot) -> Result<Option<String>, String> {
        Ok(match slot {
            HumbleSlot::Session => self.0.clone(),
            _ => None,
        })
    }
    fn set(&self, _slot: HumbleSlot, _value: &str) -> Result<(), String> {
        Ok(())
    }
    fn delete(&self, _slot: HumbleSlot) -> Result<(), String> {
        Ok(())
    }
    fn available(&self) -> Result<bool, String> {
        Ok(true)
    }
}

struct Rig {
    home: FakeHome,
    ctx: HumbleCtx,
    clock: Arc<TestClock>,
    emitter: Arc<RecordingEmitter>,
    hooks: Arc<RecordingHooks>,
    log: Arc<RecordingLog>,
    replay: Arc<Replay>,
    action: Arc<ActionReplay>,
    /// The pass the last sync started and the case has not yet settled.
    pending: Option<AppIdPass>,
}

impl Rig {
    /// A rig over a recorded case, signed in with a cookie unless `cookie` is `None`.
    fn over(case: &str, cookie: bool, ts_only: &[&str]) -> Rig {
        let (replay, action) = split_recorded(&fixtures().join("recorded/library").join(case))
            .unwrap_or_else(|e| panic!("case {case}: {e}"));
        let action = if ts_only.is_empty() {
            action
        } else {
            action.with_ts_only(ts_only)
        };
        Rig::build(Arc::new(replay), Arc::new(action), None, cookie)
    }

    fn build(
        replay: Arc<Replay>,
        action: Arc<ActionReplay>,
        transport: Option<Arc<dyn HumbleActionTransport>>,
        cookie: bool,
    ) -> Rig {
        let home = FakeHome::new("humble-library-");
        let clock = Arc::new(TestClock(AtomicU64::new(BASE_MS)));
        let emitter = Arc::new(RecordingEmitter::default());
        let log = Arc::new(RecordingLog::default());
        let ctx = HumbleCtx::new(
            Arc::new(StoreHost::new()),
            home.root().to_path_buf(),
            clock.clone(),
            Platform::Mac,
            Shutdown::new(),
            replay.clone(),
        )
        .with_action(transport.unwrap_or_else(|| action.clone()))
        .with_emitter(emitter.clone())
        .with_log(log.clone())
        .with_secrets(Arc::new(CookieSource(
            cookie.then(|| LIVE_COOKIE.to_string()),
        )));
        Rig {
            home,
            ctx,
            clock,
            emitter,
            hooks: Arc::new(RecordingHooks::default()),
            log,
            replay,
            action,
            pending: None,
        }
    }

    fn set_steam(&self, logged_in: bool, games: &[(String, String)]) {
        let config = self
            .ctx
            .host
            .open_row(
                row_for_key("steam_store/config").expect("the steam config row"),
                self.home.root().join("steam_store").join("config.json"),
            )
            .expect("opens the steam config");
        config
            .set("isLoggedIn", Json::Bool(logged_in))
            .expect("writes");
        let library = self
            .ctx
            .host
            .open_row(
                row_for_key("store_cache/steam_library").expect("the steam library row"),
                self.home
                    .root()
                    .join("store_cache")
                    .join("steam_library.json"),
            )
            .expect("opens the steam library");
        let items: Vec<Json> = games
            .iter()
            .map(|(app_name, title)| {
                let mut obj = Obj::new();
                obj.insert_js("app_name", Json::Str(app_name.clone()));
                obj.insert_js("title", Json::Str(title.clone()));
                Json::Obj(obj)
            })
            .collect();
        library.set("games", Json::Arr(items)).expect("writes");
    }

    async fn sync(&mut self) -> SyncStatus {
        // A pass the case never settled frees its slot before the next sync.
        self.pending = None;
        let outcome = sync_with(&self.ctx, &*self.hooks).await;
        self.pending = outcome.app_id_pass;
        outcome.status
    }

    fn rel(&self, rel: &str) -> PathBuf {
        let mut path = self.home.root().to_path_buf();
        for part in rel.split('/') {
            path.push(part);
        }
        path
    }

    fn file(&self, rel: &str) -> Option<String> {
        fs::read_to_string(self.rel(rel)).ok()
    }

    /// The Humble files on disk, as the set of their relative names.
    fn humble_files(&self) -> BTreeSet<String> {
        HumbleStore::ALL
            .into_iter()
            .map(rel_of)
            .filter(|rel| self.rel(rel).exists())
            .collect()
    }
}

fn rel_of(store: HumbleStore) -> String {
    format!("{}/{}.json", store.dir(), store.name())
}

fn status_value(status: SyncStatus) -> Value {
    json!({ "status": status.word() })
}

fn steam_games(case: &Value) -> Vec<(String, String)> {
    case["input"]["steam"]["games"]
        .as_array()
        .map(|games| {
            games
                .iter()
                .map(|g| {
                    (
                        g["app_name"].as_str().unwrap().to_string(),
                        g["title"].as_str().unwrap().to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The `owned library` the recompute case seeds after its first sync: the game list the Steam goldens
/// share (the TypeScript harness's `OWNED`).
fn owned_games() -> Vec<(String, String)> {
    steam_games(&golden(
        "steam-signed-in-resolves-the-exact-and-the-fuzzy-tier",
    ))
}

/// The TypeScript harness's `env.advance(ms)` calls, restated: how far the clock moves before the nth
/// (0-based) `humbleSync` call of a case.
fn advance_before_sync(case: &str, nth: usize) -> u64 {
    match (case, nth) {
        ("sync-twice-reuses-the-cached-action-id", 1)
        | ("sync-network-failure-keeps-the-cache-and-records-a-network-error", 1)
        | ("sync-prunes-items-absent-from-the-fresh-library", 1)
        | ("steam-an-unanswered-title-is-cached-as-a-miss-and-not-asked-again", 1) => 60_000,
        ("sync-denied-403-starts-the-cooldown-then-blocks-then-lapses", 1) => 5 * 60_000,
        ("sync-denied-403-starts-the-cooldown-then-blocks-then-lapses", 2) => 11 * 60_000,
        _ => 0,
    }
}

/// The calls a case may hold for this plan to run it. A case with any other call (a reveal, a mark, an
/// override, a gift link) belongs to a later plan.
const RUNNABLE: [&str; 7] = [
    "humbleSync",
    "humbleSync x3",
    "humbleGetKeys",
    "humbleGetSyncState",
    "settleAppIdPass",
    "seedSteamLibrary",
    "recomputeOwnership",
];

/// A call that only reads annotations (a later plan's op): skipped, not run.
const SKIPPED: [&str; 1] = ["humbleGetClaimAnnotations"];

fn call_names(case: &Value) -> Vec<String> {
    case["calls"]
        .as_array()
        .expect("calls")
        .iter()
        .map(|c| c["name"].as_str().expect("a call name").to_string())
        .collect()
}

fn is_runnable(case: &Value) -> bool {
    call_names(case)
        .iter()
        .all(|n| RUNNABLE.contains(&n.as_str()) || SKIPPED.contains(&n.as_str()))
}

/// How many `POST /home/library` (no query: page one) the recording holds. Each is one action session.
fn recorded_session_opens(case: &Value) -> usize {
    case["requests"]
        .as_array()
        .expect("requests")
        .iter()
        .filter(|r| r["method"] == "POST" && r["target"] == "/home/library")
        .count()
}

fn assert_no_secret_in(rig: &Rig, id: &str) {
    for line in rig.log.0.lock().unwrap().iter() {
        for secret in [
            "LIVE-SECRET",
            "fake-gamekey",
            "humblebundle.com",
            "ory_session",
        ] {
            assert!(
                !line.contains(secret),
                "case {id}: a log line leaks {secret}: {line}"
            );
        }
    }
}

// ------------------------------------------------------------------------------------------------
// Replaying a golden
// ------------------------------------------------------------------------------------------------

/// Runs one golden case end to end and compares everything it recorded.
async fn replay_case(id: &str) {
    let case = golden(id);
    assert!(is_runnable(&case), "{id} is not runnable here");
    assert_eq!(case["input"]["seed"], json!({}), "{id}: no seeded state");
    let has_cookie = match case["input"]["cookie"].as_str() {
        Some("fake") => true,
        Some("none") => false,
        other => panic!("{id}: unknown cookie input {other:?}"),
    };
    let mut rig = Rig::over(id, has_cookie, &[]);
    if let Some(steam) = case["input"]["steam"].as_object() {
        rig.set_steam(
            steam["loggedIn"].as_bool().expect("loggedIn"),
            &steam_games(&case),
        );
    }

    let mut syncs = 0usize;
    for call in case["calls"].as_array().unwrap() {
        let name = call["name"].as_str().unwrap();
        let args = call["args"].as_array().unwrap();
        rig.emitter.take();
        rig.hooks.take();
        let got: Option<Value> = match name {
            "humbleSync" => {
                rig.clock
                    .0
                    .fetch_add(advance_before_sync(id, syncs), Ordering::SeqCst);
                syncs += 1;
                let status = rig.sync().await;
                Some(status_value(status))
            }
            "humbleSync x3" => {
                rig.pending = None;
                let (a, b, c) = tokio::join!(
                    sync_with(&rig.ctx, &*rig.hooks),
                    sync_with(&rig.ctx, &*rig.hooks),
                    sync_with(&rig.ctx, &*rig.hooks),
                );
                // One run led, two joined: only the leader may carry a pass.
                let leaders = [&a, &b, &c]
                    .iter()
                    .filter(|o| o.app_id_pass.is_some())
                    .count();
                assert!(leaders <= 1, "{id}: more than one pass");
                Some(json!([
                    status_value(a.status),
                    status_value(b.status),
                    status_value(c.status)
                ]))
            }
            "humbleGetKeys" => Some(get_keys(&rig.ctx)),
            "humbleGetSyncState" => Some(get_sync_state(&rig.ctx)),
            "settleAppIdPass" => {
                let pass = rig.pending.take().unwrap_or_else(|| {
                    panic!("{id}: settleAppIdPass with no pass started");
                });
                assert_eq!(
                    json!([pass.titles()]),
                    Value::Array(args.clone()),
                    "{id}: titles the pass looks at"
                );
                run_app_id_pass(&rig.ctx, pass).await;
                Some(Value::Null)
            }
            "seedSteamLibrary" => {
                rig.set_steam(true, &owned_games());
                Some(Value::Null)
            }
            "recomputeOwnership" => {
                recompute_ownership(&rig.ctx).expect("recompute writes");
                Some(Value::Null)
            }
            skipped if SKIPPED.contains(&skipped) => None,
            other => panic!("{id}: unknown call {other}"),
        };
        let Some(got) = got else { continue };
        assert_eq!(got, call["result"], "case {id}: {name} result");
        assert_eq!(
            Value::Array(rig.emitter.take()),
            call["events"],
            "case {id}: {name} events"
        );
        assert_eq!(
            Value::Array(rig.hooks.take()),
            call["expiryDigest"],
            "case {id}: {name} digest calls"
        );
    }

    // The final bytes of every Humble file, and the set of them.
    let after = case["stateAfter"].as_object().expect("stateAfter");
    let expected: BTreeSet<String> = after.keys().cloned().collect();
    assert_eq!(rig.humble_files(), expected, "case {id}: the Humble files");
    for (rel, file) in after {
        assert_eq!(
            rig.file(rel).as_deref(),
            file["utf8"].as_str(),
            "case {id}: {rel} bytes"
        );
    }

    // The recorded wire, and the session truth (T-94-71).
    if let Err(why) = rig.replay.finish() {
        panic!("case {id}: Http replay: {why}");
    }
    if let Err(why) = rig.action.finish() {
        panic!("case {id}: action replay: {why}");
    }
    assert_eq!(
        rig.action.opens(),
        recorded_session_opens(&case),
        "case {id}: one action session per sync that reached the page"
    );
    assert_eq!(
        rig.action.opens(),
        rig.action.closes(),
        "case {id}: every session closed"
    );
    assert_no_secret_in(&rig, id);
}

#[tokio::test(start_paused = true)]
async fn the_fresh_sync_of_three_pages_replays_the_golden() {
    replay_case("sync-fresh-three-pages").await;
}
