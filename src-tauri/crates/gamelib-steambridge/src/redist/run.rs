//! One shared-redist pass over one bottle (95.1-07, 95.1-12): the Rust twin of `run` in
//! `sharedRedistInstall.ts`.
//!
//! The order is the TypeScript's: read the ledger through the version gate, work out the known-fix opt-in,
//! repair a leftover display-driver marker ([`restore_display`], 95.1-08), answer `settled` when the ledger
//! already settled at that opt-in, else clear a stale `settled` mark. Then (95.1-12) the download of the
//! declared depots through the [`crate::ports::RedistDownload`] port, and per depot and per entry: the HasRunKey
//! query (already marked: done), the `gameStatusUpdate` `redist` frame, every argv built before any runs, the
//! null display window opened lazily with the ledger marker written first, the Mono repair for a DirectX
//! depot on a built-in engine, each installer under [`REDIST_PROCESS_TIMEOUT`], the exit classified, the mark
//! written, done recorded; afterwards the display restore, and the settle.
//!
//! The failure arms (95.1-13). A done entry whose HasRunKey mark is owed gets the mark retried; an entry
//! rejected at the depot's current GID, or backed off after repeated failures at it, is skipped (the backoff
//! leaves the pass unsettled, the rejection does not). A failed, thrown or timed-out installer is counted in
//! the ledger per GID ([`REDIST_FAILURE_BACKOFF_AFTER`] failures, [`REDIST_TIMEOUT_BACKOFF_AFTER`] when the
//! last was a timeout, then [`REDIST_FAILURE_BACKOFF`] on the pinned clock), and an argv that cannot be built
//! rejects the entry at its GID. The pass settles only through [`SettleFacts::settles`].
//!
//! The repair and the session end (95.1-08). A bottle can be left on Wine's null display driver by a run that
//! died (the switch is 95.1-12's; the marker it writes first is already in the ledger). The repair puts the
//! Graphics value back with two verified attempts, then always ends the bottle's wineserver session so the game
//! starts fresh on the restored driver, and clears the marker only when both held. Every wine step goes
//! through the [`crate::ports::WineRunner`] port with its bound; every engine call through
//! [`crate::ports::BridgeEngine`].
//!
//! Cancel and quit (95.1-16). The run's own cancel (`steaminstall_cancel` by app id, the run's `TrackedOp`
//! token) stops the pass before its next entry or ends the running installer, still restores the display (two
//! verified attempts, on a fresh token) and ends the session within their bounds, answers `cancelled` and never
//! settles. The app's quit (`ctx.shutdown`'s token) is different: the exit drain has 3.5 s and a restore plus a
//! session end cannot be promised inside it, so once the app is quitting the pass skips both, writes nothing
//! more to the ledger (its `displayDriver` marker stays, and the next run repairs the bottle first, Pitfall 4)
//! and answers `cancelled`; the running installer and its tree are reclaimed by the wine seam on the same token.
//!
//! Locking. A pass writes the ledger (the marker clear, the stale-settled clear, the entry marks later) through
//! [`write_ledger`], whose temp file has a fixed name, so two passes on one bottle must never write at once.
//! The caller ([`super::install_op`]) runs the whole pass as the one flight for the app id
//! ([`super::single_flight`]), as the TypeScript in-flight map did; nothing here may be called outside it.
//!
//! Secret hygiene (T-28-04): a log line carries the app id and a reason word, never a path or a ledger key.

use std::fs;
use std::path::Path;
use std::time::Duration;

use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::redist::InstallScriptEntry;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::bottle::session_end::{kill_and_reap, SessionEnd};

use super::ledger::{
    read_ledger_noted, write_ledger, DisplayDriver, FailureRecord, Ledger, LedgerWriteError,
    ReadNote, Settled,
};
use super::pure::{
    build_has_run_key_add_parts, build_has_run_key_query_parts, build_mono_support_msi_parts,
    build_redist_process_command_parts, build_wine_graphics_delete_parts,
    build_wine_graphics_query_parts, build_wine_graphics_set_parts, entry_applies_to_bottle,
    is_redist_success_exit, normalise_shared_redist_opt_in, parse_reg_query_dword,
    parse_reg_query_graphics, shared_redist_ledger_key, system_reg_has_wine_mono,
    to_bottle_windows_path,
};
use super::{RedistCtx, RedistInstallArgs};
use crate::place::iso_from_millis;
use crate::ports::WineOutcome;

/// The bound on one installer process (`REDIST_PROCESS_TIMEOUT_MS`): a hung installer is killed with its tree.
pub const REDIST_PROCESS_TIMEOUT: Duration = Duration::from_millis(300_000);
/// The bound on one `reg` step (`REG_TIMEOUT_MS`).
const REG_TIMEOUT: Duration = Duration::from_secs(15);
/// The bound on the session end's `wineserver -k` (`SESSION_END_TIMEOUT_MS`).
const SESSION_END_TIMEOUT_MS: u64 = 20_000;
/// Consecutive failures of one entry at one GID before it is backed off (`REDIST_FAILURE_BACKOFF_AFTER`, WR-04).
pub const REDIST_FAILURE_BACKOFF_AFTER: u64 = 3;
/// The same, when the last failure was a timeout: each one cost the launch five minutes
/// (`REDIST_TIMEOUT_BACKOFF_AFTER`).
pub const REDIST_TIMEOUT_BACKOFF_AFTER: u64 = 2;
/// How long a backed-off entry is skipped after its last failure before one more attempt
/// (`REDIST_FAILURE_BACKOFF_MS`, 72 h).
pub const REDIST_FAILURE_BACKOFF: Duration = Duration::from_secs(72 * 60 * 60);

/// How a pass ended: the `status` of the op's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassStatus {
    /// Nothing is left to do at this opt-in.
    Settled,
    /// The pass stopped with work possibly left (the ledger did not settle).
    Unsettled,
    /// The download could not be reached or its answer was unusable.
    Offline,
    /// Nothing was attempted: not macOS, or the ledger must not be touched.
    Skipped,
    /// The run's cancel, or the app's quit, ended it.
    Cancelled,
}

impl PassStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            PassStatus::Settled => "settled",
            PassStatus::Unsettled => "unsettled",
            PassStatus::Offline => "offline",
            PassStatus::Skipped => "skipped",
            PassStatus::Cancelled => "cancelled",
        }
    }
}

/// What a pass answers (Q7): a status, the component labels it installed and the ledger keys of the entries that
/// failed (`<hasRunKey>|<name>`, or `|<depot>|<name>` for an entry with no key).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PassOutcome {
    pub status: PassStatus,
    pub installed: Vec<String>,
    pub failed: Vec<String>,
}

impl PassOutcome {
    /// An outcome that installed and failed nothing.
    pub fn bare(status: PassStatus) -> PassOutcome {
        PassOutcome {
            status,
            installed: Vec::new(),
            failed: Vec::new(),
        }
    }

    /// The op's wire answer: `{ status, installed, failed }`.
    pub fn to_json(&self) -> Value {
        json!({
            "status": self.status.as_str(),
            "installed": self.installed,
            "failed": self.failed,
        })
    }
}

/// The epoch milliseconds of an ISO-8601 instant in the form the ledger writes (`YYYY-MM-DDTHH:MM:SS[.fff]Z`,
/// UTC), the twin of `Date.parse` on the ledger's own `at` strings. `None` for anything else: the TypeScript's
/// `Number.isFinite` check then left the entry un-backed-off, and so does the caller.
fn millis_from_iso(text: &str) -> Option<i64> {
    if !text.is_ascii() {
        return None;
    }
    let b = text.as_bytes();
    let num = |from: usize, to: usize| -> Option<i64> {
        let part = text.get(from..to)?;
        if part.is_empty() || !part.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    if b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[b.len() - 1] != b'Z'
    {
        return None;
    }
    let (year, month, day) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (hour, minute, second) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    let mut millis = 0;
    if b.len() > 20 {
        if b[19] != b'.' || b.len() < 22 {
            return None;
        }
        let digits = text.get(20..b.len() - 1)?;
        if !digits.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let first: String = digits.chars().chain("00".chars()).take(3).collect();
        millis = first.parse().ok()?;
    }
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    // Howard Hinnant's days-from-civil, the inverse of `iso_from_millis`.
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400_000 + hour * 3_600_000 + minute * 60_000 + second * 1_000 + millis)
}

