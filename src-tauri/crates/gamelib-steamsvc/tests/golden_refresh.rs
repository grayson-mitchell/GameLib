//! Replays `golden/refresh` (90-06, recorded from the TypeScript `refresh(deps)` and `rustRefresh.ts`) against
//! [`gamelib_steamsvc::refresh`] (90-13, SC1, P-02, D-17).
//!
//! The replay drives the Rust Refresh over scripted ports (`tests/common`): a [`SessionPolicy`] over a scripted CM,
//! a scripted keyring, a real `steam_store/config` row, a real `steam_metadata` store under a temp profile that
//! holds the case's seed files, and a scripted library owner. Each port asserts every call it receives against the
//! next recorded one (channel and arguments) and answers what the recording answered; a shared trace also pins the
//! order ACROSS the CM and the owner. Per case it then compares the `steamSyncStatus` emits, the answer the shim
//! receives, the `steam_metadata` file, the config document and the sign-in verdicts.
//!
//! Only `leg: "main"` calls are the Rust's. The recorded `backfill` leg is the TypeScript's own bridge launch-target
//! backfill (P-03, 95-11): the Rust runs it itself, through the [`BridgeBackfill`] port, after the apply and before
//! the terminal frame. This crate does not depend on the bridge crate, so the replay's port is [`ScriptedBackfill`]:
//! it records what the Refresh handed it (the lease and the app ids, which the recorded `steamcm_product_info` pins),
//! and stands in for the bridge crate's own `backfill_launch_targets` (replayed by that crate's `golden_launch_exe`)
//! by writing the `.bridge` sub-record the recording left. The replay asserts the call, its place in the order, and
//! that the Refresh's own `steam_metadata` update and the sub-record are both in the file ([`BACKFILL_DELTA`]).
//!
//! Three translations, each named where it is made: the oracle's fixed bridge allowlist and its `<HOME>`
//! spelling are normalised on the Rust's arguments; the two inputs-read cases inject the failing read; and the
//! `no-steamid` stub lease becomes the acquire reply it stands for.
//!
//! One case is replayed as a documented delta (quick 261204-nnh, `refresh/deltas.json`, the table
//! [`REFUSED_APPLY_DELTAS`]). The recordings stay as the TypeScript wrote them. The TypeScript wrote the Refresh's
//! `steam_metadata` updates before the library apply, so a refused apply left the updates in the file; the Rust
//! applies the library first, so a refused apply writes no `steam_metadata` entry. The replay expects the case's
//! seed metadata file by one rule, [`refused_apply_metadata`], stated once and applied to every case, never by
//! hand. `rustRefresh.ts` was deleted in 90-18, so the case is never re-recorded and `deltas.json` is the record
//! of how the Rust differs. The P-03 difference, [`BACKFILL_DELTA`] (95-11), is in the same file and is applied where the replay builds its expectation.
//!
//! Ten cases are replayed as documented one-shape deltas (quick 261205-402, `refresh/deltas.json`, the table
//! [`ONE_SHAPE_DELTAS`]). The TypeScript answered a Refresh that did not sync in one of three shapes: `exec: null`,
//! an exec object with the detail in `stderr`, or a rejection. The Rust answers every ending as an exec object, with
//! the reason word in `stderr`. The replay derives each expected answer from the recording by one rule,
//! [`one_shape_exec`], stated once and applied to every case, never by hand. The recordings stay as the TypeScript
//! wrote them.
//!
//! Thirteen cases are replayed as documented single-syncing deltas (quick 261206-kqw, `refresh/deltas.json`, the
//! table [`SINGLE_SYNCING_DELTAS`]). On a Mac Steam attempt that fell back to the CM path, the TypeScript emitted
//! `steamSyncStatus` `syncing` when the Mac attempt began and again when the CM attempt began. The Rust emits it at
//! most once per Refresh, and the CM attempt reuses the inputs the Mac attempt read. The replay derives each
//! expected emit list from the recording by one rule, [`single_syncing_emits`], stated once and applied to every
//! case, never by hand. The recordings stay as the TypeScript wrote them.

mod common;

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use common::*;
use gamelib_core::clock::Clock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_steamlib::reconcile::{ReconcileInput, ReconcileMode, ReconcileReply};
use gamelib_steamlib::refresh::{RefreshInput, RefreshReply};
use gamelib_steamsvc::ports::{
    BridgeBackfill, ConfigPort, Outcome, OwnerPort, PortFuture, SignInChange, SignInSink,
    TokenNotice,
};
use gamelib_steamsvc::refresh::{refresh, ExecResult, RefreshCall, RefreshDeps, RefreshHost};
use gamelib_steamsvc::refresh_inputs::{
    bridge_allowlist_seed_ids, build_refresh_inputs, snapshot_metadata, BridgeBottle, InputsError,
    RefreshRoots,
};
use gamelib_steamsvc::session::SessionPolicy;
use gamelib_steamsvc::token::CachedToken;
use gamelib_steamsvc::trigger::AuthTriggerState;
use gamelib_store::host::{Store, StoreHost};
use gamelib_store::json::{to_store_bytes, Json};
use serde_json::{json, Value};

/// Cases whose behaviour is not implemented yet.
const PENDING: &[&str] = &[];

/// The oracle's fixed allowlist (`SEED_IDS` of `steamSvcRefresh.oracle.test.ts`).
const ORACLE_ALLOWLIST: [&str; 2] = ["220", "730"];

/// The darwin cases the oracle ran with `GAMELIB_STEAM_MAC_PATH=off` (its `NOT_A_FALLBACK_ENV`): the golden does not
/// record the environment, so the replay's host flag is set by name.
const MAC_PATH_OFF: [&str; 5] = [
    "refresh--mac-steam-path-off",
    BACKFILL_DELTA,
    BACKFILL_FAILS_SOFT,
    "refresh--bottle-installed-map",
    "refresh--known-fix-mac32",
];

/// The one case the oracle ran as Apple silicon.
const APPLE_SILICON_CASE: &str = "refresh--known-fix-mac32";

/// The oracle failed every manifest scan in this case (`failScan.remaining = Infinity`).
const INPUTS_FAIL_ALWAYS: &str = "refresh--inputs-read-fails-sync-failed";
/// The oracle failed the first manifest scan in this case, so the Mac attempt fell back and the CM attempt read.
const INPUTS_FAIL_ONCE: &str = "refresh--mac-steam-fallback-inputs-read";

/// The oracle's stub lease whose client had no SteamID (no real lease has none).
const NO_STEAMID: &str = "refresh--no-steamid";

/// Cases with no Rust counterpart. A recorded stub lease with a SteamID and no Rust lease id exercised the
/// TypeScript's `leaseIdOf` guard; every lease the Rust session grants is a lease id, so the branch cannot be
/// reached. Its Rust-side sibling (an empty SteamID) is `refresh--no-steamid`.
const TS_ONLY: &[&str] = &["refresh--not-a-rust-lease"];

/// The dispatch origin that armed the grant, which the golden does not record (the oracle's `grant`).
fn origin_of(case: &Case) -> &'static str {
    match case.id.as_str() {
        "refresh--store-exit-acquires-user-refresh" => "steam-store-exit",
        "refresh--login-grant" => "steam-login",
        _ => "action-icons-refresh-button",
    }
}

/// The only case where the backfill's write to `steam_metadata` shows in the recorded file (P-03, 95-11): the
/// TypeScript ran the backfill before the apply, so its write made the Refresh's own update for that app stale and
/// the update (`metacritic_score`) was skipped, while the launch target landed. The Rust runs it after the apply, so
/// the update is applied and the recorded `.bridge.launchTarget` is kept beside it (`refresh/deltas.json`).
const BACKFILL_DELTA: &str = "refresh--bridge-bottle-backfill";

/// The case whose recorded backfill read failed (`reject`): the Refresh still synced, and no target was written.
const BACKFILL_FAILS_SOFT: &str = "refresh--bridge-bottle-backfill-fails-soft";

/// The bridge app id the replay forces into a Mac Steam attempt's inputs, to prove that path runs no backfill even
/// over a library that holds a bridge title (no recorded Mac Steam case holds one).
const MAC_FORCED_BRIDGE_ID: &str = "10";

/// The cases replayed against a documented difference from the recording (`refresh/deltas.json`): each recorded a
/// refused `steamlib_apply_refresh` after the TypeScript had already written the Refresh's `steam_metadata`
/// updates. The Rust applies the library first, so the file keeps its seed ([`refused_apply_metadata`]).
const REFUSED_APPLY_DELTAS: &[&str] = &["refresh--apply-throws-sync-failed"];

/// The quick task whose reasons in `refresh/deltas.json` name the refused-apply differences.
const REFUSED_APPLY_QUICK: &str = "261204-nnh";

/// The cases replayed against the one answer shape (`refresh/deltas.json`): each recorded a Refresh that did not
/// sync, so the TypeScript answered `exec: null`, an exec object with the bare detail, or a rejection. The Rust
/// answers an exec object with the reason word in `stderr` ([`one_shape_exec`]).
const ONE_SHAPE_DELTAS: &[&str] = &[
    "refresh--apply-throws-sync-failed",
    "refresh--deferred-no-grant-no-session",
    "refresh--inputs-read-fails-sync-failed",
    "refresh--mac-apply-failure-not-a-fallback",
    "refresh--mac-steam-no-grant-never-attempted",
    "refresh--no-steamid",
    "refresh--owned-apps-failed",
    "refresh--refused-client-not-ready",
    "refresh--refused-logon-rejected",
    "refresh--transport-failure",
];

/// The quick task whose reasons in `refresh/deltas.json` name the one-shape differences.
const ONE_SHAPE_QUICK: &str = "261205-402";

