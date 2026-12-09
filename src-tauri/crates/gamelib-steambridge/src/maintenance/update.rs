//! The bridge update op (95.3-08, STM-03): the Rust twin of `updateBridgeGame` (`updateBridge.ts`), the chunk-level
//! delta of a bridge-installed game.
//!
//! The flow, in the TypeScript order ([`update_op_with`]):
//!
//! 1. the per-game rule (the bottle is the one `bridge_bottle_name_for(appId)` names and is never an argument,
//!    T-95.2-10), shutdown and the platform gate (off macOS the op answers [`NOT_MACOS`] and touches nothing);
//! 2. the running refusal (`refusedRunning`): the TS driver reads whether the bottle or a bridge launch is running
//!    and sends it as `running`; a running game answers an error with no call and no frame;
//! 3. `track_op` for the whole op (so `steaminstall_cancel` by app id and a quit reach it, before any read,
//!    T-95.3-17) and one flight per app: a second update of the app joins the first and gets its answer
//!    ([`crate::flight`]); a stale owed finish of an earlier update is dropped ([`finish::supersede`]);
//! 4. the update context (a context or a reply the op cannot read answers an error, no frame), the branch-unresolved
//!    refusal from the owner's cached state, then the planning frame `updating` with context
//!    [`PLANNING_CONTEXT`]. From the planning frame on, a terminal guard ends the update with one `done` if the flow
//!    unwinds;
//! 5. the estimate: the cached one when it is fresh for the target build and the run is not an opt-in change
//!    ([`PICS_TTL_MS`]), else `estimate` (the opt-in set reaches it as `chosenOptInDlc`); an error answers the
//!    error, or `abort` with one `done` when the op was cancelled;
//! 6. the free-disk check (a short disk answers `notEnoughDisk` with both sizes and no `done`: the download
//!    queue's own settles the tile, as in the TypeScript) and the cancel check that follows the disk read;
//! 7. the delta job with `oldGidByDepot`; the outcome mapping (below); then the shared follow-ups
//!    ([`run_followups`]) and the owed finish.
//!
//! The committed-delta rule (Pitfall 4): `delta.committed` is the point of no return. A committed delta is finished
//! work whatever the op's token or the job's `cancelled` status say: its follow-ups run and the update owes its
//! finish. An uncommitted job that raced a cancel, or answered `cancelled`, answers `abort` with one `done`.
//!
//! The update is two-step like the install (D-03). The op answers `{ result, drmPrefetch }` and OWES the finish
//! ([`OwedKind::Update`]); the TS driver runs the DRM tail and calls `steambridge_install_finish`, which forgets
//! the update state, sends the one `done` and the one toast. Every other path has sent its own terminal `done` (or,
//! for the refusals and the short disk, none by design).
//!
//! A reply the TypeScript narrowed fail-closed is narrowed the same way here: a context, an estimate or a job
//! outcome the op cannot read is never a success. A rejected port call reads as a bare op word (`steaminstall:
//! not-ready`); the TypeScript saw a rejection and narrowed it to the unreadable-reply copy (or, for the job, the
//! generic download failure), so an error that is only an op word reads that way here too ([`is_op_word`]).
//!
//! The cancel-before-register window (a cancel that arrives before `track_op` ran) stays open: todo
//! `2026-12-04-steam-cancel-before-op-registers-is-lost-in-rust`, `ready: blocked`. The op registers before any
//! read and the TS driver checks `signal.aborted` synchronously before calling (95.3-14); it is not claimed fixed.
//!
//! Secret hygiene (T-28-04, T-95.3-16): the log lines name the app id (digits only, the per-game rule), a branch
//! word, counts and fixed words. Nothing here logs an argument, a path, a copy or an error text.

use std::panic::{catch_unwind, AssertUnwindSafe};

use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use gamelib_steaminstall::ops::track_op;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steampoll::update::format_file_size;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use super::followups::{run_followups, RedistInput};
use super::MaintenanceCtx;
use crate::flight::{single_flight, FlightKind};
use crate::install::finish::{owe, supersede, OwedKind};
use crate::install::flow::{generic_install_error, send_status};
use crate::install::{self, InstallCtx, REDIST_SKIPPED_MAX};
use crate::ops::{ID_MAX, NOT_READY, SHUTTING_DOWN};
use crate::ports::BridgeCtx;
use crate::redist::BIN_DIR_MAX;

/// `steambridge_update`'s channel name.
pub const UPDATE_OP: &str = "steambridge_update";

/// What the op answers off macOS: it touched nothing.
pub const NOT_MACOS: &str = "steambridge_update:not-macos";

/// The hero's status context for the pre-transfer stretch (`STEAM_UPDATE_PLANNING_CONTEXT`). Rust's progress mapper
/// clears it with a plain `updating` once the job reports `planned`.
pub const PLANNING_CONTEXT: &str = "steam-update-planning";

/// The owner's PICS TTL (`STEAM_UPDATE_PICS_TTL_MS`): a cached estimate older than this is recomputed.
pub const PICS_TTL_MS: u64 = 600_000;

/// The most opt-in DLC ids one update carries: a game has far fewer, and the set reaches the estimate and the job.
pub const OPT_IN_MAX: usize = 1024;

/// The longest opt-in DLC id: a `u32`'s digits.
const OPT_IN_ID_MAX: usize = 10;

/// What `parseBridgeUpdateContext` and `parseEstimateReply` (`installReplies.ts`) read a reply the op cannot
/// narrow as, byte for byte.
const UNREADABLE: &str = "The Steam install service gave no usable reply";

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

fn bad_args() -> String {
    format!("{UPDATE_OP}:bad-args")
}

/// `steambridge_update`'s one argument object. The bottle is not an argument: it is derived from the numeric app
/// id, and `bottleSettings.wineCrossoverBottle` is only checked against it.
///
/// The `Debug` derive is deliberately absent (T-28-04): `bottleSettings` and `wineserverBinDir` can carry paths.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateArgs {
    pub app_id: String,
    /// Whether the game's bottle runs it or a bridge launch is in flight (`isBridgeGameRunning`), read by the TS
    /// driver, which owns the monitors.
    pub running: bool,
    /// An unattended update (the TS logs the reason it did not start).
    #[serde(default)]
    pub unattended: bool,
    /// The complete set of opt-in DLC the user wants enabled; present (even empty) turns the job into an add or
    /// remove of that DLC's depots.
    #[serde(default)]
    pub opt_in_dlc: Option<Vec<String>>,
    /// The game's bottle settings, an object. Opaque but for `wineCrossoverBottle`. Exactly one of this and
    /// [`UpdateArgs::redist_skipped`] is sent.
    #[serde(default)]
    pub bottle_settings: Option<Value>,
    /// The wineserver's bin directory for the session end, absolute. Only valid with `bottle_settings`.
    #[serde(default)]
    pub wineserver_bin_dir: Option<String>,
    /// Why the redist pass is skipped (the caller's reason), sent instead of `bottle_settings`.
    #[serde(default)]
    pub redist_skipped: Option<String>,
}

impl UpdateArgs {
    /// Every string within its bound (UTF-16 code units, as zod counts); exactly one of `bottleSettings` and
    /// `redistSkipped`; `wineserverBinDir`, when sent, with settings, absolute and free of NUL; the opt-in DLC ids
    /// each 1 to 10 ASCII digits, none repeated, at most [`OPT_IN_MAX`].
    pub fn within_bounds(&self) -> bool {
        utf16_len(&self.app_id) <= ID_MAX
            && self.bottle_settings.is_some() != self.redist_skipped.is_some()
            && self
                .redist_skipped
                .as_deref()
                .is_none_or(|reason| utf16_len(reason) <= REDIST_SKIPPED_MAX)
            && self.wineserver_bin_dir.as_deref().is_none_or(|dir| {
                self.bottle_settings.is_some()
                    && utf16_len(dir) <= BIN_DIR_MAX
                    && !dir.contains('\0')
                    && std::path::Path::new(dir).is_absolute()
            })
            && self.opt_in_dlc.as_deref().is_none_or(opt_in_within_bounds)
    }