/// The reader's app-scoped warning for what it found beside the ledger (the TypeScript's `logWarning`s).
fn warn_for_read(app_id: &str, note: ReadNote) {
    match note {
        ReadNote::Clean => {}
        ReadNote::Newer => log::warn!(
            "Steam {app_id}: shared redist ledger in this bottle is from a newer GameLib or its version could not be checked; leaving it untouched and skipping shared redists this launch"
        ),
        ReadNote::ReadFailed => log::warn!(
            "Steam {app_id}: shared redist ledger in this bottle could not be read; leaving it untouched and skipping shared redists this launch"
        ),
        ReadNote::BackupFailed => log::warn!(
            "Steam {app_id}: could not back up the unreadable shared redist ledger; leaving it untouched and skipping shared redists this launch"
        ),
        ReadNote::UnreadableBackedUp => log::warn!(
            "Steam {app_id}: shared redist ledger is unreadable, starting empty (a backup was kept)"
        ),
    }
}

/// The command object one bounded `reg` step in the game's bottle takes (the wine crate's `WineCommandArgs`):
/// never `wait: true` (`wineserver --wait` can block forever); the step is bounded by the port instead.
fn reg_command(parts: Vec<String>, bottle_settings: &Value) -> Value {
    json!({
        "commandParts": parts,
        "gameSettings": bottle_settings,
        "wait": false,
        "protonVerb": "run",
        "skipPrefixCheckIKnowWhatImDoing": true,
        "resolveOnExit": true,
    })
}

/// Nothing ran: the step never started or its child was killed with no exit. The TypeScript saw such a step
/// reject, which its restore counts as a failed attempt.
fn nothing_ran(out: &WineOutcome) -> bool {
    out.code.is_none() && !out.timed_out
}

/// How the Graphics value's restore ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Restore {
    /// A `reg query` after the write read back what was meant to be there.
    Verified,
    /// Two attempts did not verify.
    NotVerified,
    /// The run's cancel, or the app's quit, ended a step.
    Cancelled,
}

/// Puts the Graphics value back, up to two verified attempts: `prior` is set with `reg add` (or deleted with
/// `reg delete` when it was absent), then read back with `reg query`. A value that cannot be built, a step that
/// did not run and a timed-out step each fail the attempt.
fn put_graphics_back(
    ctx: &RedistCtx,
    args: &RedistInstallArgs,
    prior: Option<&str>,
    cancel: &CancelToken,
) -> Restore {
    for _ in 0..2 {
        let write = match prior {
            None => Ok(build_wine_graphics_delete_parts()),
            Some(value) => build_wine_graphics_set_parts(value),
        };
        let Ok(parts) = write else {
            continue;
        };
        let wrote = ctx.wine.run(
            &reg_command(parts, &args.bottle_settings),
            REG_TIMEOUT,
            cancel,
        );
        if wrote.cancelled {
            return Restore::Cancelled;
        }
        if nothing_ran(&wrote) {
            continue;
        }
        let read = ctx.wine.run(
            &reg_command(build_wine_graphics_query_parts(), &args.bottle_settings),
            REG_TIMEOUT,
            cancel,
        );
        if read.cancelled {
            return Restore::Cancelled;
        }
        if read.timed_out || nothing_ran(&read) {
            continue;
        }
        let current = parse_reg_query_graphics(&read.stdout);
        let verified = match prior {
            None => current.is_none(),
            Some(value) => current.as_deref() == Some(value),
        };
        if verified {
            return Restore::Verified;
        }
    }
    Restore::NotVerified
}

/// The built-in engine's own wineserver the bottle settings name (59-31 H2): `wineVersion.wineserver` when the
/// engine is not CrossOver. `None` for a CrossOver bottle, or when no wineserver is named.
fn engine_wineserver(bottle_settings: &Value) -> Option<String> {
    let version = bottle_settings.get("wineVersion")?;
    if version.get("type").and_then(Value::as_str) == Some("crossover") {
        return None;
    }
    version
        .get("wineserver")?
        .as_str()
        .filter(|bin| !bin.is_empty())
        .map(str::to_string)
}

/// The wine binaries that hint where a CrossOver install is (`hintWineBins`): the bottle's CrossOver engine bin.
/// The TypeScript read the Steam bottle's persisted engine for it; the runner has only the bottle settings.
fn crossover_hints(bottle_settings: &Value) -> Vec<String> {
    let Some(version) = bottle_settings.get("wineVersion") else {
        return Vec::new();
    };
    if version.get("type").and_then(Value::as_str) != Some("crossover") {
        return Vec::new();
    }
    version
        .get("bin")
        .and_then(Value::as_str)
        .filter(|bin| !bin.is_empty())
        .map(|bin| vec![bin.to_string()])
        .unwrap_or_default()
}

/// Ends the bottle's wineserver session so a driver change takes effect and the game starts fresh
/// (`endPerGameBridgeBottleSession`). The choice of wineserver, the kill (20 s) and the reap of every survivor
/// of the prefix are the one shared session end ([`crate::bottle::session_end::kill_and_reap`], 96.1-02, OD-1):
/// the registered runner's own bin dir (`runner_bin_dir`, Q4: read from the Rust runner registry), else the engine wineserver the bottle settings name
/// when it is absolute and exists (59-31 H2), else CrossOver's own. `true` only when a `wineserver -k` ran to its
/// end. Never panics; a bottle folder that is gone ends nothing.
pub(super) fn end_session(
    ctx: &RedistCtx,
    args: &RedistInstallArgs,
    bottle_name: &str,
    bottle_dir: &Path,
) -> bool {
    if !bottle_dir.exists() {
        return false;
    }
    let engine_hint = engine_wineserver(&args.bottle_settings);
    kill_and_reap(
        ctx.engine.as_ref(),
        &SessionEnd {
            app_id: args.app_id.as_str(),
            bottle_name,
            drm_runner_bin_dir: args.runner_bin_dir.as_deref(),
            registered_wineserver: None,
            engine_hint: engine_hint.as_deref(),
            hint_wine_bins: &crossover_hints(&args.bottle_settings),
            timeout_ms: Some(SESSION_END_TIMEOUT_MS),
        },
    )
}

/// Repairs a bottle a run left on the null display driver: puts the Graphics value back, ends the session, and
/// clears the ledger's marker only when the restore verified and the session ended. A failure is a loud warning
/// and the marker stays, so the next run repeats a harmless restore. Never returns an error.
fn restore_display(
    ctx: &RedistCtx,
    args: &RedistInstallArgs,
    bottle_name: &str,
    bottle_dir: &Path,
    ledger: &mut Ledger,
    cancel: &CancelToken,
) {
    let app_id = args.app_id.as_str();
    let Some(prior) = ledger.display_driver.as_ref().map(|m| m.prior.clone()) else {
        return;
    };
    // The exit path (95.1-16): no restore and no session end while the app quits. The marker stays in the
    // ledger, so the next run repairs the bottle before anything else.
    if ctx.shutdown.token().is_cancelled() {
        log::warn!(
            "Steam {app_id}: shutting-down, the display driver restore and the session end are left to the next launch"
        );
        return;
    }
    let verified = match put_graphics_back(ctx, args, prior.as_deref(), cancel) {
        Restore::Cancelled => {
            log::warn!("Steam {app_id}: the display driver restore was cancelled; it will be retried next launch");
            return;
        }
        Restore::Verified => true,
        Restore::NotVerified => false,
    };
    let ended = end_session(ctx, args, bottle_name, bottle_dir);
    if verified && ended {
        ledger.display_driver = None;
        if let Err(e) = write_ledger(bottle_dir, ledger) {
            // The marker may linger on disk; the next launch repeats a harmless restore.
            log::warn!(
                "Steam {app_id}: could not clear the display driver marker ({})",
                e.reason()
            );
        }
        return;
    }
    log::warn!(
        "Steam {app_id}: could not restore the Wine display driver in this bottle; the bottle may still be on Wine's null display driver, so the game may start with no display. The restore will be retried next launch"
    );
}

/// Whether a run was cancelled: by its own token (the user's cancel) or by the app quitting.
fn run_cancelled(ctx: &RedistCtx, cancel: &CancelToken) -> bool {
    cancel.is_cancelled() || ctx.shutdown.token().is_cancelled()
}

