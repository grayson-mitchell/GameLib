//! The one golden loader and the scripted ports every Phase 90 replay in this crate uses.
//!
//! A golden is `tests/fixtures/golden/<family>/<case>.json`, written by the TypeScript oracle
//! (`src/backend/testUtils/steamServicesOracle/harness.ts`); the shape is the shared contract with it:
//!
//! ```text
//! { family, case, tag, platform, seed: { config, metadata, files },
//!   steps: [ { op, input, result,
//!              rust:    [ { channel, args, reply | reject, leg: "main" | "backfill" } ],
//!              keyring: [ { op: "get"|"set"|"delete"|"available", slot, value?, atMs, reply | reject } ],
//!              emits:   [ { channel, args } ],
//!              outcomes:[ { call, args } ],
//!              config, atMs } ] }
//! ```
//!
//! plus `MANIFEST.json { count, floor }`. `atMs` is relative to [`BASE_MS`]. What the TypeScript recorded is
//! never typed in a test: a scripted port asserts each call the Rust makes against the next recorded entry
//! (channel and arguments, or op, slot, value and time) and answers what the recording answered. A call the
//! TypeScript did not make, a missing call and one out of order each fail the case, naming the channel.
//!
//! Nothing here reaches the network, the Keychain or a process: every port is scripted.
#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_core::emitter::FrontendEmitter;
use gamelib_steamcm::session::RestoreTrigger;
use gamelib_steamsvc::ports::{
    CmPort, ConfigPort, Outcome, PortFuture, SignInChange, SignInSink, TokenFailure, TokenNotice,
    TokenSource,
};
use gamelib_store::host::{Store, StoreHost};
use gamelib_store::json::Json;
use gamelib_store::table::row_for_key;
use serde_json::{json, Value};

/// `PINNED_NOW_MS` of the TypeScript harness: 2026-11-29T12:00:00Z. A recorded `atMs` is relative to it.
pub const BASE_MS: u64 = 1_795_953_600_000;

/// Where the families live, relative to the crate root.
pub const GOLDEN_ROOT: &str = "tests/fixtures/golden";

/// The keyring account the Steam refresh token is stored under.
pub const TOKEN_SLOT: &str = "steam-refresh-token";

/// Prints a summary line past libtest's capture. `println!` is captured for a passing test, and the
/// plans' verify commands grep for these lines in a plain `cargo test` run; a direct write to the stdout
/// handle is not captured.
pub fn report(line: &str) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------------------------
// The loader
// ---------------------------------------------------------------------------------------------

/// `MANIFEST.json`: the vacuous-pass guard. `count` is the case files on disk, `floor` the lowest count
/// the family may ever hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Manifest {
    pub count: usize,
    pub floor: usize,
}

/// One recorded case.
#[derive(Debug, Clone)]
pub struct Case {
    /// The file stem, which equals the case's own `case` member.
    pub id: String,
    pub value: Value,
}

/// One recorded step of a case.
#[derive(Debug, Clone)]
pub struct Step {
    pub value: Value,
}

