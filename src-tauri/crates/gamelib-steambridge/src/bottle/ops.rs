//! The bottle lifecycle's wire ops (Phase 96.1-06 and 96.1-07, STM-04, D-05): `steambridge_bottle_stop`, the stop family
//! on the wire, `steambridge_bottle_settle`, the exit settle on the wire, and `steambridge_bottle_provision`, its
//! `_cancel` and `steambridge_bottle_discard`, the create, its cancel and the discard of a bottle this process created.
//!
//! They run behind [`crate::ops::dispatch`], which decodes nothing itself but answers `steambridge:shutting-down` once
//! shutdown has begun and holds the `steambridge` Registrant for the op's duration, so nothing here registers again.
//! The ops read the bottle context ([`super::current`]) and answer `steambridge:not-ready` before the shell's boot
//! installed it; the strict decode and the member rules run first, so a malformed payload is `bad-args` whether or not
//! a context exists.
//!
//! The decode is strict: one object, every member known (`deny_unknown_fields`), every string bounded in UTF-16 code
//! units as zod's `.length` counts them, and a member that does not belong to the mode is `bad-args`. The target
//! bottle is never an argument (T-96.1-16): it is derived from the numeric app id, and a `bottleName` the caller
//! sends is only checked against that derivation. The facts are data (D-06): Rust reads no store.
//!
//! Secret hygiene (T-28-04, T-96.1-18): nothing here logs an argument or an answer, and neither args type derives
//! `Debug` (the facts carry paths).

use serde::Deserialize;
use serde_json::{json, Value};

use super::provision::{self, Fallback, ProvisionRequest};
use super::{current, settle, stop, BottleCtx, BottleFacts};
use crate::ops::{decode, utf16_len, ID_MAX, NOT_READY, SHUTTING_DOWN};

/// The op: stop the app's own per-game bottle, or end its session with a kill.
pub const BOTTLE_STOP_OP: &str = "steambridge_bottle_stop";

/// The op: schedule or cancel the exit settle of the app's own per-game bottle.
pub const BOTTLE_SETTLE_OP: &str = "steambridge_bottle_settle";

/// The op: create or reuse the app's own per-game bottle.
pub const BOTTLE_PROVISION_OP: &str = "steambridge_bottle_provision";

/// The op: end the creation that registered a cancel id.
pub const BOTTLE_PROVISION_CANCEL_OP: &str = "steambridge_bottle_provision_cancel";

/// The op: remove a per-game bottle a provision in this process created.
pub const BOTTLE_DISCARD_OP: &str = "steambridge_bottle_discard";

/// The longest bottle name, in UTF-16 code units.
pub const BOTTLE_NAME_MAX: usize = 256;
/// The longest path, in UTF-16 code units.
pub const PATH_MAX: usize = 4096;
/// The most protected bottle names a payload carries.
pub const PROTECTED_NAMES_MAX: usize = 8;
/// The most wine binary hints a payload carries.
pub const HINT_WINE_BINS_MAX: usize = 16;
/// The longest kill bound a caller may name (5 minutes; the engine caps a kill well below it).
pub const TIMEOUT_MAX_MS: u64 = 300_000;
/// The longest engine type word a provision names (`crossover`; anything longer is refused outright).
pub const WINE_VERSION_TYPE_MAX: usize = 64;
/// The longest pin id a provision names.
pub const PIN_ID_MAX: usize = 128;
/// The most a provision's `fallbackSettings` may serialize to, in UTF-16 code units of its compact JSON: the same text
/// zod bounds with `JSON.stringify` (`BOTTLE_FALLBACK_SETTINGS_MAX`). A game's settings are a few KB.
pub const FALLBACK_SETTINGS_MAX: usize = 65_536;
/// The longest settle delay a caller may name (10 minutes; the default is [`settle::SETTLE_DELAY_MS`]).
pub const DELAY_MAX_MS: u64 = 600_000;

fn bad_args(op: &str) -> String {
    format!("{op}:bad-args")
}

/// Which of the stop family `steambridge_bottle_stop` runs.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum StopMode {
    /// [`stop::stop`]: the user's Stop. Answers `{ status, error? }`.
    Stop,
    /// [`stop::kill`]: the deadline kill. Answers `{ killed }`.
    Kill,
    /// [`stop::end_session`]: the end-of-session kill with an optional CrossOver hint. Answers `{ killed }`.
    End,
    /// [`stop::end_session_with`]: the end-of-session kill with an explicit runner. Answers `{ killed }`.
    EndWith,
}

/// `steambridge_bottle_stop`'s one argument object. No `Debug`: the facts carry paths.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BottleStopArgs {
    app_id: String,
    mode: StopMode,
    /// `end` and `end-with` only: checked against the per-game name derived from `app_id`, never used as a target.
    #[serde(default)]
    bottle_name: Option<String>,
    /// `kill`, `end` and `end-with`: required. `stop` takes none (the engine caps its kill).
    #[serde(default)]
    timeout_ms: Option<u64>,
    /// `end` only: the CrossOver wineserver hint.
    #[serde(default)]
    engine_hint: Option<String>,
    /// `end-with` only: the runner's bin directory.
    #[serde(default)]
    runner_bin_dir: Option<String>,
    /// Never on the wire (97.3-11): the op computes the facts from the head's Rust state, so a request that sends
    /// `facts` is refused as an unknown member.
    #[serde(skip)]
    facts: BottleFacts,
}

