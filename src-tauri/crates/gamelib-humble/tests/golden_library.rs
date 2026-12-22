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
use gamelib_humble::action::{
    split_recorded, ActionError, ActionFuture, ActionOpened, ActionPost, ActionReplay, ActionReply,
    ActionReplyKind, HumbleActionTransport,
};
use gamelib_humble::ctx::{HumbleCtx, HumbleLog, Platform};
use gamelib_humble::dispatch;
use gamelib_humble::expiration_alerts::AlertKey;
use gamelib_humble::http::Replay;
use gamelib_humble::library::keys::{get_keys, get_sync_state};
use gamelib_humble::library::ownership::recompute_ownership;
use gamelib_humble::library::sync::{run_app_id_pass, sync_with, AppIdPass, SyncHooks, SyncStatus};
use gamelib_humble::secrets::{HumbleSecretSource, HumbleSlot};
use gamelib_humble::stores::{load_config, set_config_flag, set_username, ConfigFlag, HumbleStore};
use gamelib_humble::sync_fence::SyncFence;
use gamelib_humble::user::sign_in::{auth_state_value, note_signed_in};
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

/// A secret source holding the session cookie (or nothing), which a case can take away.
struct CookieSource(Mutex<Option<String>>);

impl HumbleSecretSource for CookieSource {
    fn get(&self, slot: HumbleSlot) -> Result<Option<String>, String> {
        Ok(match slot {
            HumbleSlot::Session => self.0.lock().unwrap().clone(),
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
    cookie: Arc<CookieSource>,
    /// The pass the last sync started and the case has not yet settled.
    pending: Option<AppIdPass>,
}

impl Rig {
    /// A rig over a recorded case, signed in with a cookie unless `cookie` is `None`.
    fn over(case: &str, cookie: bool, ts_only: &[&str]) -> Rig {
        Rig::over_dir(
            &fixtures().join("recorded/library").join(case),
            cookie,
            ts_only,
        )
    }

    /// A rig over a recording in `dir` (a case's own, or a copy a test altered).
    fn over_dir(dir: &Path, cookie: bool, ts_only: &[&str]) -> Rig {
        let (replay, action) =
            split_recorded(dir).unwrap_or_else(|e| panic!("recording {}: {e}", dir.display()));
        // 98.5-31: the recordings' later pages carry the previous page's result row in part `0`; this
        // app posts the initial state on every page (`98.5-HUMBLE-EVIDENCE-2.md`, class `state`).
        let action = action
            .with_library_part_zero(&gamelib_humble::adapter::library_action::library_part_zero());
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
        let source = Arc::new(CookieSource(Mutex::new(
            cookie.then(|| LIVE_COOKIE.to_string()),
        )));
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
        .with_secrets(source.clone());
        Rig {
            home,
            ctx,
            clock,
            emitter,
            hooks: Arc::new(RecordingHooks::default()),
            log,
            replay,
            action,
            cookie: source,
            pending: None,
        }
    }

    /// The session is gone from the secret store (the cached read is dropped with it).
    fn sign_out(&self) {
        *self.cookie.0.lock().unwrap() = None;
        self.ctx.secrets.invalidate(HumbleSlot::Session);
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

/// The TypeScript handlers took a bare machine name; the op takes it as `{ machineName }`.
fn machine_arg(args: &[Value]) -> [Value; 1] {
    [json!({ "machineName": args[0] })]
}

/// One op over the golden's recorded arguments; an op that errors fails the case.
async fn op_result(op: &str, args: &[Value], rig: &Rig, id: &str) -> Value {
    dispatch(op, args, &rig.ctx)
        .await
        .unwrap_or_else(|e| panic!("{id}: {op}: {e}"))
}

/// A transport that yields once at the open, then serves the recording: the stand-in for a webview that
/// takes time, so a second call can arrive while the first is still in flight.
struct YieldOnOpen(Arc<ActionReplay>);

impl HumbleActionTransport for YieldOnOpen {
    fn open(&self, page_url: String) -> ActionFuture<'_, ActionOpened> {
        Box::pin(async move {
            tokio::task::yield_now().await;
            self.0.open(page_url).await
        })
    }
    fn post(&self, post: ActionPost) -> ActionFuture<'_, ActionReply> {
        self.0.post(post)
    }
    fn close(&self, session_id: &str) -> bool {
        self.0.close(session_id)
    }
}

/// Removes `keyindex` from every key of one cached order, as the TypeScript harness's helper did.
fn drop_keyindex(rig: &Rig, gamekey: &str) {
    use gamelib_humble::stores::{load_library, put_library_entry};
    let entries = load_library(&rig.ctx).ok().expect("the library reads");
    let (_, entry) = entries
        .into_iter()
        .find(|(key, _)| key == gamekey)
        .expect("the order is cached");
    let Some(Json::Arr(items)) = entry.get("keys").cloned() else {
        panic!("an order has keys");
    };
    let stripped: Vec<Json> = items
        .into_iter()
        .map(|item| match item {
            Json::Obj(mut key) => {
                key.remove("keyindex");
                Json::Obj(key)
            }
            other => other,
        })
        .collect();
    let written = entry.with("keys", Json::Arr(stripped));
    put_library_entry(&rig.ctx, gamekey, &written, BASE_MS).expect("writes");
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
        | ("reveal-then-resync-carries-the-value-forward", 1)
        | ("steam-an-unanswered-title-is-cached-as-a-miss-and-not-asked-again", 1) => 60_000,
        ("sync-denied-403-starts-the-cooldown-then-blocks-then-lapses", 1) => 5 * 60_000,
        ("sync-denied-403-starts-the-cooldown-then-blocks-then-lapses", 2) => 11 * 60_000,
        _ => 0,
    }
}

const FENCED: &str = "sync-fenced-off-by-a-disconnect-commits-nothing";

/// The case whose TypeScript harness took the session away between the sync and the reveal (an unrecorded
/// harness step, like the clock advances).
const NO_CREDENTIALS: &str = "reveal-without-credentials-fails-before-the-write-ahead";

/// The calls a case may hold to be run here: every call the library goldens make.
const RUNNABLE: [&str; 19] = [
    "humbleSync",
    "humbleSync x3",
    "humbleGetKeys",
    "humbleGetSyncState",
    "settleAppIdPass",
    "seedSteamLibrary",
    "recomputeOwnership",
    "revealKey",
    "revealKey x2",
    "humbleGetRevealedKeyValue",
    "dropKeyindexFromTheCachedRow",
    "humbleMarkRedeemed",
    "humbleUndoRedeemed",
    "humbleGetClaimAnnotations",
    "humbleSetOwnershipOverride",
    "humbleClearOwnershipOverride",
    "humbleRecordGiftLinkOpened",
    "humbleGetGiftedAt",
    "humbleGetOwnershipOverrides",
];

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
        .all(|n| RUNNABLE.contains(&n.as_str()))
}

fn library_case_ids() -> Vec<String> {
    let mut ids: Vec<String> = fs::read_dir(fixtures().join("golden/library"))
        .expect("golden/library")
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".json") && n != "MANIFEST.json")
        .map(|n| n.trim_end_matches(".json").to_string())
        .collect();
    ids.sort();
    ids
}