fn array_of(v: &Value, key: &str) -> Vec<Value> {
    v.get(key)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

impl Case {
    pub fn family(&self) -> &str {
        self.value["family"].as_str().unwrap_or_default()
    }
    pub fn tag(&self) -> &str {
        self.value["tag"].as_str().unwrap_or_default()
    }
    pub fn platform(&self) -> &str {
        self.value["platform"].as_str().unwrap_or_default()
    }
    /// The `steam_store/config.json` view the case starts from, `None` when the case has no file.
    pub fn seed_config(&self) -> Option<&Value> {
        self.value["seed"]
            .get("config")
            .filter(|config| !config.is_null())
    }
    /// The `steam_metadata` object the case starts from, `None` when it has none.
    pub fn seed_metadata(&self) -> Option<&Value> {
        self.value["seed"]
            .get("metadata")
            .filter(|metadata| !metadata.is_null())
    }
    /// Files the case starts with, by path relative to the profile root.
    pub fn seed_files(&self) -> BTreeMap<String, String> {
        self.value["seed"]["files"]
            .as_object()
            .map(|files| {
                files
                    .iter()
                    .filter_map(|(path, text)| Some((path.clone(), text.as_str()?.to_string())))
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn steps(&self) -> Vec<Step> {
        array_of(&self.value, "steps")
            .into_iter()
            .map(|value| Step { value })
            .collect()
    }
    /// Every call the Rust makes over the whole case, in order: each step's `rust` entries of leg `main`. A
    /// `backfill` entry is the TypeScript's own call after a Rust Refresh returned, not the Rust's.
    pub fn rust_calls(&self) -> Vec<Value> {
        self.steps().iter().flat_map(Step::rust_main).collect()
    }
    /// Every keyring call over the whole case, in order.
    pub fn keyring_calls(&self) -> Vec<Value> {
        self.steps().iter().flat_map(Step::keyring).collect()
    }
}

impl Step {
    pub fn op(&self) -> &str {
        self.value["op"].as_str().unwrap_or_default()
    }
    pub fn input(&self) -> &Value {
        &self.value["input"]
    }
    pub fn result(&self) -> &Value {
        &self.value["result"]
    }
    pub fn rust(&self) -> Vec<Value> {
        array_of(&self.value, "rust")
    }
    /// The `rust` entries the Rust side makes (leg `main`, the default).
    pub fn rust_main(&self) -> Vec<Value> {
        self.rust()
            .into_iter()
            .filter(|entry| entry["leg"].as_str().unwrap_or("main") == "main")
            .collect()
    }
    pub fn keyring(&self) -> Vec<Value> {
        array_of(&self.value, "keyring")
    }
    pub fn emits(&self) -> Vec<Value> {
        array_of(&self.value, "emits")
    }
    pub fn outcomes(&self) -> Vec<Value> {
        array_of(&self.value, "outcomes")
    }
    /// The `steam_store/config.json` view after the step, `None` when the file did not exist.
    pub fn config(&self) -> Option<&Value> {
        self.value.get("config").filter(|config| !config.is_null())
    }
    pub fn at_ms(&self) -> u64 {
        self.value["atMs"].as_u64().unwrap_or(0)
    }
}

/// Loads one family from `root`. A family directory that does not exist is an explicit "not recorded"
/// error, never an empty list: a replay that found nothing would pass vacuously. The manifest's `count`
/// must equal the case files on disk and must not be below its `floor`.
pub fn load_family_in(root: &Path, family: &str) -> Result<(Vec<Case>, Manifest), String> {
    let dir = root.join(family);
    if !dir.is_dir() {
        return Err(format!(
            "golden family `{family}` is not recorded: no directory at {}",
            dir.display()
        ));
    }
    let manifest_text = fs::read_to_string(dir.join("MANIFEST.json"))
        .map_err(|_| format!("golden family `{family}` has no MANIFEST.json"))?;
    let manifest_value: Value = serde_json::from_str(&manifest_text)
        .map_err(|e| format!("golden family `{family}`: MANIFEST.json is not JSON: {e}"))?;
    let count = manifest_value["count"]
        .as_u64()
        .ok_or_else(|| format!("golden family `{family}`: MANIFEST.json has no count"))?
        as usize;
    let floor = manifest_value["floor"]
        .as_u64()
        .ok_or_else(|| format!("golden family `{family}`: MANIFEST.json has no floor"))?
        as usize;

    let mut names: Vec<String> = fs::read_dir(&dir)
        .map_err(|e| {
            format!(
                "golden family `{family}`: cannot list {}: {e}",
                dir.display()
            )
        })?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".json") && name != "MANIFEST.json" && name != "deltas.json")
        .collect();
    names.sort();

    let mut cases = Vec::with_capacity(names.len());
    for name in names {
        let text = fs::read_to_string(dir.join(&name))
            .map_err(|e| format!("golden `{family}/{name}`: cannot read: {e}"))?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| format!("golden `{family}/{name}`: not JSON: {e}"))?;
        let id = name.trim_end_matches(".json").to_string();
        if value["case"].as_str() != Some(id.as_str()) {
            return Err(format!(
                "golden `{family}/{name}`: its `case` member is not `{id}`"
            ));
        }
        cases.push(Case { id, value });
    }
    if cases.len() != count {
        return Err(format!(
            "golden family `{family}`: MANIFEST.json says {count} cases, {} case files on disk",
            cases.len()
        ));
    }
    if count < floor {
        return Err(format!(
            "golden family `{family}`: {count} cases is below the manifest floor {floor}"
        ));
    }
    Ok((cases, Manifest { count, floor }))
}

/// [`load_family_in`] over this crate's own fixtures.
pub fn load_family(family: &str) -> Result<(Vec<Case>, Manifest), String> {
    load_family_in(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN_ROOT),
        family,
    )
}