impl BottleStopArgs {
    /// Whether the payload is inside its bounds and carries exactly the members its mode takes.
    pub fn within_bounds(&self) -> bool {
        let text_ok = |s: &String, max: usize| utf16_len(s) <= max;
        if utf16_len(&self.app_id) > ID_MAX
            || !self.bottle_name.iter().all(|s| text_ok(s, BOTTLE_NAME_MAX))
            || !self.engine_hint.iter().all(|s| text_ok(s, PATH_MAX))
            || !self.runner_bin_dir.iter().all(|s| text_ok(s, PATH_MAX))
            || self.timeout_ms.is_some_and(|t| t > TIMEOUT_MAX_MS)
            || !self.facts.within_bounds()
        {
            return false;
        }
        let (bottle_name, timeout, hint, runner) = match self.mode {
            StopMode::Stop => (false, false, false, false),
            StopMode::Kill => (false, true, false, false),
            StopMode::End => (true, true, true, false),
            StopMode::EndWith => (true, true, false, true),
        };
        // A member the mode does not take must be absent; `timeoutMs` must be present exactly when the mode takes it.
        (bottle_name || self.bottle_name.is_none())
            && (hint || self.engine_hint.is_none())
            && (runner || self.runner_bin_dir.is_none())
            && self.timeout_ms.is_some() == timeout
    }
}

/// `steambridge_bottle_stop` over the installed bottle context (`NOT_READY` before the shell's boot).
pub fn stop_op(args: &[Value]) -> Result<Value, String> {
    let mut a: BottleStopArgs = decode(BOTTLE_STOP_OP, args)?;
    if !a.within_bounds() {
        return Err(bad_args(BOTTLE_STOP_OP));
    }
    let ctx = current().ok_or_else(|| NOT_READY.to_string())?;
    stop_op_over(&ctx, &mut a, &crate::head::bottle_facts)
}

/// [`stop_op`] over an explicit context and facts source (a test's own): the facts are computed here, never decoded.
/// `facts_of` answers [`NOT_READY`] before the head is installed.
pub fn stop_op_over(
    ctx: &BottleCtx,
    a: &mut BottleStopArgs,
    facts_of: &dyn Fn(&str) -> Result<BottleFacts, String>,
) -> Result<Value, String> {
    a.facts = facts_of(&a.app_id)?;
    if !a.facts.within_bounds() {
        return Err(bad_args(BOTTLE_STOP_OP));
    }
    stop_op_with(ctx, a)
}

/// [`stop_op`] over an explicit context (a test's own), the payload already decoded and bounded.
pub fn stop_op_with(ctx: &BottleCtx, a: &BottleStopArgs) -> Result<Value, String> {
    if ctx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    let timeout = a.timeout_ms;
    let killed = |killed: bool| Ok(json!({ "killed": killed }));
    match (a.mode, timeout) {
        (StopMode::Stop, _) => Ok(stop::stop(ctx, &a.app_id, &a.facts).to_json()),
        (StopMode::Kill, Some(t)) => killed(stop::kill(ctx, &a.app_id, &a.facts, t)),
        (StopMode::End, Some(t)) => killed(stop::end_session(
            ctx,
            &a.app_id,
            a.bottle_name.as_deref(),
            &a.facts,
            t,
            a.engine_hint.as_deref(),
        )),
        (StopMode::EndWith, Some(t)) => killed(stop::end_session_with(
            ctx,
            &a.app_id,
            a.bottle_name.as_deref(),
            &a.facts,
            a.runner_bin_dir.as_deref(),
            t,
        )),
        // `within_bounds` requires a bound for every mode but Stop; reaching here is a payload that skipped it.
        _ => Err(bad_args(BOTTLE_STOP_OP)),
    }
}

/// Which half of the exit settle `steambridge_bottle_settle` runs.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SettleAction {
    /// [`settle::schedule`]: arm the exit settle. Answers `{ scheduled }`.
    Schedule,
    /// [`settle::cancel`]: drop a pending settle and wait for a running reap. Answers `{ cancelled }`.
    Cancel,
}

/// `steambridge_bottle_settle`'s one argument object.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BottleSettleArgs {
    action: SettleAction,
    app_id: String,
    /// `schedule` only, and required there: [`settle::schedule`] accepts exactly the app's own per-game name.
    #[serde(default)]
    bottle_name: Option<String>,
    /// `schedule` only: the delay in milliseconds (default [`settle::SETTLE_DELAY_MS`]).
    #[serde(default)]
    delay_ms: Option<u64>,
}

impl BottleSettleArgs {
    /// Whether the payload is inside its bounds and carries exactly the members its action takes.
    pub fn within_bounds(&self) -> bool {
        if utf16_len(&self.app_id) > ID_MAX
            || self
                .bottle_name
                .as_ref()
                .is_some_and(|n| utf16_len(n) > BOTTLE_NAME_MAX)
            || self.delay_ms.is_some_and(|d| d > DELAY_MAX_MS)
        {
            return false;
        }
        match self.action {
            SettleAction::Schedule => self.bottle_name.is_some(),
            SettleAction::Cancel => self.bottle_name.is_none() && self.delay_ms.is_none(),
        }
    }
}

/// `steambridge_bottle_settle` over the installed bottle context (`NOT_READY` before the shell's boot).
///
/// A cancel blocks up to [`settle::SETTLE_CANCEL_WAIT_MS`] for a reap already running; the op runs on the shell's
/// rustInvoke worker thread, a blocking context. The wait ends when that reap's guard drops, the same instant its own
/// Registrant does, so it holds a quit no longer than the reap already does, and the exit drain is bounded on its own.
pub fn settle_op(args: &[Value]) -> Result<Value, String> {
    let a: BottleSettleArgs = decode(BOTTLE_SETTLE_OP, args)?;
    if !a.within_bounds() {
        return Err(bad_args(BOTTLE_SETTLE_OP));
    }
    let ctx = current().ok_or_else(|| NOT_READY.to_string())?;
    settle_op_with(&ctx, &a)
}

/// [`settle_op`] over an explicit context (a test's own), the payload already decoded and bounded.
pub fn settle_op_with(ctx: &BottleCtx, a: &BottleSettleArgs) -> Result<Value, String> {
    if ctx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    match (a.action, a.bottle_name.as_deref()) {
        (SettleAction::Schedule, Some(name)) => Ok(json!({
            "scheduled": settle::schedule(ctx, &a.app_id, name, a.delay_ms)
        })),
        (SettleAction::Cancel, _) => Ok(json!({ "cancelled": settle::cancel(ctx, &a.app_id) })),
        // `within_bounds` requires the name for a schedule; reaching here is a payload that skipped it.
        _ => Err(bad_args(BOTTLE_SETTLE_OP)),
    }
}

