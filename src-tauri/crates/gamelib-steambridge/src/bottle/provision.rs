//! Bottle creation and reuse (96.1-04): the Rust port of `provisionBridgeBottle`.
//!
//! The decision tree keeps the TypeScript's order and codes:
//!
//! 1. the bottle name must be exactly `GameLibSteamBridge-<digits>`, refused before any path is built;
//! 2. a non-CrossOver `wineVersionType` is refused (D-08);
//! 3. a bottle whose `cxbottle.conf` exists is reused, with no engine call;
//! 4. an `aborted` request answers `provision-aborted`;
//! 5. the built-in engine arm (`fallback`) creates through `engine_bottle_create_fallback`, then records the pin;
//! 6. otherwise CrossOver: resolve its bin directory (none answers `crossover-missing`), create through
//!    `engine_bottle_create_crossover`, reap the bottle's survivors, record the CrossOver marker.
//!
//! No reroute (standing rule): a failed or missing CrossOver answers its code to the caller. Nothing here names the
//! bottled-Steam `GameLibSteam` bottle or any route to it; the install driver's built-in engine retry is the
//! caller's, and stays TypeScript until 96.4.
//!
//! Every effect on a bottle goes through [`crate::ports::BridgeEngine::op`]: this module spawns and deletes nothing
//! itself. Secret hygiene (T-28-04): a log line names the bottle, never a path or a setting.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{json, Value};

use gamelib_steaminstall::bridge_facts::is_bridge_bottle_ready;

use std::sync::Arc;

use super::guard;
use super::BottleCtx;

/// The answer code for "CrossOver is not installed".
pub const CROSSOVER_MISSING: &str = "crossover-missing";
/// The answer code for "the creation was cancelled" (an abort, not a failure: the caller must not fall back).
pub const PROVISION_ABORTED: &str = "provision-aborted";
/// What the caller shows for [`CROSSOVER_MISSING`], byte for byte the TypeScript's.
pub const CROSSOVER_REQUIRED_MESSAGE: &str =
    "CrossOver is required. Install CrossOver from https://www.codeweavers.com/crossover, then try again.";

/// The most cancels remembered for provisions that had not registered yet (WR-01). The oldest goes first.
const EARLY_CANCEL_CAP: usize = 32;
/// How long such a cancel is remembered. A provision registers within milliseconds of its request; a cancel for one
/// that never comes (it had already finished) ages out instead of lingering.
const EARLY_CANCEL_TTL: Duration = Duration::from_secs(60);

/// The provisions running in this process, by cancel id: the private state of [`BottleCtx`] that lets [`cancel`] mark
/// a provision that has not reached its create yet (96.1-04, OD-3).
#[derive(Default)]
pub(super) struct Provisions {
    running: Mutex<HashMap<String, (u64, Arc<AtomicBool>)>>,
    generation: AtomicU64,
    /// The per-game bottles a provision in this process answered `createdHere: true` for and that were not discarded:
    /// the only bottles [`discard`] may remove (T-96.1-09).
    created: Mutex<BTreeSet<String>>,
    /// Cancels that reached [`cancel`] before their provision registered, oldest first, at most
    /// [`EARLY_CANCEL_CAP`] and each [`EARLY_CANCEL_TTL`] old at most: the shell handles every request on its own
    /// thread, so a cancel can overtake the provision it ends (WR-01). [`Provisions::register`] consumes its id.
    early_cancels: Mutex<VecDeque<(Instant, String)>>,
}

impl Provisions {
    /// Registers a provision under its cancel id (none: nothing to cancel it by). The entry ends with the guard.
    fn register(&self, id: Option<&str>) -> Running<'_> {
        self.register_at(id, Instant::now())
    }

    /// [`Provisions::register`] with the clock named: how a test holds the age-out to the code.
    fn register_at(&self, id: Option<&str>, now: Instant) -> Running<'_> {
        // A cancel that arrived first starts the provision already marked, so it answers before any create.
        let early = id.is_some_and(|id| self.take_early_cancel(id, now));
        let flag = Arc::new(AtomicBool::new(early));
        let generation = self.generation.fetch_add(1, Ordering::Relaxed);
        if let Some(id) = id {
            self.running
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(id.to_string(), (generation, flag.clone()));
        }
        Running {
            state: self,
            id: id.map(str::to_string),
            generation,
            flag,
        }
    }

    fn created(&self) -> std::sync::MutexGuard<'_, BTreeSet<String>> {
        self.created.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Marks the provision running under `id`; `false` when none is, and then the cancel is remembered for the
    /// provision that may register it next (WR-01).
    fn mark(&self, id: &str) -> bool {
        self.mark_at(id, Instant::now())
    }

    fn mark_at(&self, id: &str, now: Instant) -> bool {
        let marked = {
            let running = self.running.lock().unwrap_or_else(|e| e.into_inner());
            running
                .get(id)
                .map(|(_, flag)| flag.store(true, Ordering::SeqCst))
                .is_some()
        };
        if !marked {
            let mut early = self.early_cancels();
            Self::age_out(&mut early, now);
            if !early.iter().any(|(_, known)| known == id) {
                if early.len() >= EARLY_CANCEL_CAP {
                    early.pop_front();
                }
                early.push_back((now, id.to_string()));
            }
        }
        marked
    }

    fn early_cancels(&self) -> std::sync::MutexGuard<'_, VecDeque<(Instant, String)>> {
        self.early_cancels.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Drops the remembered cancels older than [`EARLY_CANCEL_TTL`] at `now`.
    fn age_out(early: &mut VecDeque<(Instant, String)>, now: Instant) {
        early.retain(|(at, _)| now.saturating_duration_since(*at) < EARLY_CANCEL_TTL);
    }

    /// Takes the remembered cancel for `id`, if one is still young: `true` when there was one.
    fn take_early_cancel(&self, id: &str, now: Instant) -> bool {
        let mut early = self.early_cancels();
        Self::age_out(&mut early, now);
        match early.iter().position(|(_, known)| known == id) {
            Some(at) => {
                early.remove(at);
                true
            }
            None => false,
        }
    }
}