/// Writes the files a case's `seed.files` names under `home`.
pub fn write_seed_files(home: &Path, files: &BTreeMap<String, String>) {
    for (relative, text) in files {
        let path = home.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create a seed file's directory");
        }
        fs::write(path, text).expect("write a seed file");
    }
}

// ---------------------------------------------------------------------------------------------
// Scripted CM
// ---------------------------------------------------------------------------------------------

/// A [`CmPort`] that answers from the recorded `rust` entries. Each call is turned into the channel and
/// arguments the TypeScript sent (`steamcm_<method>`, camelCase wire object), asserted equal to the next
/// recorded entry, and answers that entry's `reply`, or an `Err` of its `reject`. A call the recording
/// does not hold, or one that differs, is recorded as a problem naming the channel and answers an `Err`.
pub struct ScriptedCm {
    queue: Mutex<VecDeque<Value>>,
    problems: Mutex<Vec<String>>,
    /// Channels whose next call is held after it is recorded, until the notify is fired (see [`ScriptedCm::hold`]).
    holds: Mutex<HashMap<&'static str, Arc<tokio::sync::Notify>>>,
    /// Applied to every argument before it is compared (see [`ScriptedCm::with_arg_map`]).
    arg_map: Option<ArgMap>,
    /// One-shot callbacks run when a call on the channel arrives (see [`ScriptedCm::before_reply`]).
    hooks: Mutex<HashMap<&'static str, Hook>>,
    /// Every channel called, in order, into a trace the replay shares with its other scripted ports.
    trace: Option<CallTrace>,
}

/// A one-shot callback run when a call arrives.
pub type Hook = Box<dyn FnOnce() + Send>;

/// A rewrite applied to a call's arguments before they are compared with the recording.
pub type ArgMap = Box<dyn Fn(Value) -> Value + Send + Sync>;

/// The channels the scripted ports were called on, across ports, in order.
pub type CallTrace = Arc<Mutex<Vec<String>>>;

impl ScriptedCm {
    pub fn new(entries: Vec<Value>) -> ScriptedCm {
        ScriptedCm {
            queue: Mutex::new(entries.into()),
            problems: Mutex::new(Vec::new()),
            holds: Mutex::new(HashMap::new()),
            arg_map: None,
            hooks: Mutex::new(HashMap::new()),
            trace: None,
        }
    }

    /// Rewrites every argument the Rust sends before it is compared, so a recording that spells the profile
    /// `<HOME>` can be compared with the paths a temp directory gives.
    pub fn with_arg_map(
        mut self,
        map: impl Fn(Value) -> Value + Send + Sync + 'static,
    ) -> ScriptedCm {
        self.arg_map = Some(Box::new(map));
        self
    }

    /// Records every call's channel into `trace`.
    pub fn with_trace(mut self, trace: CallTrace) -> ScriptedCm {
        self.trace = Some(trace);
        self
    }

    /// Runs `hook` once, when the next call on `channel` arrives (after it is recorded, before it answers): the
    /// place a test makes the write another process made while the call was in flight.
    pub fn before_reply(&self, channel: &'static str, hook: impl FnOnce() + Send + 'static) {
        locked(&self.hooks).insert(channel, Box::new(hook));
    }

    /// Holds the next call on `channel`: it is checked and recorded when issued, but its answer is not
    /// delivered until the returned notify fires. A test uses it to keep a logon in flight while another
    /// operation (a sign-out, a shutdown) runs. One-shot: the hold is dropped by the call it held.
    pub fn hold(&self, channel: &'static str) -> Arc<tokio::sync::Notify> {
        let notify = Arc::new(tokio::sync::Notify::new());
        locked(&self.holds).insert(channel, Arc::clone(&notify));
        notify
    }