/// A cancel id the sidecar makes: 1 to 64 of `[A-Za-z0-9_-]`, the engine's own rule (`gamelib-engine`, which this
/// crate does not depend on at run time).
fn is_cancel_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// `steambridge_bottle_provision`'s one argument object. No `Debug`: the fallback settings are a setting (T-28-04).
///
/// The target is only ever the per-game bottle `bottleName` names, and [`provision::provision`] refuses a name that is
/// not exactly `GameLibSteamBridge-<digits>` before any path is built (T-96.1-19): no path or directory is an argument.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BottleProvisionArgs {
    bottle_name: String,
    /// The engine type the caller selected, when it selected one. Anything but `crossover` is refused by the provision.
    #[serde(default)]
    wine_version_type: Option<String>,
    /// The built-in engine to create with instead of CrossOver: opaque here, decoded strictly and refused when
    /// untrusted by `engine_bottle_create_fallback` (T-96.1-21). Comes with `fallback_pin_id`, or not at all.
    #[serde(default)]
    fallback_engine: Option<Value>,
    #[serde(default)]
    fallback_pin_id: Option<String>,
    /// The game's settings for the built-in engine's bottle: an object, opaque here, at most
    /// [`FALLBACK_SETTINGS_MAX`] long, and sent with `fallback_engine` or not at all (the CrossOver arm reads none). A
    /// present `null` is kept (and refused as not an object), not read as absent.
    #[serde(default, deserialize_with = "present_value")]
    fallback_settings: Option<Value>,
    #[serde(default)]
    create_timeout_ms: Option<u64>,
    hint_wine_bins: Vec<String>,
    #[serde(default)]
    cancel_id: Option<String>,
    #[serde(default)]
    aborted: Option<bool>,
}

/// A member that is present, `null` included, as `Some`: a missing one is `None` through `#[serde(default)]`.
fn present_value<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

/// Whether `settings` serializes to at most [`FALLBACK_SETTINGS_MAX`] UTF-16 code units.
fn settings_fit(settings: &Value) -> bool {
    serde_json::to_string(settings).is_ok_and(|text| utf16_len(&text) <= FALLBACK_SETTINGS_MAX)
}

impl BottleProvisionArgs {
    /// Whether the payload is inside its bounds and obeys the both-or-neither and object rules.
    pub fn within_bounds(&self) -> bool {
        let text_ok = |s: &String, max: usize| utf16_len(s) <= max;
        utf16_len(&self.bottle_name) <= BOTTLE_NAME_MAX
            && self
                .wine_version_type
                .iter()
                .all(|s| text_ok(s, WINE_VERSION_TYPE_MAX))
            && self.fallback_pin_id.iter().all(|s| text_ok(s, PIN_ID_MAX))
            && self.fallback_engine.is_some() == self.fallback_pin_id.is_some()
            && self.fallback_engine.iter().all(Value::is_object)
            && self.fallback_settings.is_some() == self.fallback_engine.is_some()
            && self
                .fallback_settings
                .iter()
                .all(|v| v.is_object() && settings_fit(v))
            && self.create_timeout_ms.is_none_or(|t| t <= TIMEOUT_MAX_MS)
            && self.hint_wine_bins.len() <= HINT_WINE_BINS_MAX
            && self.hint_wine_bins.iter().all(|s| text_ok(s, PATH_MAX))
            && self.cancel_id.iter().all(|id| is_cancel_id(id))
    }

    fn into_request(self) -> ProvisionRequest {
        let fallback = match (self.fallback_engine, self.fallback_pin_id) {
            (Some(engine), Some(pin_id)) => Some(Fallback { engine, pin_id }),
            // `within_bounds` requires both or neither; one alone is dropped with its partner.
            _ => None,
        };
        ProvisionRequest {
            bottle_name: self.bottle_name,
            wine_version_type: self.wine_version_type,
            fallback,
            fallback_settings: self.fallback_settings.unwrap_or_else(|| json!({})),
            create_timeout_ms: self.create_timeout_ms,
            hint_wine_bins: self.hint_wine_bins,
            cancel_id: self.cancel_id,
            aborted: self.aborted.unwrap_or(false),
        }
    }
}

/// `steambridge_bottle_provision` over the installed bottle context (`NOT_READY` before the shell's boot): answers
/// `{ status, errorCode?, error?, createdHere? }`, the TypeScript's `ProvisionBottleResult`.
///
/// A create may run up to the engine's 120 s cap (the built-in engine's wineboot longer): the channel is a long one.
pub fn provision_op(args: &[Value]) -> Result<Value, String> {
    let a: BottleProvisionArgs = decode(BOTTLE_PROVISION_OP, args)?;
    if !a.within_bounds() {
        return Err(bad_args(BOTTLE_PROVISION_OP));
    }
    let ctx = current().ok_or_else(|| NOT_READY.to_string())?;
    provision_op_with(&ctx, a)
}

/// [`provision_op`] over an explicit context (a test's own), the payload already decoded and bounded.
pub fn provision_op_with(ctx: &BottleCtx, a: BottleProvisionArgs) -> Result<Value, String> {
    if ctx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    Ok(provision::provision(ctx, &a.into_request()).to_json())
}

/// `steambridge_bottle_provision_cancel`'s one argument object.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BottleProvisionCancelArgs {
    cancel_id: String,
}

impl BottleProvisionCancelArgs {
    /// Whether the cancel id follows the engine's rule.
    pub fn within_bounds(&self) -> bool {
        is_cancel_id(&self.cancel_id)
    }
}