    /// The per-game rule: the per-game bottle name the numeric app id names, `None` unless `bottleSettings`, when
    /// sent, names exactly that bottle in `wineCrossoverBottle`. A non-numeric app id names no bottle.
    pub fn per_game_bottle(&self) -> Option<String> {
        let name = bridge_bottle_name_for(&self.app_id)?;
        let Some(settings) = &self.bottle_settings else {
            return Some(name);
        };
        let given = settings.as_object()?.get("wineCrossoverBottle")?.as_str()?;
        (given == name).then_some(name)
    }

    /// The bottle name when every entry rule that needs no context holds.
    fn valid_bottle(&self) -> Option<String> {
        if !self.within_bounds() {
            return None;
        }
        self.per_game_bottle()
    }
}

fn opt_in_within_bounds(ids: &[String]) -> bool {
    ids.len() <= OPT_IN_MAX
        && ids.iter().enumerate().all(|(i, id)| {
            (1..=OPT_IN_ID_MAX).contains(&id.len())
                && id.bytes().all(|b| b.is_ascii_digit())
                && !ids[..i].contains(id)
        })
}

/// `steambridge_update` over the installed install and maintenance contexts (`NOT_READY` while either is
/// missing, before the shell's boot). The per-game rule runs first, so a payload naming another bottle is
/// `bad-args` whether or not a context exists.
pub fn update_op(bridge: &BridgeCtx, args: &UpdateArgs) -> Result<Value, String> {
    args.valid_bottle().ok_or_else(bad_args)?;
    let ictx = install::current().ok_or_else(|| NOT_READY.to_string())?;
    let mctx = super::current().ok_or_else(|| NOT_READY.to_string())?;
    update_op_with(bridge, &ictx, &mctx, args)
}

/// [`update_op`] over explicit contexts (a test's own). Answers `{ result, drmPrefetch }`; `result` is the
/// `InstallResult` the TypeScript returned.
pub fn update_op_with(
    bridge: &BridgeCtx,
    ictx: &InstallCtx,
    mctx: &MaintenanceCtx,
    args: &UpdateArgs,
) -> Result<Value, String> {
    // The per-game rule first, on every platform: a payload naming any other bottle is refused the same way
    // everywhere, and the refusal reads no context.
    let Some(bottle) = args.valid_bottle() else {
        return Err(bad_args());
    };
    if ictx.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    if ictx.platform != "darwin" {
        return Err(NOT_MACOS.to_string());
    }
    let app = args.app_id.as_str();
    if args.running {
        // A value, read in a log line and the update result, so rendered unescaped (quick 261204-bjt).
        let error = mctx.copies.t_unescaped(
            "gamelib:steam.update.refusedRunning",
            "Quit {{title}} before updating it.",
            &params(&[("title", title_of(ictx, app))]),
        );
        return Ok(answer(json!({ "status": "error", "error": error })));
    }
    // Registered before any read or spawn: a cancel by app id and a quit both reach the run from here.
    let tracked = track_op(&ictx.shutdown, "bridge update", app);
    single_flight(FlightKind::Update, app, || {
        // A finish still owed for this app is stale: its update is over and this one sends its own frames. The
        // table never holds two records for one app, and the stale one sends nothing.
        supersede(app);
        // A panic anywhere in the flow has already ended the update on the renderer (the terminal guard sent the
        // one `done`); here it becomes the op's `panic` word, so a caller and every joiner get an answer.
        catch_unwind(AssertUnwindSafe(|| {
            run(bridge, ictx, mctx, args, &bottle, tracked.token())
        }))
        .map_err(|_| {
            log::error!("{UPDATE_OP}: the update panicked for {app}");
            format!("{UPDATE_OP}:panic")
        })
    })
}

/// The wire answer of the op: `{ result, drmPrefetch }`.
fn answer_with(result: Value, drm_prefetch: Value) -> Value {
    json!({ "result": result, "drmPrefetch": drm_prefetch })
}

/// The wire answer with no DRM prefetch.
fn answer(result: Value) -> Value {
    answer_with(result, Value::Null)
}

/// `{ status: "error", error }`.
fn error_answer(error: String) -> Value {
    answer(json!({ "status": "error", "error": error }))
}

/// The fail-closed answer for what the op cannot read or reach (the generic download failure, with a retry):
/// what `updateBridgeGame` surfaced when a step threw. No frame is sent with it.
fn generic_update_error() -> Value {
    answer(generic_install_error())
}

pub(super) fn params(pairs: &[(&str, String)]) -> Map<String, Value> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_string(), Value::String(value.clone())))
        .collect()
}

/// The library entry's title, else the app id (`getGameInfo().title || appId`).
pub(super) fn title_of(ictx: &InstallCtx, app: &str) -> String {
    ictx.library
        .title(app)
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| app.to_string())
}

/// A word safe for a log line: lowercase letters, digits, `-`, `_` and `.` up to 40 long, else `unspecified`.
pub(super) fn safe_word(text: &str) -> &str {
    if !text.is_empty()
        && text.len() <= 40
        && text.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.')
        })
    {
        text
    } else {
        "unspecified"
    }
}

/// Whether an error text is only an op word (`steaminstall:not-ready`, `steaminstall:bad-args`): two lowercase
/// words around one colon, no space. A real error is a copy or a message, which always has a space or none of
/// that shape. The TypeScript saw a rejected call where Rust sees such a word.
pub(super) fn is_op_word(text: &str) -> bool {
    let part = |s: &str| {
        !s.is_empty()
            && s.len() <= 48
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
    };
    text.split_once(':')
        .is_some_and(|(ns, word)| part(ns) && part(word))
}

fn is_string_array(value: &Value) -> bool {
    value
        .as_array()
        .is_some_and(|items| items.iter().all(Value::is_string))
}

/// Where a bridge install lives and what it has installed (`BridgeUpdateContext`).
pub(super) struct UpdateContext {
    pub(super) bridge_bottle_name: String,
    pub(super) steamapps_dir: String,
    pub(super) installdir: String,
    pub(super) branch: String,
    /// Installed GID per depot id, exact strings (they exceed 2^53), a repeated depot keeping its first position
    /// and its last GID (as `new Map(pairs)` did).
    pub(super) old_gid_by_depot: Vec<(String, String)>,
}

/// `parseBridgeUpdateContext`: the context, or the error text. A reply the op cannot read is [`UNREADABLE`], so no
/// update runs against a guessed bottle.
pub(super) fn parse_context(reply: &Value) -> Result<UpdateContext, String> {
    let unreadable = || UNREADABLE.to_string();
    let Some(object) = reply.as_object() else {
        return Err(unreadable());
    };
    if let Some(error) = object.get("error") {
        return Err(match error.as_str() {
            Some(text) if !is_op_word(text) => text.to_string(),
            _ => unreadable(),
        });
    }
    let text = |member: &str| object.get(member)?.as_str().map(str::to_string);
    let mut pairs: Vec<(String, String)> = Vec::new();
    for pair in object
        .get("oldGidByDepot")
        .and_then(Value::as_array)
        .ok_or_else(unreadable)?
    {
        let pair = pair.as_array().filter(|p| p.len() == 2);
        let (Some(depot), Some(gid)) = (
            pair.and_then(|p| p[0].as_str()),
            pair.and_then(|p| p[1].as_str()),
        ) else {
            return Err(unreadable());
        };
        match pairs.iter_mut().find(|(d, _)| d == depot) {
            Some(slot) => slot.1 = gid.to_string(),
            None => pairs.push((depot.to_string(), gid.to_string())),
        }
    }
    match (
        text("bridgeBottleName"),
        text("steamappsDir"),
        text("installdir"),
        text("branch"),
    ) {
        (Some(bridge_bottle_name), Some(steamapps_dir), Some(installdir), Some(branch)) => {
            Ok(UpdateContext {
                bridge_bottle_name,
                steamapps_dir,
                installdir,
                branch,
                old_gid_by_depot: pairs,
            })
        }
        _ => Err(unreadable()),
    }
}