    /// Scripted from every Rust call the case records.
    pub fn for_case(case: &Case) -> ScriptedCm {
        ScriptedCm::new(case.rust_calls())
    }

    /// Scripted from one step's Rust calls.
    pub fn for_step(step: &Step) -> ScriptedCm {
        ScriptedCm::new(step.rust_main())
    }

    fn take(&self, channel: &str, args: Vec<Value>) -> Result<Value, String> {
        if let Some(trace) = &self.trace {
            locked(trace).push(channel.to_string());
        }
        let args = match &self.arg_map {
            Some(map) => args.into_iter().map(map).collect(),
            None => args,
        };
        let next = locked(&self.queue).pop_front();
        let Some(next) = next else {
            locked(&self.problems).push(format!(
                "{channel}: the recording holds no further call, but the Rust made one"
            ));
            return Err(format!("scripted:{channel}:unrecorded"));
        };
        let want_channel = next["channel"].as_str().unwrap_or_default().to_string();
        let want_args = next["args"].clone();
        if want_channel != channel || want_args != Value::Array(args.clone()) {
            locked(&self.problems).push(format!(
                "{channel}: the next recorded call is {want_channel} with {want_args}, the Rust made {channel} with {}",
                Value::Array(args)
            ));
            return Err(format!("scripted:{channel}:mismatch"));
        }
        match next.get("reject").and_then(Value::as_str) {
            Some(reject) => Err(reject.to_string()),
            None => Ok(next.get("reply").cloned().unwrap_or(Value::Null)),
        }
    }