/// The cases replayed against the single `syncing` frame (`refresh/deltas.json`): each recorded a Mac Steam attempt
/// that fell back to the CM path, so the TypeScript emitted `syncing` twice. The Rust emits it once
/// ([`single_syncing_emits`]).
const SINGLE_SYNCING_DELTAS: &[&str] = &[
    "refresh--mac-steam-fallback-account-mismatch",
    "refresh--mac-steam-fallback-ambiguous-slot",
    "refresh--mac-steam-fallback-helper-failed",
    "refresh--mac-steam-fallback-helper-missing",
    "refresh--mac-steam-fallback-inputs-read",
    "refresh--mac-steam-fallback-not-logged-on",
    "refresh--mac-steam-fallback-not-macos",
    "refresh--mac-steam-fallback-other-kind",
    "refresh--mac-steam-fallback-parse",
    "refresh--mac-steam-fallback-pics-failed",
    "refresh--mac-steam-fallback-timeout",
    "refresh--mac-steam-fallback-transport",
    "refresh--mac-steam-fallback-without-reason",
];

/// The quick task whose reasons in `refresh/deltas.json` name the single-syncing differences.
const SINGLE_SYNCING_QUICK: &str = "261206-kqw";

/// The rule for the `syncing` frame (quick 261206-kqw): a Refresh emits `steamSyncStatus` `syncing` at most once. The
/// expected emits are the recorded ones with every `syncing` frame after the first removed. Every other frame stays,
/// in order. A recording that holds one `syncing` frame or none stands as it is.
fn single_syncing_emits(step: &Step) -> Vec<Value> {
    let mut seen = false;
    step.emits()
        .into_iter()
        .filter(|frame| {
            let is_syncing =
                frame["channel"] == "steamSyncStatus" && frame["args"][0]["status"] == "syncing";
            let keep = !(is_syncing && seen);
            seen |= is_syncing;
            keep
        })
        .collect()
}

/// The rule for the answer's shape (quick 261205-402). A recorded exec object whose `stderr` is empty synced, and
/// stands as it is. Every other ending answers `{stdout: "", stderr}`, where `stderr` is the reason word, followed by
/// `: ` and the detail when there is one. The word is the `reason` of the last `steamSyncStatus` frame when that
/// frame is `failed`, and `deferred` when it is `idle`. The detail is the recorded rejection text, or else the
/// recorded `stderr` with one leading JavaScript `Error: ` removed, or else there is none. A recording whose last
/// frame is neither is outside the rule, and panics.
fn one_shape_exec(id: &str, step: &Step) -> Value {
    let recorded = &step.result()["exec"];
    if recorded.is_object() && recorded["stderr"] == "" {
        return recorded.clone();
    }
    let emits = step.emits();
    let frame = &emits
        .last()
        .unwrap_or_else(|| panic!("{id}: a Refresh that did not sync emitted nothing"))["args"][0];
    let word = match frame["status"].as_str() {
        Some("failed") => frame["reason"]
            .as_str()
            .unwrap_or_else(|| panic!("{id}: a failed frame names no reason")),
        Some("idle") => "deferred",
        _ => panic!("{id}: the last frame {frame} is outside the one-shape rule"),
    };
    let detail = match recorded.get("rejected").and_then(Value::as_str) {
        Some(rejected) => Some(rejected.to_string()),
        None => recorded
            .get("stderr")
            .and_then(Value::as_str)
            .map(|stderr| stderr.strip_prefix("Error: ").unwrap_or(stderr).to_string()),
    };
    let stderr = match detail {
        Some(detail) if !detail.is_empty() => format!("{word}: {detail}"),
        _ => word.to_string(),
    };
    json!({ "stdout": "", "stderr": stderr })
}

/// The rule for a refused library apply (quick 261204-nnh): a Refresh whose `steamlib_apply_refresh` the owner
/// refused writes no `steam_metadata` entry, because the Rust applies the library before the metadata. So the
/// metadata file it leaves is the case's seed (`null` when the case seeded none). `None` for a case whose recorded
/// apply was not refused, whose recorded metadata file stands as it is.
fn refused_apply_metadata(case: &Case) -> Option<Value> {
    let refused = case
        .rust_calls()
        .iter()
        .any(|c| c["channel"] == "steamlib_apply_refresh" && c.get("reject").is_some());
    refused.then(|| case.seed_metadata().cloned().unwrap_or(Value::Null))
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn norm(text: &str) -> String {
    text.replace('\\', "/")
}

/// Every string of `value` with backslashes as slashes and the home spelled `<HOME>`, and the bundled bridge
/// allowlist spelled as the oracle's fixed pair.
fn canonical(value: &mut Value, home: &str, bundled: &Value) {
    match value {
        Value::String(s) => *s = norm(s).replace(home, "<HOME>"),
        Value::Array(items) => items.iter_mut().for_each(|v| canonical(v, home, bundled)),
        Value::Object(map) => {
            for (key, v) in map.iter_mut() {
                if key == "bridgeAllowlist" && v == bundled {
                    *v = json!(ORACLE_ALLOWLIST);
                } else {
                    canonical(v, home, bundled);
                }
            }
        }
        _ => {}
    }
}

/// The sign-in probe owner's half of a verdict, as `applySignInVerdict` writes it to the config document
/// (`expired` latches `credentialsMissing`, `healthy` clears it, `unknown` writes nothing), so the document a
/// step leaves is comparable to the recorded one. The policy only SENDS the verdict (golden/session pins the
/// same split).
struct OwnerSink {
    config: Arc<RecordingConfig>,
    changes: Mutex<Vec<SignInChange>>,
}

impl SignInSink for OwnerSink {
    fn changed(&self, change: SignInChange) {
        locked(&self.changes).push(change);
        let SignInChange::Verdict(outcome) = change else {
            return;
        };
        let set = self.config.get("credentialsMissing").is_some();
        match (outcome, set) {
            (Outcome::Expired, false) => {
                let _ = self.config.set("credentialsMissing", Json::Bool(true));
            }
            (Outcome::Healthy, true) => {
                let _ = self.config.delete("credentialsMissing");
            }
            _ => {}
        }
    }

    fn token_notice(&self, _notice: TokenNotice) {}
}

/// A clock stopped at the oracle's pinned time.
struct Fixed(u64);

impl Clock for Fixed {
    fn now_ms(&self) -> u64 {
        self.0
    }
}

// ---------------------------------------------------------------------------------------------
// The profile
// ---------------------------------------------------------------------------------------------

struct Profile {
    _dir: tempfile::TempDir,
    home: PathBuf,
    text: String,
}

impl Profile {
    fn new() -> Profile {
        let dir = tempfile::Builder::new()
            .prefix("gamelib-steamsvc-refresh-")
            .tempdir()
            .expect("temp dir standing in for HOME");
        let home = dir.path().to_path_buf();
        let text = home.to_string_lossy().into_owned();
        Profile {
            _dir: dir,
            home,
            text,
        }
    }

    /// `<HOME>` in a vdf value: a backslash home is doubled, as Steam escapes it.
    fn fill(&self, recorded: &str) -> String {
        recorded.replace("<HOME>", &self.text.replace('\\', "\\\\"))
    }

    fn path(&self, recorded: &str) -> String {
        recorded.replace("<HOME>", &self.text)
    }

    fn write_seed(&self, case: &Case) {
        for (relative, text) in case.seed_files() {
            let path = self.home.join(&relative);
            fs::create_dir_all(path.parent().expect("a seed file has a directory"))
                .expect("create a seed directory");
            fs::write(path, self.fill(&text)).expect("write a seed file");
        }
    }

    fn write_metadata(&self, seed: Option<&Value>) {
        let Some(seed) = seed else { return };
        let dir = self.home.join("store_cache");
        fs::create_dir_all(&dir).expect("create store_cache");
        fs::write(
            dir.join("steam_metadata.json"),
            to_store_bytes(&Json::from(seed.clone())),
        )
        .expect("write the metadata seed");
    }

    fn open_metadata(&self) -> Arc<Store> {
        StoreHost::new()
            .open_cache(&self.home.join("store_cache"), "steam_metadata")
            .expect("open steam_metadata")
    }

    fn metadata_file(&self) -> Value {
        fs::read(self.home.join("store_cache").join("steam_metadata.json"))
            .ok()
            .map(|bytes| serde_json::from_slice(&bytes).expect("the store file is JSON"))
            .unwrap_or(Value::Null)
    }

    fn known_fix_ctx(&self) -> Arc<KnownFixCtx> {
        let root = self.home.clone();
        let engine = EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(gamelib_core::clock::SystemClock),
            Platform::Mac,
            EnginePaths {
                app_folder: root.join("app"),
                user_data: root.join("app"),
                tools_path: root.join("app").join("tools"),
                user_home: root.clone(),
                temp: root.join("tmp"),
            },
            Shutdown::new(),
        );
        let mut ctx = KnownFixCtx::new(
            Arc::new(engine),
            Some(root.join("fixes").join("bundled")),
            "https://relay.test",
            "0",
        );
        ctx.paths.local = root.join("fixes").join("local");
        ctx.paths.fixes = root.join("fixes").join("remote");
        Arc::new(ctx)
    }
}

fn bridge_steamapps(profile: &Profile, name: &str) -> String {
    format!(
        "{}/Library/Application Support/CrossOver/Bottles/{name}/drive_c/Program Files (x86)/Steam/steamapps",
        profile.text
    )
}

/// The roots the shim will send, from the step `input` the oracle recorded.
fn call_of(input: &Value, profile: &Profile) -> RefreshCall {
    let bridge_bottles: Vec<BridgeBottle> = input["readyBridgeBottles"]
        .as_array()
        .expect("readyBridgeBottles")
        .iter()
        .map(|name| {
            let name = name.as_str().expect("a bottle name");
            BridgeBottle {
                name: name.to_string(),
                steamapps_dir: bridge_steamapps(profile, name),
            }
        })
        .collect();
    let by_app: BTreeMap<String, Option<String>> = input["bridgeSteamappsRoots"]
        .as_object()
        .expect("bridgeSteamappsRoots")
        .iter()
        .map(|(app, root)| (app.clone(), root.as_str().map(|r| profile.path(r))))
        .collect();
    RefreshCall {
        roots: RefreshRoots {
            steam_root: profile.path(input["nativeSteamRoot"].as_str().expect("nativeSteamRoot")),
            bottle_steamapps_root: input["bottleSteamappsRoot"]
                .as_str()
                .map(|r| profile.path(r)),
            bridge_bottles,
            bridge_root_by_app: Some(by_app),
        },
        in_flight: input["nativeInstallsInFlight"]
            .as_array()
            .expect("nativeInstallsInFlight")
            .iter()
            .filter_map(|id| id.as_str().map(str::to_string))
            .collect(),
    }
}