/// A `SteamUpdateEstimate`, narrowed (`narrowEstimate`).
struct Estimate {
    target_build: String,
    peak_bytes: f64,
    old_manifest_available: bool,
    computed_at: f64,
}

fn narrow_estimate(raw: &Value) -> Option<Estimate> {
    let object = raw.as_object()?;
    let number = |member: &str| object.get(member)?.as_f64();
    number("downloadBytes")?;
    Some(Estimate {
        target_build: object.get("targetBuild")?.as_str()?.to_string(),
        peak_bytes: number("peakBytes")?,
        old_manifest_available: object.get("oldManifestAvailable")?.as_bool()?,
        computed_at: number("computedAt")?,
    })
}

/// `parseEstimateReply`: the estimate, or the error text. A reply the op cannot read is [`UNREADABLE`], so no
/// estimate is used that Rust did not compute.
fn parse_estimate(reply: &Value) -> Result<Estimate, String> {
    if let Some(error) = reply.as_object().and_then(|o| o.get("error")) {
        return Err(match error.as_str() {
            Some(text) if !is_op_word(text) => text.to_string(),
            _ => UNREADABLE.to_string(),
        });
    }
    narrow_estimate(reply).ok_or_else(|| UNREADABLE.to_string())
}

/// The status a job answered.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum JobStatus {
    Done,
    Error,
    Cancelled,
}

/// The delta report of a delta job (`narrowDelta`), as far as the update reads it.
struct Delta {
    file_fallback: bool,
    changed_files: Vec<String>,
    committed: bool,
}

/// What the delta job answered, narrowed (`parseDepotOutcome`).
pub(super) struct Outcome {
    pub(super) status: JobStatus,
    pub(super) error: Option<String>,
    pub(super) error_action: Option<String>,
    delta: Option<Delta>,
    /// The depots a verify skipped (`skippedDepots`), in the job's order.
    pub(super) skipped_depots: Vec<String>,
    /// Whether a verify job rewrote any damaged file (`repaired`, 95.3-02); a job that does not say is `false`.
    pub(super) repaired: bool,
}

fn narrow_delta(raw: &Value) -> Option<Delta> {
    let object = raw.as_object()?;
    let mode = object.get("mode")?.as_str()?;
    if !matches!(mode, "chunk" | "commit_resume" | "file_fallback") {
        return None;
    }
    let files = |member: &str| -> Option<Vec<String>> {
        let list = object.get(member)?;
        is_string_array(list).then(|| {
            list.as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| f.as_str().map(str::to_string))
                .collect()
        })
    };
    let changed_files = files("changedFiles")?;
    files("removedFiles")?;
    for member in ["reusedBytes", "cdnBytes", "peakBytes"] {
        object.get(member)?.as_f64()?;
    }
    Some(Delta {
        file_fallback: mode == "file_fallback",
        changed_files,
        committed: object.get("committed")?.as_bool()?,
    })
}

/// The outcome of a job whose reply cannot be read: never a success.
fn failed_outcome() -> Outcome {
    let generic = generic_install_error();
    Outcome {
        status: JobStatus::Error,
        error: generic["error"].as_str().map(str::to_string),
        error_action: generic["errorAction"].as_str().map(str::to_string),
        delta: None,
        skipped_depots: Vec::new(),
        repaired: false,
    }
}

/// `parseDepotOutcome`. A malformed reply, a rejection (an error that is only an op word) and a delta that cannot
/// be read are the generic download failure with a retry: never a `done` the update would finish.
pub(super) fn parse_outcome(reply: &Value) -> Outcome {
    let Some(object) = reply.as_object() else {
        return failed_outcome();
    };
    let status = match object.get("status").and_then(Value::as_str) {
        Some("done") => JobStatus::Done,
        Some("error") => JobStatus::Error,
        Some("cancelled") => JobStatus::Cancelled,
        _ => return failed_outcome(),
    };
    let optional_string = |member: &str| -> Result<Option<String>, ()> {
        match object.get(member) {
            None => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(()),
        }
    };
    let (Ok(error), Ok(error_action)) = (optional_string("error"), optional_string("errorAction"))
    else {
        return failed_outcome();
    };
    if error.as_deref().is_some_and(is_op_word)
        || error_action
            .as_deref()
            .is_some_and(|a| !matches!(a, "retry" | "signIn" | "none"))
        || object
            .get("skippedDepots")
            .is_some_and(|s| !is_string_array(s))
    {
        return failed_outcome();
    }
    let delta = match object.get("delta") {
        None => None,
        Some(raw) => match narrow_delta(raw) {
            Some(delta) => Some(delta),
            None => return failed_outcome(),
        },
    };
    let skipped_depots = object
        .get("skippedDepots")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|d| d.as_str().map(str::to_string))
        .collect();
    Outcome {
        status,
        error,
        error_action,
        delta,
        skipped_depots,
        repaired: object.get("repaired").and_then(Value::as_bool) == Some(true),
    }
}

/// The terminal guard: armed once the planning frame is sent, settled when the flow returns. A flow that unwinds
/// never reaches the settle, so the drop ends the update the way the TypeScript's `finally` did: it sends the one
/// `done` that clears the tile. No toast and no marker, and nothing is owed (the update did not finish); the drop
/// never panics itself.
struct TerminalGuard<'a> {
    ctx: &'a InstallCtx,
    app_id: &'a str,
    armed: bool,
}

impl Drop for TerminalGuard<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let (ctx, app) = (self.ctx, self.app_id);
        let sent = catch_unwind(AssertUnwindSafe(|| {
            log::error!("{UPDATE_OP}: the update ended abnormally for {app}");
            send_status(ctx, app, "done", None);
        }));
        if sent.is_err() {
            log::error!("{UPDATE_OP}: the terminal frame was not sent for {app}");
        }
    }
}

/// One `unattended=true update not started|failed: <word>` line (a fixed word, never an error text).
fn log_unattended(args: &UpdateArgs, phase: &str, word: &str) {
    if args.unattended {
        log::info!(
            "{UPDATE_OP}: appId {} unattended=true update {phase}: {word}",
            args.app_id
        );
    }
}

/// Cancelled before the job: the tile settles with the one `done` and the update answers `abort`.
fn abort(ictx: &InstallCtx, app: &str) -> Value {
    send_status(ictx, app, "done", None);
    answer(json!({ "status": "abort" }))
}

/// The flow, once the flight is led.
fn run(
    bridge: &BridgeCtx,
    ictx: &InstallCtx,
    mctx: &MaintenanceCtx,
    args: &UpdateArgs,
    bottle: &str,
    cancel: &CancelToken,
) -> Value {
    let mut guard = TerminalGuard {
        ctx: ictx,
        app_id: args.app_id.as_str(),
        armed: false,
    };
    let out = run_flow(bridge, ictx, mctx, args, bottle, cancel, &mut guard);
    guard.armed = false;
    out
}

/// A cached estimate for the build detection currently sees, if still fresh (`freshCachedEstimate`).
fn fresh_cached_estimate(mctx: &MaintenanceCtx, state: Option<&Value>) -> Option<Estimate> {
    let state = state?;
    let estimate = narrow_estimate(state.get("estimate")?)?;
    let fresh = state.get("targetBuild").and_then(Value::as_str)
        == Some(estimate.target_build.as_str())
        && (mctx.clock.now_ms() as f64) - estimate.computed_at < PICS_TTL_MS as f64;
    fresh.then_some(estimate)
}