    fn call(
        &self,
        channel: &'static str,
        args: Vec<Value>,
    ) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(async move {
            let reply = self.take(channel, args);
            let hook = locked(&self.hooks).remove(channel);
            if let Some(hook) = hook {
                hook();
            }
            let held = locked(&self.holds).remove(channel);
            if let Some(notify) = held {
                notify.notified().await;
            }
            reply
        })
    }

    /// What went wrong so far, one line per problem, each naming the channel.
    pub fn problems(&self) -> Vec<String> {
        locked(&self.problems).clone()
    }

    /// The end of a case: every problem, plus one for each recorded call the Rust never made. `Ok` only
    /// when the Rust made exactly the recorded calls.
    pub fn finish(&self) -> Result<(), Vec<String>> {
        let mut out = self.problems();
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

impl CmPort for ScriptedCm {
    fn configure(&self, app_folder: String) -> PortFuture<'_, Result<Value, String>> {
        self.call(
            "steamcm_configure",
            vec![json!({ "appFolder": app_folder })],
        )
    }
    fn session_acquire(
        &self,
        refresh_token: String,
        reason: String,
        logon_id: u32,
    ) -> PortFuture<'_, Result<Value, String>> {
        self.call(
            "steamcm_session_acquire",
            vec![json!({ "refreshToken": refresh_token, "reason": reason, "logonId": logon_id })],
        )
    }
    fn session_acquire_open(&self, reason: String) -> PortFuture<'_, Result<Value, String>> {
        self.call(
            "steamcm_session_acquire_open",
            vec![json!({ "reason": reason })],
        )
    }
    fn session_release(&self, lease_id: u32) -> PortFuture<'_, Result<Value, String>> {
        self.call(
            "steamcm_session_release",
            vec![json!({ "leaseId": lease_id })],
        )
    }
    fn session_ensure_connected(&self) -> PortFuture<'_, Result<Value, String>> {
        self.call("steamcm_session_ensure_connected", Vec::new())
    }
    fn session_logout(&self) -> PortFuture<'_, Result<Value, String>> {
        self.call("steamcm_session_logout", Vec::new())
    }
    fn session_status(&self) -> PortFuture<'_, Result<Value, String>> {
        self.call("steamcm_session_status", Vec::new())
    }
    fn licenses(&self, lease_id: u32) -> PortFuture<'_, Result<Value, String>> {
        self.call("steamcm_licenses", vec![json!({ "leaseId": lease_id })])
    }
    fn personas(
        &self,
        lease_id: u32,
        steam_ids: Vec<u64>,
    ) -> PortFuture<'_, Result<Value, String>> {
        let ids: Vec<String> = steam_ids.iter().map(u64::to_string).collect();
        self.call(
            "steamcm_personas",
            vec![json!({ "leaseId": lease_id, "steamIds": ids })],
        )
    }
    fn redeem_key(&self, lease_id: u32, key: String) -> PortFuture<'_, Result<Value, String>> {
        self.call(
            "steamcm_redeem_key",
            vec![json!({ "leaseId": lease_id, "key": key })],
        )
    }
    fn anon_close(&self, reason: String) -> PortFuture<'_, Result<Value, String>> {
        self.call("steamcm_anon_close", vec![json!({ "reason": reason })])
    }
    fn signin_qr_start(&self) -> PortFuture<'_, Result<Value, String>> {
        self.call("steamcm_signin_qr_start", Vec::new())
    }
    fn signin_credentials_start(
        &self,
        account_name: String,
        password: String,
    ) -> PortFuture<'_, Result<Value, String>> {
        self.call(
            "steamcm_signin_credentials_start",
            vec![json!({ "accountName": account_name, "password": password })],
        )
    }
    fn signin_guard_submit(
        &self,
        flow_id: String,
        code: String,
    ) -> PortFuture<'_, Result<Value, String>> {
        self.call(
            "steamcm_signin_guard_submit",
            vec![json!({ "flowId": flow_id, "code": code })],
        )
    }
    fn signin_status(&self, flow_id: String) -> PortFuture<'_, Result<Value, String>> {
        self.call("steamcm_signin_status", vec![json!({ "flowId": flow_id })])
    }
    fn signin_cancel(&self, flow_id: String) -> PortFuture<'_, Result<Value, String>> {
        self.call("steamcm_signin_cancel", vec![json!({ "flowId": flow_id })])
    }
    fn wrap_restore_if_owed(
        &self,
        trigger: RestoreTrigger,
    ) -> PortFuture<'_, Result<Value, String>> {
        let word = match trigger {
            RestoreTrigger::Boot => "boot",
            RestoreTrigger::Shutdown => "shutdown",
        };
        self.call(
            "steamcm_wrap_restore_if_owed",
            vec![json!({ "trigger": word })],
        )
    }
    fn refresh(&self, args: Value) -> PortFuture<'_, Result<Value, String>> {
        self.call("steamcm_refresh", vec![args])
    }
    /// The whole-core shutdown is recorded under the sidecar's session-shutdown channel.
    fn shutdown_all(&self, bound: Duration) -> PortFuture<'_, Result<Value, String>> {
        self.call(
            "steamcm_session_shutdown",
            vec![json!({ "boundMs": bound.as_millis() as u64 })],
        )
    }
}

// ---------------------------------------------------------------------------------------------
// Scripted token source
// ---------------------------------------------------------------------------------------------

/// A [`TokenSource`] driven by the recorded `keyring` entries. Each call must be the next recorded one:
/// its op (`get`, `set`, `delete`), slot, written value and time. The time is compared against the paused
/// tokio clock: `start` is the `tokio::time::Instant` that stands for the case's `atMs` 0, so a test pauses
/// the clock, builds the source, and advances the clock by what the case moved. A read answers the recorded
/// `reply` (`null` is an empty slot) or a [`TokenFailure`] classified from the recorded `reject`.
pub struct ScriptedTokenSource {
    queue: Mutex<VecDeque<Value>>,
    problems: Mutex<Vec<String>>,
    start: tokio::time::Instant,
}

impl ScriptedTokenSource {
    pub fn new(entries: Vec<Value>, start: tokio::time::Instant) -> ScriptedTokenSource {
        ScriptedTokenSource {
            queue: Mutex::new(entries.into()),
            problems: Mutex::new(Vec::new()),
            start,
        }
    }

    pub fn for_case(case: &Case, start: tokio::time::Instant) -> ScriptedTokenSource {
        ScriptedTokenSource::new(case.keyring_calls(), start)
    }