// ---------------------------------------------------------------------------------------------
// The scripted owner
// ---------------------------------------------------------------------------------------------

/// An [`OwnerPort`] that answers from the recorded `steamlib_*` entries. The library it holds is the owner's:
/// seeded from the recorded `previousGames` (or the ids the step names), and replaced by an apply's `upserts`, as
/// `Owner::apply_refresh` replaces it.
struct ScriptedOwner {
    queue: Mutex<VecDeque<Value>>,
    problems: Mutex<Vec<String>>,
    games: Mutex<Vec<Json>>,
    trace: CallTrace,
    map: Box<dyn Fn(Value) -> Value + Send + Sync>,
    /// The app ids the arch check was asked about.
    verified: Mutex<Vec<Vec<String>>>,
    /// The `steam_metadata` store the Refresh writes, when a test reads it at each owner call.
    metadata: Option<Arc<Store>>,
    /// Each owner call's channel with a copy of `steam_metadata` taken as the call arrived.
    seen: Mutex<Vec<(String, Value)>>,
}

impl ScriptedOwner {
    fn new(
        entries: Vec<Value>,
        games: Vec<Json>,
        trace: CallTrace,
        map: impl Fn(Value) -> Value + Send + Sync + 'static,
    ) -> ScriptedOwner {
        ScriptedOwner {
            queue: Mutex::new(entries.into()),
            problems: Mutex::new(Vec::new()),
            games: Mutex::new(games),
            trace,
            map: Box::new(map),
            verified: Mutex::new(Vec::new()),
            metadata: None,
            seen: Mutex::new(Vec::new()),
        }
    }

    /// Takes a copy of `store` at every owner call, for a test that reads what each call saw.
    fn with_metadata(mut self, store: Arc<Store>) -> ScriptedOwner {
        self.metadata = Some(store);
        self
    }

    fn take(&self, channel: &str, args: Value) -> Result<Value, String> {
        locked(&self.trace).push(channel.to_string());
        if let Some(store) = &self.metadata {
            locked(&self.seen).push((channel.to_string(), snapshot_metadata(store).to_value()));
        }
        let args = (self.map)(Value::Array(vec![args]));
        let next = locked(&self.queue).pop_front();
        let Some(next) = next else {
            locked(&self.problems).push(format!(
                "{channel}: the recording holds no further call, but the Rust made one"
            ));
            return Err(format!("scripted:{channel}:unrecorded"));
        };
        let want_channel = next["channel"].as_str().unwrap_or_default().to_string();
        if want_channel != channel || next["args"] != args {
            locked(&self.problems).push(format!(
                "{channel}: the next recorded call is {want_channel} with {}, the Rust made {channel} with {args}",
                next["args"]
            ));
            return Err(format!("scripted:{channel}:mismatch"));
        }
        match next.get("reject").and_then(Value::as_str) {
            Some(reject) => Err(reject.to_string()),
            None => Ok(next.get("reply").cloned().unwrap_or(Value::Null)),
        }
    }

    fn finish(&self) -> Result<(), Vec<String>> {
        let mut out = locked(&self.problems).clone();
        for left in locked(&self.queue).iter() {
            out.push(format!(
                "{}: recorded, but the Rust never made it",
                left["channel"].as_str().unwrap_or("<no channel>")
            ));
        }
        if out.is_empty() {
            Ok(())
        } else {
            Err(out)
        }
    }
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn json_list(value: &Value) -> Vec<Json> {
    value
        .as_array()
        .map(|items| items.iter().cloned().map(Json::from).collect())
        .unwrap_or_default()
}

/// The wire object a `steamlib_reconcile` call carries (the TypeScript's `reconcileCalls`).
fn reconcile_wire(input: &ReconcileInput) -> Value {
    let (mode, app_ids) = match &input.mode {
        ReconcileMode::Boot => ("boot", None),
        ReconcileMode::Focus => ("focus", None),
        ReconcileMode::RestoreLocal => ("restoreLocal", input.only.clone()),
        ReconcileMode::AfterRefresh { app_ids } => ("afterRefresh", Some(app_ids.clone())),
    };
    let mut wire = json!({
        "inFlight": input.in_flight,
        "bridgeAllowlist": input.bridge_allowlist,
        "roots": serde_json::to_value(&input.roots).expect("roots serialise"),
        "mode": mode,
    });
    if let Some(ids) = app_ids {
        wire["appIds"] = json!(ids);
    }
    wire
}

impl OwnerPort for ScriptedOwner {
    fn apply_refresh(&self, input: RefreshInput) -> Result<RefreshReply, String> {
        let wire = json!({
            "entries": input.entries.iter().map(Json::to_value).collect::<Vec<_>>(),
            "syncedAtMs": input.synced_at_ms,
        });
        let reply = self.take("steamlib_apply_refresh", wire)?;
        let upserts = json_list(&reply["upserts"]);
        *locked(&self.games) = upserts.clone();
        Ok(RefreshReply {
            rev: reply["rev"].as_u64().unwrap_or(0),
            upserts,
            removed: strings(&reply["removed"]),
            removed_in_use: strings(&reply["removedInUse"]),
            needs_reconcile: strings(&reply["needsReconcile"]),
        })
    }

    fn reconcile(&self, input: ReconcileInput) -> PortFuture<'_, ReconcileReply> {
        let reply = self.take("steamlib_reconcile", reconcile_wire(&input));
        Box::pin(async move {
            let reply = reply.unwrap_or(Value::Null);
            ReconcileReply {
                rev: reply["rev"].as_u64().unwrap_or(0),
                upserts: json_list(&reply["upserts"]),
                surfaced: strings(&reply["surfaced"]),
                flipped_native: strings(&reply["flippedNative"]),
                complete: reply["complete"].as_bool().unwrap_or(true),
                skipped: reply["skipped"].as_bool().unwrap_or(false),
                uninstalling: Vec::new(),
            }
        })
    }

    fn synced_at(&self) -> Option<u64> {
        None
    }

    fn game_ids(&self) -> Vec<String> {
        locked(&self.games)
            .iter()
            .filter_map(|g| gamelib_steamlib::entry::app_id_of(g).map(str::to_string))
            .collect()
    }

    fn games(&self) -> Vec<Json> {
        locked(&self.games).clone()
    }

    fn metadata_store(&self, _app_id: &str) -> Option<Json> {
        None
    }

    fn verify_flipped_native(&self, app_ids: Vec<String>) -> PortFuture<'_, ()> {
        locked(&self.verified).push(app_ids);
        Box::pin(async {})
    }
}

// ---------------------------------------------------------------------------------------------
// The bridge backfill port
// ---------------------------------------------------------------------------------------------

/// The scripted [`BridgeBackfill`] (95-11). It records the call into the shared trace (so the replay pins its place
/// in the order across the CM and the owner), keeps the lease and ids it was handed and a copy of `steam_metadata`
/// as the call arrived, and applies the recorded outcome of the TypeScript's backfill: the `.bridge` sub-record each
/// recorded app ended with, written under the app's key and nothing else. A recorded read that failed (`reject`)
/// leaves nothing to write, which is the fail-soft case.
struct ScriptedBackfill {
    trace: CallTrace,
    metadata: Arc<Store>,
    emitter: Arc<RecordingEmitter>,
    calls: Mutex<Vec<(u32, Vec<String>)>>,
    /// Whether a terminal `steamSyncStatus` frame (`idle` or `failed`) was already out as each call arrived.
    terminal_at_call: Mutex<Vec<bool>>,
    /// A copy of `steam_metadata` taken as each call arrived.
    seen: Mutex<Vec<Value>>,
    /// The lease and the app ids the recorded TypeScript backfill read PICS for, when the case recorded one.
    recorded_read: Option<(u32, Vec<String>)>,
    /// The `.bridge` sub-records the recorded backfill left, by app id.
    writes: Vec<(String, Value)>,
}

impl ScriptedBackfill {
    fn from_recording(
        step: &Step,
        trace: CallTrace,
        metadata: Arc<Store>,
        emitter: Arc<RecordingEmitter>,
    ) -> ScriptedBackfill {
        let leg = step
            .rust()
            .into_iter()
            .find(|e| e["leg"] == "backfill" && e["channel"] == "steamcm_product_info");
        let recorded_read = leg.as_ref().map(|e| {
            let lease = e["args"][0]["leaseId"]
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .expect("the recorded backfill read names its lease");
            let apps: Vec<String> = e["args"][0]["apps"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|n| n.as_u64().map(|n| n.to_string()))
                .collect();
            (lease, apps)
        });
        let writes = match (&leg, &recorded_read) {
            (Some(e), Some((_, apps))) if e.get("reject").is_none() => apps
                .iter()
                .filter_map(|id| {
                    step.result()["metadata"][id]
                        .get("bridge")
                        .map(|bridge| (id.clone(), bridge.clone()))
                })
                .collect(),
            _ => Vec::new(),
        };
        ScriptedBackfill {
            trace,
            metadata,
            emitter,
            calls: Mutex::new(Vec::new()),
            terminal_at_call: Mutex::new(Vec::new()),
            seen: Mutex::new(Vec::new()),
            recorded_read,
            writes,
        }
    }
}

impl BridgeBackfill for ScriptedBackfill {
    fn backfill(&self, lease_id: u32, app_ids: Vec<String>) -> PortFuture<'_, usize> {
        locked(&self.trace).push(BACKFILL_CALL.to_string());
        locked(&self.seen).push(snapshot_metadata(&self.metadata).to_value());
        let terminal = self.emitter.emits().iter().any(|frame| {
            matches!(
                frame["args"][0]["status"].as_str(),
                Some("idle") | Some("failed")
            )
        });
        locked(&self.terminal_at_call).push(terminal);
        locked(&self.calls).push((lease_id, app_ids));
        for (id, bridge) in &self.writes {
            self.metadata
                .set(&format!("{id}.bridge"), Json::from(bridge.clone()))
                .expect("the recorded .bridge sub-record is written");
        }
        let recorded = self.writes.len();
        Box::pin(async move { recorded })
    }
}