/// The `gameStatusUpdate` `redist` frame for `label`, to the renderer and to the app-runtime bus: the one shape
/// the download's components and every installer entry share.
fn send_redist_status(ctx: &RedistCtx, app_id: &str, label: &str) {
    let status = json!({
        "appName": app_id,
        "runner": "steam",
        "status": "redist",
        "context": label,
    });
    ctx.frontend.emit("gameStatusUpdate", status.clone());
    ctx.frontend.bus("gameStatusUpdate", status);
}

/// Runs one pass over `bottle_dir`, the per-game bottle `args.app_id` names, up to the download boundary. The
/// caller is the app id's flight ([`super::single_flight`]) and holds a [`gamelib_steaminstall::ops::track_op`]
/// registration whose token is `cancel`.
pub fn run_pass(
    ctx: &RedistCtx,
    args: &RedistInstallArgs,
    bottle_dir: &Path,
    cancel: &CancelToken,
) -> PassOutcome {
    let app_id = args.app_id.as_str();
    let Some(bottle_name) = bridge_bottle_name_for(app_id) else {
        return PassOutcome::bare(PassStatus::Skipped);
    };
    let (ledger, note) = read_ledger_noted(bottle_dir);
    warn_for_read(app_id, note);
    // A newer build's ledger, or one that cannot be read or backed up, is never touched: skip the pass.
    let Some(mut ledger) = ledger else {
        return PassOutcome::bare(PassStatus::Skipped);
    };
    let mut opt_in = normalise_shared_redist_opt_in(
        &ctx.opt_in
            .steam_shared_redists(app_id)
            .unwrap_or(Value::Null),
    );
    opt_in.sort();

    // A leftover display-driver marker is repaired before anything else, the settled fast path included.
    if ledger.display_driver.is_some() {
        log::info!(
            "Steam {app_id}: a previous run left the Wine display driver switched, restoring it first"
        );
        restore_display(ctx, args, &bottle_name, bottle_dir, &mut ledger, cancel);
    }

    if let Some(settled) = &ledger.settled {
        let mut settled_opt_in = settled.opt_in.clone();
        settled_opt_in.sort();
        if settled_opt_in == opt_in {
            log::info!("Steam {app_id}: shared redists already settled, nothing to do");
            return PassOutcome::bare(PassStatus::Settled);
        }
        // Re-evaluating (the opt-in changed): clear the stale mark until a later pass settles again.
        ledger.settled = None;
        if let Err(e) = write_ledger(bottle_dir, &ledger) {
            log::warn!(
                "Steam {app_id}: could not clear the stale shared redist settled mark ({})",
                e.reason()
            );
        }
    }

    if run_cancelled(ctx, cancel) {
        return PassOutcome::bare(PassStatus::Cancelled);
    }

    // The download, under the depot-then-index lock `gamelib-steaminstall` takes inside the port. A run that
    // began already cancelled downloaded nothing above; one cancelled during the download answers through
    // the port's own `aborted` status or an error word.
    let mut download_args = json!({
        "gameAppId": app_id,
        "cacheSteamappsDir": ctx.cache_steamapps_dir.to_string_lossy(),
        "optInDepotIds": opt_in,
    });
    if let Some(allow) = args.allow_logon {
        download_args["allowLogon"] = json!(allow);
    }
    // The component the download is working on reaches the UI as a `redist` status frame carrying its label.
    let on_component = |label: &str| send_redist_status(ctx, app_id, label);
    let reply = match ctx.download.download(&download_args, cancel, &on_component) {
        Ok(reply) => narrow_reply(&reply),
        Err(word) => {
            log::warn!(
                "Steam {app_id}: the shared redist download failed ({word}), will retry next launch"
            );
            return PassOutcome::bare(if run_cancelled(ctx, cancel) {
                PassStatus::Cancelled
            } else {
                PassStatus::Unsettled
            });
        }
    };
    let reply = match reply {
        Reply::Offline => {
            log::info!(
                "Steam {app_id}: Steam client offline or no Steam session at Play, shared redists deferred to next launch"
            );
            return PassOutcome::bare(PassStatus::Offline);
        }
        // A cancel that landed during the plan-build reads (95.1-04): nothing was evaluated, nothing settles.
        Reply::Aborted => {
            return PassOutcome::bare(if run_cancelled(ctx, cancel) {
                PassStatus::Cancelled
            } else {
                PassStatus::Unsettled
            });
        }
        Reply::Result(reply) => reply,
    };

    let mut pass = Pass {
        ctx,
        args,
        bottle_name: &bottle_name,
        bottle_dir,
        cancel,
        ledger,
        window_tried: false,
        window_prior: None,
        mono_checked: false,
        stop: false,
        step_cancelled: false,
        timed_out: false,
        any_failed: false,
        installed: Vec::new(),
        failed: Vec::new(),
    };
    pass.run_depots(&reply.depots);
    pass.restore_window();
    pass.settle(&opt_in, &reply)
}

/// What the download answered, narrowed fail-closed (`parseSharedRedistReply`).
enum Reply {
    /// No session, or a malformed answer: defer to the next launch, settle nothing.
    Offline,
    /// A cancel landed during the plan-build reads.
    Aborted,
    Result(RedistReply),
}

/// An answered download: `status` `ok` or `none`.
#[derive(Deserialize)]
struct RedistReply {
    depots: Vec<ReplyDepot>,
    failed: Vec<String>,
    skipped: Vec<String>,
}

/// One downloaded depot (`SharedRedistDepot`).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReplyDepot {
    depot_id: String,
    gid: String,
    kind: gamelib_steaminstall::redist::SharedRedistKind,
    label: String,
    install_dir_host: String,
    entries: Vec<InstallScriptEntry>,
}

/// `parseSharedRedistReply`: anything but `ok`, `none` or `offline` with well-formed members is offline, so
/// nothing runs over a guessed list. `aborted` (95.1-04) is told apart, the TypeScript never saw it.
fn narrow_reply(reply: &Value) -> Reply {
    let status = reply.get("status").and_then(Value::as_str);
    if status == Some("aborted") {
        return Reply::Aborted;
    }
    if !matches!(status, Some("ok" | "none")) {
        return Reply::Offline;
    }
    // The TypeScript requires an entry's `minimumHasRunValue` and `processes`; the serde defaults would not.
    let entries_complete = reply
        .get("depots")
        .and_then(Value::as_array)
        .is_some_and(|depots| {
            depots.iter().all(|d| {
                d.get("entries")
                    .and_then(Value::as_array)
                    .is_some_and(|entries| {
                        entries.iter().all(|e| {
                            e.get("minimumHasRunValue").is_some_and(Value::is_number)
                                && e.get("processes").is_some_and(Value::is_array)
                        })
                    })
            })
        });
    if !entries_complete {
        return Reply::Offline;
    }
    match serde_json::from_value::<RedistReply>(reply.clone()) {
        Ok(parsed) => Reply::Result(parsed),
        Err(_) => Reply::Offline,
    }
}

/// The pass's working state from the download to the settle. Every ledger write goes through it, and it exists
/// only inside the app id's flight ([`super::single_flight`]).
struct Pass<'a> {
    ctx: &'a RedistCtx,
    args: &'a RedistInstallArgs,
    bottle_name: &'a str,
    bottle_dir: &'a Path,
    cancel: &'a CancelToken,
    ledger: Ledger,
    /// The null display window is opened at most once per pass (`windowTried`).
    window_tried: bool,
    /// `Some(prior)` while the bottle is switched to the null driver (`windowPrior`).
    window_prior: Option<Option<String>>,
    /// The Mono repair runs at most once per pass (`monoChecked`).
    mono_checked: bool,
    /// No further entry runs: a cancel, an abort between entries, an installer timeout or a removed bottle.
    stop: bool,
    /// A wine step answered that the run was cancelled: the pass answers `cancelled` whoever cancelled it.
    step_cancelled: bool,
    /// An installer hit its bound this pass.
    timed_out: bool,
    any_failed: bool,
    /// The labels of the depots with an entry that ran successfully this pass.
    installed: Vec<String>,
    /// The ledger keys of entries that failed this pass.
    failed: Vec<String>,
}