    /// `classifyKeyringFailure`: a message with `timeout` or `timed out` (any case) is a timeout, every
    /// other failure is unavailable.
    fn classify(message: &str) -> TokenFailure {
        let lower = message.to_ascii_lowercase();
        if lower.contains("timeout") || lower.contains("timed out") {
            TokenFailure::Timeout
        } else {
            TokenFailure::Unavailable
        }
    }

    fn take(&self, op: &str, value: Option<&str>) -> Result<Value, TokenFailure> {
        let now_ms = self.start.elapsed().as_millis() as u64;
        let next = locked(&self.queue).pop_front();
        let Some(next) = next else {
            locked(&self.problems).push(format!(
                "keyring {op}: the recording holds no further call, but the Rust made one"
            ));
            return Err(TokenFailure::Unavailable);
        };
        let want_op = next["op"].as_str().unwrap_or_default();
        let want_slot = next["slot"].as_str().unwrap_or_default();
        let want_value = next.get("value").and_then(Value::as_str);
        let want_at = next["atMs"].as_u64().unwrap_or(0);
        let slot_ok = op == "available" || want_slot == TOKEN_SLOT;
        if want_op != op || !slot_ok || want_value != value || want_at != now_ms {
            locked(&self.problems).push(format!(
                "keyring {op}: the next recorded call is {want_op} on `{want_slot}` at {want_at} ms, the Rust made {op} at {now_ms} ms (value matches: {})",
                want_value == value
            ));
            return Err(TokenFailure::Unavailable);
        }
        match next.get("reject").and_then(Value::as_str) {
            Some(reject) => Err(Self::classify(reject)),
            None => Ok(next.get("reply").cloned().unwrap_or(Value::Null)),
        }
    }

    pub fn problems(&self) -> Vec<String> {
        locked(&self.problems).clone()
    }

    /// Every problem, plus one for each recorded call the Rust never made.
    pub fn finish(&self) -> Result<(), Vec<String>> {
        let mut out = self.problems();
        for left in locked(&self.queue).iter() {
            out.push(format!(
                "keyring {}: recorded at {} ms, but the Rust never made it",
                left["op"].as_str().unwrap_or("<no op>"),
                left["atMs"].as_u64().unwrap_or(0)
            ));
        }
        if out.is_empty() {
            Ok(())
        } else {
            Err(out)
        }
    }
}

impl TokenSource for ScriptedTokenSource {
    fn read(&self, _trigger: String) -> PortFuture<'_, Result<Option<String>, TokenFailure>> {
        Box::pin(async move {
            self.take("get", None)
                .map(|reply| reply.as_str().map(str::to_string))
        })
    }
    fn write(&self, token: String) -> PortFuture<'_, Result<(), TokenFailure>> {
        Box::pin(async move { self.take("set", Some(&token)).map(|_| ()) })
    }
    fn clear(&self) -> PortFuture<'_, Result<(), TokenFailure>> {
        Box::pin(async move { self.take("delete", None).map(|_| ()) })
    }
}

// ---------------------------------------------------------------------------------------------
// Recording ports
// ---------------------------------------------------------------------------------------------

/// A [`ConfigPort`] over a real `StoreHost` and the real `steam_store/config` row, on a temp directory
/// seeded from a case's `seed.config`, so a change goes through the same store layer the shell uses (origin
/// Rust). [`RecordingConfig::document`] is the parsed file, the same view the oracle's `snapshotSteamConfig`
/// records into each step's `config`.
pub struct RecordingConfig {
    dir: tempfile::TempDir,
    _host: StoreHost,
    store: std::sync::Arc<Store>,
    file: PathBuf,
}