/// What [`ScriptedBackfill`] puts in the shared trace.
const BACKFILL_CALL: &str = "bridge_backfill";

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

/// The recorded `steamcm_refresh` call the Rust makes last, if the case reached one.
fn last_refresh_call(calls: &[Value]) -> Option<&Value> {
    calls
        .iter()
        .rev()
        .find(|c| c["channel"] == "steamcm_refresh")
}

/// The recorded main-leg calls, translated where the TypeScript's stub has no Rust counterpart.
fn script_of(case: &Case) -> Vec<Value> {
    let calls = case.rust_calls();
    if case.id != NO_STEAMID {
        return calls;
    }
    // The oracle held a stub lease with no SteamID and recorded no CM call for it. The Rust session answers the
    // acquire it stands for: a lease whose SteamID is empty, then the licence read, then the release at the end.
    let mut out = vec![
        json!({
            "channel": "steamcm_session_acquire",
            "args": [{ "refreshToken": "fake-refresh-token-0001", "reason": "user-refresh", "logonId": 0 }],
            "leg": "main",
            "reply": { "ok": true, "leaseId": 1, "steamId": "" }
        }),
        json!({
            "channel": "steamcm_licenses",
            "args": [{ "leaseId": 1 }],
            "leg": "main",
            "reply": { "ok": true, "result": [{ "package_id": 10 }] }
        }),
    ];
    out.extend(calls);
    out.push(json!({
        "channel": "steamcm_session_release",
        "args": [{ "leaseId": 1 }],
        "leg": "main",
        "reply": { "ok": true }
    }));
    out
}

fn is_cm(entry: &Value) -> bool {
    entry["channel"]
        .as_str()
        .is_some_and(|c| c.starts_with("steamcm_"))
}

/// What a TypeScript writer did to `steam_metadata` while the Refresh ran, read back from the recorded outcome:
/// an entry the file holds that is not the Refresh's update is the TypeScript one (it was skipped as stale).
fn ts_writes(case: &Case, call: &Value) -> Vec<(String, Value)> {
    let step = &case.steps()[0];
    let recorded = &step.result()["metadata"];
    let mut writes = Vec::new();
    if let Some(updates) = call["reply"]["result"]["metadataUpdates"].as_object() {
        for (id, update) in updates {
            let held = &recorded[id];
            if !held.is_null() && held != update && case.id != BACKFILL_DELTA {
                writes.push((id.clone(), held.clone()));
            }
        }
        if case.id == "refresh--metadata-rewritten-equal-still-applied" {
            // The same content written again as a new object: the compare is deep, so it is not stale.
            let id = updates.keys().next().expect("an update").clone();
            writes.push((id.clone(), call["args"][0]["metadata"][&id].clone()));
        }
    }
    writes
}

fn ts_write(store: &Store, id: &str, entry: &Value) {
    store
        .set(id, Json::from(entry.clone()))
        .expect("a TS write");
    store
        .set(
            &format!("__timestamp.{id}"),
            Json::Str(gamelib_info::cache_view::js_date_string(BASE_MS as i64)),
        )
        .expect("stamp a TS write");
}

/// How many times a Refresh reads its inputs (the ACF scans, the `steam_metadata` snapshot, the owner's library),
/// stated once (quick 261206-kqw). One read when the recorded script holds a `steamcm_refresh` call, and one when the
/// case is [`INPUTS_FAIL_ALWAYS`] (its read failed, and the Refresh answered `sync-failed`). A Mac Steam fallback
/// hands the CM attempt the inputs the Mac attempt read, so it reads once; [`INPUTS_FAIL_ONCE`] is the exception,
/// because the Mac attempt's own read failed and the CM attempt reads afresh, one more. A Refresh that deferred, was
/// refused or found no SteamID never reads.
fn expected_reads(id: &str, script: &[Value]) -> usize {
    let called = script.iter().any(|c| c["channel"] == "steamcm_refresh");
    usize::from(called || id == INPUTS_FAIL_ALWAYS) + usize::from(id == INPUTS_FAIL_ONCE)
}