impl Pass<'_> {
    fn app_id(&self) -> &str {
        self.args.app_id.as_str()
    }

    /// Whether the run was cancelled: by its own token (the user's cancel) or by the app quitting.
    fn cancelled(&self) -> bool {
        self.step_cancelled || run_cancelled(self.ctx, self.cancel)
    }

    /// One bounded wine step in the game's bottle.
    fn wine(&self, parts: Vec<String>, bound: Duration) -> WineOutcome {
        self.ctx.wine.run(
            &reg_command(parts, &self.args.bottle_settings),
            bound,
            self.cancel,
        )
    }

    /// Writes the ledger; a failure is a logged reason word and `false` (the TypeScript's write threw). A bottle
    /// that is gone also stops the pass: nothing more is run in it (95.1 IN-05).
    fn write(&mut self) -> bool {
        match write_ledger(self.bottle_dir, &self.ledger) {
            Ok(()) => true,
            Err(e) => {
                log::warn!(
                    "Steam {}: could not write the shared redist ledger ({})",
                    self.app_id(),
                    e.reason()
                );
                if e == LedgerWriteError::BottleGone {
                    self.stop = true;
                }
                false
            }
        }
    }

    fn iso_now(&self) -> String {
        iso_from_millis(self.ctx.clock.now_ms() as i64)
    }

    /// Writes Steam's HasRunKey mark: `false` on a timeout, a non-zero exit, a step that did not run or an
    /// argv that cannot be built (`writeMark`).
    fn write_mark(&self, has_run_key: &str, name: &str) -> bool {
        let Ok(parts) = build_has_run_key_add_parts(has_run_key, name) else {
            return false;
        };
        let mark = self.wine(parts, REG_TIMEOUT);
        !mark.timed_out && mark.code == Some(0)
    }

    /// The token a cleanup step (the display restore) runs under. A restore after the run's own cancel must
    /// still run or the bottle would be left on the null driver, so it takes a fresh token; once the app is
    /// quitting it takes the run's, and the ledger marker leaves the repair to the next launch.
    fn cleanup_token(&self) -> CancelToken {
        if self.ctx.shutdown.token().is_cancelled() {
            self.cancel.clone()
        } else {
            CancelToken::new()
        }
    }

    /// Puts the Graphics value back and ends the session; the marker clears only when both held.
    fn restore(&mut self) {
        let token = self.cleanup_token();
        restore_display(
            self.ctx,
            self.args,
            self.bottle_name,
            self.bottle_dir,
            &mut self.ledger,
            &token,
        );
    }

    /// The `finally` of the entry loop: a bottle this pass switched is put back. A bottle removed under the pass
    /// has nothing to put back, and a wine step would recreate a non-CrossOver prefix.
    fn restore_window(&mut self) {
        if self.window_prior.take().is_none() || !self.bottle_dir.is_dir() {
            return;
        }
        self.restore();
    }

    /// Lazily switches this app id's per-game bottle to `Graphics=null` so an installer's windows stay off the
    /// Dock (`openNullDisplay`). Never fails the pass. The marker is written to the ledger before the switch,
    /// so a run that dies in between is repaired by the next launch. The per-game rule the TypeScript checked
    /// here is the op's entry rule.
    fn open_null_display(&mut self) {
        if self.window_tried {
            return;
        }
        self.window_tried = true;
        let app_id = self.app_id().to_string();
        let q = self.wine(build_wine_graphics_query_parts(), REG_TIMEOUT);
        if q.cancelled {
            return;
        }
        if q.timed_out {
            log::info!("Steam {app_id}: Graphics query timed out, redists run on the Mac driver");
            return;
        }
        if nothing_ran(&q) {
            log::warn!("Steam {app_id}: null display window failed (the query did not run)");
            return;
        }
        let mut prior: Option<String> = None;
        if q.code == Some(0) {
            match parse_reg_query_graphics(&q.stdout) {
                None => return,
                Some(value) => prior = Some(value),
            }
        }
        let Ok(set_null) = build_wine_graphics_set_parts("null") else {
            return;
        };
        // A prior value that could not be replayed is not switched over.
        if let Some(value) = prior.as_deref() {
            if build_wine_graphics_set_parts(value).is_err() {
                log::warn!("Steam {app_id}: null display window failed (the prior value cannot be replayed)");
                return;
            }
        }
        self.ledger.display_driver = Some(DisplayDriver {
            prior: prior.clone(),
            at: self.iso_now(),
        });
        if !self.write() {
            self.ledger.display_driver = None;
            log::warn!("Steam {app_id}: null display window failed (the marker was not written)");
            return;
        }
        self.window_prior = Some(prior);
        let add = self.wine(set_null, REG_TIMEOUT);
        let ended = !add.timed_out
            && add.code == Some(0)
            && end_session(self.ctx, self.args, self.bottle_name, self.bottle_dir);
        if !ended {
            log::warn!(
                "Steam {app_id}: could not switch the bottle to the null display driver, redists run on the Mac driver (cosmetic: Dock icons only)"
            );
            self.window_prior = None;
            self.restore();
        }
    }

    /// 59-32 H1: a built-in-engine bottle made while mscoree was disabled has no registered Wine Mono, and
    /// DXSETUP's Managed DirectX step then fails (exit 247). Registers the engine's bundled Mono support
    /// package once, before the first DirectX run. Best effort: with no bundled package, or on a failure, the
    /// caller logs and runs DXSETUP anyway. A CrossOver bottle is never touched.
    fn ensure_engine_mono(&self) {
        let app_id = self.app_id();
        let Some(version) = self.args.bottle_settings.get("wineVersion") else {
            return;
        };
        if version.get("type").and_then(Value::as_str) == Some("crossover") {
            return;
        }
        let Some(bin) = version
            .get("bin")
            .and_then(Value::as_str)
            .filter(|bin| !bin.is_empty())
        else {
            return;
        };
        // `system.reg` is read through its real path, which must stay inside the bottle.
        let reg = gamelib_scan::contain::contained_real(
            &self.bottle_dir.join("system.reg"),
            self.bottle_dir,
        )
        .real
        .and_then(|real| fs::read(real).ok())
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .unwrap_or_default();
        if system_reg_has_wine_mono(&reg) {
            return;
        }
        let mono_root = Path::new(bin)
            .parent()
            .and_then(Path::parent)
            .map(|engine| engine.join("share").join("wine").join("mono"));
        let msi = mono_root.and_then(|root| bundled_mono_msi(&root));
        let Some(parts) = msi
            .as_deref()
            .and_then(Path::to_str)
            .and_then(build_mono_support_msi_parts)
        else {
            log::warn!(
                "Steam {app_id}: no bundled Wine Mono found for the built-in engine; running DirectX setup without it (it may fail with exit 247)"
            );
            return;
        };
        log::info!(
            "Steam {app_id}: registering the engine's bundled Wine Mono in the bottle before DirectX setup"
        );
        let r = self.wine(parts, REG_TIMEOUT);
        if r.timed_out || r.code != Some(0) {
            let how = if r.timed_out {
                "timed out"
            } else if r.code.is_none() {
                "did not run"
            } else {
                "exited non-zero"
            };
            log::warn!(
                "Steam {app_id}: registering Wine Mono did not complete ({how}); running DirectX setup anyway"
            );
        }
    }

    /// Every depot's entries, in the order the download answered.
    fn run_depots(&mut self, depots: &[ReplyDepot]) {
        for depot in depots {
            if self.stop {
                break;
            }
            let install_dir_win = match to_bottle_windows_path(&depot.install_dir_host) {
                Ok(dir) => dir,
                Err(e) => {
                    // The TypeScript threw out of the whole run here; the depot stays unsettled.
                    log::warn!(
                        "Steam {}: {} has an unusable install directory ({}), will retry next launch",
                        self.app_id(),
                        depot.label,
                        e.reason()
                    );
                    self.any_failed = true;
                    continue;
                }
            };
            for entry in &depot.entries {
                if self.stop {
                    break;
                }
                if self.cancelled() {
                    log::info!(
                        "Steam {}: shared redist step aborted, no further redists this launch",
                        self.app_id()
                    );
                    self.stop = true;
                    break;
                }
                self.run_entry(depot, entry, &install_dir_win);
            }
        }
    }

    /// One installscript entry (the body of the TypeScript's entry loop up to the mark).
    fn run_entry(&mut self, depot: &ReplyDepot, entry: &InstallScriptEntry, install_dir_win: &str) {
        let app_id = self.app_id().to_string();
        if !entry_applies_to_bottle(entry) {
            return;
        }
        let key =
            shared_redist_ledger_key(entry.has_run_key.as_deref(), &entry.name, &depot.depot_id);
        // An empty HasRunKey is no key, as the TypeScript's truthiness read it (95.1 WR-03). The ledger key
        // above keeps the raw value.
        let has_run_key = entry.has_run_key.as_deref().filter(|k| !k.is_empty());
        if self.ledger.done.contains_key(&key) {
            // The installer already ran; only an owed HasRunKey mark is retried (IN-01). The pass stays
            // unsettled while the mark is owed ([`SettleFacts`]). A mark owed for no key can never be
            // written, so it is dropped.
            if self.ledger.mark_pending.contains_key(&key) {
                let paid = has_run_key.is_none_or(|k| self.write_mark(k, &entry.name));
                if paid {
                    self.ledger.mark_pending.remove(&key);
                    if !self.write() {
                        self.any_failed = true;
                    }
                } else {
                    log::warn!(
                        "Steam {app_id}: still could not write the HasRunKey mark for {}",
                        depot.label
                    );
                }
            }
            return;
        }
        if self.ledger.rejected.get(&key) == Some(&depot.gid) {
            log::info!(
                "Steam {app_id}: {} was rejected by the containment rules at manifest {}, skipping",
                depot.label,
                depot.gid
            );
            return;
        }
        if let Some(until) = self.backoff_until(&key, &depot.gid) {
            let count = self.ledger.failures.get(&key).map_or(0, |f| f.count);
            log::warn!(
                "Steam {app_id}: {} failed {count} times in a row at manifest {}, skipping until {}",
                depot.label,
                depot.gid,
                iso_from_millis(until)
            );
            // Skipped, not installed: the pass must not settle over it.
            self.any_failed = true;
            return;
        }

        if let Some(has_run_key) = has_run_key {
            let Ok(parts) = build_has_run_key_query_parts(has_run_key, &entry.name) else {
                // The TypeScript's builder threw: the entry failed.
                self.fail_entry(&key, &depot.gid, false);
                return;
            };
            let q = self.wine(parts, REG_TIMEOUT);
            if q.cancelled {
                self.stop = true;
                self.step_cancelled = true;
                return;
            }
            if nothing_ran(&q) {
                // The TypeScript saw the step throw: the entry failed.
                self.fail_entry(&key, &depot.gid, false);
                return;
            }
            if !q.timed_out {
                let value = parse_reg_query_dword(&q.stdout);
                if value.is_some_and(|v| i128::from(v) >= i128::from(entry.minimum_has_run_value)) {
                    log::info!(
                        "Steam {app_id}: {} already marked in the bottle registry",
                        depot.label
                    );
                    self.ledger.done.insert(key, depot.gid.clone());
                    if !self.write() {
                        self.any_failed = true;
                    }
                    return;
                }
            }
        }

        if entry.processes.is_empty() {
            return;
        }

        send_redist_status(self.ctx, &app_id, &depot.label);

        // Every process is built first, so a rejected entry runs none of its processes.
        let all_parts: Vec<Option<Vec<String>>> = entry
            .processes
            .iter()
            .map(|proc| build_redist_process_command_parts(proc, depot.kind, install_dir_win))
            .collect();
        if all_parts.iter().any(Option::is_none) {
            log::warn!(
                "Steam {app_id}: {} has an unsafe process entry, skipping it (depot {})",
                depot.label,
                depot.depot_id
            );
            // Rejected at this manifest GID: skipped from now until the depot's GID changes. It is not a
            // failure, so the pass still settles over it (WR-04).
            self.ledger.rejected.insert(key, depot.gid.clone());
            if !self.write() {
                self.any_failed = true;
            }
            return;
        }

        self.open_null_display();
        if self.stop {
            // The marker write found the bottle gone: no mono repair and no installer in it.
            return;
        }
        if depot.kind == gamelib_steaminstall::redist::SharedRedistKind::Directx
            && !self.mono_checked
        {
            self.mono_checked = true;
            self.ensure_engine_mono();
        }

        for parts in all_parts.into_iter().flatten() {
            let r = self.wine(parts, REDIST_PROCESS_TIMEOUT);
            if r.cancelled {
                self.stop = true;
                self.step_cancelled = true;
                return;
            }
            if r.timed_out {
                log::warn!(
                    "Steam {app_id}: {} installer timed out; it may keep running in the bottle, no further redists this launch",
                    depot.label
                );
                // The bound killed the installer with its whole tree (the port's contract), so nothing keeps
                // running in the bottle: T-rkj-09 is closed here, where the TypeScript could only log it.
                // Recorded as a timeout, which backs off after two failures instead of three.
                self.stop = true;
                self.timed_out = true;
                self.fail_entry(&key, &depot.gid, true);
                return;
            }
            if nothing_ran(&r) || !is_redist_success_exit(depot.kind, r.code.map(i64::from)) {
                log::warn!(
                    "Steam {app_id}: {} installer did not succeed, will retry",
                    depot.label
                );
                self.fail_entry(&key, &depot.gid, false);
                return;
            }
        }

        // The installer succeeded, so the entry is done whatever happens to the mark; a failed mark is
        // retried next launch and blocks settling (IN-01).
        let marked = match has_run_key {
            Some(has_run_key) => self.write_mark(has_run_key, &entry.name),
            None => true,
        };
        if marked {
            self.ledger.mark_pending.remove(&key);
        } else {
            log::warn!(
                "Steam {app_id}: could not write the HasRunKey mark for {}, will retry the mark next launch",
                depot.label
            );
            self.ledger
                .mark_pending
                .insert(key.clone(), depot.gid.clone());
        }
        log::info!(
            "Steam {app_id}: installed {} (depot {})",
            depot.label,
            depot.depot_id
        );
        self.ledger.done.insert(key.clone(), depot.gid.clone());
        self.ledger.timed_out.remove(&key);
        self.ledger.failures.remove(&key);
        self.ledger.rejected.remove(&key);
        if !self.write() {
            self.any_failed = true;
            return;
        }
        if !self.installed.contains(&depot.label) {
            self.installed.push(depot.label.clone());
        }
    }

    /// When a failing entry may next be attempted (epoch ms), or `None` when it may run now (`backoffUntil`):
    /// the entry's failures were counted at this GID, reached the threshold (two when the last was a timeout,
    /// else three), and the pinned clock is still inside the window after the last failure.
    fn backoff_until(&self, key: &str, gid: &str) -> Option<i64> {
        let failure = self.ledger.failures.get(key)?;
        if failure.gid != gid {
            return None;
        }
        let threshold = if self.ledger.timed_out.contains_key(key) {
            REDIST_TIMEOUT_BACKOFF_AFTER
        } else {
            REDIST_FAILURE_BACKOFF_AFTER
        };
        if failure.count < threshold {
            return None;
        }
        let window = i64::try_from(REDIST_FAILURE_BACKOFF.as_millis()).ok()?;
        let until = millis_from_iso(&failure.at)?.checked_add(window)?;
        ((self.ctx.clock.now_ms() as i64) < until).then_some(until)
    }

    /// Counts one failure of `key` at `gid` (`recordFailure`): a new GID starts from one, `at` is the pinned
    /// clock's ISO time, and the `timedOut` marker is set for a timeout and cleared otherwise.
    fn record_failure(&mut self, key: &str, gid: &str, timed_out: bool) {
        let count = match self.ledger.failures.get(key) {
            Some(prev) if prev.gid == gid => prev.count + 1,
            _ => 1,
        };
        let at = self.iso_now();
        self.ledger.failures.insert(
            key,
            FailureRecord {
                gid: gid.to_string(),
                count,
                at: at.clone(),
            },
        );
        if timed_out {
            self.ledger.timed_out.insert(key, at);
        } else {
            self.ledger.timed_out.remove(key);
        }
    }

    /// An entry that did not install: the failure is counted and written, the pass stays unsettled and the
    /// ledger key is answered as failed.
    fn fail_entry(&mut self, key: &str, gid: &str, timed_out: bool) {
        self.any_failed = true;
        if !self.failed.iter().any(|k| k == key) {
            self.failed.push(key.to_string());
        }
        self.record_failure(key, gid, timed_out);
        // Best effort, as the TypeScript's: the entry already stays not-done and unsettled.
        self.write();
    }

    /// Settles when [`SettleFacts::settles`] holds: writes `settled` and answers `settled`. Otherwise the pass
    /// answers `unsettled`, or `cancelled` after a cancel.
    fn settle(mut self, opt_in: &[String], reply: &RedistReply) -> PassOutcome {
        let marks_pending = !self.ledger.mark_pending.is_empty();
        let cancelled = self.cancelled();
        let mut status = if cancelled {
            PassStatus::Cancelled
        } else {
            PassStatus::Unsettled
        };
        let facts = SettleFacts {
            declared_failed: !reply.failed.is_empty(),
            entry_failed: self.any_failed,
            stopped: self.stop || cancelled,
            timed_out: self.timed_out,
            mark_pending: marks_pending,
        };
        if facts.settles() {
            self.ledger.settled = Some(Settled {
                opt_in: opt_in.to_vec(),
                depot_ids: reply.depots.iter().map(|d| d.depot_id.clone()).collect(),
                skipped: reply.skipped.clone(),
                rejected: Some(
                    self.ledger
                        .rejected
                        .iter()
                        .map(|(k, _)| k.clone())
                        .collect(),
                ),
                at: self.iso_now(),
            });
            if self.write() {
                status = PassStatus::Settled;
            }
        } else {
            log::warn!(
                "Steam {}: shared redists not settled ({} declared depots failed{}), will retry next launch",
                self.app_id(),
                reply.failed.len(),
                if marks_pending {
                    ", HasRunKey marks pending"
                } else {
                    ""
                }
            );
        }
        PassOutcome {
            status,
            installed: self.installed,
            failed: self.failed,
        }
    }
}