/// How many action sessions the recording holds: each `POST /home/library` (no query: page one) is one
/// sync's session, and each `POST /home/library/<gamekey>` is one reveal's, opened on the key's own page.
fn recorded_session_opens(case: &Value) -> usize {
    case["requests"]
        .as_array()
        .expect("requests")
        .iter()
        .filter(|r| {
            r["method"] == "POST"
                && r["target"]
                    .as_str()
                    .is_some_and(|t| t == "/home/library" || t.starts_with("/home/library/"))
        })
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

    if id == FENCED {
        // The TypeScript's `env.onEvent`: a disconnect lands as the first progress push goes out.
        let fence = rig.ctx.sync_fence.clone();
        *rig.emitter.hook.lock().unwrap() = Some(Arc::new(move |channel: &str| {
            if channel == "humbleSyncProgress" {
                fence.invalidate();
            }
        }));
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
            "revealKey" => {
                if id == NO_CREDENTIALS {
                    rig.sign_out();
                }
                let (gamekey, machine_name) = (args[0].clone(), args[1].clone());
                let got = dispatch(
                    "humble_reveal_key",
                    &[json!({ "gamekey": gamekey, "machineName": machine_name })],
                    &rig.ctx,
                )
                .await;
                Some(got.unwrap_or_else(|e| panic!("{id}: humble_reveal_key: {e}")))
            }
            "revealKey x2" => {
                let one = [json!({ "gamekey": args[0], "machineName": args[1] })];
                // The recorded transport answers at once, so the first reveal would finish before the
                // second is polled. The real one takes a while: yield at the open so the two interleave.
                let slow = rig
                    .ctx
                    .clone()
                    .with_action(Arc::new(YieldOnOpen(rig.action.clone())));
                let (a, b) = tokio::join!(
                    dispatch("humble_reveal_key", &one, &slow),
                    dispatch("humble_reveal_key", &one, &slow),
                );
                Some(json!([a.expect("first reveal"), b.expect("second reveal")]))
            }
            "humbleGetRevealedKeyValue" => Some(
                dispatch("humble_get_revealed_key_value", args, &rig.ctx)
                    .await
                    .unwrap_or_else(|e| panic!("{id}: humble_get_revealed_key_value: {e}")),
            ),
            "dropKeyindexFromTheCachedRow" => {
                // The TypeScript harness's own helper: a pre-Phase-14 cached row has no `keyindex`.
                drop_keyindex(&rig, args[0].as_str().expect("a gamekey"));
                Some(Value::Null)
            }
            "humbleMarkRedeemed" => Some(op_result("humble_mark_redeemed", args, &rig, id).await),
            "humbleUndoRedeemed" => Some(op_result("humble_undo_redeemed", args, &rig, id).await),
            "humbleSetOwnershipOverride" => Some(
                op_result(
                    "humble_set_ownership_override",
                    &machine_arg(args),
                    &rig,
                    id,
                )
                .await,
            ),
            "humbleClearOwnershipOverride" => Some(
                op_result(
                    "humble_clear_ownership_override",
                    &machine_arg(args),
                    &rig,
                    id,
                )
                .await,
            ),
            "humbleRecordGiftLinkOpened" => Some(
                op_result(
                    "humble_record_gift_link_opened",
                    &machine_arg(args),
                    &rig,
                    id,
                )
                .await,
            ),
            "humbleGetGiftedAt" => Some(op_result("humble_get_gifted_at", &[], &rig, id).await),
            "humbleGetOwnershipOverrides" => {
                Some(op_result("humble_get_ownership_overrides", &[], &rig, id).await)
            }
            "humbleGetClaimAnnotations" => {
                Some(op_result("humble_get_claim_annotations", &[], &rig, id).await)
            }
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

/// Every golden this plan can run: the sync cases, the Steam cross-reference cases and the recompute case.
fn runnable_ids() -> Vec<String> {
    library_case_ids()
        .into_iter()
        .filter(|id| is_runnable(&golden(id)))
        .collect()
}

#[tokio::test(start_paused = true)]
async fn every_runnable_golden_replays() {
    let ids = runnable_ids();
    // A floor, so a renamed recording or a harness that skips everything cannot pass by running nothing.
    assert!(
        ids.len() >= 20,
        "only {} runnable goldens: {ids:?}",
        ids.len()
    );
    // Nothing is left for a later plan: every golden in the MANIFEST is run.
    assert_eq!(
        ids.len(),
        library_case_ids().len(),
        "a library golden holds a call this harness does not run"
    );
    for prefix in [
        "sync-",
        "steam-",
        "recompute-ownership-",
        "reveal-",
        "mark-redeemed-",
        "undo-redeemed-",
        "override-",
        "gift-link-",
        "claim-annotations-",
    ] {
        assert!(
            ids.iter().any(|id| id.starts_with(prefix)),
            "no runnable {prefix} case"
        );
    }
    for id in &ids {
        replay_case(id).await;
    }
}

#[test]
fn the_manifest_counts_every_library_golden() {
    let manifest: Value = serde_json::from_str(
        &fs::read_to_string(fixtures().join("golden/library/MANIFEST.json")).expect("MANIFEST"),
    )
    .expect("MANIFEST is JSON");
    let count = library_case_ids().len();
    assert_eq!(manifest["count"], json!(count));
    assert!(count >= manifest["floor"].as_u64().unwrap() as usize);
    // Every golden has its recording beside it.
    for id in library_case_ids() {
        assert!(
            fixtures()
                .join("recorded/library")
                .join(&id)
                .join("exchanges.json")
                .exists(),
            "{id} has no recording"
        );
    }
}

// ------------------------------------------------------------------------------------------------
// Rust-only cases
// ------------------------------------------------------------------------------------------------

fn state_events(events: &[Value]) -> Vec<Value> {
    events
        .iter()
        .filter(|e| e["channel"] == "humbleSyncStateChanged")
        .cloned()
        .collect()
}

/// An action transport that cancels the shutdown token as the first post goes out, then lets it through.
struct CancelOnPost {
    inner: Arc<ActionReplay>,
    shutdown: Shutdown,
}

impl HumbleActionTransport for CancelOnPost {
    fn open(&self, page_url: String) -> ActionFuture<'_, ActionOpened> {
        self.inner.open(page_url)
    }
    fn post(&self, post: ActionPost) -> ActionFuture<'_, ActionReply> {
        self.shutdown.token().cancel();
        self.inner.post(post)
    }
    fn close(&self, session_id: &str) -> bool {
        self.inner.close(session_id)
    }
}