impl RecordingConfig {
    /// Starts from `seed` (a case's `seed.config`, `None` for no file).
    pub fn seeded(seed: Option<&Value>) -> RecordingConfig {
        let dir = tempfile::Builder::new()
            .prefix("gamelib-steamsvc-config-")
            .tempdir()
            .expect("temp dir for the config document");
        let row = row_for_key("steam_store/config").expect("the steam_store/config row");
        let folder = dir.path().join(&row.dir);
        fs::create_dir_all(&folder).expect("create the store directory");
        let file = folder.join("config.json");
        if let Some(seed) = seed {
            let text = serde_json::to_string_pretty(seed).expect("serialise the seed config");
            fs::write(&file, text).expect("write the seed config");
        }
        let host = StoreHost::new();
        let store = host
            .open_row(row, file.clone())
            .expect("open the steam_store/config row");
        RecordingConfig {
            dir,
            _host: host,
            store,
            file,
        }
    }

    /// The profile root the document lives under.
    pub fn home(&self) -> &Path {
        self.dir.path()
    }

    /// The parsed `steam_store/config.json`, `None` while the file does not exist.
    pub fn document(&self) -> Option<Value> {
        let text = fs::read_to_string(&self.file).ok()?;
        serde_json::from_str(&text).ok()
    }
}

impl ConfigPort for RecordingConfig {
    fn get(&self, key: &str) -> Option<Json> {
        self.store.get(key)
    }
    fn set(&self, key: &str, value: Json) -> Result<(), String> {
        self.store
            .set(key, value)
            .map_err(|e| format!("config:set:{}", e.kind()))
    }
    fn delete(&self, key: &str) -> Result<(), String> {
        self.store
            .remove(key)
            .map(|_| ())
            .map_err(|e| format!("config:delete:{}", e.kind()))
    }
}

/// A [`SignInSink`] that keeps every change in order.
#[derive(Default)]
pub struct RecordingSink {
    changes: Mutex<Vec<SignInChange>>,
}

impl RecordingSink {
    pub fn new() -> RecordingSink {
        RecordingSink::default()
    }
    pub fn changes(&self) -> Vec<SignInChange> {
        locked(&self.changes).clone()
    }
}

impl SignInSink for RecordingSink {
    fn changed(&self, change: SignInChange) {
        locked(&self.changes).push(change);
    }

    fn token_notice(&self, _notice: TokenNotice) {}
}

/// An emitter that keeps every push in order. It implements `gamelib-core`'s `FrontendEmitter`, so it is
/// an `Emitter` of this crate's ports too.
#[derive(Default)]
pub struct RecordingEmitter {
    pushed: Mutex<Vec<(String, Vec<Value>)>>,
}

impl RecordingEmitter {
    pub fn new() -> RecordingEmitter {
        RecordingEmitter::default()
    }
    /// Every push as `{channel, args}`, the shape of a step's `emits`.
    pub fn emits(&self) -> Vec<Value> {
        locked(&self.pushed)
            .iter()
            .map(|(channel, args)| json!({ "channel": channel, "args": args }))
            .collect()
    }
}

impl FrontendEmitter for RecordingEmitter {
    fn emit(&self, channel: &str, args: Vec<Value>) {
        locked(&self.pushed).push((channel.to_string(), args));
    }
}

/// Maps one recorded `outcomes` entry to the [`SignInChange`] the Rust makes in its place:
///
/// - `noteSignInSucceeded` is [`SignInChange::SignedIn`];
/// - `noteSignedOut` is [`SignInChange::SignedOut`];
/// - `applySignInVerdict` is [`SignInChange::Verdict`] with the outcome word in its arguments (the oracle
///   harness records the verdict's write as `record(store, outcome)`, so `record` maps the same way);
/// - `publish` and anything else is `None`: a re-publish is the sign-in probe owner's own work, not a change
///   the services make.
pub fn outcome_to_change(entry: &Value) -> Option<SignInChange> {
    let call = entry["call"].as_str()?;
    let verdict = || {
        entry["args"]
            .as_array()?
            .iter()
            .rev()
            .find_map(|arg| match arg.as_str()? {
                "healthy" => Some(Outcome::Healthy),
                "expired" => Some(Outcome::Expired),
                "unknown" => Some(Outcome::Unknown),
                _ => None,
            })
            .map(SignInChange::Verdict)
    };
    match call {
        "noteSignInSucceeded" => Some(SignInChange::SignedIn),
        "noteSignedOut" => Some(SignInChange::SignedOut),
        "applySignInVerdict" | "record" => verdict(),
        _ => None,
    }
}