/// `steambridge_bottle_provision_cancel` over the installed bottle context: answers `{ cancelled }`, `true` when a
/// provision running here or the engine knew the id, `false` for a creation already finished.
pub fn provision_cancel_op(args: &[Value]) -> Result<Value, String> {
    let a: BottleProvisionCancelArgs = decode(BOTTLE_PROVISION_CANCEL_OP, args)?;
    if !a.within_bounds() {
        return Err(bad_args(BOTTLE_PROVISION_CANCEL_OP));
    }
    let ctx = current().ok_or_else(|| NOT_READY.to_string())?;
    provision_cancel_op_with(&ctx, &a)
}

/// [`provision_cancel_op`] over an explicit context (a test's own), the payload already decoded and bounded.
pub fn provision_cancel_op_with(
    ctx: &BottleCtx,
    a: &BottleProvisionCancelArgs,
) -> Result<Value, String> {
    if ctx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    Ok(json!({ "cancelled": provision::cancel(ctx, &a.cancel_id) }))
}

/// `steambridge_bottle_discard`'s one argument object.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BottleDiscardArgs {
    bottle_name: String,
}

impl BottleDiscardArgs {
    /// Whether the name is inside its bound. Whether it is a bottle this process created is [`provision::discard`]'s.
    pub fn within_bounds(&self) -> bool {
        utf16_len(&self.bottle_name) <= BOTTLE_NAME_MAX
    }
}

/// `steambridge_bottle_discard` over the installed bottle context: answers `{ removed }`. Only a per-game bottle that a
/// provision in this process answered `createdHere: true` for is removed; any other name answers `false` with no
/// engine call (T-96.1-19).
pub fn discard_op(args: &[Value]) -> Result<Value, String> {
    let a: BottleDiscardArgs = decode(BOTTLE_DISCARD_OP, args)?;
    if !a.within_bounds() {
        return Err(bad_args(BOTTLE_DISCARD_OP));
    }
    let ctx = current().ok_or_else(|| NOT_READY.to_string())?;
    discard_op_with(&ctx, &a)
}