async fn replay(case: &Case) -> Vec<String> {
    let id = case.id.as_str();
    let start = tokio::time::Instant::now();
    let mut problems = Vec::new();
    let steps = case.steps();
    assert_eq!(steps.len(), 1, "{id}: one Refresh per case");
    let step = &steps[0];
    if step.op() != "refresh" {
        return vec![format!(
            "{id}: an op the replay does not drive: {}",
            step.op()
        )];
    }

    let profile = Profile::new();
    profile.write_seed(case);
    profile.write_metadata(case.seed_metadata());
    let store = profile.open_metadata();
    let config = Arc::new(RecordingConfig::seeded(case.seed_config()));

    let bundled = json!(bridge_allowlist_seed_ids().expect("the bundled allowlist is valid"));
    let home = norm(&profile.text);
    let map = {
        let home = home.clone();
        let bundled = bundled.clone();
        move |mut v: Value| {
            canonical(&mut v, &home, &bundled);
            v
        }
    };

    let script = script_of(case);
    let trace: CallTrace = Arc::new(Mutex::new(Vec::new()));
    let cm_entries: Vec<Value> = script.iter().filter(|e| is_cm(e)).cloned().collect();
    let owner_entries: Vec<Value> = script.iter().filter(|e| !is_cm(e)).cloned().collect();
    let cm = Arc::new(
        ScriptedCm::new(cm_entries)
            .with_arg_map(map.clone())
            .with_trace(Arc::clone(&trace)),
    );

    // The owner's library: what the Rust sent as `previousGames`, or the ids the step names.
    let games: Vec<Json> = match last_refresh_call(&script) {
        Some(call) => json_list(&call["args"][0]["previousGames"]),
        None => step.input()["libraryAppIds"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|id| Json::from(json!({ "app_name": id })))
            .collect(),
    };
    let owner = Arc::new(ScriptedOwner::new(
        owner_entries,
        games,
        Arc::clone(&trace),
        map,
    ));

    let keyring = if id == NO_STEAMID {
        // The stub lease the oracle held read no token; the acquire it stands for does.
        vec![
            json!({ "op": "get", "slot": TOKEN_SLOT, "atMs": 0, "reply": "fake-refresh-token-0001" }),
        ]
    } else {
        case.keyring_calls()
    };
    let source = Arc::new(ScriptedTokenSource::new(keyring, start));
    let trigger = Arc::new(AuthTriggerState::new());
    let sink = Arc::new(OwnerSink {
        config: config.clone(),
        changes: Mutex::new(Vec::new()),
    });
    let policy = Arc::new(SessionPolicy::new(
        cm.clone(),
        config.clone(),
        Arc::new(CachedToken::new(source.clone(), Arc::new(Fixed(BASE_MS)))),
        trigger.clone(),
        sink.clone(),
    ));
    let emitter = Arc::new(RecordingEmitter::new());
    let backfill = Arc::new(ScriptedBackfill::from_recording(
        step,
        Arc::clone(&trace),
        store.clone(),
        emitter.clone(),
    ));

    let is_mac = case.platform() == "darwin";
    let host = RefreshHost {
        is_mac,
        apple_silicon: id == APPLE_SILICON_CASE,
        mac_path_enabled: is_mac && !MAC_PATH_OFF.contains(&id),
        helper_path: Some(profile.path("<HOME>/bin/steam-bridge-helper")),
        known_fix: profile.known_fix_ctx(),
    };
    let mut deps = RefreshDeps::new(
        policy,
        trigger.clone(),
        cm.clone(),
        owner.clone(),
        emitter.clone(),
        backfill.clone(),
        store.clone(),
        Arc::new(Fixed(BASE_MS)),
        Shutdown::new(),
        host,
    );
    // The Mac Steam path holds no lease, so it runs no backfill (95-11, P-03). No recorded Mac Steam case holds a
    // bridge title, so a case whose last (only) `steamcm_refresh` was a Mac Steam call has one injected into the
    // inputs the Refresh computed: the call's arguments are untouched, and the check below demands no backfill call.
    let mac_source = last_refresh_call(&script)
        .is_some_and(|call| call["args"][0]["source"]["kind"] == "macSteam");
    // Every case reads its inputs through one counting builder (quick 261206-kqw): the count is pinned below.
    let reads = Arc::new(Mutex::new(0usize));
    {
        let reads = Arc::clone(&reads);
        let always = id == INPUTS_FAIL_ALWAYS;
        let once = id == INPUTS_FAIL_ONCE;
        deps = deps.with_inputs_builder(Arc::new(move |roots, metadata, previous, host| {
            let mut n = locked(&reads);
            *n += 1;
            // The oracle scripted the manifest scan to reject. The Rust read is a file read that cannot be made
            // to fail on demand, so the builder fails the same calls.
            if always || (once && *n == 1) {
                // Any InputsError stands in for the scripted scan rejection.
                return Err(InputsError::Allowlist);
            }
            let (body, mut bridge_ids) = build_refresh_inputs(roots, metadata, previous, host)?;
            if mac_source {
                bridge_ids = vec![MAC_FORCED_BRIDGE_ID.to_string()];
            }
            Ok((body, bridge_ids))
        }));
    }

    // A TypeScript writer landing while the CM call is in flight.
    if let Some(call) = last_refresh_call(&script) {
        let refresh_calls = script
            .iter()
            .filter(|c| c["channel"] == "steamcm_refresh")
            .count();
        if refresh_calls == 1 {
            let writes = ts_writes(case, call);
            if !writes.is_empty() {
                let store = store.clone();
                cm.before_reply("steamcm_refresh", move || {
                    for (id, entry) in &writes {
                        ts_write(&store, id, entry);
                    }
                });
            }
        }
    }

    // The dispatch that armed the grant (the golden records only what it caused).
    if script[0]["channel"] != "steamcm_session_acquire_open" {
        trigger.note_refresh_trigger(None, Some(origin_of(case)));
    }

    let outcome = refresh(&deps, call_of(step.input(), &profile)).await;
    let at = format!("{id} step 0");

    // How often the Refresh read its inputs (quick 261206-kqw). The recordings do not record reads, so this is a
    // Rust-side pin, not a difference from a recording.
    let read_count = *locked(&reads);
    let want_reads = expected_reads(id, &script);
    if read_count != want_reads {
        problems.push(format!(
            "{at}: the inputs were read {read_count} times, expected {want_reads}"
        ));
    }

    // The answer the shim receives, in the one shape (the 261205-402 delta, `refresh/deltas.json`).
    let got = serde_json::to_value(&outcome.exec).expect("exec serialises");
    if id == INPUTS_FAIL_ALWAYS {
        // The inputs-read text is the transport's in the TypeScript; the Rust wording is its own.
        let detail = got["stderr"]
            .as_str()
            .and_then(|stderr| stderr.strip_prefix("sync-failed: "));
        if got["stdout"] != "" || detail.is_none_or(str::is_empty) {
            problems.push(format!(
                "{at}: the exec was {got}, expected an empty stdout and `sync-failed: <detail>`"
            ));
        }
    } else {
        let want = one_shape_exec(id, step);
        if got != want {
            problems.push(format!(
                "{at}: the exec was {got}, the one-shape rule over the recording says {want}"
            ));
        }
    }

    // The bridge launch-target backfill (95-11, P-03): one call, on the Refresh's own lease, over the keys of the
    // bridge install map the Refresh sent, and only when the CM path applied the library. The Mac Steam path holds
    // no lease and makes none, even over a bridge title (`mac_source` injected one).
    let recorded_backfill = step.rust().iter().any(|entry| entry["leg"] == "backfill");
    let sent = last_refresh_call(&script);
    let on_cm_lease = sent.is_some_and(|call| call["args"][0]["source"]["kind"] == "cm");
    let applied = script
        .iter()
        .any(|e| e["channel"] == "steamlib_apply_refresh" && e.get("reject").is_none());
    let sent_ids: Vec<String> = sent
        .and_then(|call| call["args"][0]["installState"]["bridge"].as_object())
        .map(|map| map.keys().cloned().collect())
        .unwrap_or_default();
    let lease = sent
        .and_then(|call| call["args"][0]["source"]["leaseId"].as_u64())
        .and_then(|n| u32::try_from(n).ok());
    let want_backfill = on_cm_lease && applied && !sent_ids.is_empty();
    let backfill_calls = locked(&backfill.calls).clone();
    let want_calls: Vec<(u32, Vec<String>)> = match (want_backfill, lease) {
        (true, Some(lease)) => vec![(lease, sent_ids.clone())],
        _ => Vec::new(),
    };
    if backfill_calls != want_calls {
        problems.push(format!(
            "{at}: the backfill was called with {backfill_calls:?}, expected {want_calls:?}"
        ));
    }
    if locked(&backfill.terminal_at_call).iter().any(|out| *out) {
        problems.push(format!(
            "{at}: the backfill ran after the Refresh's terminal steamSyncStatus frame"
        ));
    }
    if recorded_backfill != (id == BACKFILL_DELTA || id == BACKFILL_FAILS_SOFT) {
        problems.push(format!(
            "{at}: only the two backfill cases hold a backfill leg"
        ));
    }
    // The recorded TypeScript read PICS for the same lease and the same apps the Rust handed its port.
    if let Some(read) = &backfill.recorded_read {
        if backfill_calls.first() != Some(read) {
            problems.push(format!(
                "{at}: the recorded backfill read {read:?}, the Rust handed the port {backfill_calls:?}"
            ));
        }
    }

    // The `steamSyncStatus` pushes.
    // One `syncing` per Refresh (the 261206-kqw delta, `refresh/deltas.json`).
    let want_emits = single_syncing_emits(step);
    if emitter.emits() != want_emits {
        problems.push(format!(
            "{at}: the emits were {:?}, the recording under the single-syncing rule says {want_emits:?}",
            emitter.emits()
        ));
    }

    // The `steam_metadata` file. A refused apply leaves the seed (the 261204-nnh delta, `refresh/deltas.json`).
    // The backfill runs after the apply (the P-03 delta, 95-11): the Refresh's update for that app is applied
    // instead of skipped, and the recorded `.bridge` sub-record is kept beside it.
    let mut want_metadata =
        refused_apply_metadata(case).unwrap_or_else(|| step.result()["metadata"].clone());
    if id == BACKFILL_DELTA {
        if let Some(call) = last_refresh_call(&script) {
            if let Some(updates) = call["reply"]["result"]["metadataUpdates"].as_object() {
                for (app, update) in updates {
                    let bridge = want_metadata[app].get("bridge").cloned();
                    want_metadata[app] = update.clone();
                    if let Some(bridge) = bridge {
                        want_metadata[app]["bridge"] = bridge;
                    }
                }
            }
        }
        // The update was already in the file when the backfill ran, and the backfill added only `.bridge`.
        let at_call = locked(&backfill.seen)
            .first()
            .cloned()
            .unwrap_or(Value::Null);
        if at_call["10"]["metacritic_score"] != 99 || !at_call["10"]["bridge"].is_null() {
            problems.push(format!(
                "{at}: the backfill ran before the apply (steam_metadata held {} as it was called)",
                at_call["10"]
            ));
        }
    }
    if profile.metadata_file() != want_metadata {
        problems.push(format!(
            "{at}: the metadata file was {}, expected {want_metadata}",
            profile.metadata_file()
        ));
    }

    // The config document and the sign-in verdicts.
    // `wineVersion` is the TypeScript bottle resolver's own write while it resolved the roots (the shim's part, P-04),
    // not the Refresh's.
    let mut want_config = step.config().cloned();
    if let Some(Value::Object(map)) = want_config.as_mut() {
        map.remove("wineVersion");
    }
    let document = config.document();
    if document != want_config {
        problems.push(format!(
            "{at}: the config document was {document:?}, the recording says {want_config:?}"
        ));
    }
    let want_changes: Vec<_> = step
        .outcomes()
        .iter()
        .filter_map(outcome_to_change)
        .collect();
    // A granted acquire also sends the `healthy` verdict (golden/session pins it); the refresh recorder did not
    // capture that one, so only the verdicts a refusal sends (`expired`) are compared here.
    let got_changes: Vec<_> = locked(&sink.changes)
        .clone()
        .into_iter()
        .filter(|c| *c != SignInChange::Verdict(Outcome::Healthy))
        .collect();
    if got_changes != want_changes {
        problems.push(format!(
            "{at}: the verdicts were {got_changes:?}, the recording says {want_changes:?}"
        ));
    }

    // The order of every call, across the CM and the owner.
    let mut want_trace: Vec<String> = script
        .iter()
        .map(|e| e["channel"].as_str().unwrap_or_default().to_string())
        .collect();
    if want_backfill {
        // After the apply and any reconcile, and before the lease is released.
        let at = want_trace
            .iter()
            .rposition(|c| c == "steamcm_session_release")
            .unwrap_or(want_trace.len());
        want_trace.insert(at, BACKFILL_CALL.to_string());
    }
    if *locked(&trace) != want_trace {
        problems.push(format!(
            "{at}: the calls were {:?}, the recording says {want_trace:?}",
            locked(&trace)
        ));
    }
    // The deferral asks for an open session only, never a logon, and restores the local library once.
    if id == "refresh--deferred-no-grant-no-session" {
        let want = ["steamcm_session_acquire_open", "steamlib_reconcile"];
        if *locked(&trace) != want || script[1]["args"][0]["mode"] != "restoreLocal" {
            problems.push(format!(
                "{at}: the deferral made {:?}, expected one open-session probe and one restoreLocal reconcile",
                locked(&trace)
            ));
        }
    }
    // The arch check runs for what a reconcile flipped, on macOS only; no recorded reply flipped anything.
    let flipped: usize = script
        .iter()
        .map(|e| strings(&e["reply"]["flippedNative"]).len())
        .sum();
    let verified = locked(&owner.verified).clone();
    if (flipped == 0) != verified.is_empty() {
        problems.push(format!(
            "{at}: the arch check ran over {verified:?}, the recording flipped {flipped}"
        ));
    }
    if let Err(left) = cm.finish() {
        problems.extend(left.into_iter().map(|p| format!("{id}: {p}")));
    }
    if let Err(left) = owner.finish() {
        problems.extend(left.into_iter().map(|p| format!("{id}: {p}")));
    }
    if let Err(left) = source.finish() {
        problems.extend(left.into_iter().map(|p| format!("{id}: {p}")));
    }
    problems
}