fn run_flow(
    bridge: &BridgeCtx,
    ictx: &InstallCtx,
    mctx: &MaintenanceCtx,
    args: &UpdateArgs,
    bottle: &str,
    cancel: &CancelToken,
    guard: &mut TerminalGuard<'_>,
) -> Value {
    let app = args.app_id.as_str();
    let title = title_of(ictx, app);

    let context = match parse_context(&mctx.depot.update_context(app)) {
        Ok(context) => context,
        Err(error) => {
            log_unattended(args, "not started", "context");
            return error_answer(error);
        }
    };
    // A context naming any bottle but the app's own per-game one is not trusted (T-95.2-10, T-95.3-16).
    if context.bridge_bottle_name != bottle {
        log::warn!("{UPDATE_OP}: the context names another bottle for {app}");
        log_unattended(args, "not started", "context");
        return generic_update_error();
    }

    let state = mctx.library.update_state(app);
    if state
        .as_ref()
        .and_then(|s| s.get("reason"))
        .and_then(Value::as_str)
        == Some("branch-unresolved")
    {
        let error = mctx.copies.t_unescaped(
            "gamelib:steam.update.branchUnknown",
            "GameLib can't see the {{branch}} branch of {{title}}, so it can't update it.",
            &params(&[("branch", context.branch.clone()), ("title", title)]),
        );
        log_unattended(args, "not started", "branch-unresolved");
        return error_answer(error);
    }

    // The planning stretch: label the hero until the job reports `planned` (WR-07). From here a flow that unwinds
    // is ended by the guard.
    send_status(ictx, app, "updating", Some(PLANNING_CONTEXT));
    guard.armed = true;

    // An opt-in change was not part of a cached estimate, so it computes its own.
    let opt_in = args.opt_in_dlc.as_ref();
    let estimate = match opt_in
        .is_none()
        .then(|| fresh_cached_estimate(mctx, state.as_ref()))
        .flatten()
    {
        Some(cached) => cached,
        None => {
            let mut estimate_args = json!({ "appId": app });
            if let Some(ids) = opt_in {
                estimate_args["chosenOptInDlc"] = json!(ids);
            }
            match parse_estimate(&mctx.depot.estimate(estimate_args, cancel)) {
                Ok(estimate) => estimate,
                Err(error) => {
                    if cancel.is_cancelled() {
                        return abort(ictx, app);
                    }
                    log_unattended(args, "not started", "estimate");
                    return error_answer(error);
                }
            }
        }
    };
    if cancel.is_cancelled() {
        return abort(ictx, app);
    }

    // An unreadable volume is a step that threw: the download queue's own `done` settles the tile.
    let Some(free) = mctx.depot.disk_free_bytes(&context.steamapps_dir) else {
        log_unattended(args, "not started", "disk-unreadable");
        return generic_update_error();
    };
    if free < estimate.peak_bytes {
        let error = mctx.copies.t_unescaped(
            "gamelib:steam.update.notEnoughDisk",
            "Not enough free space to update {{title}}: needs {{needed}} free, {{available}} available.",
            &params(&[
                ("title", title),
                ("needed", format_file_size(estimate.peak_bytes)),
                ("available", format_file_size(free)),
            ]),
        );
        log_unattended(args, "not started", "not-enough-disk");
        return error_answer(error);
    }
    // A cancel during the disk read found no job to stop, so it is lost unless it is seen here.
    if cancel.is_cancelled() {
        return abort(ictx, app);
    }

    log::info!(
        "{UPDATE_OP}: appId {app} starting delta (branch {}, oldManifest={})",
        safe_word(&context.branch),
        estimate.old_manifest_available
    );
    if let Some(ids) = opt_in {
        log::info!("{UPDATE_OP}: appId {app} opt-in DLC set of {}", ids.len());
    }
    // `oldGidByDepot` (as `[depotId, gid]` pairs in ACF order) makes the job a chunk-level delta.
    let mut opts = json!({
        "os": "windows",
        "branch": context.branch,
        "targetSteamappsDir": context.steamapps_dir,
        "installdir": context.installdir,
        "defaultSteamPath": mctx.depot.default_steam_path(),
        "oldGidByDepot": context.old_gid_by_depot.iter().map(|(d, g)| json!([d, g])).collect::<Vec<_>>(),
    });
    if let Some(ids) = opt_in {
        opts["chosenOptInDlc"] = json!(ids);
    }
    let outcome = parse_outcome(
        &mctx
            .depot
            .download_depots(json!({ "appId": app, "opts": opts }), cancel),
    );

    // Commit is the point of no return: a committed delta is finished work whatever the token says, so its
    // follow-ups (shim re-handover, redists, cache invalidation) must run. An abort that raced an uncommitted job
    // still reports cancelled (D-UAT-09).
    let committed = outcome.delta.as_ref().is_some_and(|d| d.committed);
    if !committed && (outcome.status == JobStatus::Cancelled || cancel.is_cancelled()) {
        return abort(ictx, app);
    }
    if outcome.status == JobStatus::Error {
        log::warn!("{UPDATE_OP}: appId {app} failed");
        log_unattended(args, "failed", "job");
        send_status(ictx, app, "done", None);
        let mut result = json!({ "status": "error" });
        if let Some(error) = outcome.error {
            result["error"] = json!(error);
        }
        if let Some(action) = outcome.error_action {
            result["errorAction"] = json!(action);
        }
        return answer(result);
    }

    let (full_reconcile, changed_paths) = match &outcome.delta {
        Some(delta) => (delta.file_fallback, delta.changed_files.as_slice()),
        None => (true, [].as_slice()),
    };
    let report = run_followups(
        bridge,
        ictx,
        app,
        bottle,
        RedistInput {
            settings: args.bottle_settings.as_ref(),
            skipped: args.redist_skipped.as_deref(),
            wineserver_bin_dir: args.wineserver_bin_dir.as_deref(),
        },
        full_reconcile,
        changed_paths,
    );
    if !report.errors.is_empty() {
        log::warn!(
            "{UPDATE_OP}: appId {app} follow-ups reported {} error(s)",
            report.errors.len()
        );
    }
    // The finish forgets the update state, sends the one `done` and the one toast. It is OWED, so the TS driver's
    // DRM tail runs before the tile settles.
    owe(
        ictx,
        app,
        OwedKind::Update {
            opt_in_dlc: opt_in.is_some(),
            library: mctx.library.clone(),
        },
    );
    answer_with(json!({ "status": "done" }), report.drm_prefetch)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use super::super::ports::MaintenanceDepot;
    use super::super::test_fakes::MFake;
    use super::*;
    use crate::flight::flight_joiners;
    use crate::install::finish::owed_count_for;
    use crate::install::test_fakes::{bridge_ctx_over, Fake, Gate, MemStore};

    fn call(app: &str) -> Value {
        json!({ "appId": app, "running": false, "redistSkipped": "no engine" })
    }

    fn args(v: Value) -> UpdateArgs {
        serde_json::from_value(v).expect("a good payload decodes")
    }

    struct Rig {
        fake: Arc<Fake>,
        m: Arc<MFake>,
        store: Arc<MemStore>,
    }

    impl Rig {
        fn new(app: &str) -> Rig {
            let fake = Fake::new();
            *fake.title.lock().unwrap() = Some("Synthetic Game".to_string());
            Rig {
                fake,
                m: MFake::new(),
                store: MemStore::with_entries(&[app]),
            }
        }

        fn run_args(&self, platform: &'static str, a: &UpdateArgs) -> Result<Value, String> {
            update_op_with(
                &bridge_ctx_over(self.store.clone()),
                &self.fake.ctx(platform),
                &self.m.ctx(),
                a,
            )
        }

        fn run(&self, app: &str) -> Result<Value, String> {
            self.run_args("darwin", &args(call(app)))
        }
    }

    #[test]
    fn a_committed_delta_runs_the_calls_in_order_then_the_followups_and_owes_the_finish() {
        let app = "830001";
        let rig = Rig::new(app);
        let ictx = rig.fake.ctx("darwin");
        let out = update_op_with(
            &bridge_ctx_over(rig.store.clone()),
            &ictx,
            &rig.m.ctx(),
            &args(call(app)),
        )
        .expect("answered");
        assert_eq!(out["result"], json!({ "status": "done" }));
        assert_eq!(rig.m.call_names(), ["context", "estimate", "disk", "job"]);
        // Resolve and place ran after the job.
        assert!(
            rig.fake
                .step_calls
                .load(std::sync::atomic::Ordering::SeqCst)
                >= 2
        );
        // The planning frame only: the `done` and the toast are the finish's.
        assert_eq!(rig.fake.statuses(), ["updating"]);
        let first = rig.fake.emits.lock().unwrap()[0].1.clone();
        assert_eq!(first[0]["context"], PLANNING_CONTEXT);
        assert_eq!(rig.fake.toasts.lock().unwrap().len(), 0);
        assert_eq!(rig.m.invalidate_count(), 0);
        assert_eq!(owed_count_for(app), 1);
        assert!(install::finish::finish(&ictx, app));
        assert_eq!(rig.fake.statuses(), ["updating", "done"]);
        let toasts = rig.fake.toasts.lock().unwrap().clone();
        assert_eq!(toasts.len(), 1);
        assert_eq!(toasts[0].0, "Synthetic Game");
        assert_eq!(toasts[0].2, "Update finished");
        assert_eq!(rig.m.invalidate_count(), 1);
        assert_eq!(owed_count_for(app), 0);
    }

    #[test]
    fn the_job_opts_are_the_contexts_and_carry_the_old_gids_in_order() {
        let app = "830002";
        let rig = Rig::new(app);
        rig.run(app).expect("answered");
        let job = rig.m.call_arg("job").expect("a job ran");
        assert_eq!(job["appId"], app);
        assert_eq!(
            job["opts"],
            json!({
                "os": "windows",
                "branch": "public",
                "targetSteamappsDir": "/gamelib-steambridge-test-home/steamapps",
                "installdir": "Game",
                "defaultSteamPath": "/gamelib-steambridge-test-home/steam",
                "oldGidByDepot": [["1001", "11"], ["1002", "22"]]
            })
        );
        assert_eq!(rig.m.call_arg("estimate"), Some(json!({ "appId": app })));
        install::finish::finish(&rig.fake.ctx("darwin"), app);
    }

    #[test]
    fn a_running_game_answers_the_refusal_with_no_call_and_no_frame() {
        let app = "830003";
        let rig = Rig::new(app);
        let mut a = call(app);
        a["running"] = json!(true);
        let out = rig.run_args("darwin", &args(a.clone())).expect("answered");
        assert_eq!(
            out,
            json!({
                "result": { "status": "error", "error": "Quit Synthetic Game before updating it." },
                "drmPrefetch": null
            })
        );
        assert!(rig.m.call_names().is_empty());
        assert!(rig.fake.nothing_sent());
        assert_eq!(owed_count_for(app), 0);
        // With no library title the app id stands in.
        *rig.fake.title.lock().unwrap() = None;
        let out = rig.run_args("darwin", &args(a)).expect("answered");
        assert_eq!(out["result"]["error"], "Quit 830003 before updating it.");
    }

    #[test]
    fn two_updates_of_one_app_run_one_flow_and_both_get_the_same_answer() {
        let app = "830004";
        let rig = Rig::new(app);
        let (entered_tx, entered_rx) = channel();
        let (release_tx, release_rx) = channel::<()>();
        *rig.m.job_gate.lock().unwrap() = Some(Gate {
            entered: entered_tx,
            release: release_rx,
        });
        let ictx = Arc::new(rig.fake.ctx("darwin"));
        let mctx = Arc::new(rig.m.ctx());
        let bridge = Arc::new(bridge_ctx_over(rig.store.clone()));
        let leader = {
            let (ictx, mctx, bridge) = (ictx.clone(), mctx.clone(), bridge.clone());
            std::thread::spawn(move || update_op_with(&bridge, &ictx, &mctx, &args(call(app))))
        };
        entered_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the leader is inside the job");
        let joiner = {
            let (ictx, mctx, bridge) = (ictx.clone(), mctx.clone(), bridge.clone());
            std::thread::spawn(move || update_op_with(&bridge, &ictx, &mctx, &args(call(app))))
        };
        let deadline = Instant::now() + Duration::from_secs(10);
        while flight_joiners(app) != Some(1) {
            assert!(Instant::now() < deadline, "the second caller never joined");
            std::thread::sleep(Duration::from_millis(5));
        }
        release_tx.send(()).unwrap();
        let first = leader.join().expect("leader returned");
        let second = joiner.join().expect("joiner returned");
        assert_eq!(first, second);
        assert!(first.is_ok());
        assert_eq!(
            rig.m.call_names(),
            ["context", "estimate", "disk", "job"],
            "one flow ran"
        );
        assert_eq!(rig.fake.statuses(), ["updating"]);
        assert_eq!(owed_count_for(app), 1, "one finish is owed");
        assert!(install::finish::finish(&ictx, app));
        assert_eq!(rig.fake.statuses(), ["updating", "done"]);
        assert_eq!(flight_joiners(app), None, "the flight is over");
    }

    #[test]
    fn a_planted_member_or_a_bad_shape_is_refused_and_a_bad_bound_fails_the_bounds() {
        let with = |key: &str, value: Value| {
            let mut v = call("830005");
            v[key] = value;
            v
        };
        for v in [
            with("bottle", json!("../x")),
            with("bottleName", json!("GameLibSteamBridge")),
            with("running", json!("no")),
            with("unattended", json!(1)),
            with("optInDlc", json!("900301")),
            with("appId", json!(830005)),
        ] {
            assert!(
                serde_json::from_value::<UpdateArgs>(v.clone()).is_err(),
                "{v}"
            );
        }
        let mut missing = call("830005");
        missing.as_object_mut().unwrap().remove("running");
        assert!(serde_json::from_value::<UpdateArgs>(missing).is_err());
        let settings = |bottle: &str| json!({ "wineCrossoverBottle": bottle });
        let mut both = call("830005");
        both["bottleSettings"] = settings("GameLibSteamBridge-830005");
        let mut other_bottle = call("830005");
        other_bottle
            .as_object_mut()
            .unwrap()
            .remove("redistSkipped");
        other_bottle["bottleSettings"] = settings("GameLibSteamBridge");
        let mut bin_without_settings = call("830005");
        bin_without_settings["wineserverBinDir"] = json!("/opt/bin");
        let mut relative_bin = call("830005");
        relative_bin
            .as_object_mut()
            .unwrap()
            .remove("redistSkipped");
        relative_bin["bottleSettings"] = settings("GameLibSteamBridge-830005");
        relative_bin["wineserverBinDir"] = json!("bin");
        let mut neither = call("830005");
        neither.as_object_mut().unwrap().remove("redistSkipped");
        for (why, v) in [
            ("both settings and a skip reason", both),
            ("settings naming the shared bottle", other_bottle),
            ("a bin directory without settings", bin_without_settings),
            ("a relative bin directory", relative_bin),
            ("neither settings nor a skip reason", neither),
            ("a non-numeric app id", call("7x")),
            ("an over-long app id", call(&"9".repeat(ID_MAX + 1))),
            ("a repeated opt-in id", with("optInDlc", json!(["1", "1"]))),
            ("a non-digit opt-in id", with("optInDlc", json!(["1x"]))),
            (
                "an over-long opt-in id",
                with("optInDlc", json!(["12345678901"])),
            ),
            ("an empty opt-in id", with("optInDlc", json!([""]))),
        ] {
            let a = args(v);
            assert!(a.valid_bottle().is_none(), "{why}");
            let rig = Rig::new("830005");
            assert_eq!(rig.run_args("darwin", &a), Err(bad_args()), "{why}");
            assert!(rig.m.call_names().is_empty(), "{why}");
            assert!(rig.fake.nothing_sent(), "{why}");
        }
        let good = args(with("optInDlc", json!(["313250", "7"])));
        assert!(good.valid_bottle().is_some());
        let empty = args(with("optInDlc", json!([])));
        assert!(empty.valid_bottle().is_some(), "an empty set is a set");
        let many: Vec<String> = (0..=OPT_IN_MAX).map(|i| i.to_string()).collect();
        assert!(args(with("optInDlc", json!(many))).valid_bottle().is_none());
    }

    #[test]
    fn off_macos_the_op_answers_not_macos_and_touches_nothing() {
        for platform in ["linux", "win32"] {
            let rig = Rig::new("830006");
            assert_eq!(
                rig.run_args(platform, &args(call("830006"))),
                Err(NOT_MACOS.to_string())
            );
            assert!(rig.m.call_names().is_empty());
            assert!(rig.fake.nothing_sent());
            assert_eq!(flight_joiners("830006"), None);
        }
        assert_eq!(NOT_MACOS, "steambridge_update:not-macos");
    }

    #[test]
    fn after_shutdown_began_the_op_answers_shutting_down_and_touches_nothing() {
        use gamelib_core::shutdown::Shutdown;
        let rig = Rig::new("830007");
        let shutdown = Shutdown::new();
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        let ictx = rig.fake.ctx_with("darwin", shutdown);
        assert_eq!(
            update_op_with(
                &bridge_ctx_over(rig.store.clone()),
                &ictx,
                &rig.m.ctx(),
                &args(call("830007"))
            ),
            Err(SHUTTING_DOWN.to_string())
        );
        assert!(rig.m.call_names().is_empty());
        assert!(rig.fake.nothing_sent());
    }

    #[test]
    fn the_op_answers_not_ready_while_either_context_is_missing_and_bad_args_first() {
        let _i = install::SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let _m = super::super::SLOT_TURN
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        install::reset_for_test();
        super::super::reset_for_test();
        let bridge = bridge_ctx_over(MemStore::with_entries(&["830008"]));
        let a = args(call("830008"));
        assert_eq!(update_op(&bridge, &a), Err(NOT_READY.to_string()));
        let fake = Fake::new();
        install::install_for_test(Arc::new(fake.ctx("darwin")));
        assert_eq!(update_op(&bridge, &a), Err(NOT_READY.to_string()));
        install::reset_for_test();
        super::super::install_for_test(Arc::new(MFake::new().ctx()));
        assert_eq!(update_op(&bridge, &a), Err(NOT_READY.to_string()));
        // The per-game rule answers before any context is read.
        let bad = args(call("7x"));
        assert_eq!(update_op(&bridge, &bad), Err(bad_args()));
        super::super::reset_for_test();
        assert!(fake.nothing_sent());
    }

    fn dones(rig: &Rig) -> usize {
        rig.fake.statuses().iter().filter(|s| *s == "done").count()
    }

    fn set_job(rig: &Rig, answer: Value) {
        *rig.m.job_answer.lock().unwrap() = answer;
    }

    fn uncommitted() -> Value {
        json!({
            "status": "done",
            "delta": {
                "mode": "chunk", "changedFiles": [], "removedFiles": [],
                "reusedBytes": 0, "cdnBytes": 0, "peakBytes": 0, "committed": false
            }
        })
    }

    #[test]
    fn a_cancel_during_the_estimate_the_disk_read_or_the_job_answers_abort_with_one_done() {
        for (i, (after, calls)) in [
            ("estimate", vec!["context", "estimate"]),
            ("disk", vec!["context", "estimate", "disk"]),
            ("job", vec!["context", "estimate", "disk", "job"]),
        ]
        .into_iter()
        .enumerate()
        {
            let app = format!("83010{i}");
            let rig = Rig::new(&app);
            *rig.m.cancel_after.lock().unwrap() = Some(after);
            if after == "job" {
                set_job(&rig, uncommitted());
            }
            let out = rig.run(&app).expect("answered");
            assert_eq!(out["result"], json!({ "status": "abort" }), "{after}");
            assert_eq!(rig.m.call_names(), calls, "{after}");
            assert_eq!(rig.fake.statuses(), ["updating", "done"], "{after}");
            assert_eq!(owed_count_for(&app), 0, "{after}: nothing is owed");
            assert_eq!(rig.fake.toasts.lock().unwrap().len(), 0, "{after}");
            assert_eq!(rig.m.invalidate_count(), 0, "{after}");
        }
    }

    #[test]
    fn a_cancelled_estimate_error_is_an_abort_and_an_uncancelled_one_is_the_error() {
        let app = "830110";
        let rig = Rig::new(app);
        *rig.m.estimate_answer.lock().unwrap() = json!({ "error": "cancelled" });
        *rig.m.cancel_after.lock().unwrap() = Some("estimate");
        let out = rig.run(app).expect("answered");
        assert_eq!(out["result"], json!({ "status": "abort" }));
        assert_eq!(dones(&rig), 1);

        let app = "830111";
        let rig = Rig::new(app);
        *rig.m.estimate_answer.lock().unwrap() =
            json!({ "error": "Steam sign-in unavailable (no-session)" });
        let out = rig.run(app).expect("answered");
        assert_eq!(
            out["result"],
            json!({ "status": "error", "error": "Steam sign-in unavailable (no-session)" })
        );
        assert_eq!(rig.m.call_names(), ["context", "estimate"]);
        assert_eq!(
            rig.fake.statuses(),
            ["updating"],
            "no done on an estimate error"
        );
    }

    #[test]
    fn a_job_that_answered_cancelled_is_abort_unless_its_delta_was_committed() {
        let app = "830112";
        let rig = Rig::new(app);
        set_job(&rig, json!({ "status": "cancelled" }));
        let out = rig.run(app).expect("answered");
        assert_eq!(out["result"], json!({ "status": "abort" }));
        assert_eq!(rig.fake.statuses(), ["updating", "done"]);
        assert_eq!(owed_count_for(app), 0);

        let app = "830113";
        let rig = Rig::new(app);
        let mut committed = uncommitted();
        committed["status"] = json!("cancelled");
        committed["delta"]["committed"] = json!(true);
        set_job(&rig, committed);
        let out = rig.run(app).expect("answered");
        assert_eq!(out["result"], json!({ "status": "done" }));
        assert_eq!(owed_count_for(app), 1, "a committed delta owes its finish");
        assert_eq!(rig.fake.statuses(), ["updating"]);
        install::finish::finish(&rig.fake.ctx("darwin"), app);
        assert_eq!(rig.fake.statuses(), ["updating", "done"]);
    }

    #[test]
    fn a_committed_delta_finishes_even_when_the_token_was_cancelled_after_the_job() {
        let app = "830114";
        let rig = Rig::new(app);
        *rig.m.cancel_after.lock().unwrap() = Some("job");
        let out = rig.run(app).expect("answered");
        assert_eq!(out["result"], json!({ "status": "done" }));
        assert_eq!(owed_count_for(app), 1);
        assert_eq!(rig.fake.statuses(), ["updating"]);
        install::finish::finish(&rig.fake.ctx("darwin"), app);
        assert_eq!(dones(&rig), 1);
        assert_eq!(rig.m.invalidate_count(), 1);
    }

    #[test]
    fn a_job_error_sends_one_done_maps_through_and_owes_nothing() {
        let app = "830115";
        let rig = Rig::new(app);
        set_job(
            &rig,
            json!({ "status": "error", "error": "boom", "errorAction": "retry" }),
        );
        let out = rig.run(app).expect("answered");
        assert_eq!(
            out["result"],
            json!({ "status": "error", "error": "boom", "errorAction": "retry" })
        );
        assert_eq!(rig.fake.statuses(), ["updating", "done"]);
        assert_eq!(owed_count_for(app), 0);
        assert_eq!(
            rig.fake
                .step_calls
                .load(std::sync::atomic::Ordering::SeqCst),
            0,
            "no follow-ups"
        );
    }

    #[test]
    fn a_job_reply_that_cannot_be_read_or_is_a_rejected_call_is_the_generic_retryable_failure() {
        let generic = json!({
            "status": "error", "error": "The Steam download failed.", "errorAction": "retry"
        });
        for (i, reply) in [
            Value::Null,
            json!("done"),
            json!({ "status": "weird" }),
            json!({ "status": "done", "delta": { "mode": "chunk" } }),
            json!({ "status": "done", "delta": { "mode": "other", "changedFiles": [],
                "removedFiles": [], "reusedBytes": 0, "cdnBytes": 0, "peakBytes": 0,
                "committed": true } }),
            json!({ "status": "error", "error": "steaminstall:not-ready" }),
            json!({ "status": "error", "error": "x", "errorAction": "later" }),
            json!({ "status": "done", "skippedDepots": [1] }),
            json!({ "status": "error", "error": 7 }),
        ]
        .into_iter()
        .enumerate()
        {
            let app = format!("83012{i}");
            let rig = Rig::new(&app);
            set_job(&rig, reply.clone());
            let out = rig.run(&app).expect("answered");
            assert_eq!(out["result"], generic, "{reply}");
            assert_eq!(rig.fake.statuses(), ["updating", "done"], "{reply}");
            assert_eq!(owed_count_for(&app), 0, "{reply}");
        }
    }

    #[test]
    fn a_context_error_or_an_unreadable_context_answers_its_error_with_no_frame_and_no_estimate() {
        let cases: Vec<(Value, &str)> = vec![
            (
                json!({ "error": "No bridge install found" }),
                "No bridge install found",
            ),
            (json!({ "error": "steaminstall:not-ready" }), UNREADABLE),
            (json!({ "error": 7 }), UNREADABLE),
            (json!({ "steamappsDir": 7 }), UNREADABLE),
            (Value::Null, UNREADABLE),
            (json!("x"), UNREADABLE),
            (
                json!({
                    "bridgeBottleName": "b", "steamappsDir": "/s", "installdir": "g",
                    "branch": "public", "oldGidByDepot": [["1"]]
                }),
                UNREADABLE,
            ),
            (
                json!({
                    "bridgeBottleName": "b", "steamappsDir": "/s", "installdir": "g",
                    "branch": "public", "oldGidByDepot": "x"
                }),
                UNREADABLE,
            ),
        ];
        for (i, (reply, error)) in cases.into_iter().enumerate() {
            let app = format!("83013{i}");
            let rig = Rig::new(&app);
            *rig.m.context_answer.lock().unwrap() = Some(reply.clone());
            let out = rig.run(&app).expect("answered");
            assert_eq!(
                out["result"],
                json!({ "status": "error", "error": error }),
                "{reply}"
            );
            assert_eq!(rig.m.call_names(), ["context"], "{reply}");
            assert!(rig.fake.nothing_sent(), "{reply}");
        }
    }

    #[test]
    fn a_context_naming_another_bottle_is_the_generic_failure_with_no_frame() {
        let app = "830140";
        let rig = Rig::new(app);
        let mut context = MFake::good_context(app);
        context["bridgeBottleName"] = json!("GameLibSteamBridge");
        *rig.m.context_answer.lock().unwrap() = Some(context);
        let out = rig.run(app).expect("answered");
        assert_eq!(
            out["result"],
            json!({ "status": "error", "error": "The Steam download failed.", "errorAction": "retry" })
        );
        assert_eq!(rig.m.call_names(), ["context"]);
        assert!(rig.fake.nothing_sent());
    }

    #[test]
    fn a_repeated_depot_keeps_its_first_position_and_its_last_gid() {
        let app = "830141";
        let rig = Rig::new(app);
        let mut context = MFake::good_context(app);
        context["oldGidByDepot"] = json!([["1", "a"], ["2", "b"], ["1", "c"]]);
        *rig.m.context_answer.lock().unwrap() = Some(context);
        rig.run(app).expect("answered");
        assert_eq!(
            rig.m.call_arg("job").unwrap()["opts"]["oldGidByDepot"],
            json!([["1", "c"], ["2", "b"]])
        );
        install::finish::finish(&rig.fake.ctx("darwin"), app);
    }

    #[test]
    fn a_branch_unresolved_state_refuses_with_no_frame_and_the_branch_in_the_copy() {
        let app = "830150";
        let rig = Rig::new(app);
        *rig.m.state.lock().unwrap() = Some(json!({ "reason": "branch-unresolved" }));
        let out = rig.run(app).expect("answered");
        assert_eq!(
            out["result"],
            json!({
                "status": "error",
                "error": "GameLib can't see the public branch of Synthetic Game, so it can't update it."
            })
        );
        assert_eq!(rig.m.call_names(), ["context"]);
        assert!(rig.fake.nothing_sent());
    }

    #[test]
    fn a_short_disk_refuses_with_both_sizes_and_no_done_and_an_unreadable_volume_is_generic() {
        let app = "830151";
        let rig = Rig::new(app);
        *rig.m.estimate_answer.lock().unwrap() = json!({
            "targetBuild": "200", "downloadBytes": 1, "peakBytes": 13.0 * 1073741824.0,
            "oldManifestAvailable": true, "computedAt": 0
        });
        *rig.m.disk_free.lock().unwrap() = Some(4.0 * 1073741824.0);
        let out = rig.run(app).expect("answered");
        assert_eq!(
            out["result"],
            json!({
                "status": "error",
                "error": "Not enough free space to update Synthetic Game: needs 13 GiB free, 4 GiB available."
            })
        );
        assert_eq!(rig.m.call_names(), ["context", "estimate", "disk"]);
        assert_eq!(rig.fake.statuses(), ["updating"], "no done on a short disk");
        assert_eq!(owed_count_for(app), 0);

        let app = "830152";
        let rig = Rig::new(app);
        *rig.m.disk_free.lock().unwrap() = None;
        let out = rig.run(app).expect("answered");
        assert_eq!(out["result"]["status"], "error");
        assert_eq!(out["result"]["errorAction"], "retry");
        assert_eq!(rig.m.call_names(), ["context", "estimate", "disk"]);
        assert_eq!(rig.fake.statuses(), ["updating"]);
    }

    fn cached_state(computed_at: u64, target: &str) -> Value {
        json!({
            "kind": "bridge", "state": "stale", "targetBuild": target,
            "estimate": {
                "targetBuild": "200", "downloadBytes": 5, "peakBytes": 1000,
                "oldManifestAvailable": true, "computedAt": computed_at
            }
        })
    }

    #[test]
    fn a_fresh_cached_estimate_for_the_target_build_skips_the_estimate_and_a_stale_one_does_not() {
        for (i, (now, target, skipped)) in [
            (1_000u64, "200", true),
            (600_000 + 1_000, "200", false),
            (1_000, "300", false),
        ]
        .into_iter()
        .enumerate()
        {
            let app = format!("83016{i}");
            let rig = Rig::new(&app);
            rig.m.now_ms.store(now, std::sync::atomic::Ordering::SeqCst);
            *rig.m.state.lock().unwrap() = Some(cached_state(500, target));
            rig.run(&app).expect("answered");
            let names = rig.m.call_names();
            assert_eq!(!names.contains(&"estimate"), skipped, "{now} {target}");
            install::finish::finish(&rig.fake.ctx("darwin"), &app);
        }
    }

    #[test]
    fn an_opt_in_run_skips_a_fresh_cached_estimate_passes_the_set_and_toasts_the_dlc_copy() {
        let app = "830170";
        let rig = Rig::new(app);
        rig.m
            .now_ms
            .store(1_000, std::sync::atomic::Ordering::SeqCst);
        *rig.m.state.lock().unwrap() = Some(cached_state(500, "200"));
        let mut a = call(app);
        a["optInDlc"] = json!(["313250"]);
        let ictx = rig.fake.ctx("darwin");
        update_op_with(
            &bridge_ctx_over(rig.store.clone()),
            &ictx,
            &rig.m.ctx(),
            &args(a),
        )
        .expect("answered");
        assert_eq!(rig.m.call_names(), ["context", "estimate", "disk", "job"]);
        assert_eq!(
            rig.m.call_arg("estimate"),
            Some(json!({ "appId": app, "chosenOptInDlc": ["313250"] }))
        );
        assert_eq!(
            rig.m.call_arg("job").unwrap()["opts"]["chosenOptInDlc"],
            json!(["313250"])
        );
        install::finish::finish(&ictx, app);
        assert_eq!(
            rig.fake.toasts.lock().unwrap()[0].2,
            "Optional content updated"
        );
    }

    #[test]
    fn an_empty_opt_in_set_is_still_an_opt_in_run() {
        let app = "830171";
        let rig = Rig::new(app);
        let mut a = call(app);
        a["optInDlc"] = json!([]);
        let ictx = rig.fake.ctx("darwin");
        update_op_with(
            &bridge_ctx_over(rig.store.clone()),
            &ictx,
            &rig.m.ctx(),
            &args(a),
        )
        .expect("answered");
        assert_eq!(
            rig.m.call_arg("estimate"),
            Some(json!({ "appId": app, "chosenOptInDlc": [] }))
        );
        install::finish::finish(&ictx, app);
        assert_eq!(
            rig.fake.toasts.lock().unwrap()[0].2,
            "Optional content updated"
        );
    }

    #[test]
    fn a_failed_invalidate_is_swallowed_and_the_finish_still_sends_its_done_and_toast() {
        let app = "830172";
        let rig = Rig::new(app);
        rig.m
            .invalidate_fails
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let ictx = rig.fake.ctx("darwin");
        let out = update_op_with(
            &bridge_ctx_over(rig.store.clone()),
            &ictx,
            &rig.m.ctx(),
            &args(call(app)),
        )
        .expect("answered");
        assert_eq!(out["result"], json!({ "status": "done" }));
        assert!(install::finish::finish(&ictx, app));
        assert_eq!(rig.m.invalidate_count(), 1);
        assert_eq!(rig.fake.statuses(), ["updating", "done"]);
        assert_eq!(rig.fake.toasts.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_new_update_drops_a_stale_owed_finish_and_sends_no_extra_done() {
        let app = "830173";
        let rig = Rig::new(app);
        rig.run(app).expect("first");
        assert_eq!(owed_count_for(app), 1);
        rig.run(app).expect("second");
        assert_eq!(owed_count_for(app), 1, "one record, never two");
        let ictx = rig.fake.ctx("darwin");
        assert!(install::finish::finish(&ictx, app));
        assert!(!install::finish::finish(&ictx, app), "nothing is left owed");
        assert_eq!(dones(&rig), 1, "one done for the two runs");
    }

    #[test]
    fn a_panic_after_the_planning_frame_sends_one_done_owes_nothing_and_answers_the_panic_word() {
        struct PanickingDepot(Arc<MFake>);
        impl MaintenanceDepot for PanickingDepot {
            fn update_context(&self, app_id: &str) -> Value {
                self.0.update_context(app_id)
            }
            fn estimate(&self, _: Value, _: &CancelToken) -> Value {
                panic!("scripted estimate panic");
            }
            fn download_depots(&self, a: Value, c: &CancelToken) -> Value {
                self.0.download_depots(a, c)
            }
            fn verify(&self, a: Value, c: &CancelToken) -> Value {
                self.0.verify(a, c)
            }
            fn installed_depots(&self, d: &str, a: &str) -> Option<Value> {
                self.0.installed_depots(d, a)
            }
            fn disk_free_bytes(&self, p: &str) -> Option<f64> {
                self.0.disk_free_bytes(p)
            }
            fn default_steam_path(&self) -> String {
                self.0.default_steam_path()
            }
        }
        let app = "830180";
        let rig = Rig::new(app);
        let mut mctx = rig.m.ctx();
        mctx.depot = Arc::new(PanickingDepot(rig.m.clone()));
        let result = update_op_with(
            &bridge_ctx_over(rig.store.clone()),
            &rig.fake.ctx("darwin"),
            &mctx,
            &args(call(app)),
        );
        assert_eq!(result, Err("steambridge_update:panic".to_string()));
        assert_eq!(rig.fake.statuses(), ["updating", "done"]);
        assert_eq!(owed_count_for(app), 0);
        assert_eq!(flight_joiners(app), None, "no flight is left behind");
        // The next update runs.
        assert!(rig.run(app).is_ok());
        install::finish::finish(&rig.fake.ctx("darwin"), app);
    }

    #[test]
    fn a_panic_before_the_planning_frame_sends_no_done() {
        struct PanickingContext;
        impl MaintenanceDepot for PanickingContext {
            fn update_context(&self, _: &str) -> Value {
                panic!("scripted context panic");
            }
            fn estimate(&self, _: Value, _: &CancelToken) -> Value {
                Value::Null
            }
            fn download_depots(&self, _: Value, _: &CancelToken) -> Value {
                Value::Null
            }
            fn verify(&self, _: Value, _: &CancelToken) -> Value {
                Value::Null
            }
            fn installed_depots(&self, _: &str, _: &str) -> Option<Value> {
                None
            }
            fn disk_free_bytes(&self, _: &str) -> Option<f64> {
                None
            }
            fn default_steam_path(&self) -> String {
                String::new()
            }
        }
        let app = "830181";
        let rig = Rig::new(app);
        let mut mctx = rig.m.ctx();
        mctx.depot = Arc::new(PanickingContext);
        let result = update_op_with(
            &bridge_ctx_over(rig.store.clone()),
            &rig.fake.ctx("darwin"),
            &mctx,
            &args(call(app)),
        );
        assert_eq!(result, Err("steambridge_update:panic".to_string()));
        assert!(rig.fake.nothing_sent(), "the tile was never labelled");
    }

    #[test]
    fn an_op_word_is_two_lowercase_words_around_one_colon_and_a_message_is_not() {
        for word in [
            "steaminstall:not-ready",
            "steaminstall:bad-args",
            "steambridge_update:panic",
        ] {
            assert!(is_op_word(word), "{word}");
        }
        for text in [
            "",
            "cancelled",
            "boom",
            "No bridge install found",
            "Steam sign-in unavailable (no-session)",
            "ENOENT: no such file",
            "a:b:c",
            "Steam:Not-Ready",
        ] {
            assert!(!is_op_word(text), "{text}");
        }
    }

    #[test]
    fn a_log_word_is_a_short_lowercase_token_and_anything_else_is_unspecified() {
        assert_eq!(safe_word("public"), "public");
        assert_eq!(safe_word("beta-1.2"), "beta-1.2");
        assert_eq!(safe_word("/home/u/branch"), "unspecified");
        assert_eq!(safe_word("Public"), "unspecified");
        assert_eq!(safe_word(""), "unspecified");
        assert_eq!(safe_word(&"a".repeat(41)), "unspecified");
    }
}