/// What decides whether a pass may mark the ledger settled. The one place a wrong answer would mark a
/// redistributable that did not install as done, so the rule lives here and nowhere else.
#[derive(Clone, Copy, Debug, Default)]
struct SettleFacts {
    /// A declared depot did not download (the download's `failed` list).
    declared_failed: bool,
    /// An entry did not install this pass: a failed or thrown installer or step, an entry skipped by its
    /// backoff, or a ledger write that did not land.
    entry_failed: bool,
    /// The pass stopped before it finished: the run's cancel, the app's quit, an abort between entries.
    stopped: bool,
    /// An installer ran into its bound and was killed.
    timed_out: bool,
    /// A done entry's HasRunKey mark is still owed (IN-01).
    mark_pending: bool,
}

impl SettleFacts {
    /// `true` only when all four hold: nothing failed (no declared depot, no entry), nothing stopped, nothing
    /// timed out, and no mark is pending. Any one of them leaves the ledger unsettled, so the next launch
    /// retries. A rejected entry is none of the four: it is skipped by design until its manifest GID changes
    /// and the pass still settles over it (WR-04).
    fn settles(self) -> bool {
        !self.declared_failed
            && !self.entry_failed
            && !self.stopped
            && !self.timed_out
            && !self.mark_pending
    }
}