#[tokio::test(start_paused = true)]
async fn an_open_that_lands_off_its_origin_is_failed_with_no_post_and_no_session() {
    // The recording holds a POST the TypeScript made (a 307 to the auth host); here the open itself lands
    // there, so no post is made and no session exists to close.
    let id = "sync-session-expired-by-a-redirect-to-the-auth-host";
    let mut rig = Rig::over(id, true, &["4"]);
    rig.action.script_open(ActionError::Redirected {
        host: "auth.humblebundle.com".to_string(),
    });
    assert_eq!(rig.sync().await, SyncStatus::Failed);
    assert_eq!((rig.action.opens(), rig.action.closes()), (0, 0));
    // The same renderer truth as the recorded redirect: the state push and nothing else, no file.
    assert_eq!(
        rig.emitter.take(),
        golden(id)["calls"][0]["events"].as_array().unwrap().clone()
    );
    assert!(rig.hooks.take().is_empty());
    assert!(rig.humble_files().is_empty());
    rig.replay.finish().expect("the discovery GETs were made");
    rig.action.finish().expect("no post was made");
    assert_no_secret_in(&rig, id);
}

/// The stored name a signed-in account carries in these tests.
const TEST_USER: &str = "fake-humble-user";

/// Seeds a signed-in config (the account the expiry tests flag), through the crate's own store functions.
fn seed_signed_in(rig: &Rig) {
    set_config_flag(&rig.ctx, ConfigFlag::IsLoggedIn, true).expect("writes isLoggedIn");
    set_username(&rig.ctx, TEST_USER).expect("writes the username");
}

/// The `humbleAuthState` events among `events`, and the rest in order.
fn split_auth_state(events: Vec<Value>) -> (Vec<Value>, Vec<Value>) {
    events
        .into_iter()
        .partition(|event| event["channel"] == "humbleAuthState")
}