/// One running provision's registration.
struct Running<'a> {
    state: &'a Provisions,
    id: Option<String>,
    generation: u64,
    flag: Arc<AtomicBool>,
}

impl Running<'_> {
    /// Whether [`cancel`] landed on this provision.
    fn cancelled(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

impl Drop for Running<'_> {
    /// Ends the registration, but only if the entry is still this provision's own.
    fn drop(&mut self) {
        let Some(id) = &self.id else {
            return;
        };
        let mut running = self.state.running.lock().unwrap_or_else(|e| e.into_inner());
        if running.get(id).is_some_and(|(g, _)| *g == self.generation) {
            running.remove(id);
        }
    }
}

/// The built-in engine a creation uses instead of CrossOver: opaque to this module. `engine_bottle_create_fallback`
/// refuses one that is not trusted (T-96.1-11); nothing here runs it.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Fallback {
    /// The engine, as `engine_bottle_create_fallback` takes it.
    pub engine: Value,
    /// The pin the engine came from: recorded as the bottle's engine marker. The TypeScript defaulted to the
    /// current pin; every caller passes it, so the default is not copied.
    pub pin_id: String,
}

/// What a provision is asked. No `Debug`: the fallback settings are a setting (T-28-04).
#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProvisionRequest {
    /// The per-game bottle to create or reuse.
    pub bottle_name: String,
    /// The engine type the caller selected, when it selected one. Anything but `crossover` is refused.
    #[serde(default)]
    pub wine_version_type: Option<String>,
    /// Create with this built-in engine instead of CrossOver.
    #[serde(default)]
    pub fallback: Option<Fallback>,
    /// The game's settings, for the built-in engine's bottle (data from the caller, never a store read).
    #[serde(default)]
    pub fallback_settings: Value,
    /// A cap on `cxbottle --create`. None: the engine's own 120 s cap (the TypeScript spawn had none at all).
    #[serde(default)]
    pub create_timeout_ms: Option<u64>,
    /// The wine binaries that hint where a CrossOver install is.
    #[serde(default)]
    pub hint_wine_bins: Vec<String>,
    /// Names this creation so [`cancel`] can end it. 1 to 64 of `[A-Za-z0-9_-]` (the engine refuses anything else).
    #[serde(default)]
    pub cancel_id: Option<String>,
    /// The caller was already cancelled before it asked.
    #[serde(default)]
    pub aborted: bool,
}

/// `status` of a [`ProvisionAnswer`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProvisionStatus {
    Done,
    Error,
}

/// What a provision answered: the TypeScript's `ProvisionBottleResult`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProvisionAnswer {
    pub status: ProvisionStatus,
    pub error_code: Option<String>,
    pub error: Option<String>,
    /// Whether this call made the bottle (`Some` on a `done`).
    pub created_here: Option<bool>,
}

impl ProvisionAnswer {
    fn done(created_here: bool) -> ProvisionAnswer {
        ProvisionAnswer {
            status: ProvisionStatus::Done,
            error_code: None,
            error: None,
            created_here: Some(created_here),
        }
    }

    fn error(code: Option<&str>, message: impl Into<String>) -> ProvisionAnswer {
        ProvisionAnswer {
            status: ProvisionStatus::Error,
            error_code: code.map(str::to_string),
            error: Some(message.into()),
            created_here: None,
        }
    }

    /// An engine create answer (`{status, error?, errorCode?, createdHere?}`), as the TypeScript passed it through.
    fn from_engine(value: &Value) -> ProvisionAnswer {
        let text = |key: &str| value[key].as_str().map(str::to_string);
        let status = if value["status"] == json!("done") {
            ProvisionStatus::Done
        } else {
            ProvisionStatus::Error
        };
        ProvisionAnswer {
            status,
            error_code: text("errorCode"),
            error: text("error"),
            created_here: value["createdHere"].as_bool(),
        }
    }

    /// Whether the creation ended well.
    pub fn is_done(&self) -> bool {
        self.status == ProvisionStatus::Done
    }

    /// The wire answer: `{ status, errorCode?, error?, createdHere? }`, each member only when set.
    pub fn to_json(&self) -> Value {
        let mut out = json!({
            "status": if self.is_done() { "done" } else { "error" },
        });
        if let Some(code) = &self.error_code {
            out["errorCode"] = json!(code);
        }
        if let Some(error) = &self.error {
            out["error"] = json!(error);
        }
        if let Some(created) = self.created_here {
            out["createdHere"] = json!(created);
        }
        out
    }
}