/// The newest bundled `winemono-support.msi` under an engine's `share/wine/mono`: among the `wine-mono-*`
/// directories, newest name first, the first that holds a readable file.
fn bundled_mono_msi(mono_root: &Path) -> Option<std::path::PathBuf> {
    let mut dirs: Vec<String> = fs::read_dir(mono_root)
        .ok()?
        .filter_map(Result::ok)
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| name.to_ascii_lowercase().starts_with("wine-mono-"))
        .collect();
    dirs.sort();
    dirs.reverse();
    dirs.into_iter()
        .map(|d| {
            mono_root
                .join(d)
                .join("support")
                .join("winemono-support.msi")
        })
        .find(|candidate| {
            fs::metadata(candidate).is_ok_and(|m| m.is_file()) && fs::File::open(candidate).is_ok()
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_steaminstall::ports::Frontend;

    use crate::ports::{BridgeEngine, RedistDownload, RedistOptIn, WineRunner};

    /// Records the first two words of every wine step and answers a `reg query` as "no such value".
    struct Recording(Mutex<Vec<String>>);

    impl WineRunner for Recording {
        fn run(&self, command: &Value, _: Duration, _: &CancelToken) -> WineOutcome {
            let parts: Vec<&str> = command["commandParts"]
                .as_array()
                .expect("parts")
                .iter()
                .filter_map(Value::as_str)
                .collect();
            self.0.lock().unwrap().push(parts[..2].join(" "));
            WineOutcome {
                code: Some(1),
                ..WineOutcome::default()
            }
        }
    }

    struct Nothing;

    impl BridgeEngine for Nothing {
        fn op(&self, _: &str, _: Value) -> Result<Value, String> {
            Err("not-ready".to_string())
        }
    }

    impl RedistDownload for Nothing {
        fn download(&self, _: &Value, _: &CancelToken, _: &dyn Fn(&str)) -> Result<Value, String> {
            Err("download-failed".to_string())
        }
    }

    impl RedistOptIn for Nothing {
        fn steam_shared_redists(&self, _: &str) -> Option<Value> {
            None
        }
    }

    impl Frontend for Nothing {
        fn emit(&self, _: &str, _: Value) {}
        fn bus(&self, _: &str, _: Value) {}
    }

    #[test]
    fn every_one_of_the_four_conditions_alone_blocks_the_settle() {
        assert!(SettleFacts::default().settles());
        let blocked = [
            SettleFacts {
                declared_failed: true,
                ..SettleFacts::default()
            },
            SettleFacts {
                entry_failed: true,
                ..SettleFacts::default()
            },
            SettleFacts {
                stopped: true,
                ..SettleFacts::default()
            },
            SettleFacts {
                timed_out: true,
                ..SettleFacts::default()
            },
            SettleFacts {
                mark_pending: true,
                ..SettleFacts::default()
            },
        ];
        for facts in blocked {
            assert!(!facts.settles(), "{facts:?}");
        }
    }

    /// The marker is written to the ledger before the switch, so a marker that cannot be written means no
    /// switch at all: the query is the only wine step, the driver is untouched, and the pass holds no window.
    #[cfg(unix)]
    #[test]
    fn a_marker_that_cannot_be_written_switches_nothing() {
        use std::os::unix::fs::PermissionsExt;

        let home = tempfile::tempdir().expect("a profile");
        let bottle = home.path().join("bottle");
        fs::create_dir(&bottle).expect("a bottle folder");
        fs::set_permissions(&bottle, fs::Permissions::from_mode(0o555)).expect("read-only");
        if fs::write(bottle.join("probe"), b"x").is_ok() {
            // A process that can write anyway (root) cannot show the refusal.
            fs::set_permissions(&bottle, fs::Permissions::from_mode(0o755)).expect("restore");
            return;
        }
        let wine = Arc::new(Recording(Mutex::new(Vec::new())));
        let ctx = RedistCtx {
            wine: wine.clone(),
            engine: Arc::new(Nothing),
            download: Arc::new(Nothing),
            opt_in: Arc::new(Nothing),
            frontend: Arc::new(Nothing),
            clock: Arc::new(SystemClock),
            cache_steamapps_dir: home.path().join("cache"),
            user_home: home.path().to_path_buf(),
            platform: "darwin",
            shutdown: Shutdown::new(),
        };
        let args: RedistInstallArgs = serde_json::from_value(json!({
            "appId": "70",
            "bottleSettings": { "wineCrossoverBottle": "GameLibSteamBridge-70" },
        }))
        .expect("args");
        let cancel = CancelToken::new();
        let mut pass = Pass {
            ctx: &ctx,
            args: &args,
            bottle_name: "GameLibSteamBridge-70",
            bottle_dir: &bottle,
            cancel: &cancel,
            ledger: Ledger::empty(),
            window_tried: false,
            window_prior: None,
            mono_checked: false,
            stop: false,
            step_cancelled: false,
            timed_out: false,
            any_failed: false,
            installed: Vec::new(),
            failed: Vec::new(),
        };
        pass.open_null_display();
        fs::set_permissions(&bottle, fs::Permissions::from_mode(0o755)).expect("restore");

        assert_eq!(*wine.0.lock().unwrap(), vec!["reg query".to_string()]);
        assert!(pass.window_prior.is_none(), "no window is held");
        assert!(pass.ledger.display_driver.is_none(), "no marker is kept");
        assert!(!bottle.join(super::super::ledger::LEDGER_FILE).exists());
    }

    // ---- cancel and quit (95.1-16) ----

    /// Records every wine step: `reg <verb>` for a registry step, `installer` for anything else. A `reg query`
    /// answers "no such value", every other step as done. The first installer answers that the run was
    /// cancelled; when `quit` is set it cancels the app's shutdown token first, as a quit during the installer.
    struct Script {
        calls: Mutex<Vec<String>>,
        quit: Option<Shutdown>,
    }

    impl WineRunner for Script {
        fn run(&self, command: &Value, _: Duration, _: &CancelToken) -> WineOutcome {
            let parts: Vec<&str> = command["commandParts"]
                .as_array()
                .expect("parts")
                .iter()
                .filter_map(Value::as_str)
                .collect();
            if parts[0] == "reg" {
                self.calls.lock().unwrap().push(format!("reg {}", parts[1]));
                return WineOutcome {
                    code: Some(if parts[1] == "query" { 1 } else { 0 }),
                    ..WineOutcome::default()
                };
            }
            self.calls.lock().unwrap().push("installer".to_string());
            if let Some(quit) = &self.quit {
                quit.token().cancel();
            }
            WineOutcome {
                cancelled: true,
                ..WineOutcome::default()
            }
        }
    }

    /// Answers the session end and records the engine ops it was asked.
    struct SessionEngine(Mutex<Vec<String>>);

    impl BridgeEngine for SessionEngine {
        fn op(&self, op: &str, _: Value) -> Result<Value, String> {
            self.0.lock().unwrap().push(op.to_string());
            match op {
                "engine_cx_resolve_bin_dir" => Ok(json!("/cx/bin")),
                "engine_bottle_kill_wineserver" => Ok(json!(true)),
                _ => Ok(Value::Null),
            }
        }
    }

    /// One vcredist depot with two entries, so a stop after the first shows the second never ran.
    struct TwoEntries;

    impl RedistDownload for TwoEntries {
        fn download(&self, _: &Value, _: &CancelToken, _: &dyn Fn(&str)) -> Result<Value, String> {
            let entry = |name: &str| {
                json!({
                    "name": name,
                    "hasRunKey": null,
                    "minimumHasRunValue": 1,
                    "processes": [{
                        "process": format!("%INSTALLDIR%\\_CommonRedist\\vcredist\\2010\\{name}.exe"),
                        "command": "/quiet"
                    }],
                    "requirementOs": null
                })
            };
            Ok(json!({
                "status": "ok",
                "depots": [{
                    "depotId": "228983",
                    "gid": "gid-228983",
                    "kind": "vcredist",
                    "label": "vcredist 2010",
                    "installDirHost": "/cache/steamapps/common/Steamworks Shared",
                    "entries": [entry("x86"), entry("x64")]
                }],
                "failed": [],
                "skipped": []
            }))
        }
    }

    /// A pass over a fresh bottle: the wine script, the engine and the shutdown it quits through.
    fn cancelled_pass(quit: bool) -> (PassOutcome, Vec<String>, Vec<String>, Ledger) {
        let home = tempfile::tempdir().expect("a profile");
        let bottle = home.path().join("bottle");
        fs::create_dir(&bottle).expect("a bottle folder");
        let shutdown = Shutdown::new();
        let wine = Arc::new(Script {
            calls: Mutex::new(Vec::new()),
            quit: quit.then(|| shutdown.clone()),
        });
        let engine = Arc::new(SessionEngine(Mutex::new(Vec::new())));
        let ctx = RedistCtx {
            wine: wine.clone(),
            engine: engine.clone(),
            download: Arc::new(TwoEntries),
            opt_in: Arc::new(Nothing),
            frontend: Arc::new(Nothing),
            clock: Arc::new(SystemClock),
            cache_steamapps_dir: home.path().join("cache"),
            user_home: home.path().to_path_buf(),
            platform: "darwin",
            shutdown,
        };
        let args: RedistInstallArgs = serde_json::from_value(json!({
            "appId": "70",
            "bottleSettings": { "wineCrossoverBottle": "GameLibSteamBridge-70" },
        }))
        .expect("args");
        let out = run_pass(&ctx, &args, &bottle, &CancelToken::new());
        let ledger = read_ledger_noted(&bottle).0.expect("a readable ledger");
        let calls = wine.calls.lock().unwrap().clone();
        let ops = engine.0.lock().unwrap().clone();
        (out, calls, ops, ledger)
    }

    /// A user cancel during an installer: the second entry never runs, the display is restored and the session
    /// ended, the pass answers `cancelled` and never settles.
    #[test]
    fn a_user_cancel_during_an_installer_still_restores_the_display_and_never_settles() {
        let (out, calls, ops, ledger) = cancelled_pass(false);
        assert_eq!(out.status, PassStatus::Cancelled);
        assert_eq!(
            calls,
            [
                "reg query",
                "reg add",
                "installer",
                // The restore: the Graphics value was absent, so it is deleted and read back.
                "reg delete",
                "reg query"
            ]
        );
        // The window's session end, then the restore's.
        let kills = ops
            .iter()
            .filter(|o| *o == "engine_bottle_kill_wineserver")
            .count();
        assert_eq!(kills, 2, "{ops:?}");
        assert!(ledger.settled.is_none(), "a cancelled pass settled");
        assert!(ledger.done.is_empty(), "nothing was installed");
        assert!(
            ledger.display_driver.is_none(),
            "the restore cleared the marker"
        );
    }

    /// An app quit during an installer: no restore and no session end, the marker stays for the next run.
    #[test]
    fn an_app_quit_during_an_installer_does_no_restore_and_no_session_end() {
        let (out, calls, ops, ledger) = cancelled_pass(true);
        assert_eq!(out.status, PassStatus::Cancelled);
        assert_eq!(calls, ["reg query", "reg add", "installer"]);
        // The one session end is the null display window's, before the installer; the exit path made none.
        let kills = ops
            .iter()
            .filter(|o| *o == "engine_bottle_kill_wineserver")
            .count();
        assert_eq!(kills, 1, "{ops:?}");
        assert!(ledger.settled.is_none(), "a cancelled pass settled");
        assert!(
            ledger.display_driver.is_some(),
            "the exit path cleared the marker"
        );
    }

    /// The download's component label reaches the renderer and the bus as a `redist` status frame.
    #[test]
    fn a_download_component_label_is_sent_as_a_redist_status_frame() {
        struct Labelled;

        impl RedistDownload for Labelled {
            fn download(
                &self,
                _: &Value,
                _: &CancelToken,
                on_component: &dyn Fn(&str),
            ) -> Result<Value, String> {
                on_component("Visual C++ 2019");
                Err("download-failed".to_string())
            }
        }

        struct Frames(Mutex<Vec<(String, Value)>>);

        impl Frontend for Frames {
            fn emit(&self, channel: &str, payload: Value) {
                self.0
                    .lock()
                    .unwrap()
                    .push((format!("emit {channel}"), payload));
            }
            fn bus(&self, event: &str, payload: Value) {
                self.0
                    .lock()
                    .unwrap()
                    .push((format!("bus {event}"), payload));
            }
        }

        let home = tempfile::tempdir().expect("a profile");
        let bottle = home.path().join("bottle");
        fs::create_dir(&bottle).expect("a bottle folder");
        let frames = Arc::new(Frames(Mutex::new(Vec::new())));
        let ctx = RedistCtx {
            wine: Arc::new(Recording(Mutex::new(Vec::new()))),
            engine: Arc::new(Nothing),
            download: Arc::new(Labelled),
            opt_in: Arc::new(Nothing),
            frontend: frames.clone(),
            clock: Arc::new(SystemClock),
            cache_steamapps_dir: home.path().join("cache"),
            user_home: home.path().to_path_buf(),
            platform: "darwin",
            shutdown: Shutdown::new(),
        };
        let args: RedistInstallArgs = serde_json::from_value(json!({
            "appId": "70",
            "bottleSettings": { "wineCrossoverBottle": "GameLibSteamBridge-70" },
        }))
        .expect("args");
        run_pass(&ctx, &args, &bottle, &CancelToken::new());
        let status = json!({
            "appName": "70",
            "runner": "steam",
            "status": "redist",
            "context": "Visual C++ 2019",
        });
        assert_eq!(
            *frames.0.lock().unwrap(),
            vec![
                ("emit gameStatusUpdate".to_string(), status.clone()),
                ("bus gameStatusUpdate".to_string(), status),
            ]
        );
    }

    // ---- an empty HasRunKey (95.1 WR-03) ----

    /// One `other` depot whose single entry carries `"HasRunKey" ""`.
    struct EmptyKey;

    impl RedistDownload for EmptyKey {
        fn download(&self, _: &Value, _: &CancelToken, _: &dyn Fn(&str)) -> Result<Value, String> {
            Ok(json!({
                "status": "ok",
                "depots": [{
                    "depotId": "1001",
                    "gid": "gid-1001",
                    "kind": "other",
                    "label": "other 1",
                    "installDirHost": "/cache/steamapps/common/Steamworks Shared",
                    "entries": [{
                        "name": "setup",
                        "hasRunKey": "",
                        "minimumHasRunValue": 1,
                        "processes": [{
                            "process": "%INSTALLDIR%\\_CommonRedist\\Other\\1.0\\setup.exe",
                            "command": "/quiet"
                        }],
                        "requirementOs": null
                    }]
                }],
                "failed": [],
                "skipped": []
            }))
        }
    }

    /// Records every wine step's argv and answers as wine would: `reg` cannot address an empty key, no value
    /// is present, every other step succeeds.
    struct Argv(Mutex<Vec<Vec<String>>>);

    impl WineRunner for Argv {
        fn run(&self, command: &Value, _: Duration, _: &CancelToken) -> WineOutcome {
            let parts: Vec<String> = command["commandParts"]
                .as_array()
                .expect("parts")
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
            let is_reg = parts[0] == "reg";
            let empty_key = is_reg && parts.get(2).is_some_and(String::is_empty);
            let code = if empty_key || (is_reg && parts[1] == "query") {
                1
            } else {
                0
            };
            self.0.lock().unwrap().push(parts);
            WineOutcome {
                code: Some(code),
                ..WineOutcome::default()
            }
        }
    }

    /// A pass over a bottle seeded with `seed`, whose one entry has an empty HasRunKey.
    fn empty_key_pass(seed: Option<Ledger>) -> (PassOutcome, Vec<Vec<String>>, Ledger) {
        let home = tempfile::tempdir().expect("a profile");
        let bottle = home.path().join("bottle");
        fs::create_dir(&bottle).expect("a bottle folder");
        if let Some(seed) = &seed {
            write_ledger(&bottle, seed).expect("a seeded ledger");
        }
        let wine = Arc::new(Argv(Mutex::new(Vec::new())));
        let ctx = RedistCtx {
            wine: wine.clone(),
            engine: Arc::new(SessionEngine(Mutex::new(Vec::new()))),
            download: Arc::new(EmptyKey),
            opt_in: Arc::new(Nothing),
            frontend: Arc::new(Nothing),
            clock: Arc::new(SystemClock),
            cache_steamapps_dir: home.path().join("cache"),
            user_home: home.path().to_path_buf(),
            platform: "darwin",
            shutdown: Shutdown::new(),
        };
        let args: RedistInstallArgs = serde_json::from_value(json!({
            "appId": "70",
            "bottleSettings": { "wineCrossoverBottle": "GameLibSteamBridge-70" },
        }))
        .expect("args");
        let out = run_pass(&ctx, &args, &bottle, &CancelToken::new());
        let ledger = read_ledger_noted(&bottle).0.expect("a readable ledger");
        let calls = wine.0.lock().unwrap().clone();
        (out, calls, ledger)
    }

    fn empty_key_steps(calls: &[Vec<String>]) -> Vec<&Vec<String>> {
        calls
            .iter()
            .filter(|p| p[0] == "reg" && p.get(2).is_some_and(String::is_empty))
            .collect()
    }

    /// An empty HasRunKey is no key: no query and no mark against it, and the pass settles. The ledger key
    /// keeps the raw value.
    #[test]
    fn an_empty_has_run_key_is_never_queried_or_marked_and_the_pass_settles() {
        let (out, calls, ledger) = empty_key_pass(None);
        let key = shared_redist_ledger_key(Some(""), "setup", "1001");
        assert_eq!(key, "|setup");
        assert_eq!(empty_key_steps(&calls), Vec::<&Vec<String>>::new());
        assert!(ledger.done.contains_key(&key));
        assert!(ledger.mark_pending.is_empty());
        assert_eq!(out.status, PassStatus::Settled);
    }

    /// A ledger an earlier build left owing that mark settles too: nothing can be written for no key.
    #[test]
    fn an_owed_mark_for_an_empty_has_run_key_is_dropped_and_the_pass_settles() {
        let key = shared_redist_ledger_key(Some(""), "setup", "1001");
        let mut seed = Ledger::empty();
        seed.done.insert(key.clone(), "gid-1001".to_string());
        seed.mark_pending.insert(key, "gid-1001".to_string());
        let (out, calls, ledger) = empty_key_pass(Some(seed));
        assert_eq!(empty_key_steps(&calls), Vec::<&Vec<String>>::new());
        assert!(ledger.mark_pending.is_empty());
        assert_eq!(out.status, PassStatus::Settled);
    }

    // ---- a bottle removed under a running pass (95.1 IN-05) ----

    /// Records every wine step as [`Script`] does. The installer removes the bottle folder, as a removal that
    /// ran beside the pass would, and succeeds.
    struct RemovingInstaller {
        calls: Mutex<Vec<String>>,
        bottle: std::path::PathBuf,
    }

    impl WineRunner for RemovingInstaller {
        fn run(&self, command: &Value, _: Duration, _: &CancelToken) -> WineOutcome {
            let parts = command["commandParts"].as_array().expect("parts");
            let word = |i: usize| parts[i].as_str().unwrap_or_default();
            let code = if word(0) == "reg" {
                self.calls.lock().unwrap().push(format!("reg {}", word(1)));
                i32::from(word(1) == "query")
            } else {
                self.calls.lock().unwrap().push("installer".to_string());
                // A rename takes the bottle out of its place as a removal does; the crate source rule bans `remove_dir_all`.
                fs::rename(&self.bottle, self.bottle.with_extension("removed"))
                    .expect("the bottle is moved away");
                0
            };
            WineOutcome {
                code: Some(code),
                ..WineOutcome::default()
            }
        }
    }

    #[test]
    fn a_bottle_removed_during_an_installer_stops_the_pass_and_is_not_recreated() {
        let home = tempfile::tempdir().expect("a profile");
        let bottle = home.path().join("bottle");
        fs::create_dir(&bottle).expect("a bottle folder");
        let wine = Arc::new(RemovingInstaller {
            calls: Mutex::new(Vec::new()),
            bottle: bottle.clone(),
        });
        let engine = Arc::new(SessionEngine(Mutex::new(Vec::new())));
        let ctx = RedistCtx {
            wine: wine.clone(),
            engine: engine.clone(),
            download: Arc::new(TwoEntries),
            opt_in: Arc::new(Nothing),
            frontend: Arc::new(Nothing),
            clock: Arc::new(SystemClock),
            cache_steamapps_dir: home.path().join("cache"),
            user_home: home.path().to_path_buf(),
            platform: "darwin",
            shutdown: Shutdown::new(),
        };
        let args: RedistInstallArgs = serde_json::from_value(json!({
            "appId": "70",
            "bottleSettings": { "wineCrossoverBottle": "GameLibSteamBridge-70" },
        }))
        .expect("args");

        let out = run_pass(&ctx, &args, &bottle, &CancelToken::new());

        // No second installer and no display restore.
        assert_eq!(
            *wine.calls.lock().unwrap(),
            ["reg query", "reg add", "installer"]
        );
        // The one session end is the null display window's, before the installer.
        let kills = engine
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|o| *o == "engine_bottle_kill_wineserver")
            .count();
        assert_eq!(kills, 1);
        assert_ne!(out.status, PassStatus::Settled);
        assert!(!bottle.exists(), "the bottle folder was recreated");
    }

    #[test]
    fn the_ledger_instant_parses_back_to_the_millis_it_was_written_from() {
        for ms in [0_i64, 951_782_400_000, 1_700_000_000_123, 1_767_225_599_999] {
            assert_eq!(millis_from_iso(&iso_from_millis(ms)), Some(ms), "{ms}");
        }
        assert_eq!(
            millis_from_iso("2026-11-29T12:00:00Z"),
            millis_from_iso("2026-11-29T12:00:00.000Z")
        );
    }

    #[test]
    fn an_instant_the_ledger_never_writes_is_not_a_time() {
        for bad in [
            "",
            "yesterday",
            "2026-11-29",
            "2026-13-29T12:00:00.000Z",
            "2026-11-29T24:00:00.000Z",
            "2026-11-29T12:00:00.000",
            "2026-11-29 12:00:00.000Z",
            "2026-11-29T12:00:00.Z",
        ] {
            assert_eq!(millis_from_iso(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_backoff_window_is_seventy_two_hours() {
        assert_eq!(REDIST_FAILURE_BACKOFF.as_secs(), 72 * 3600);
        assert_eq!(
            (REDIST_FAILURE_BACKOFF_AFTER, REDIST_TIMEOUT_BACKOFF_AFTER),
            (3, 2)
        );
    }
}