#[tokio::test(start_paused = true)]
async fn a_signed_in_sync_redirected_off_origin_flags_the_session_expired_and_pushes_it() {
    // CR-01: the open lands on the auth host for an account whose config says signed in. The sync is
    // Failed as before, and now the session owner's flag latches and the renderer is told.
    let id = "sync-session-expired-by-a-redirect-to-the-auth-host";
    let mut rig = Rig::over(id, true, &["4"]);
    rig.action.script_open(ActionError::Redirected {
        host: "auth.humblebundle.com".to_string(),
    });
    seed_signed_in(&rig);
    let files_before = rig.humble_files();
    assert_eq!(rig.sync().await, SyncStatus::Failed);
    assert_eq!(
        load_config(&rig.ctx).ok().and_then(|c| c.expired),
        Some(true),
        "the expired flag latched"
    );
    let (auth, rest) = split_auth_state(rig.emitter.take());
    assert_eq!(
        auth,
        vec![json!({
            "channel": "humbleAuthState",
            "payload": auth_state_value(Some(TEST_USER), true),
        })],
        "exactly one display-safe push"
    );
    assert_eq!(
        rest,
        golden(id)["calls"][0]["events"].as_array().unwrap().clone()
    );
    assert_eq!((rig.action.opens(), rig.action.closes()), (0, 0));
    assert!(rig.hooks.take().is_empty());
    // Only the config file the test seeded: expiry rewrites no library or sync file (prohibition 1).
    assert_eq!(rig.humble_files(), files_before);
    assert!(rig.file("store_cache/humble_library.json").is_none());
    assert!(rig.file("store_cache/humble_sync.json").is_none());
    rig.replay.finish().expect("the discovery GETs were made");
    rig.action.finish().expect("no post was made");
    assert_no_secret_in(&rig, id);
}

#[tokio::test(start_paused = true)]
async fn a_signed_in_reveal_answered_401_rolls_back_flags_expired_and_pushes() {
    // CR-01 (reveal): a 401 on the post is a definitive failure, rolled back exactly as the golden records,
    // and the session it found unusable is flagged and pushed. Nothing is retried or re-posted.
    let id = "reveal-401-is-a-definitive-failure";
    let case = golden(id);
    let mut rig = Rig::over(id, true, &[]);
    seed_signed_in(&rig);
    assert_eq!(rig.sync().await, SyncStatus::Ok);
    rig.emitter.take();
    let args = case["calls"][1]["args"].as_array().unwrap().clone();
    let got = dispatch(
        "humble_reveal_key",
        &[json!({ "gamekey": args[0], "machineName": args[1] })],
        &rig.ctx,
    )
    .await
    .expect("the reveal answers");
    assert_eq!(got, case["calls"][1]["result"]);
    assert_eq!(
        rig.emitter.take(),
        vec![json!({
            "channel": "humbleAuthState",
            "payload": auth_state_value(Some(TEST_USER), true),
        })],
        "one humbleAuthState and no other event"
    );
    assert_eq!(
        load_config(&rig.ctx).ok().and_then(|c| c.expired),
        Some(true)
    );
    // The write-ahead stamp is rolled back to the golden's bytes, and the other files are unchanged.
    for (rel, file) in case["stateAfter"].as_object().unwrap() {
        assert_eq!(
            rig.file(rel).as_deref(),
            file["utf8"].as_str(),
            "{rel} bytes"
        );
    }
    rig.replay.finish().expect("the recorded GETs were made");
    rig.action
        .finish()
        .expect("the recorded post was made once");
    assert_eq!(rig.action.opens(), rig.action.closes());
    assert_no_secret_in(&rig, id);
}

/// A transport that lands a sign-in at the open, as one arriving while the hidden page loads would, then
/// answers the redirect: the verdict about the old session must not touch the fresh one.
struct SignInOnOpen {
    /// A clone of the rig's context: it shares the sign-in epoch with the one the sync runs on.
    ctx: HumbleCtx,
}

impl HumbleActionTransport for SignInOnOpen {
    fn open(&self, _page_url: String) -> ActionFuture<'_, ActionOpened> {
        Box::pin(async move {
            note_signed_in(&self.ctx);
            Err(ActionError::Redirected {
                host: "auth.humblebundle.com".to_string(),
            })
        })
    }
    fn post(&self, _post: ActionPost) -> ActionFuture<'_, ActionReply> {
        Box::pin(async { Err(ActionError::NoSession) })
    }
    fn close(&self, _session_id: &str) -> bool {
        false
    }
}