/// Creates the per-game bottle the request names, or answers that it already exists. Never panics.
///
/// A bottle this call created (`createdHere: true`) is remembered, so a later [`discard`] of it is allowed. A later
/// provision that reuses the bottle forgets it again: only the install that made a bottle may discard it.
pub fn provision(ctx: &BottleCtx, req: &ProvisionRequest) -> ProvisionAnswer {
    let answer = provision_checked(ctx, req);
    if answer.is_done() && answer.created_here == Some(true) {
        ctx.provisions.created().insert(req.bottle_name.clone());
    }
    answer
}

/// Removes the bottle a provision of this process created and the caller no longer wants (the install was
/// abandoned after the create). `true` when the engine removed it.
///
/// Only a per-game bridge bottle that a [`provision`] in this process answered `createdHere: true` for is removed,
/// through `engine_bottle_remove_created` (which holds its own trust-root guard and removes only below the Bottles
/// root); any other name answers `false` with no engine call. The TypeScript removed whatever its caller named and
/// documented "never call for a bottle that pre-existed" as the caller's promise: this makes it a rule (T-96.1-09).
/// The name is forgotten whatever the engine answered, so a second discard asks nothing.
pub fn discard(ctx: &BottleCtx, bottle_name: &str) -> bool {
    if guard::per_game_app_id(bottle_name).is_none() {
        log::warn!(
            "Steam provision: refused to discard a bottle that is not a per-game bridge bottle"
        );
        return false;
    }
    if !ctx.provisions.created().remove(bottle_name) {
        log::warn!("Steam provision: refused to discard bottle {bottle_name:?}: no provision here created it");
        return false;
    }
    log::info!("Steam provision: discarding newly created bottle {bottle_name:?}");
    match ctx.engine.op(
        "engine_bottle_remove_created",
        json!({ "bottleName": bottle_name }),
    ) {
        Ok(Value::Bool(removed)) => removed,
        _ => {
            log::warn!("Steam provision: could not discard bottle {bottle_name:?}");
            false
        }
    }
}

fn provision_checked(ctx: &BottleCtx, req: &ProvisionRequest) -> ProvisionAnswer {
    let name = req.bottle_name.as_str();

    // (1) Refuse anything that is not exactly this app's per-game bottle name, before any path is built (T-24-06).
    // The TypeScript accepted any clean name; the one caller provisions a per-game bottle, and `GameLibSteam` or a
    // sibling's name must never reach a create.
    if guard::per_game_app_id(name).is_none() {
        log::error!("Steam provision: rejected a bottle name that is not a per-game bridge bottle (T-24-06)");
        return ProvisionAnswer::error(None, format!("Invalid bottle name: \"{name}\""));
    }

    // (2) D-08: CrossOver-only, with the built-in engine as its own explicit arm. A GPTK or plain Wine selection
    // would make a broken bottle (T-24-09).
    if let Some(kind) = req.wine_version_type.as_deref() {
        if kind != "crossover" {
            log::error!("Steam provision: rejected non-CrossOver engine {kind:?} for bottle {name:?} (D-08)");
            return ProvisionAnswer::error(
                None,
                format!("The bridge bottle requires a CrossOver engine, got \"{kind}\""),
            );
        }
    }

    // (3) Idempotent: a bottle with a cxbottle.conf is reused, with no engine call. A bottle that is being reused
    // pre-existed this call: it may hold an installed game now, so an earlier create's claim on it ends here and a
    // later [`discard`] of it is refused (T-96.1-09).
    if is_bridge_bottle_ready(&ctx.user_home, name) {
        ctx.provisions.created().remove(name);
        return ProvisionAnswer::done(false);
    }

    // (4) The caller was cancelled before it asked.
    if req.aborted {
        return aborted();
    }

    // Registered from here to the end of the call, so a cancel that lands before the create is seen by it.
    let running = ctx.provisions.register(req.cancel_id.as_deref());
    match &req.fallback {
        Some(fallback) => provision_builtin(ctx, req, fallback, &running),
        None => provision_crossover(ctx, req, &running),
    }
}

/// Ends the creation of the provision that registered `cancel_id`, either engine's. A provision that has not
/// reached its create yet is marked and answers `provision-aborted` without making one; a create in flight is ended
/// through `engine_bottle_cancel_create`. `true` when either knew the id; `false` for a creation already finished or
/// not registered yet. In that last case the cancel is remembered (bounded, aged out) and the provision that registers
/// the id next starts already cancelled, because a cancel can overtake the provision it ends (WR-01).
pub fn cancel(ctx: &BottleCtx, cancel_id: &str) -> bool {
    let marked = ctx.provisions.mark(cancel_id);
    let forwarded = matches!(
        ctx.engine.op(
            "engine_bottle_cancel_create",
            json!({ "cancelId": cancel_id })
        ),
        Ok(Value::Bool(true))
    );
    marked || forwarded
}

fn aborted() -> ProvisionAnswer {
    ProvisionAnswer::error(Some(PROVISION_ABORTED), "bottle creation cancelled")
}