/// [`discard_op`] over an explicit context (a test's own), the payload already decoded and bounded.
pub fn discard_op_with(ctx: &BottleCtx, a: &BottleDiscardArgs) -> Result<Value, String> {
    if ctx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    Ok(json!({ "removed": provision::discard(ctx, &a.bottle_name) }))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use gamelib_core::shutdown::Shutdown;
    use gamelib_steaminstall::bridge_facts::bottle_dir;

    use super::*;
    use crate::ports::BridgeEngine;

    /// Records every `(op, args)`; answers a CrossOver bin dir, a successful kill and an empty reap.
    struct Rec(Mutex<Vec<(String, Value)>>);

    impl Rec {
        fn ops(&self) -> Vec<String> {
            self.0
                .lock()
                .unwrap()
                .iter()
                .map(|(o, _)| o.clone())
                .collect()
        }
    }

    impl BridgeEngine for Rec {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            self.0.lock().unwrap().push((op.to_string(), args));
            match op {
                "engine_cx_resolve_bin_dir" => Ok(json!("/cx/bin")),
                "engine_bottle_kill_wineserver" => Ok(json!(true)),
                // 96.1-07: a create that makes the bottle, its markers, its removal and a cancel nobody knew.
                "engine_bottle_create_crossover" | "engine_bottle_create_fallback" => {
                    Ok(json!({ "status": "done", "createdHere": true }))
                }
                "engine_bottle_record_crossover"
                | "engine_bottle_record_pinned"
                | "engine_bottle_remove_created" => Ok(json!(true)),
                "engine_bottle_cancel_create" => Ok(json!(false)),
                _ => Ok(json!(null)),
            }
        }
    }

    const OWN: &str = "GameLibSteamBridge-206060";

    fn setup(bottles: &[&str]) -> (tempfile::TempDir, BottleCtx, Arc<Rec>) {
        let dir = tempfile::tempdir().unwrap();
        for b in bottles {
            std::fs::create_dir_all(bottle_dir(dir.path(), b)).unwrap();
        }
        let rec = Arc::new(Rec(Mutex::new(Vec::new())));
        let ctx = BottleCtx::new(rec.clone(), PathBuf::from(dir.path()), Shutdown::new());
        (dir, ctx, rec)
    }

    fn facts() -> Value {
        json!({
            "protectedNames": [],
            "drmRunnerBinDir": null,
            "registeredWineserverBin": null,
            "hintWineBins": []
        })
    }

    /// Runs the op over `ctx` exactly as the entry does: the strict decode, the bounds, then the context's run.
    ///
    /// The payloads still carry the recorded `facts` object: the test lifts it out (the wire refuses it) and sets it as
    /// the computed facts, which is what `stop_op` does from the head.
    fn run(ctx: &BottleCtx, mut payload: Value) -> Result<Value, String> {
        let facts = payload.as_object_mut().and_then(|o| o.remove("facts"));
        let mut a: BottleStopArgs = decode(BOTTLE_STOP_OP, &[payload])?;
        if let Some(facts) = facts {
            a.facts = serde_json::from_value(facts).map_err(|_| bad_args(BOTTLE_STOP_OP))?;
        }
        if !a.within_bounds() {
            return Err(bad_args(BOTTLE_STOP_OP));
        }
        stop_op_with(ctx, &a)
    }

    #[test]
    fn stop_of_an_absent_bottle_answers_absent_and_makes_no_engine_call() {
        let (_h, ctx, rec) = setup(&["GameLibSteamBridge-1"]);
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "stop", "facts": facts() })
            ),
            Ok(json!({ "status": "absent" }))
        );
        assert!(rec.ops().is_empty());
    }

    #[test]
    fn stop_of_an_existing_bottle_kills_once_and_reaps_once() {
        let (_h, ctx, rec) = setup(&[OWN]);
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "stop", "facts": facts() })
            ),
            Ok(json!({ "status": "stopped" }))
        );
        let ops = rec.ops();
        assert_eq!(
            ops.iter()
                .filter(|o| *o == "engine_bottle_kill_wineserver")
                .count(),
            1
        );
        assert_eq!(
            ops.iter()
                .filter(|o| *o == "engine_bottle_reap_survivors")
                .count(),
            1
        );
    }

    #[test]
    fn a_non_numeric_app_id_is_refused_with_the_guards_text_and_touches_nothing() {
        let (_h, ctx, rec) = setup(&[OWN]);
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "abc", "mode": "stop", "facts": facts() })
            ),
            Ok(json!({ "status": "refused", "error": "Invalid appId: \"abc\"" }))
        );
        assert!(rec.ops().is_empty());
    }

    #[test]
    fn the_other_modes_answer_killed() {
        let (_h, ctx, rec) = setup(&[OWN]);
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "kill", "timeoutMs": 15000, "facts": facts() })
            ),
            Ok(json!({ "killed": true }))
        );
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "end", "bottleName": OWN,
                    "timeoutMs": 10000, "engineHint": "/hint/bin/wineserver", "facts": facts() })
            ),
            Ok(json!({ "killed": true }))
        );
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "end-with", "bottleName": OWN,
                    "timeoutMs": 10000, "runnerBinDir": "/runner/bin", "facts": facts() })
            ),
            Ok(json!({ "killed": true }))
        );
        // A name that is not this app's own answers false with no engine call (end and end-with).
        let before = rec.ops().len();
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "end", "bottleName": "GameLibSteamBridge-1",
                    "timeoutMs": 10000, "facts": facts() })
            ),
            Ok(json!({ "killed": false }))
        );
        assert_eq!(rec.ops().len(), before);
    }

    #[test]
    fn a_payload_that_does_not_fit_its_mode_or_its_bounds_is_bad_args() {
        let (_h, ctx, rec) = setup(&[OWN]);
        let bad = Err(bad_args(BOTTLE_STOP_OP));
        let nine = vec!["GameLibSteam"; 9];
        let long = "a".repeat(PATH_MAX + 1);
        let with_facts = |f: Value, extra: Value| {
            let mut v = json!({ "appId": "206060", "mode": "stop", "facts": f });
            for (k, val) in extra.as_object().unwrap() {
                v[k] = val.clone();
            }
            run(&ctx, v)
        };
        // kill without a bound, stop with an engine hint, an unknown member.
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "kill", "facts": facts() })
            ),
            bad
        );
        assert_eq!(
            with_facts(facts(), json!({ "engineHint": "/x/wineserver" })),
            bad
        );
        assert_eq!(with_facts(facts(), json!({ "timeoutMs": 1000 })), bad);
        assert_eq!(with_facts(facts(), json!({ "extra": true })), bad);
        // 9 protected names, a 4097-unit path, an over-long hint list.
        let mut f = facts();
        f["protectedNames"] = json!(nine);
        assert_eq!(with_facts(f, json!({})), bad);
        let mut f = facts();
        f["drmRunnerBinDir"] = json!(long);
        assert_eq!(with_facts(f, json!({})), bad);
        let mut f = facts();
        f["hintWineBins"] = json!(vec!["/x"; HINT_WINE_BINS_MAX + 1]);
        assert_eq!(with_facts(f, json!({})), bad);
        let mut f = facts();
        f["surprise"] = json!(1);
        assert_eq!(with_facts(f, json!({})), bad);
        // A member that belongs to a different end mode.
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "end", "timeoutMs": 1, "runnerBinDir": "/r",
                    "facts": facts() })
            ),
            bad
        );
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "end-with", "timeoutMs": 1, "engineHint": "/h",
                    "facts": facts() })
            ),
            bad
        );
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "kill", "bottleName": OWN, "timeoutMs": 1,
                    "facts": facts() })
            ),
            bad
        );
        // The bound's ceiling, a wrong mode word, a negative bound.
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "kill", "timeoutMs": TIMEOUT_MAX_MS + 1,
                    "facts": facts() })
            ),
            bad
        );
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "delete", "facts": facts() })
            ),
            bad
        );
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "kill", "timeoutMs": -1, "facts": facts() })
            ),
            bad
        );
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "9".repeat(ID_MAX + 1), "mode": "stop", "facts": facts() })
            ),
            bad
        );
        assert!(rec.ops().is_empty(), "a refused payload touches nothing");
    }

    #[test]
    fn the_op_is_not_ready_before_the_boot_and_refuses_once_shutdown_began() {
        let _turn = super::super::slot_turn();
        super::super::reset_for_test();
        let valid = json!({ "appId": "206060", "mode": "stop" });
        assert_eq!(
            stop_op(std::slice::from_ref(&valid)),
            Err(NOT_READY.to_string()),
            "no context installed"
        );
        // The facts are never on the wire (97.3-11): a request that carries them is refused.
        assert_eq!(
            stop_op(&[json!({ "appId": "206060", "mode": "stop", "facts": facts() })]),
            Err(bad_args(BOTTLE_STOP_OP))
        );
        // The strict decode runs before the context is looked up.
        assert_eq!(
            stop_op(&[json!({ "appId": "206060" })]),
            Err(bad_args(BOTTLE_STOP_OP))
        );
        assert_eq!(stop_op(&[]), Err(bad_args(BOTTLE_STOP_OP)));

        let (_h, ctx, rec) = setup(&[OWN]);
        super::super::install_for_test(Arc::new(ctx.clone()));
        assert_eq!(
            stop_op(std::slice::from_ref(&valid)),
            Err(NOT_READY.to_string()),
            "a context but no head: the facts have no source"
        );
        let mut a: BottleStopArgs = decode(BOTTLE_STOP_OP, std::slice::from_ref(&valid)).unwrap();
        assert_eq!(
            stop_op_over(&ctx, &mut a, &|_| Ok(BottleFacts::default())),
            Ok(json!({ "status": "stopped" })),
            "the installed context answers over computed facts"
        );
        ctx.shutdown.token().cancel();
        let calls = rec.ops().len();
        assert_eq!(
            run(
                &ctx,
                json!({ "appId": "206060", "mode": "stop", "facts": facts() })
            ),
            Err(SHUTTING_DOWN.to_string()),
            "a cancelled shutdown refuses"
        );
        assert_eq!(rec.ops().len(), calls, "and does nothing");
        super::super::reset_for_test();
    }

    /// A timer that never fires: a settle stays pending until it is cancelled or replaced.
    struct NeverTimer;

    struct NeverHandle;

    impl settle::TimerHandle for NeverHandle {
        fn cancel(&self) {}
    }

    impl settle::SettleTimer for NeverTimer {
        fn after(
            &self,
            _delay_ms: u64,
            _fire: Box<dyn FnOnce() + Send>,
        ) -> Box<dyn settle::TimerHandle> {
            Box::new(NeverHandle)
        }
    }

    fn settle_run(ctx: &BottleCtx, payload: Value) -> Result<Value, String> {
        let a: BottleSettleArgs = decode(BOTTLE_SETTLE_OP, &[payload])?;
        if !a.within_bounds() {
            return Err(bad_args(BOTTLE_SETTLE_OP));
        }
        settle_op_with(ctx, &a)
    }

    #[test]
    fn settle_schedules_only_the_apps_own_bottle_and_cancel_answers() {
        let (_h, ctx, rec) = setup(&[]);
        let ctx = ctx.with_settle_timer(Arc::new(NeverTimer));
        assert_eq!(
            settle_run(
                &ctx,
                json!({ "action": "schedule", "appId": "206060", "bottleName": OWN })
            ),
            Ok(json!({ "scheduled": true }))
        );
        assert_eq!(
            settle_run(
                &ctx,
                json!({ "action": "schedule", "appId": "206060",
                    "bottleName": "GameLibSteamBridge-1284190", "delayMs": 6000 })
            ),
            Ok(json!({ "scheduled": false })),
            "another app's bottle is never scheduled"
        );
        assert_eq!(
            settle_run(&ctx, json!({ "action": "cancel", "appId": "206060" })),
            Ok(json!({ "cancelled": true }))
        );
        // Nothing pending or running is nothing left running: still true, and nothing is touched.
        assert_eq!(
            settle_run(&ctx, json!({ "action": "cancel", "appId": "206060" })),
            Ok(json!({ "cancelled": true }))
        );
        assert!(rec.ops().is_empty(), "no reap ran");
    }

    #[test]
    fn a_settle_payload_that_does_not_fit_its_action_or_its_bounds_is_bad_args() {
        let (_h, ctx, _rec) = setup(&[]);
        let bad = Err(bad_args(BOTTLE_SETTLE_OP));
        for payload in [
            // cancel takes neither member
            json!({ "action": "cancel", "appId": "206060", "bottleName": OWN }),
            json!({ "action": "cancel", "appId": "206060", "delayMs": 1000 }),
            // schedule needs the name, and the delay is bounded
            json!({ "action": "schedule", "appId": "206060" }),
            json!({ "action": "schedule", "appId": "206060", "bottleName": OWN,
                "delayMs": DELAY_MAX_MS + 1 }),
            json!({ "action": "schedule", "appId": "206060", "bottleName": OWN, "delayMs": -1 }),
            // a wrong action word, an unknown member, a missing id, over-long text
            json!({ "action": "fire", "appId": "206060" }),
            json!({ "action": "cancel", "appId": "206060", "extra": 1 }),
            json!({ "action": "cancel" }),
            json!({ "action": "cancel", "appId": "9".repeat(ID_MAX + 1) }),
            json!({ "action": "schedule", "appId": "206060",
                "bottleName": "n".repeat(BOTTLE_NAME_MAX + 1) }),
        ] {
            assert_eq!(settle_run(&ctx, payload.clone()), bad, "{payload}");
        }
        // The ceiling itself is accepted.
        let (_h, ctx, _rec) = setup(&[]);
        let ctx = ctx.with_settle_timer(Arc::new(NeverTimer));
        assert_eq!(
            settle_run(
                &ctx,
                json!({ "action": "schedule", "appId": "206060", "bottleName": OWN,
                    "delayMs": DELAY_MAX_MS })
            ),
            Ok(json!({ "scheduled": true }))
        );
    }

    #[test]
    fn the_settle_op_is_not_ready_before_the_boot_and_refuses_once_shutdown_began() {
        let _turn = super::super::slot_turn();
        super::super::reset_for_test();
        let valid = json!({ "action": "cancel", "appId": "206060" });
        assert_eq!(
            settle_op(std::slice::from_ref(&valid)),
            Err(NOT_READY.to_string())
        );
        assert_eq!(
            settle_op(&[json!({ "action": "cancel" })]),
            Err(bad_args(BOTTLE_SETTLE_OP))
        );
        let (_h, ctx, _rec) = setup(&[]);
        super::super::install_for_test(Arc::new(ctx.clone()));
        assert_eq!(
            settle_op(std::slice::from_ref(&valid)),
            Ok(json!({ "cancelled": true }))
        );
        ctx.shutdown.token().cancel();
        assert_eq!(settle_run(&ctx, valid), Err(SHUTTING_DOWN.to_string()));
        super::super::reset_for_test();
    }

    fn provision_run(ctx: &BottleCtx, payload: Value) -> Result<Value, String> {
        let a: BottleProvisionArgs = decode(BOTTLE_PROVISION_OP, &[payload])?;
        if !a.within_bounds() {
            return Err(bad_args(BOTTLE_PROVISION_OP));
        }
        provision_op_with(ctx, a)
    }

    fn cancel_run(ctx: &BottleCtx, payload: Value) -> Result<Value, String> {
        let a: BottleProvisionCancelArgs = decode(BOTTLE_PROVISION_CANCEL_OP, &[payload])?;
        if !a.within_bounds() {
            return Err(bad_args(BOTTLE_PROVISION_CANCEL_OP));
        }
        provision_cancel_op_with(ctx, &a)
    }

    fn discard_run(ctx: &BottleCtx, payload: Value) -> Result<Value, String> {
        let a: BottleDiscardArgs = decode(BOTTLE_DISCARD_OP, &[payload])?;
        if !a.within_bounds() {
            return Err(bad_args(BOTTLE_DISCARD_OP));
        }
        discard_op_with(ctx, &a)
    }

    /// The smallest valid provision payload for `name`.
    fn provision_payload(name: &str) -> Value {
        json!({ "bottleName": name, "hintWineBins": [] })
    }

    #[test]
    fn provision_of_a_ready_bottle_reuses_it_with_no_engine_call() {
        let (dir, ctx, rec) = setup(&[OWN]);
        std::fs::write(
            bottle_dir(dir.path(), OWN).join("cxbottle.conf"),
            "[Bottle]\n",
        )
        .unwrap();
        assert_eq!(
            provision_run(&ctx, provision_payload(OWN)),
            Ok(json!({ "status": "done", "createdHere": false }))
        );
        assert!(rec.ops().is_empty());
    }

    #[test]
    fn provision_refuses_a_name_that_is_not_a_per_game_bottle_without_a_call() {
        let (_h, ctx, rec) = setup(&[]);
        for bad in ["a/../b", "GameLibSteam", "GameLibSteamBridge-", "../x", ""] {
            assert_eq!(
                provision_run(&ctx, provision_payload(bad)),
                Ok(
                    json!({ "status": "error", "error": format!("Invalid bottle name: \"{bad}\"") })
                ),
                "{bad}"
            );
        }
        assert!(rec.ops().is_empty());
    }

    #[test]
    fn provision_creates_through_crossover_then_discard_removes_it_once() {
        let (_h, ctx, rec) = setup(&[]);
        let mut payload = provision_payload(OWN);
        payload["cancelId"] = json!("c-1");
        payload["createTimeoutMs"] = json!(60000);
        payload["hintWineBins"] = json!(["/cx/bin/wine"]);
        assert_eq!(
            provision_run(&ctx, payload),
            Ok(json!({ "status": "done", "createdHere": true }))
        );
        assert!(rec
            .ops()
            .contains(&"engine_bottle_create_crossover".to_string()));
        assert_eq!(
            discard_run(&ctx, json!({ "bottleName": OWN })),
            Ok(json!({ "removed": true }))
        );
        assert_eq!(
            discard_run(&ctx, json!({ "bottleName": OWN })),
            Ok(json!({ "removed": false })),
            "forgotten once discarded"
        );
        let removes = rec
            .ops()
            .iter()
            .filter(|o| *o == "engine_bottle_remove_created")
            .count();
        assert_eq!(removes, 1);
    }

    #[test]
    fn provision_with_a_fallback_creates_with_the_built_in_engine_and_records_the_pin() {
        let (_h, ctx, rec) = setup(&[]);
        let mut payload = provision_payload(OWN);
        payload["fallbackEngine"] = json!({ "label": "Wine" });
        payload["fallbackPinId"] = json!("pin-1");
        payload["fallbackSettings"] = json!({ "wineVersion": { "name": "x" } });
        assert_eq!(
            provision_run(&ctx, payload),
            Ok(json!({ "status": "done", "createdHere": true }))
        );
        let calls = rec.0.lock().unwrap();
        let create = calls
            .iter()
            .find(|(o, _)| o == "engine_bottle_create_fallback")
            .expect("the built-in create ran");
        assert_eq!(create.1["engine"], json!({ "label": "Wine" }));
        assert_eq!(
            create.1["fallbackSettings"],
            json!({ "wineVersion": { "name": "x" } })
        );
        assert!(calls
            .iter()
            .any(|(o, a)| o == "engine_bottle_record_pinned" && a["pinId"] == "pin-1"));
        assert!(!calls
            .iter()
            .any(|(o, _)| o == "engine_bottle_create_crossover"));
    }

    #[test]
    fn provision_payloads_that_do_not_fit_are_bad_args_and_touch_nothing() {
        let (_h, ctx, rec) = setup(&[]);
        let bad = Err(bad_args(BOTTLE_PROVISION_OP));
        let with = |k: &str, v: Value| {
            let mut p = provision_payload(OWN);
            p[k] = v;
            p
        };
        let mut engine_only = provision_payload(OWN);
        engine_only["fallbackEngine"] = json!({});
        let mut pin_only = provision_payload(OWN);
        pin_only["fallbackPinId"] = json!("p");
        // The built-in arm needs its settings; the CrossOver arm sends none (96.1 IN-04).
        let mut builtin = provision_payload(OWN);
        builtin["fallbackEngine"] = json!({});
        builtin["fallbackPinId"] = json!("p");
        let builtin_with = |settings: Value| {
            let mut p = builtin.clone();
            p["fallbackSettings"] = settings;
            p
        };
        let no_settings = builtin.clone();
        let crossover_with_settings = with("fallbackSettings", json!({}));
        let too_big_settings = builtin_with(json!({ "blob": "x".repeat(FALLBACK_SETTINGS_MAX) }));
        let mut no_hints = provision_payload(OWN);
        no_hints.as_object_mut().unwrap().remove("hintWineBins");
        let mut engine_array = provision_payload(OWN);
        engine_array["fallbackEngine"] = json!([]);
        engine_array["fallbackPinId"] = json!("p");
        for payload in [
            engine_only,
            pin_only,
            engine_array,
            no_settings,
            crossover_with_settings,
            too_big_settings,
            no_hints,
            builtin_with(json!([])),
            builtin_with(json!(null)),
            builtin_with(json!("x")),
            with("cancelId", json!("bad id")),
            with("cancelId", json!("")),
            with("cancelId", json!("a".repeat(65))),
            with("createTimeoutMs", json!(300_001)),
            with("createTimeoutMs", json!(-1)),
            with("extra", json!(true)),
            with("bottleName", json!("n".repeat(BOTTLE_NAME_MAX + 1))),
            with(
                "wineVersionType",
                json!("t".repeat(WINE_VERSION_TYPE_MAX + 1)),
            ),
            with("fallbackPinId", json!("p".repeat(PIN_ID_MAX + 1))),
            with("hintWineBins", json!(vec!["/x"; HINT_WINE_BINS_MAX + 1])),
            with("hintWineBins", json!(["h".repeat(PATH_MAX + 1)])),
            with("aborted", json!("yes")),
            json!("not an object"),
        ] {
            assert_eq!(provision_run(&ctx, payload.clone()), bad, "{payload}");
        }
        // The settings' ceiling itself is accepted on the built-in arm (`{"blob":"…"}` is 11 units of frame).
        let frame = serde_json::to_string(&json!({ "blob": "" })).unwrap().len();
        let at_ceiling = builtin_with(json!({ "blob": "x".repeat(FALLBACK_SETTINGS_MAX - frame) }));
        assert!(
            decode::<BottleProvisionArgs>(BOTTLE_PROVISION_OP, &[at_ceiling])
                .unwrap()
                .within_bounds()
        );
        // The ceilings themselves are accepted, and an aborted request is answered, not refused.
        let mut ok = provision_payload(OWN);
        ok["cancelId"] = json!("a".repeat(64));
        ok["createTimeoutMs"] = json!(TIMEOUT_MAX_MS);
        ok["aborted"] = json!(true);
        assert_eq!(
            provision_run(&ctx, ok),
            Ok(json!({
                "status": "error",
                "errorCode": "provision-aborted",
                "error": "bottle creation cancelled"
            }))
        );
        assert!(rec.ops().is_empty(), "nothing reached the engine");
    }

    #[test]
    fn the_cancel_op_answers_whether_anything_knew_the_id_and_refuses_a_bad_one() {
        let (_h, ctx, rec) = setup(&[]);
        assert_eq!(
            cancel_run(&ctx, json!({ "cancelId": "c-1" })),
            Ok(json!({ "cancelled": false })),
            "nothing registered it"
        );
        assert_eq!(rec.ops(), ["engine_bottle_cancel_create"]);
        let bad = Err(bad_args(BOTTLE_PROVISION_CANCEL_OP));
        for payload in [
            json!({ "cancelId": "bad id" }),
            json!({ "cancelId": "" }),
            json!({ "cancelId": "a".repeat(65) }),
            json!({ "cancelId": 7 }),
            json!({}),
            json!({ "cancelId": "c", "extra": 1 }),
        ] {
            assert_eq!(cancel_run(&ctx, payload.clone()), bad, "{payload}");
        }
        assert_eq!(rec.ops().len(), 1, "a bad id never reaches the engine");
    }

    #[test]
    fn the_discard_op_removes_only_a_bottle_this_process_created() {
        let (_h, ctx, rec) = setup(&[OWN]);
        // A bottle that is there, but that no provision here created: never removed.
        assert_eq!(
            discard_run(&ctx, json!({ "bottleName": OWN })),
            Ok(json!({ "removed": false }))
        );
        for name in ["a/../b", "GameLibSteam", "GameLibSteamBridge-1a", ""] {
            assert_eq!(
                discard_run(&ctx, json!({ "bottleName": name })),
                Ok(json!({ "removed": false })),
                "{name}"
            );
        }
        assert!(rec.ops().is_empty(), "no engine call for any of them");
        let bad = Err(bad_args(BOTTLE_DISCARD_OP));
        for payload in [
            json!({}),
            json!({ "bottleName": 7 }),
            json!({ "bottleName": "n".repeat(BOTTLE_NAME_MAX + 1) }),
            json!({ "bottleName": OWN, "extra": 1 }),
            json!({ "path": "/tmp/x" }),
        ] {
            assert_eq!(discard_run(&ctx, payload.clone()), bad, "{payload}");
        }
    }

    #[test]
    fn the_provision_family_is_not_ready_before_the_boot_and_refuses_once_shutdown_began() {
        let _turn = super::super::slot_turn();
        super::super::reset_for_test();
        let provision = provision_payload(OWN);
        let cancel = json!({ "cancelId": "c-1" });
        let discard = json!({ "bottleName": OWN });
        assert_eq!(
            provision_op(std::slice::from_ref(&provision)),
            Err(NOT_READY.to_string())
        );
        assert_eq!(
            provision_cancel_op(std::slice::from_ref(&cancel)),
            Err(NOT_READY.to_string())
        );
        assert_eq!(
            discard_op(std::slice::from_ref(&discard)),
            Err(NOT_READY.to_string())
        );
        // The strict decode runs before the context is looked up.
        assert_eq!(provision_op(&[]), Err(bad_args(BOTTLE_PROVISION_OP)));
        assert_eq!(
            provision_cancel_op(&[json!({ "cancelId": "bad id" })]),
            Err(bad_args(BOTTLE_PROVISION_CANCEL_OP))
        );
        assert_eq!(discard_op(&[json!({})]), Err(bad_args(BOTTLE_DISCARD_OP)));

        let (_h, ctx, rec) = setup(&[]);
        super::super::install_for_test(Arc::new(ctx.clone()));
        assert_eq!(
            provision_op(std::slice::from_ref(&provision)),
            Ok(json!({ "status": "done", "createdHere": true })),
            "the installed context answers"
        );
        ctx.shutdown.token().cancel();
        let calls = rec.ops().len();
        assert_eq!(
            provision_run(&ctx, provision),
            Err(SHUTTING_DOWN.to_string())
        );
        assert_eq!(cancel_run(&ctx, cancel), Err(SHUTTING_DOWN.to_string()));
        assert_eq!(discard_run(&ctx, discard), Err(SHUTTING_DOWN.to_string()));
        assert_eq!(rec.ops().len(), calls, "and do nothing");
        super::super::reset_for_test();
    }
}