#[tokio::test(start_paused = true)]
async fn a_sign_in_that_lands_during_the_sync_leaves_the_fresh_session_unflagged() {
    let id = "sync-session-expired-by-a-redirect-to-the-auth-host";
    let mut rig = Rig::over(id, true, &["4"]);
    seed_signed_in(&rig);
    rig.ctx = rig.ctx.clone().with_action(Arc::new(SignInOnOpen {
        ctx: rig.ctx.clone(),
    }));
    assert_eq!(rig.sync().await, SyncStatus::Failed);
    assert_eq!(
        load_config(&rig.ctx).ok().and_then(|c| c.expired),
        None,
        "the fresh session is not flagged"
    );
    let (auth, _) = split_auth_state(rig.emitter.take());
    assert!(auth.is_empty(), "no humbleAuthState: {auth:?}");
    let log = rig.log.0.lock().unwrap();
    assert!(
        log.iter()
            .any(|line| line == "info Humble session expired (sync): stale"),
        "the stale verdict is logged: {log:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn an_already_latched_session_is_not_written_or_pushed_again() {
    let id = "sync-session-expired-by-a-redirect-to-the-auth-host";
    let mut rig = Rig::over(id, true, &["4"]);
    rig.action.script_open(ActionError::Redirected {
        host: "auth.humblebundle.com".to_string(),
    });
    seed_signed_in(&rig);
    set_config_flag(&rig.ctx, ConfigFlag::Expired, true).expect("latches");
    let before = rig.file("humble_store/config.json").expect("the config");
    assert_eq!(rig.sync().await, SyncStatus::Failed);
    assert_eq!(
        rig.file("humble_store/config.json").as_deref(),
        Some(before.as_str()),
        "no config byte changed"
    );
    let (auth, _) = split_auth_state(rig.emitter.take());
    assert!(auth.is_empty(), "no second push: {auth:?}");
    let log = rig.log.0.lock().unwrap();
    assert!(log
        .iter()
        .any(|line| line == "info Humble session expired (sync): unchanged"));
}

#[tokio::test(start_paused = true)]
async fn a_shutdown_at_the_first_post_writes_nothing_and_closes_the_session() {
    let id = "sync-fresh-three-pages";
    let mut rig = Rig::over(id, true, &[]);
    rig.ctx = rig.ctx.clone().with_action(Arc::new(CancelOnPost {
        inner: rig.action.clone(),
        shutdown: rig.ctx.shutdown.clone(),
    }));
    assert_eq!(rig.sync().await, SyncStatus::Failed);
    assert_eq!(rig.action.opens(), 1, "the session was opened");
    assert_eq!(rig.action.closes(), 1, "and closed on the shutdown path");
    assert!(rig.humble_files().is_empty(), "no partial write");
    assert!(rig.hooks.take().is_empty(), "no digest after a cancel");
    let events = rig.emitter.take();
    assert!(
        events
            .iter()
            .all(|e| e["channel"] == "humbleSyncStateChanged"),
        "no progress, no keys: {events:?}"
    );
    assert_eq!(state_events(&events).len(), 1);
    assert_no_secret_in(&rig, id);
}

#[tokio::test(start_paused = true)]
async fn a_shutdown_between_two_orders_keeps_whole_writes_and_no_sync_state() {
    let id = "sync-fresh-three-pages";
    let mut rig = Rig::over(id, true, &[]);
    let token = rig.ctx.shutdown.token();
    *rig.emitter.hook.lock().unwrap() = Some(Arc::new(move |channel: &str| {
        if channel == "humbleKeysUpdated" {
            token.cancel();
        }
    }));
    assert_eq!(rig.sync().await, SyncStatus::Failed);
    assert_eq!((rig.action.opens(), rig.action.closes()), (1, 1));
    // One order committed and no more: the library file is whole JSON with one entry, and there is no
    // sync record (the sync did not finish).
    let library = rig
        .file("store_cache/humble_library.json")
        .expect("one order landed");
    let parsed: Value = serde_json::from_str(&library).expect("a whole file, never half written");
    let orders = parsed
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| k.starts_with("fake-gamekey-"))
        .count();
    assert_eq!(orders, 1);
    assert!(rig.file("store_cache/humble_sync.json").is_none());
    assert!(rig.hooks.take().is_empty());
    assert_eq!(
        get_sync_state(&rig.ctx),
        json!({ "syncedAt": null, "syncError": "none" })
    );
}

#[tokio::test(start_paused = true)]
async fn a_second_sync_after_the_first_finished_leads_again_and_the_fence_stays_current() {
    let mut rig = Rig::over("sync-twice-reuses-the-cached-action-id", true, &[]);
    let fence: Arc<SyncFence> = rig.ctx.sync_fence.clone();
    let captured = fence.current();
    assert_eq!(rig.sync().await, SyncStatus::Ok);
    assert!(!fence.sync_running(), "the slot is free after a sync");
    rig.clock.0.fetch_add(60_000, Ordering::SeqCst);
    assert_eq!(rig.sync().await, SyncStatus::Ok);
    assert_eq!(
        fence.current(),
        captured,
        "a sync never moves the generation"
    );
}

#[tokio::test(start_paused = true)]
async fn the_digest_runs_before_the_app_id_pass_which_the_caller_drives() {
    let id = "steam-signed-in-resolves-the-exact-and-the-fuzzy-tier";
    let case = golden(id);
    let mut rig = Rig::over(id, true, &[]);
    rig.set_steam(true, &steam_games(&case));
    assert_eq!(rig.sync().await, SyncStatus::Ok);
    // The sync's reply did not wait for the pass: it is pending, the digest ran once, and no title has been
    // looked up yet.
    assert_eq!(rig.hooks.take().len(), 1);
    assert!(rig.file("store_cache/humble_steam_appid.json").is_none());
    let pass = rig.pending.take().expect("the sync started a pass");
    // A second pass cannot start while this one holds the slot.
    run_app_id_pass(&rig.ctx, pass).await;
    assert!(rig.file("store_cache/humble_steam_appid.json").is_some());
    rig.replay.finish().expect("the Steam searches were made");
}

#[tokio::test(start_paused = true)]
async fn the_ops_dispatch_to_the_same_library() {
    let id = "sync-without-credentials-fails-without-a-request";
    let rig = Rig::over(id, false, &[]);
    use gamelib_humble::OPS;
    for op in [
        "humble_get_keys",
        "humble_get_sync_state",
        "humble_recompute_ownership",
        "humble_sync",
    ] {
        assert!(OPS.contains(&op), "{op} is registered");
    }
    assert_eq!(
        dispatch("humble_sync", &[], &rig.ctx).await,
        Ok(json!({ "status": "failed" }))
    );
    assert_eq!(
        dispatch("humble_get_keys", &[], &rig.ctx).await,
        Ok(json!([]))
    );
    assert_eq!(
        dispatch("humble_get_sync_state", &[], &rig.ctx).await,
        Ok(json!({ "syncedAt": null, "syncError": "none" }))
    );
    assert_eq!(
        dispatch("humble_recompute_ownership", &[], &rig.ctx).await,
        Ok(Value::Null)
    );
    // An argument is refused with the fixed word, never echoed.
    assert_eq!(
        dispatch("humble_sync", &[json!("LIVE-SECRET")], &rig.ctx).await,
        Err("humble_sync:bad-args".to_string())
    );
    assert_eq!(rig.action.opens(), 0);
    rig.replay.finish().expect("no request was made");
}