/// The CrossOver arm: resolve its bin directory, create, reap what the create left, record the marker.
fn provision_crossover(
    ctx: &BottleCtx,
    req: &ProvisionRequest,
    running: &Running,
) -> ProvisionAnswer {
    let name = req.bottle_name.as_str();
    let resolved = ctx.engine.op(
        "engine_cx_resolve_bin_dir",
        json!({ "hintWineBins": req.hint_wine_bins }),
    );
    let bin_dir = match resolved {
        Ok(Value::String(dir)) if !dir.is_empty() => dir,
        _ => {
            log::warn!(
                "Steam provision: CrossOver not found, cannot create bridge bottle {name:?}"
            );
            return ProvisionAnswer::error(Some(CROSSOVER_MISSING), CROSSOVER_REQUIRED_MESSAGE);
        }
    };

    // A cancel that landed while CrossOver was being found is honoured before anything is created.
    if running.cancelled() {
        log::info!("Steam provision: bottle creation cancelled for {name:?} before it started");
        return aborted();
    }

    // No `createTimeoutMs` means the engine's own 120 s cap (the TypeScript spawn had no bound at all).
    let mut args = json!({ "bottleName": name, "binDir": bin_dir });
    if let Some(ms) = req.create_timeout_ms {
        args["createTimeoutMs"] = json!(ms);
    }
    if let Some(id) = &req.cancel_id {
        args["cancelId"] = json!(id);
    }
    let made = match ctx.engine.op("engine_bottle_create_crossover", args) {
        Ok(reply) => ProvisionAnswer::from_engine(&reply),
        Err(word) => {
            log::error!(
                "Steam provision: the CrossOver create was refused for bottle {name:?}: {word}"
            );
            return ProvisionAnswer::error(
                None,
                format!("Failed to create bridge bottle \"{name}\": {word}"),
            );
        }
    };
    // The engine killed the wineserver and removed only what it created before it answered; this ends what a failed
    // or finished create's server left behind, as the TypeScript's kill did on every path.
    reap(ctx, name);
    if !made.is_done() {
        return made;
    }
    if let Some(late) = abort_if_cancelled_late(ctx, name, &made, running) {
        return late;
    }

    // D-07a: the marker, so a new bottle never relies on inference. A missing marker is a warn line, not a failure.
    let recorded = ctx.engine.op(
        "engine_bottle_record_crossover",
        json!({ "bottleName": name, "binDir": bin_dir }),
    );
    if !matches!(recorded, Ok(Value::Bool(true))) {
        log::warn!("Steam provision: could not record the CrossOver marker for bottle {name:?}");
    }
    log::info!(
        "Steam provision: bridge bottle {name:?} created (no Windows Steam client installed, R6)"
    );
    ProvisionAnswer::done(made.created_here.unwrap_or(false))
}

/// The built-in engine arm: the engine creates the bottle, then the pin is recorded as its marker.
fn provision_builtin(
    ctx: &BottleCtx,
    req: &ProvisionRequest,
    fallback: &Fallback,
    running: &Running,
) -> ProvisionAnswer {
    let name = req.bottle_name.as_str();
    if running.cancelled() {
        log::info!("Steam provision: bottle creation cancelled for {name:?} before it started");
        return aborted();
    }
    let mut args = json!({
        "bottleName": name,
        "engine": fallback.engine,
        "fallbackSettings": req.fallback_settings,
    });
    if let Some(id) = &req.cancel_id {
        args["cancelId"] = json!(id);
    }
    let made = match ctx.engine.op("engine_bottle_create_fallback", args) {
        Ok(reply) => ProvisionAnswer::from_engine(&reply),
        Err(word) => {
            log::error!("Steam provision: the built-in engine create was refused for bottle {name:?}: {word}");
            return ProvisionAnswer::error(
                None,
                format!("Failed to create bridge bottle \"{name}\": {word}"),
            );
        }
    };
    if !made.is_done() {
        return made;
    }
    if let Some(late) = abort_if_cancelled_late(ctx, name, &made, running) {
        return late;
    }
    // D-07a: the install records the engine it used.
    let recorded = ctx.engine.op(
        "engine_bottle_record_pinned",
        json!({ "bottleName": name, "pinId": fallback.pin_id, "engine": fallback.engine }),
    );
    if !matches!(recorded, Ok(Value::Bool(true))) {
        log::warn!("Steam provision: could not record the engine marker for bottle {name:?}");
    }
    made
}

/// The late cancel (96.1-07, carried from 96.1-04): a [`cancel`] that landed after the engine's create finished but
/// before this provision answered was seen by neither the pre-create check nor the engine (its create had already
/// returned), so without this the bottle just created would be left behind, which the TypeScript's `abortedCrossOver`
/// removed. `None` when no cancel arrived. Otherwise the bottle is removed when this call made it (`createdHere`;
/// one that pre-existed is never touched, by the same rule as [`discard`]), and the answer is `provision-aborted`:
/// the caller must not go on to install into, or fall back from, a cancelled create. The bottle is never added to the
/// created set, because the caller is told the creation was aborted.
fn abort_if_cancelled_late(
    ctx: &BottleCtx,
    name: &str,
    made: &ProvisionAnswer,
    running: &Running,
) -> Option<ProvisionAnswer> {
    if !running.cancelled() {
        return None;
    }
    log::info!("Steam provision: bottle creation cancelled for {name:?} after its create finished");
    if made.created_here == Some(true) {
        let removed = matches!(
            ctx.engine.op(
                "engine_bottle_remove_created",
                json!({ "bottleName": name })
            ),
            Ok(Value::Bool(true))
        );
        if !removed {
            log::warn!("Steam provision: could not remove the cancelled bottle {name:?}");
        }
    }
    Some(aborted())
}