#[tokio::test(start_paused = true)]
async fn refresh_replays_what_the_typescript_recorded() {
    let (cases, manifest) = load_family("refresh").expect("golden/refresh loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    let mut ts_only = 0;
    for case in &cases {
        assert_eq!(case.family(), "refresh");
        if PENDING.contains(&case.id.as_str()) {
            continue;
        }
        if TS_ONLY.contains(&case.id.as_str()) {
            ts_only += 1;
            continue;
        }
        problems.extend(replay(case).await);
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(
        compared + ts_only + PENDING.len(),
        manifest.count,
        "every manifest case ran, is TypeScript-only or is pending"
    );
    report(&format!(
        "golden refresh: compared {compared} floor {}",
        manifest.floor
    ));
}

#[test]
fn every_named_case_is_in_the_family() {
    let (cases, _) = load_family("refresh").expect("golden/refresh loads");
    for name in PENDING.iter().chain(TS_ONLY).chain(&MAC_PATH_OFF) {
        assert!(cases.iter().any(|c| c.id == *name), "{name}");
    }
}

#[test]
fn the_documented_deltas_are_exactly_the_cases_the_rules_change() {
    let text = fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(GOLDEN_ROOT)
            .join("refresh")
            .join("deltas.json"),
    )
    .expect("refresh/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut keys: Vec<&str> = deltas.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut all: Vec<&str> = REFUSED_APPLY_DELTAS
        .iter()
        .chain(ONE_SHAPE_DELTAS)
        .chain(SINGLE_SYNCING_DELTAS)
        .chain(&[BACKFILL_DELTA])
        .copied()
        .collect();
    all.sort_unstable();
    all.dedup();
    assert_eq!(keys, all, "deltas.json names the replay's delta cases");
    let mut wanted: Vec<&str> = REFUSED_APPLY_DELTAS.to_vec();
    wanted.sort_unstable();

    // Not vacuous: the rule changes exactly the delta cases, so each one's recorded metadata file differs from
    // what the replay expects, and every other case the rule applies to already recorded its seed.
    let (cases, _) = load_family("refresh").expect("golden/refresh loads");
    let mut changed: Vec<&str> = Vec::new();
    for case in &cases {
        let Some(expected) = refused_apply_metadata(case) else {
            continue;
        };
        // The seed is the exact state before the apply: no TypeScript write is injected into such a case.
        if let Some(call) = last_refresh_call(&case.rust_calls()) {
            assert!(
                ts_writes(case, call).is_empty(),
                "{}: a refused-apply case injects a TypeScript write",
                case.id
            );
        }
        if case.steps()[0].result()["metadata"] != expected {
            changed.push(case.id.as_str());
        }
    }
    changed.sort_unstable();
    assert_eq!(
        changed, wanted,
        "the cases the refused-apply rule changes are the delta table"
    );

    // Not vacuous either: over every replayed case, the one-shape rule changes the recorded answer of exactly the
    // one-shape table.
    let mut reshaped: Vec<&str> = cases
        .iter()
        .filter(|case| !TS_ONLY.contains(&case.id.as_str()) && !PENDING.contains(&case.id.as_str()))
        .filter(|case| {
            let step = &case.steps()[0];
            one_shape_exec(&case.id, step) != step.result()["exec"]
        })
        .map(|case| case.id.as_str())
        .collect();
    reshaped.sort_unstable();
    let mut one_shape: Vec<&str> = ONE_SHAPE_DELTAS.to_vec();
    one_shape.sort_unstable();
    assert_eq!(
        reshaped, one_shape,
        "the cases the one-shape rule changes are the delta table"
    );

    // And the single-syncing rule changes the recorded emits of exactly its table.
    let mut resynced: Vec<&str> = cases
        .iter()
        .filter(|case| !TS_ONLY.contains(&case.id.as_str()) && !PENDING.contains(&case.id.as_str()))
        .filter(|case| {
            let step = &case.steps()[0];
            single_syncing_emits(step) != step.emits()
        })
        .map(|case| case.id.as_str())
        .collect();
    resynced.sort_unstable();
    let mut single_syncing: Vec<&str> = SINGLE_SYNCING_DELTAS.to_vec();
    single_syncing.sort_unstable();
    assert_eq!(
        resynced, single_syncing,
        "the cases the single-syncing rule changes are the delta table"
    );

    for (table, quick) in [
        (REFUSED_APPLY_DELTAS, REFUSED_APPLY_QUICK),
        (ONE_SHAPE_DELTAS, ONE_SHAPE_QUICK),
        (SINGLE_SYNCING_DELTAS, SINGLE_SYNCING_QUICK),
    ] {
        for id in table {
            let why = deltas[*id].as_str().unwrap_or_default();
            assert!(why.len() > 150, "{id}: the reason is too short");
            assert!(
                why.contains(quick),
                "{id}: the reason names no quick {quick}"
            );
            for home in ["/Users/", "/home/", "\\Users\\"] {
                assert!(!why.contains(home), "{id}: the reason holds a home path");
            }
        }
    }
}

#[test]
fn exec_reason_names_the_word_and_a_synced_answer_has_none() {
    let exec = |stdout: &str, stderr: &str| ExecResult {
        stdout: stdout.to_string(),
        stderr: stderr.to_string(),
    };
    assert_eq!(exec("2 games synced", "").reason(), None);
    assert_eq!(exec("", "deferred").reason(), Some("deferred"));
    assert_eq!(
        exec("", "owned-apps-failed: a: b").reason(),
        Some("owned-apps-failed")
    );
}

// ---------------------------------------------------------------------------------------------
// Grant ordering, shutdown and the answer's shape (Pitfall 2, D-19)
// ---------------------------------------------------------------------------------------------

const TRACER: &str = "refresh--granted-cm-one-native";
const DEFERRED: &str = "refresh--deferred-no-grant-no-session";

fn case_named(name: &str) -> Case {
    let (cases, _) = load_family("refresh").expect("golden/refresh loads");
    cases
        .into_iter()
        .find(|c| c.id == name)
        .unwrap_or_else(|| panic!("{name} is recorded"))
}

/// One Refresh's worth of scripted ports over the tracer's profile, for a test that scripts its own calls.
struct Fixture {
    cm: Arc<ScriptedCm>,
    owner: Arc<ScriptedOwner>,
    source: Arc<ScriptedTokenSource>,
    deps: RefreshDeps,
    trigger: Arc<AuthTriggerState>,
    emitter: Arc<RecordingEmitter>,
    trace: CallTrace,
    call: RefreshCall,
    // Keeps the profile directory alive.
    _profile: Profile,
}

/// `keyring_reads` is how many token reads the test expects (the tracer's recording holds one).
fn fixture(entries: Vec<Value>, shutdown: Shutdown, keyring_reads: usize) -> Fixture {
    fixture_of(TRACER, entries, shutdown, keyring_reads)
}

/// [`fixture`] over the profile, the library and the host of the case `name`.
fn fixture_of(
    name: &str,
    entries: Vec<Value>,
    shutdown: Shutdown,
    keyring_reads: usize,
) -> Fixture {
    let tracer = case_named(name);
    let step = &tracer.steps()[0];
    let profile = Profile::new();
    profile.write_seed(&tracer);
    profile.write_metadata(tracer.seed_metadata());
    let store = profile.open_metadata();
    let config = Arc::new(RecordingConfig::seeded(tracer.seed_config()));
    let bundled = json!(bridge_allowlist_seed_ids().expect("the bundled allowlist is valid"));
    let home = norm(&profile.text);
    let map = move |mut v: Value| {
        canonical(&mut v, &home, &bundled);
        v
    };
    let trace: CallTrace = Arc::new(Mutex::new(Vec::new()));
    let cm = Arc::new(
        ScriptedCm::new(entries.iter().filter(|e| is_cm(e)).cloned().collect())
            .with_arg_map(map.clone())
            .with_trace(Arc::clone(&trace)),
    );
    let games = last_refresh_call(&tracer.rust_calls())
        .map(|call| json_list(&call["args"][0]["previousGames"]))
        .unwrap_or_default();
    let owner = Arc::new(
        ScriptedOwner::new(
            entries.iter().filter(|e| !is_cm(e)).cloned().collect(),
            games,
            Arc::clone(&trace),
            map,
        )
        .with_metadata(store.clone()),
    );
    let start = tokio::time::Instant::now();
    let keyring: Vec<Value> = tracer
        .keyring_calls()
        .into_iter()
        .take(keyring_reads)
        .collect();
    let source = Arc::new(ScriptedTokenSource::new(keyring, start));
    let trigger = Arc::new(AuthTriggerState::new());
    let policy = Arc::new(SessionPolicy::new(
        cm.clone(),
        config.clone(),
        Arc::new(CachedToken::new(source.clone(), Arc::new(Fixed(BASE_MS)))),
        trigger.clone(),
        Arc::new(RecordingSink::new()),
    ));
    let emitter = Arc::new(RecordingEmitter::new());
    let deps = RefreshDeps::new(
        policy,
        trigger.clone(),
        cm.clone(),
        owner.clone(),
        emitter.clone(),
        Arc::new(ScriptedBackfill::from_recording(
            step,
            Arc::clone(&trace),
            store.clone(),
            emitter.clone(),
        )),
        store,
        Arc::new(Fixed(BASE_MS)),
        shutdown,
        {
            let is_mac = name != TRACER && tracer.platform() == "darwin";
            RefreshHost {
                is_mac,
                apple_silicon: false,
                mac_path_enabled: is_mac && !MAC_PATH_OFF.contains(&name),
                helper_path: is_mac.then(|| profile.path("<HOME>/bin/steam-bridge-helper")),
                known_fix: profile.known_fix_ctx(),
            }
        },
    );
    let call = call_of(step.input(), &profile);
    Fixture {
        cm,
        owner,
        source,
        deps,
        trigger,
        emitter,
        trace,
        call,
        _profile: profile,
    }
}

fn status_words(emitter: &RecordingEmitter) -> Vec<String> {
    emitter
        .emits()
        .iter()
        .map(|e| {
            e["args"][0]["status"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn a_grant_armed_before_the_refresh_is_consumed_by_it_and_a_second_refresh_sees_none() {
    let mut entries = case_named(TRACER).rust_calls();
    // The second Refresh: no grant, so it asks for an open session, finds none and defers.
    entries.extend(case_named(DEFERRED).rust_calls());
    let f = fixture(entries, Shutdown::new(), 1);

    f.trigger
        .note_refresh_trigger(None, Some("action-icons-refresh-button"));
    let first = refresh(&f.deps, f.call.clone()).await;
    assert_eq!(first.exec.stdout, "2 games synced");
    // Nothing re-arms the trigger: the one-shot grant went with the first call.
    let second = refresh(&f.deps, f.call.clone()).await;
    assert_eq!(second.exec.stdout, "");
    assert_eq!(second.exec.stderr, "deferred");

    assert_eq!(status_words(&f.emitter), ["syncing", "idle", "idle"]);
    let want = [
        "steamcm_session_acquire",
        "steamcm_licenses",
        "steamcm_refresh",
        "steamlib_apply_refresh",
        "steamcm_session_release",
        "steamcm_session_acquire_open",
        "steamlib_reconcile",
    ];
    assert_eq!(*locked(&f.trace), want);
    f.cm.finish().expect("exactly the recorded CM calls");
    f.owner.finish().expect("exactly the recorded owner calls");
    f.source
        .finish()
        .expect("one keyring read, for the granted Refresh only");
}

#[tokio::test(start_paused = true)]
async fn a_named_non_steam_runner_arms_no_grant_so_the_refresh_defers() {
    let f = fixture(case_named(DEFERRED).rust_calls(), Shutdown::new(), 0);
    // A GOG dispatch with a deliberate origin: the trigger fan-out is not Steam-inclusive.
    f.trigger
        .note_refresh_trigger(Some("gog"), Some("action-icons-refresh-button"));
    let outcome = refresh(&f.deps, f.call.clone()).await;
    assert_eq!(outcome.exec.stdout, "");
    assert_eq!(outcome.exec.stderr, "deferred");
    assert_eq!(status_words(&f.emitter), ["idle"]);
    assert_eq!(
        *locked(&f.trace),
        ["steamcm_session_acquire_open", "steamlib_reconcile"]
    );
    f.cm.finish().expect("no logon was attempted");
    f.owner.finish().expect("one restore-local reconcile");
    f.source.finish().expect("the keyring was never read");
}

#[tokio::test(start_paused = true)]
async fn a_cancelled_shutdown_during_the_cm_call_ends_the_run_failed_and_releases_everything() {
    // The tracer up to the CM call, then the release: the apply is never reached.
    let entries: Vec<Value> = case_named(TRACER)
        .rust_calls()
        .into_iter()
        .filter(|e| e["channel"] != "steamlib_apply_refresh")
        .collect();
    let local = Shutdown::new();
    let f = fixture(entries, local.clone(), 1);
    let _held = f.cm.hold("steamcm_refresh");
    f.trigger
        .note_refresh_trigger(None, Some("action-icons-refresh-button"));

    let run = refresh(&f.deps, f.call.clone());
    let driver = async {
        // Let the run reach the CM call, which stays in flight.
        for _ in 0..200 {
            if locked(&f.trace).iter().any(|c| c == "steamcm_refresh") {
                break;
            }
            tokio::task::yield_now().await;
        }
        assert!(locked(&f.trace).iter().any(|c| c == "steamcm_refresh"));
        // The run holds its registrant while it waits; draining cancels the token and names what is held.
        let held = local.drain(std::time::Duration::ZERO);
        assert_eq!(
            held,
            ["steam-refresh"],
            "the run registers for its whole length"
        );
    };
    let (outcome, ()) = tokio::join!(run, driver);

    assert_eq!(outcome.exec.stdout, "");
    assert_eq!(outcome.exec.stderr, "owned-apps-failed: shutting-down");
    let emits = f.emitter.emits();
    assert_eq!(
        emits.last().expect("a last push")["args"][0],
        json!({ "status": "failed", "reason": "owned-apps-failed" })
    );
    // The lease went back, and no library write happened.
    assert_eq!(
        locked(&f.trace).last().map(String::as_str),
        Some("steamcm_session_release")
    );
    f.cm.finish().expect("the recorded calls, with the release");
    f.owner
        .finish()
        .expect("no owner call was recorded or made");
    // The registrant is gone once the run ended.
    assert!(local.drain(std::time::Duration::ZERO).is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_reply_with_no_games_never_replaces_the_library_with_nothing() {
    let entries: Vec<Value> = case_named(TRACER)
        .rust_calls()
        .into_iter()
        .map(|mut e| {
            if e["channel"] == "steamcm_refresh" {
                e["reply"] = json!({ "ok": true, "result": {} });
            }
            e
        })
        .filter(|e| e["channel"] != "steamlib_apply_refresh")
        .collect();
    let f = fixture(entries, Shutdown::new(), 1);
    f.trigger
        .note_refresh_trigger(None, Some("action-icons-refresh-button"));
    let outcome = refresh(&f.deps, f.call.clone()).await;
    assert_eq!(outcome.exec.stdout, "");
    assert_eq!(
        outcome.exec.stderr, "sync-failed: the Refresh reply holds no games",
        "a malformed reply fails the Refresh"
    );
    assert_eq!(status_words(&f.emitter), ["syncing", "failed"]);
    f.owner
        .finish()
        .expect("the owner was never asked to apply");
    f.cm.finish().expect("the lease was released");
}

#[tokio::test(start_paused = true)]
async fn a_refresh_writes_steam_metadata_after_the_library_apply_and_before_the_reconcile() {
    // The tracer, whose reply updates app 10's metadata, with the after-refresh reconcile that
    // `refresh--needs-reconcile-after-refresh` recorded (no recording holds both).
    let tracer = case_named(TRACER);
    let after = case_named("refresh--needs-reconcile-after-refresh");
    let after_calls = after.rust_calls();
    let after_apply = after_calls
        .iter()
        .find(|e| e["channel"] == "steamlib_apply_refresh")
        .expect("an apply is recorded");
    let after_reconcile = after_calls
        .iter()
        .find(|e| e["channel"] == "steamlib_reconcile")
        .expect("an after-refresh reconcile is recorded")
        .clone();
    assert_eq!(after_reconcile["args"][0]["mode"], "afterRefresh");
    let mut entries = Vec::new();
    for mut e in tracer.rust_calls() {
        let is_apply = e["channel"] == "steamlib_apply_refresh";
        if is_apply {
            e["reply"]["needsReconcile"] = after_apply["reply"]["needsReconcile"].clone();
        }
        entries.push(e);
        if is_apply {
            entries.push(after_reconcile.clone());
        }
    }

    let seed = tracer.seed_metadata().expect("the tracer seeds metadata")["10"].clone();
    let update = last_refresh_call(&tracer.rust_calls()).expect("a CM refresh is recorded")
        ["reply"]["result"]["metadataUpdates"]["10"]
        .clone();
    assert!(!update.is_null(), "the tracer's reply updates app 10");
    assert_ne!(
        seed, update,
        "the update changes app 10, so the order is observable"
    );

    let f = fixture(entries, Shutdown::new(), 1);
    f.trigger
        .note_refresh_trigger(None, Some("action-icons-refresh-button"));
    refresh(&f.deps, f.call.clone()).await;
    f.owner.finish().expect("exactly the scripted owner calls");
    f.cm.finish().expect("exactly the scripted CM calls");

    let seen = locked(&f.owner.seen).clone();
    let channels: Vec<&str> = seen.iter().map(|(c, _)| c.as_str()).collect();
    assert_eq!(channels, ["steamlib_apply_refresh", "steamlib_reconcile"]);
    assert_eq!(
        seen[0].1["10"], seed,
        "the library apply runs before the Refresh writes steam_metadata"
    );
    assert_eq!(
        seen[1].1["10"], update,
        "the after-refresh reconcile reads the Refresh's steam_metadata"
    );
}

/// A backfill whose worker outlives the shutdown token for `after_cancel` (WR-02): it records when it starts and when
/// it ends in the shared trace, so a test can pin the lease release against the worker's end. `None` never ends.
struct LingeringBackfill {
    trace: CallTrace,
    shutdown: Shutdown,
    after_cancel: Option<std::time::Duration>,
}

impl BridgeBackfill for LingeringBackfill {
    fn backfill(&self, _lease_id: u32, _app_ids: Vec<String>) -> PortFuture<'_, usize> {
        locked(&self.trace).push("backfill_worker_start".to_string());
        let token = self.shutdown.token();
        let trace = Arc::clone(&self.trace);
        let after = self.after_cancel;
        Box::pin(async move {
            token.cancelled().await;
            match after {
                Some(after) => tokio::time::sleep(after).await,
                None => std::future::pending::<()>().await,
            }
            locked(&trace).push("backfill_worker_done".to_string());
            0
        })
    }
}

/// The tracer's Refresh with one bridge id forced in, so the CM path runs the backfill over [`LingeringBackfill`],
/// and a shutdown drain landing once the worker has started. Returns the trace and the fixture.
async fn refresh_cancelled_during_backfill(
    after_cancel: Option<std::time::Duration>,
) -> (Vec<String>, Fixture) {
    let local = Shutdown::new();
    let mut f = fixture(case_named(TRACER).rust_calls(), local.clone(), 1);
    f.deps.backfill = Arc::new(LingeringBackfill {
        trace: Arc::clone(&f.trace),
        shutdown: local.clone(),
        after_cancel,
    });
    f.deps = f
        .deps
        .with_inputs_builder(Arc::new(move |roots, metadata, previous, host| {
            let (body, _) = build_refresh_inputs(roots, metadata, previous, host)?;
            Ok((body, vec![MAC_FORCED_BRIDGE_ID.to_string()]))
        }));
    f.trigger
        .note_refresh_trigger(None, Some("action-icons-refresh-button"));
    let run = refresh(&f.deps, f.call.clone());
    let driver = async {
        for _ in 0..400 {
            if locked(&f.trace)
                .iter()
                .any(|c| c == "backfill_worker_start")
            {
                break;
            }
            tokio::task::yield_now().await;
        }
        assert!(locked(&f.trace)
            .iter()
            .any(|c| c == "backfill_worker_start"));
        local.drain(std::time::Duration::ZERO);
    };
    let (_, ()) = tokio::join!(run, driver);
    let trace = locked(&f.trace).clone();
    (trace, f)
}

#[tokio::test(start_paused = true)]
async fn a_backfill_worker_still_running_at_shutdown_keeps_the_lease_until_it_ends() {
    // WR-02: the worker stops at the token a moment later. The lease it reads PICS on must not go back before then.
    let (trace, f) =
        refresh_cancelled_during_backfill(Some(std::time::Duration::from_millis(50))).await;
    let at = |name: &str| trace.iter().position(|c| c == name);
    let done = at("backfill_worker_done").expect("the worker was waited for, not dropped");
    let release = at("steamcm_session_release").expect("the lease went back");
    assert!(
        done < release,
        "the lease was released before the worker ended: {trace:?}"
    );
    f.cm.finish().expect("the recorded calls, with the release");
}

#[tokio::test(start_paused = true)]
async fn a_backfill_worker_that_never_ends_cannot_hold_the_lease_past_the_grace() {
    // The wait is bounded: a worker that ignores the token is abandoned, and the lease still goes back.
    let (trace, f) = refresh_cancelled_during_backfill(None).await;
    assert!(trace.iter().any(|c| c == "steamcm_session_release"));
    assert!(!trace.iter().any(|c| c == "backfill_worker_done"));
    f.cm.finish().expect("the recorded calls, with the release");
}

#[test]
fn the_call_rejects_an_unknown_field_and_the_answer_is_exec_only() {
    let ok = json!({ "roots": { "steamRoot": "/s" }, "inFlight": ["10"] });
    assert!(serde_json::from_value::<RefreshCall>(ok).is_ok());
    let extra = json!({ "roots": { "steamRoot": "/s" }, "inFlight": [], "helperPath": "/bin/sh" });
    assert!(serde_json::from_value::<RefreshCall>(extra).is_err());

    let outcome = gamelib_steamsvc::refresh::RefreshOutcome {
        exec: ExecResult {
            stdout: String::new(),
            stderr: "deferred".to_string(),
        },
    };
    assert_eq!(
        serde_json::to_value(outcome).expect("serialises"),
        json!({ "exec": { "stdout": "", "stderr": "deferred" } })
    );
}

// ---------------------------------------------------------------------------------------------
// The metadata of apps a Refresh removes (quick 261229-c3h)
// ---------------------------------------------------------------------------------------------

/// The app the runs below remove. It has a metadata entry and no recording names it.
const REMOVED: &str = "55";

/// A successful Mac Steam Refresh, and one that fell back to the CM session.
const MAC_OK: &str = "refresh--mac-steam-source-ok";
const MAC_FELL_BACK: &str = "refresh--mac-steam-fallback-helper-failed";

/// One Refresh of a recorded case, with what the two ports answer about [`REMOVED`].
struct Removal {
    case: &'static str,
    /// The result's `goneAppIds`; `None` leaves the member out.
    named: Option<Value>,
    removed: Value,
    in_use: Value,
    in_flight: &'static [&'static str],
}

impl Removal {
    /// The owner removed the app and Steam's answer proves it gone.
    fn of(case: &'static str) -> Removal {
        Removal {
            case,
            named: Some(json!([REMOVED])),
            removed: json!([REMOVED]),
            in_use: json!([]),
            in_flight: &[],
        }
    }
}

fn removed_entry() -> Value {
    json!({ "art_cover": "", "art_square": "", "extra": { "reqs": [] } })
}

/// The case's recorded calls, with [`REMOVED`] in the metadata the CM is sent and in what the ports answer.
/// `edit` changes the calls further.
async fn remove_with(removal: &Removal, edit: impl FnOnce(&mut Vec<Value>)) -> Fixture {
    let case = case_named(removal.case);
    let mut entries = script_of(&case);
    for e in entries.iter_mut() {
        if e["channel"] == "steamcm_refresh" {
            e["args"][0]["metadata"][REMOVED] = removed_entry();
            if e["reply"]["ok"] == true {
                if let Some(named) = &removal.named {
                    e["reply"]["result"]["goneAppIds"] = named.clone();
                }
            }
        }
        if e["channel"] == "steamlib_apply_refresh" && e.get("reject").is_none() {
            e["reply"]["removed"] = removal.removed.clone();
            e["reply"]["removedInUse"] = removal.in_use.clone();
        }
    }
    edit(&mut entries);
    let grant = entries[0]["channel"] != "steamcm_session_acquire_open";
    let mut f = fixture_of(
        removal.case,
        entries,
        Shutdown::new(),
        case.keyring_calls().len(),
    );
    f.deps
        .metadata
        .set(REMOVED, Json::from(removed_entry()))
        .expect("seed the entry");
    f.deps
        .metadata
        .set(
            &format!("__timestamp.{REMOVED}"),
            Json::Str("t".to_string()),
        )
        .expect("seed its timestamp");
    f.call.in_flight = removal.in_flight.iter().map(ToString::to_string).collect();
    if grant {
        f.trigger.note_refresh_trigger(None, Some(origin_of(&case)));
    }
    refresh(&f.deps, f.call.clone()).await;
    f
}

fn has_entry(f: &Fixture) -> bool {
    f.deps.metadata.get(REMOVED).is_some()
}

#[tokio::test(start_paused = true)]
async fn a_removed_app_steam_no_longer_holds_loses_its_metadata_after_the_apply_and_before_the_reconcile(
) {
    let after = case_named("refresh--needs-reconcile-after-refresh");
    let after_calls = after.rust_calls();
    let needs = after_calls
        .iter()
        .find(|e| e["channel"] == "steamlib_apply_refresh")
        .expect("an apply is recorded")["reply"]["needsReconcile"]
        .clone();
    let reconcile = after_calls
        .iter()
        .find(|e| e["channel"] == "steamlib_reconcile")
        .expect("an after-refresh reconcile is recorded")
        .clone();

    // The CM session off a Mac, and Mac Steam.
    for case in [TRACER, MAC_OK] {
        let removal = Removal::of(case);
        // The recorded reconcile with this case's own Steam root (a Mac's differs).
        let steam_root = case_named(case).steps()[0].input()["nativeSteamRoot"].clone();
        assert!(
            steam_root.is_string(),
            "{case}: the step names its Steam root"
        );
        let mut reconcile = reconcile.clone();
        reconcile["args"][0]["roots"]["steamRoot"] = steam_root;
        let f = remove_with(&removal, |entries| {
            let at = entries
                .iter()
                .position(|e| e["channel"] == "steamlib_apply_refresh")
                .expect("an apply is recorded");
            entries[at]["reply"]["needsReconcile"] = needs.clone();
            entries.insert(at + 1, reconcile.clone());
        })
        .await;
        f.owner.finish().expect("exactly the scripted owner calls");
        f.cm.finish().expect("exactly the scripted CM calls");

        assert!(!has_entry(&f), "{case}");
        assert_eq!(
            f.deps.metadata.get(&format!("__timestamp.{REMOVED}")),
            None,
            "{case}"
        );
        let seen = locked(&f.owner.seen).clone();
        let held: Vec<(&str, bool)> = seen
            .iter()
            .map(|(channel, metadata)| (channel.as_str(), metadata.get(REMOVED).is_some()))
            .collect();
        assert_eq!(
            held,
            [
                ("steamlib_apply_refresh", true),
                ("steamlib_reconcile", false)
            ],
            "{case}: library, then metadata, then reconcile"
        );
    }
}

/// Runs `removal` and asserts the entry is still there.
async fn keeps(why: &str, removal: Removal) {
    let f = remove_with(&removal, |_| {}).await;
    f.cm.finish()
        .unwrap_or_else(|p| panic!("{why}: the CM calls: {p:?}"));
    assert!(has_entry(&f), "{why}");
}

/// The Mac Steam hole: `demosFailed` is false and `ownedCount` positive, and Steam still lists the app.
#[tokio::test(start_paused = true)]
async fn a_removed_app_the_refresh_does_not_name_keeps_its_metadata() {
    for case in [MAC_OK, TRACER] {
        let result = &last_refresh_call(&case_named(case).rust_calls())
            .expect("a refresh is recorded")["reply"]["result"]
            .clone();
        assert_eq!(result["demosFailed"], false, "{case}");
        assert!(result["ownedCount"].as_u64().unwrap_or(0) > 0, "{case}");
        for (why, named) in [
            ("an empty list", Some(json!([]))),
            ("no member", None),
            ("another app", Some(json!(["77"]))),
            ("a string", Some(json!(REMOVED))),
            ("an object", Some(json!({ REMOVED: true }))),
        ] {
            keeps(
                &format!("{case}: {why}"),
                Removal {
                    named,
                    ..Removal::of(case)
                },
            )
            .await;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_named_app_the_owner_did_not_remove_or_one_in_use_keeps_its_metadata() {
    keeps(
        "not removed",
        Removal {
            removed: json!([]),
            ..Removal::of(TRACER)
        },
    )
    .await;
    keeps(
        "installing",
        Removal {
            in_flight: &[REMOVED],
            ..Removal::of(TRACER)
        },
    )
    .await;
    keeps(
        "in use",
        Removal {
            in_use: json!([REMOVED]),
            ..Removal::of(TRACER)
        },
    )
    .await;
}

/// Plan addition 1: on a Mac with the Mac Steam path on, a CM answer may lack family-shared apps that Mac
/// Steam lists, so it proves nothing. With the path off the CM session is the only source, as off a Mac.
#[tokio::test(start_paused = true)]
async fn a_cm_answer_on_a_mac_that_uses_mac_steam_drops_no_metadata() {
    keeps("fell back", Removal::of(MAC_FELL_BACK)).await;
    keeps(
        "never attempted, no grant",
        Removal::of("refresh--mac-steam-no-grant-never-attempted"),
    )
    .await;

    let f = remove_with(&Removal::of("refresh--mac-steam-path-off"), |_| {}).await;
    f.cm.finish().expect("exactly the scripted CM calls");
    assert!(!has_entry(&f), "the path is off");
}

#[tokio::test(start_paused = true)]
async fn a_refused_apply_and_a_failed_owned_read_drop_no_metadata() {
    let f = remove_with(&Removal::of(TRACER), |entries| {
        for e in entries.iter_mut() {
            if e["channel"] == "steamlib_apply_refresh" {
                e["reject"] = json!("steamlib:refused");
            }
        }
    })
    .await;
    assert!(has_entry(&f), "a refused apply");

    let f = remove_with(&Removal::of(TRACER), |entries| {
        for e in entries.iter_mut() {
            if e["channel"] == "steamcm_refresh" {
                e["reply"] = json!({ "ok": false, "kind": "ownedFailed" });
            }
        }
        entries.retain(|e| e["channel"] != "steamlib_apply_refresh");
    })
    .await;
    assert!(has_entry(&f), "a failed owned read");
}