// ------------------------------------------------------------------------------------------------
// The reveal (94-26): the route, C2, C4 and the write-ahead
// ------------------------------------------------------------------------------------------------

const REVEAL_OK: &str = "reveal-success-stores-the-value-and-flags-the-key-revealed";

fn reveal_args(gamekey: &str, machine_name: &str) -> [Value; 1] {
    [json!({ "gamekey": gamekey, "machineName": machine_name })]
}

/// A copy of a case's recording with the revealed key replaced by `key`, a value no fixture holds, so a
/// leak of it anywhere is unmistakable. Returns the home that keeps the copy alive, and its path.
fn recording_with_key(case: &str, key: &str) -> (FakeHome, PathBuf) {
    let home = FakeHome::new("humble-c4-recording-");
    let dir = home.root().join("recording");
    fs::create_dir_all(&dir).expect("creates the copy");
    let from = fixtures().join("recorded/library").join(case);
    for entry in fs::read_dir(&from).expect("the recording") {
        let entry = entry.expect("an entry");
        let text = fs::read(entry.path()).expect("reads");
        let altered = String::from_utf8_lossy(&text)
            .replace("\"key\":\"REDACTED\"", &format!("\"key\":\"{key}\""))
            .into_bytes();
        fs::write(dir.join(entry.file_name()), altered).expect("writes the copy");
    }
    (home, dir)
}

#[tokio::test(start_paused = true)]
async fn a_reveal_opens_one_session_on_the_orders_page_and_posts_once_through_the_action_transport()
{
    let mut rig = Rig::over(REVEAL_OK, true, &[]);
    assert_eq!(rig.sync().await, SyncStatus::Ok);
    assert_eq!((rig.action.opens(), rig.action.closes()), (1, 1));
    let outcome = dispatch(
        "humble_reveal_key",
        &reveal_args("fake-gamekey-0003", "other_steam"),
        &rig.ctx,
    )
    .await
    .expect("the op answers");
    assert_eq!(outcome["status"], "revealed");
    // One more session, opened on the real order-page address (94-23's carry-forward: a `content`
    // segment, then the id), and closed.
    assert_eq!((rig.action.opens(), rig.action.closes()), (2, 2));
    assert_eq!(
        rig.action.opened_urls()[1],
        "https://www.humblebundle.com/home/library/content/fake-gamekey-0003"
    );
    // The recorded GETs and posts were all consumed in order and nothing else was sent on either seam:
    // in particular no next-action request reached `Http` (it would be unmatched there).
    rig.replay.finish().expect("no stray request on Http");
    rig.action.finish().expect("exactly the recorded posts");
    assert_eq!(
        rig.action.exchange_count(),
        2,
        "the sync's post and the reveal's"
    );
}

#[tokio::test(start_paused = true)]
async fn an_owned_elsewhere_key_opens_no_session_and_makes_no_request() {
    let id = "reveal-owned-elsewhere-is-blocked-without-a-redeem-request";
    let case = golden(id);
    let mut rig = Rig::over(id, true, &[]);
    rig.set_steam(true, &steam_games(&case));
    assert_eq!(rig.sync().await, SyncStatus::Ok);
    let pass = rig
        .pending
        .take()
        .expect("the sync started the app-id pass");
    run_app_id_pass(&rig.ctx, pass).await;
    let keys = get_keys(&rig.ctx);
    let blocked = keys
        .as_array()
        .expect("keys")
        .iter()
        .find(|k| k["ownedElsewhere"] == true && k["state"] == "UNREVEALED")
        .expect("the pass flags an owned key");
    let (opens, urls) = (rig.action.opens(), rig.action.opened_urls().len());
    let outcome = dispatch(
        "humble_reveal_key",
        &reveal_args(
            blocked["gamekey"].as_str().unwrap(),
            blocked["machineName"].as_str().unwrap(),
        ),
        &rig.ctx,
    )
    .await
    .expect("the op answers");
    assert_eq!(outcome, json!({ "status": "owned_blocked" }));
    assert_eq!(rig.action.opens(), opens, "no session was opened");
    assert_eq!(rig.action.opened_urls().len(), urls);
    // Nothing recorded was left over and nothing unrecorded was sent, on either seam.
    rig.replay.finish().expect("no request was made for it");
    rig.action.finish().expect("no post was made for it");
    // The block is on the record: the audit trail names it, with no key value.
    let audit = rig
        .file("store_cache/humble_audit.json")
        .expect("the audit");
    assert!(audit.contains("\"event\": \"c2_block\""), "{audit}");
}