/// Ends what a wineserver left behind in `name`, best effort.
fn reap(ctx: &BottleCtx, name: &str) {
    let reaped = ctx.engine.op(
        "engine_bottle_reap_survivors",
        json!({ "bottleName": name, "scope": "all" }),
    );
    if reaped.is_err() {
        log::warn!("Steam provision: could not reap the leftover processes of bottle {name:?}");
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    use gamelib_core::shutdown::Shutdown;

    use super::*;
    use crate::ports::BridgeEngine;

    /// Records every `(op, args)` and answers from a script keyed by op.
    struct Fake {
        calls: Mutex<Vec<(String, Value)>>,
        resolve: Value,
        create: Result<Value, String>,
        /// Runs when CrossOver is being resolved: a cancel that lands before the create.
        on_resolve: Mutex<Option<Box<dyn Fn() + Send>>>,
        /// What `engine_bottle_cancel_create` answers.
        cancel_reply: bool,
        /// Runs as a create returns: a cancel that lands after the create finished, before the answer.
        on_create: Mutex<Option<Box<dyn Fn() + Send>>>,
    }

    impl Fake {
        fn new(resolve: Value, create: Result<Value, String>) -> Arc<Fake> {
            Arc::new(Fake {
                calls: Mutex::new(Vec::new()),
                resolve,
                create,
                on_resolve: Mutex::new(None),
                cancel_reply: false,
                on_create: Mutex::new(None),
            })
        }
        fn good() -> Arc<Fake> {
            Fake::new(
                json!("/cx/bin"),
                Ok(json!({ "status": "done", "createdHere": true })),
            )
        }
        fn names(&self) -> Vec<String> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .map(|(op, _)| op.clone())
                .collect()
        }
        fn args(&self, op: &str) -> Option<Value> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .find(|(name, _)| name == op)
                .map(|(_, args)| args.clone())
        }
    }

    impl BridgeEngine for Fake {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            self.calls.lock().unwrap().push((op.to_string(), args));
            match op {
                "engine_cx_resolve_bin_dir" => {
                    if let Some(hook) = self.on_resolve.lock().unwrap().as_ref() {
                        hook();
                    }
                    Ok(self.resolve.clone())
                }
                "engine_bottle_cancel_create" => Ok(json!(self.cancel_reply)),
                "engine_bottle_remove_created" => Ok(json!(true)),
                "engine_bottle_create_crossover" | "engine_bottle_create_fallback" => {
                    if let Some(hook) = self.on_create.lock().unwrap().as_ref() {
                        hook();
                    }
                    self.create.clone()
                }
                "engine_bottle_reap_survivors" => Ok(json!({ "found": [] })),
                "engine_bottle_record_crossover" | "engine_bottle_record_pinned" => Ok(json!(true)),
                other => Err(format!("unexpected op {other}")),
            }
        }
    }

    fn ctx(engine: &Arc<Fake>, home: &Path) -> BottleCtx {
        BottleCtx::new(engine.clone(), PathBuf::from(home), Shutdown::new())
    }

    fn request(name: &str) -> ProvisionRequest {
        ProvisionRequest {
            bottle_name: name.to_string(),
            ..ProvisionRequest::default()
        }
    }

    const NAME: &str = "GameLibSteamBridge-206060";

    #[test]
    fn a_name_that_is_not_a_per_game_bridge_bottle_is_refused_before_any_call() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        for bad in [
            "a/../b",
            "GameLibSteam",
            "GameLibSteamBridge-",
            "GameLibSteamBridge-1a",
            "",
        ] {
            let answer = provision(&ctx(&engine, home.path()), &request(bad));
            assert_eq!(
                answer.to_json(),
                json!({ "status": "error", "error": format!("Invalid bottle name: \"{bad}\"") })
            );
        }
        assert!(engine.names().is_empty());
    }

    #[test]
    fn a_non_crossover_engine_type_is_refused_and_crossover_is_accepted() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        let mut req = request(NAME);
        req.wine_version_type = Some("toolkit".to_string());
        let answer = provision(&ctx(&engine, home.path()), &req);
        assert_eq!(
            answer.error.as_deref(),
            Some("The bridge bottle requires a CrossOver engine, got \"toolkit\"")
        );
        assert!(engine.names().is_empty());
        req.wine_version_type = Some("crossover".to_string());
        assert!(provision(&ctx(&engine, home.path()), &req).is_done());
    }

    #[test]
    fn a_ready_bottle_is_reused_with_no_engine_call() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        let dir = gamelib_steaminstall::bridge_facts::bottle_dir(home.path(), NAME);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("cxbottle.conf"), "[Bottle]\n").unwrap();
        let answer = provision(&ctx(&engine, home.path()), &request(NAME));
        assert_eq!(
            answer.to_json(),
            json!({ "status": "done", "createdHere": false })
        );
        assert!(engine.names().is_empty());
    }

    #[test]
    fn an_aborted_request_makes_no_engine_call_and_answers_provision_aborted() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        let mut req = request(NAME);
        req.aborted = true;
        let answer = provision(&ctx(&engine, home.path()), &req);
        assert_eq!(answer.error_code.as_deref(), Some(PROVISION_ABORTED));
        assert!(engine.names().is_empty());
    }

    #[test]
    fn no_crossover_answers_crossover_missing_and_asks_with_empty_hints() {
        let engine = Fake::new(Value::Null, Ok(json!(null)));
        let home = tempfile::tempdir().unwrap();
        let answer = provision(&ctx(&engine, home.path()), &request(NAME));
        assert_eq!(answer.error_code.as_deref(), Some(CROSSOVER_MISSING));
        assert_eq!(answer.error.as_deref(), Some(CROSSOVER_REQUIRED_MESSAGE));
        assert_eq!(engine.names(), ["engine_cx_resolve_bin_dir"]);
        assert_eq!(
            engine.args("engine_cx_resolve_bin_dir"),
            Some(json!({ "hintWineBins": [] }))
        );
    }

    #[test]
    fn a_crossover_create_resolves_creates_reaps_then_records_in_that_order() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        let mut req = request(NAME);
        req.create_timeout_ms = Some(60_000);
        let answer = provision(&ctx(&engine, home.path()), &req);
        assert_eq!(
            answer.to_json(),
            json!({ "status": "done", "createdHere": true })
        );
        assert_eq!(
            engine.names(),
            [
                "engine_cx_resolve_bin_dir",
                "engine_bottle_create_crossover",
                "engine_bottle_reap_survivors",
                "engine_bottle_record_crossover"
            ]
        );
        assert_eq!(
            engine.args("engine_bottle_create_crossover"),
            Some(json!({ "bottleName": NAME, "binDir": "/cx/bin", "createTimeoutMs": 60000 }))
        );
        assert_eq!(
            engine.args("engine_bottle_record_crossover"),
            Some(json!({ "bottleName": NAME, "binDir": "/cx/bin" }))
        );
    }

    #[test]
    fn a_built_in_engine_create_records_the_request_s_pin() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        let mut req = request(NAME);
        req.fallback = Some(Fallback {
            engine: json!({ "label": "Wine" }),
            pin_id: "pin-1".to_string(),
        });
        req.fallback_settings = json!({});
        let answer = provision(&ctx(&engine, home.path()), &req);
        assert_eq!(
            answer.to_json(),
            json!({ "status": "done", "createdHere": true })
        );
        assert_eq!(
            engine.names(),
            [
                "engine_bottle_create_fallback",
                "engine_bottle_record_pinned"
            ]
        );
        assert_eq!(
            engine.args("engine_bottle_record_pinned"),
            Some(json!({ "bottleName": NAME, "pinId": "pin-1", "engine": { "label": "Wine" } }))
        );
    }

    #[test]
    fn an_engine_error_answer_is_passed_through_and_records_nothing() {
        let engine = Fake::new(
            json!("/cx/bin"),
            Ok(json!({
                "status": "error", "errorCode": "crossover-create-timeout", "error": "late"
            })),
        );
        let home = tempfile::tempdir().unwrap();
        let answer = provision(&ctx(&engine, home.path()), &request(NAME));
        assert_eq!(
            answer.to_json(),
            json!({ "status": "error", "errorCode": "crossover-create-timeout", "error": "late" })
        );
        let names = engine.names();
        assert!(!names.contains(&"engine_bottle_record_crossover".to_string()));
        assert_eq!(
            names.last().map(String::as_str),
            Some("engine_bottle_reap_survivors"),
            "a failed create is reaped, as the TypeScript's kill was on every path"
        );
    }

    #[test]
    fn a_refused_create_is_not_reaped_because_nothing_started() {
        let engine = Fake::new(json!("/cx/bin"), Err("bad-args".to_string()));
        let home = tempfile::tempdir().unwrap();
        let answer = provision(&ctx(&engine, home.path()), &request(NAME));
        assert!(!answer.is_done());
        assert_eq!(answer.error_code, None);
        assert!(!engine
            .names()
            .contains(&"engine_bottle_reap_survivors".to_string()));
    }

    #[test]
    fn the_cancel_id_rides_both_creates() {
        let home = tempfile::tempdir().unwrap();
        let engine = Fake::good();
        let mut req = request(NAME);
        req.cancel_id = Some("c-1".to_string());
        provision(&ctx(&engine, home.path()), &req);
        assert_eq!(
            engine.args("engine_bottle_create_crossover").unwrap()["cancelId"],
            json!("c-1")
        );
        let engine = Fake::good();
        req.fallback = Some(Fallback {
            engine: json!({}),
            pin_id: "p".to_string(),
        });
        req.fallback_settings = json!({});
        provision(&ctx(&engine, home.path()), &req);
        assert_eq!(
            engine.args("engine_bottle_create_fallback").unwrap()["cancelId"],
            json!("c-1")
        );
        // No id, none sent.
        let engine = Fake::good();
        provision(&ctx(&engine, home.path()), &request(NAME));
        assert!(engine.args("engine_bottle_create_crossover").unwrap()["cancelId"].is_null());
    }

    #[test]
    fn a_cancel_that_lands_before_the_create_is_honoured_with_no_create_call() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx(&engine, home.path());
        let mut req = request(NAME);
        req.cancel_id = Some("c-2".to_string());
        // The cancel lands while CrossOver is being found: after the provision registered, before its create.
        let cancelling = ctx.clone();
        *engine.on_resolve.lock().unwrap() = Some(Box::new(move || {
            assert!(
                cancel(&cancelling, "c-2"),
                "a running provision knows its id"
            );
        }));
        let answer = provision(&ctx, &req);
        assert_eq!(answer.error_code.as_deref(), Some(PROVISION_ABORTED));
        assert_eq!(answer.error.as_deref(), Some("bottle creation cancelled"));
        let names = engine.names();
        assert!(!names.contains(&"engine_bottle_create_crossover".to_string()));
        assert!(
            !names.contains(&"engine_bottle_reap_survivors".to_string()),
            "nothing was started, so nothing is reaped"
        );
        // The cancel was also forwarded: the engine may be creating under that id.
        assert!(names.contains(&"engine_bottle_cancel_create".to_string()));
    }

    /// Arms `engine`'s create to cancel `id` as it returns, then provisions with that id (`builtin`: the built-in arm).
    fn provision_cancelled_late(
        engine: &Arc<Fake>,
        home: &Path,
        builtin: bool,
    ) -> (BottleCtx, ProvisionAnswer) {
        let ctx = ctx(engine, home);
        let mut req = request(NAME);
        req.cancel_id = Some("c-late".to_string());
        if builtin {
            req.fallback = Some(Fallback {
                engine: json!({}),
                pin_id: "p".to_string(),
            });
            req.fallback_settings = json!({});
        }
        let cancelling = ctx.clone();
        *engine.on_create.lock().unwrap() = Some(Box::new(move || {
            assert!(cancel(&cancelling, "c-late"), "the provision is running");
        }));
        let answer = provision(&ctx, &req);
        (ctx, answer)
    }

    #[test]
    fn a_cancel_between_the_create_returning_and_the_answer_removes_the_new_bottle() {
        for builtin in [false, true] {
            let engine = Fake::good();
            let home = tempfile::tempdir().unwrap();
            let (ctx, answer) = provision_cancelled_late(&engine, home.path(), builtin);
            assert_eq!(answer.error_code.as_deref(), Some(PROVISION_ABORTED));
            assert_eq!(answer.error.as_deref(), Some("bottle creation cancelled"));
            assert_eq!(
                engine.args("engine_bottle_remove_created"),
                Some(json!({ "bottleName": NAME })),
                "the bottle this call made is removed (builtin: {builtin})"
            );
            let names = engine.names();
            assert!(
                !names.contains(&"engine_bottle_record_crossover".to_string())
                    && !names.contains(&"engine_bottle_record_pinned".to_string()),
                "no marker is written for a cancelled bottle: {names:?}"
            );
            // Dropped from the created set: it was never in it, so a discard asks nothing more.
            let before = engine.names().len();
            assert!(!discard(&ctx, NAME));
            assert_eq!(engine.names().len(), before);
        }
    }

    #[test]
    fn a_late_cancel_never_removes_a_bottle_that_pre_existed_the_create() {
        let engine = Fake::new(
            json!("/cx/bin"),
            Ok(json!({ "status": "done", "createdHere": false })),
        );
        let home = tempfile::tempdir().unwrap();
        let (_ctx, answer) = provision_cancelled_late(&engine, home.path(), false);
        assert_eq!(answer.error_code.as_deref(), Some(PROVISION_ABORTED));
        assert!(!engine
            .names()
            .contains(&"engine_bottle_remove_created".to_string()));
    }

    #[test]
    fn a_failed_create_with_a_late_cancel_is_the_engine_s_answer_and_removes_nothing() {
        let engine = Fake::new(
            json!("/cx/bin"),
            Ok(json!({ "status": "error", "errorCode": "crossover-create-failed", "error": "x" })),
        );
        let home = tempfile::tempdir().unwrap();
        let (_ctx, answer) = provision_cancelled_late(&engine, home.path(), false);
        assert_eq!(
            answer.error_code.as_deref(),
            Some("crossover-create-failed")
        );
        assert!(!engine
            .names()
            .contains(&"engine_bottle_remove_created".to_string()));
    }

    #[test]
    fn cancel_answers_true_for_a_running_provision_or_an_engine_that_knew_the_id() {
        let home = tempfile::tempdir().unwrap();
        let mut fake = Fake::good();
        // Unknown to the crate, unknown to the engine.
        assert!(!cancel(&ctx(&fake, home.path()), "nobody"));
        // Unknown to the crate, known to the engine (a create another caller started).
        Arc::get_mut(&mut fake).unwrap().cancel_reply = true;
        assert!(cancel(&ctx(&fake, home.path()), "nobody"));
        assert_eq!(
            fake.args("engine_bottle_cancel_create"),
            Some(json!({ "cancelId": "nobody" }))
        );
    }

    #[test]
    fn a_bottle_this_provision_created_is_discarded_once_through_the_engine() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx(&engine, home.path());
        assert!(provision(&ctx, &request(NAME)).is_done());
        assert!(discard(&ctx, NAME));
        assert_eq!(
            engine.args("engine_bottle_remove_created"),
            Some(json!({ "bottleName": NAME }))
        );
        // Forgotten: a second discard asks nothing.
        let before = engine.names().len();
        assert!(!discard(&ctx, NAME));
        assert_eq!(engine.names().len(), before);
    }

    #[test]
    fn a_bottle_no_provision_here_created_is_never_discarded() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx(&engine, home.path());
        // Never provisioned in this process: a pre-existing bottle.
        assert!(!discard(&ctx, NAME));
        // Reused (createdHere false) is not created here either.
        let dir = gamelib_steaminstall::bridge_facts::bottle_dir(home.path(), NAME);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("cxbottle.conf"), "[Bottle]\n").unwrap();
        assert!(provision(&ctx, &request(NAME)).is_done());
        assert!(!discard(&ctx, NAME));
        // A foreign or shared name is refused outright, whatever was provisioned.
        for bad in ["a/../b", "GameLibSteam", "GameLibSteamBridge-1a", ""] {
            assert!(!discard(&ctx, bad), "{bad}");
        }
        assert!(
            engine.names().is_empty(),
            "no engine call for any of them: {:?}",
            engine.names()
        );
    }

    #[test]
    fn a_bottle_a_later_provision_reuses_is_no_longer_discardable() {
        // 96.1 WR-02: the created set must not outlive the install that made the bottle.
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx(&engine, home.path());
        let first = provision(&ctx, &request(NAME));
        assert_eq!(first.created_here, Some(true));
        // The create made the bottle on disk (the fake makes none, so the test does).
        let dir = gamelib_steaminstall::bridge_facts::bottle_dir(home.path(), NAME);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("cxbottle.conf"), "[Bottle]\n").unwrap();
        let second = provision(&ctx, &request(NAME));
        assert_eq!(second.created_here, Some(false));
        let before = engine.names().len();
        assert!(!discard(&ctx, NAME), "a reused bottle is never discarded");
        assert_eq!(
            engine.names().len(),
            before,
            "and nothing is asked of the engine"
        );
    }

    #[test]
    fn a_failed_create_or_a_refused_engine_answer_does_not_make_a_bottle_discardable() {
        let failed = Fake::new(
            json!("/cx/bin"),
            Ok(json!({ "status": "error", "errorCode": "crossover-create-failed", "error": "x" })),
        );
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx(&failed, home.path());
        assert!(!provision(&ctx, &request(NAME)).is_done());
        assert!(!discard(&ctx, NAME));
        assert!(!failed
            .names()
            .contains(&"engine_bottle_remove_created".to_string()));
    }

    #[test]
    fn a_cancel_that_reaches_rust_before_the_provision_registers_still_ends_it() {
        // 96.1 WR-01: the shell handles each request on its own thread, so the cancel can overtake the provision.
        for builtin in [false, true] {
            let engine = Fake::good();
            let home = tempfile::tempdir().unwrap();
            let ctx = ctx(&engine, home.path());
            assert!(
                !cancel(&ctx, "c-early"),
                "nothing was running and the engine knew no such create"
            );
            let mut req = request(NAME);
            req.cancel_id = Some("c-early".to_string());
            if builtin {
                req.fallback = Some(Fallback {
                    engine: json!({}),
                    pin_id: "p".to_string(),
                });
                req.fallback_settings = json!({});
            }
            let answer = provision(&ctx, &req);
            assert_eq!(answer.error_code.as_deref(), Some(PROVISION_ABORTED));
            let names = engine.names();
            assert!(
                !names.contains(&"engine_bottle_create_crossover".to_string())
                    && !names.contains(&"engine_bottle_create_fallback".to_string()),
                "no create ran for a provision cancelled before it registered (builtin: {builtin}): {names:?}"
            );
            // Consumed: the same id on a new provision is not cancelled again.
            assert!(provision(&ctx, &req).is_done());
        }
    }

    #[test]
    fn a_cancel_for_another_id_does_not_end_a_provision() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx(&engine, home.path());
        cancel(&ctx, "someone-else");
        let mut req = request(NAME);
        req.cancel_id = Some("mine".to_string());
        assert!(provision(&ctx, &req).is_done());
    }

    #[test]
    fn the_cancelled_before_registered_set_is_capped_and_ages_out() {
        let state = Provisions::default();
        let t0 = Instant::now();
        for n in 0..(EARLY_CANCEL_CAP + 8) {
            state.mark_at(&format!("id-{n}"), t0);
        }
        assert_eq!(state.early_cancels().len(), EARLY_CANCEL_CAP);
        // The oldest eight were dropped to make room; the newest are kept.
        assert!(!state.take_early_cancel("id-0", t0));
        assert!(state.take_early_cancel(&format!("id-{}", EARLY_CANCEL_CAP + 7), t0));
        // The same id twice is remembered once.
        state.mark_at("dup", t0);
        state.mark_at("dup", t0);
        assert!(state.take_early_cancel("dup", t0));
        assert!(!state.take_early_cancel("dup", t0));
        // Past the TTL a remembered cancel no longer ends a provision, and the next cancel prunes it.
        state.mark_at("old", t0);
        let later = t0 + EARLY_CANCEL_TTL + Duration::from_secs(1);
        assert!(!state.register_at(Some("old"), later).cancelled());
        state.mark_at("new", later);
        assert!(state.early_cancels().iter().all(|(at, _)| *at == later));
    }

    #[test]
    fn a_finished_provision_leaves_no_cancel_entry_behind() {
        let engine = Fake::good();
        let home = tempfile::tempdir().unwrap();
        let ctx = ctx(&engine, home.path());
        let mut req = request(NAME);
        req.cancel_id = Some("c-3".to_string());
        assert!(provision(&ctx, &req).is_done());
        assert!(
            !ctx.provisions.mark("c-3"),
            "the entry ended with its provision"
        );
    }

    /// No reroute (standing rule): the code of this module never names the bottled-Steam bottle.
    #[test]
    fn nothing_in_the_provision_path_names_the_bottled_steam_bottle() {
        let source = include_str!("provision.rs");
        let (code, _tests) = source.split_once("#[cfg(test)]").unwrap();
        let comment_free: String = code
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!comment_free.contains("STEAM_BOTTLE_DEFAULT_NAME"));
        assert!(!comment_free.contains("\"GameLibSteam\""));
    }
}