#[tokio::test(start_paused = true)]
async fn a_revealed_key_value_reaches_no_log_line_event_or_other_result() {
    const KEY: &str = "ZQ7K9-DISTINCT-KEY-4491";
    let (_keep, dir) = recording_with_key(REVEAL_OK, KEY);
    let mut rig = Rig::over_dir(&dir, true, &[]);
    assert_eq!(rig.sync().await, SyncStatus::Ok);

    // The reveal's own result and the explicit read are the only places the value may appear.
    let revealed = dispatch(
        "humble_reveal_key",
        &reveal_args("fake-gamekey-0003", "other_steam"),
        &rig.ctx,
    )
    .await
    .expect("the op answers");
    assert_eq!(revealed, json!({ "status": "revealed", "key": KEY }));
    let read = dispatch(
        "humble_get_revealed_key_value",
        &reveal_args("fake-gamekey-0003", "other_steam"),
        &rig.ctx,
    )
    .await
    .expect("the read answers");
    assert_eq!(read, json!(KEY));

    // Everything else a caller or the renderer can see: every pushed event (the sync's and the reveal's),
    // every log line, every other op's answer, and every Humble file but the library cache that holds the
    // value by design.
    let mut seen = String::new();
    seen.push_str(&Value::Array(rig.emitter.take()).to_string());
    seen.push_str(&rig.log.0.lock().unwrap().join("\n"));
    for op in [
        "humble_get_keys",
        "humble_get_sync_state",
        "humble_get_gifted_at",
        "humble_get_ownership_overrides",
    ] {
        seen.push_str(&dispatch(op, &[], &rig.ctx).await.expect(op).to_string());
    }
    for store in HumbleStore::ALL {
        if store != HumbleStore::Library {
            if let Some(text) = rig.file(&rel_of(store)) {
                seen.push_str(&text);
            }
        }
    }
    assert!(!seen.contains(KEY), "the key value leaked");
    // It is stored once, in the cache's internal field, and nowhere a push reads.
    let library = rig
        .file("store_cache/humble_library.json")
        .expect("the cache");
    assert_eq!(library.matches(KEY).count(), 1);
    assert!(library.contains(&format!("\"revealedKeyValue\": \"{KEY}\"")));
    assert_no_secret_in(&rig, "c4");
}

#[tokio::test(start_paused = true)]
async fn a_reveal_that_cannot_write_its_write_ahead_record_sends_nothing() {
    let mut rig = Rig::over(REVEAL_OK, true, &[]);
    assert_eq!(rig.sync().await, SyncStatus::Ok);
    // The audit file is one the host cannot read: the record before the post cannot be written.
    fs::write(rig.rel("store_cache/humble_audit.json"), b"{ not json").expect("seeds");
    let outcome = dispatch(
        "humble_reveal_key",
        &reveal_args("fake-gamekey-0003", "other_steam"),
        &rig.ctx,
    )
    .await
    .expect("the op answers");
    assert_eq!(outcome, json!({ "status": "failed" }));
    assert_eq!(rig.action.opens(), 1, "no session for the reveal");
    assert!(rig.file("store_cache/humble_revealed.json").is_none());
    assert_eq!(
        get_keys(&rig.ctx)[0]["state"],
        "UNREVEALED",
        "the key is still claimable"
    );
}

#[tokio::test(start_paused = true)]
async fn the_reveal_ops_refuse_a_bad_argument_with_a_fixed_word() {
    let rig = Rig::over(
        "sync-without-credentials-fails-without-a-request",
        false,
        &[],
    );
    use gamelib_humble::OPS;
    for op in [
        "humble_reveal_key",
        "humble_get_revealed_key_value",
        "humble_mark_redeemed",
        "humble_undo_redeemed",
        "humble_set_ownership_override",
        "humble_clear_ownership_override",
        "humble_record_gift_link_opened",
    ] {
        assert!(OPS.contains(&op), "{op} is registered");
        for bad in [
            vec![],
            vec![json!({ "gamekey": "SECRET-GK" })],
            vec![json!({ "gamekey": "a", "machineName": "b", "extra": "SECRET-X" })],
            vec![json!("SECRET-STRING")],
            vec![json!({ "gamekey": 1, "machineName": "b" })],
        ] {
            let error = dispatch(op, &bad, &rig.ctx).await.unwrap_err();
            assert_eq!(error, format!("{op}:bad-args"));
            assert!(!error.contains("SECRET"));
        }
    }
    // A key that is not cached is ineligible, and reading a value for it is null.
    assert_eq!(
        dispatch("humble_reveal_key", &reveal_args("none", "none"), &rig.ctx).await,
        Ok(json!({ "status": "ineligible" }))
    );
    assert_eq!(
        dispatch(
            "humble_get_revealed_key_value",
            &reveal_args("none", "none"),
            &rig.ctx
        )
        .await,
        Ok(Value::Null)
    );
    assert_eq!(rig.action.opens(), 0);
    // Mark and undo of a key that is not cached change nothing and write no file.
    assert_eq!(
        dispatch(
            "humble_mark_redeemed",
            &reveal_args("none", "none"),
            &rig.ctx
        )
        .await,
        Ok(json!({ "status": "ineligible" }))
    );
    assert_eq!(
        dispatch(
            "humble_undo_redeemed",
            &reveal_args("none", "none"),
            &rig.ctx
        )
        .await,
        Ok(Value::Null)
    );
    assert_eq!(
        dispatch("humble_get_claim_annotations", &[], &rig.ctx).await,
        Ok(json!({}))
    );
    assert_eq!(
        dispatch("humble_get_claim_annotations", &[json!("SECRET")], &rig.ctx).await,
        Err("humble_get_claim_annotations:bad-args".to_string())
    );
    // The override and gift-link ops refuse what is not a cached key, with no write and no push; a bad
    // argument is the fixed word.
    for op in [
        "humble_set_ownership_override",
        "humble_clear_ownership_override",
        "humble_record_gift_link_opened",
    ] {
        assert_eq!(
            dispatch(op, &[json!({ "machineName": "none" })], &rig.ctx).await,
            Ok(Value::Null),
            "{op}"
        );
        for bad in [json!({ "machineName": 1 }), json!("SECRET-NAME"), json!({})] {
            assert_eq!(
                dispatch(op, &[bad], &rig.ctx).await,
                Err(format!("{op}:bad-args"))
            );
        }
    }
    assert!(rig.emitter.take().is_empty());
    assert!(rig.humble_files().is_empty());
}

// ------------------------------------------------------------------------------------------------
// The cause class of a failed library fetch reaches the log (98.5-20, gap `test: 50`)
// ------------------------------------------------------------------------------------------------

/// A transport that opens through the recording but answers every post with a fixed reply.
struct FixedReply {
    inner: Arc<ActionReplay>,
    status: u16,
    body: &'static str,
}

impl HumbleActionTransport for FixedReply {
    fn open(&self, page_url: String) -> ActionFuture<'_, ActionOpened> {
        self.inner.open(page_url)
    }
    fn post(&self, _post: ActionPost) -> ActionFuture<'_, ActionReply> {
        let reply = ActionReply {
            status: self.status,
            body: self.body.to_string(),
            content_type: Some("text/html".to_string()),
            redirected: false,
            kind: ActionReplyKind::Basic,
        };
        Box::pin(async move { Ok(reply) })
    }
    fn close(&self, session_id: &str) -> bool {
        self.inner.close(session_id)
    }
}

/// A rig whose library post answers `status` with `body`, over the discovery GETs of a recorded case.
fn rig_answering(status: u16, body: &'static str) -> Rig {
    let dir = fixtures()
        .join("recorded/library")
        .join("sync-fresh-single-page-with-the-steam-session-signed-out");
    let (replay, action) = split_recorded(&dir).expect("the recording loads");
    let action = Arc::new(action);
    let transport = Arc::new(FixedReply {
        inner: action.clone(),
        status,
        body,
    });
    Rig::build(Arc::new(replay), action, Some(transport), true)
}

fn logged(rig: &Rig) -> Vec<String> {
    rig.log.0.lock().unwrap().clone()
}

#[tokio::test(start_paused = true)]
async fn a_500_on_page_one_names_its_class_page_and_masked_head_and_changes_nothing_else() {
    let mut rig = rig_answering(500, "Internal error, ref ABCDEFGHIJKLMNOP1234 try again");
    assert_eq!(rig.sync().await, SyncStatus::Failed);
    let lines = logged(&rig);
    let has = |needle: &str| lines.iter().any(|l| l.contains(needle));
    assert!(
        has("warn Humble sync: library fetch threw (transient), cache untouched: library action 500"),
        "{lines:?}"
    );
    assert!(
        has("warn Humble library: page 1 failed: library action 500"),
        "{lines:?}"
    );
    assert!(
        has("server error diagnostic status=500 bodyBytes=50 head=\"Internal error, ref <masked> try again\""),
        "{lines:?}"
    );
    assert!(!has("ABCDEFGHIJKLMNOP"), "{lines:?}");
    // The sync's own state is what it was before the log lines existed.
    assert_eq!(get_sync_state(&rig.ctx)["syncError"], "network");
    assert!(rig.humble_files().iter().all(|f| !f.contains("library")));
    assert_no_secret_in(&rig, "500-on-page-one");
}

#[tokio::test(start_paused = true)]
async fn a_403_still_logs_no_body_and_a_page_timeout_and_a_transport_word_name_themselves() {
    let mut rig = rig_answering(403, "<html>KEYLIKEVALUE0123456789</html>");
    assert_eq!(rig.sync().await, SyncStatus::Failed);
    let lines = logged(&rig);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("HTTP failure diagnostic status=403")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .all(|l| !l.contains("head=") && !l.contains("KEYLIKEVALUE")),
        "{lines:?}"
    );

    // The hidden window never reported a loaded page.
    let mut rig = Rig::over(
        "sync-fresh-single-page-with-the-steam-session-signed-out",
        true,
        &[],
    );
    rig.action.script_open(ActionError::PageTimeout);
    assert_eq!(rig.sync().await, SyncStatus::Failed);
    let lines = logged(&rig);
    assert!(
        lines.iter().any(|l| l.contains(
            "library fetch threw (transient), cache untouched: action failed: page-timeout"
        )),
        "{lines:?}"
    );
    assert_eq!(get_sync_state(&rig.ctx)["syncError"], "network");

    // A transport word reads the same way.
    let mut rig = Rig::over(
        "sync-fresh-single-page-with-the-steam-session-signed-out",
        true,
        &[],
    );
    rig.action.script_open(ActionError::Timeout);
    assert_eq!(rig.sync().await, SyncStatus::Failed);
    assert!(
        logged(&rig).iter().any(|l| l
            .contains("library fetch threw (transient), cache untouched: action failed: timeout")),
        "{:?}",
        logged(&rig)
    );
}

#[tokio::test(start_paused = true)]
async fn a_redeem_5xx_logs_counts_and_never_a_head() {
    use gamelib_humble::adapter::library_action::gate;
    use gamelib_humble::adapter::ServerCall;
    let rig = rig_answering(502, "AAAAA-BBBBB-CCCCC");
    let reply = ActionReply {
        status: 502,
        body: "AAAAA-BBBBB-CCCCC".to_string(),
        content_type: None,
        redirected: false,
        kind: ActionReplyKind::Basic,
    };
    assert!(gate(&rig.ctx, "redeem", ServerCall::RedeemAction, &reply).is_err());
    let lines = logged(&rig);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("redeem server error diagnostic status=502 bodyBytes=17")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .all(|l| !l.contains("head=") && !l.contains("AAAAA")),
        "{lines:?}"
    );
}
