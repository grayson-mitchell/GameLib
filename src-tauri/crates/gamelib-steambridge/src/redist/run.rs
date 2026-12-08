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
//! What stays for 95.1-13: the failure arms (a failed, thrown or timed-out installer recorded in the ledger
//! and backed off, an entry the containment rules reject, the retry of an owed mark) and the full settle rule
//! as one function. Where this pass meets one of them it stops that entry safely, never settles, and records
//! nothing, so a pass that did not install can never answer `settled`.
//!
//! The repair and the session end (95.1-08). A bottle can be left on Wine's null display driver by a run that
//! died (the switch is 95.1-12's; the marker it writes first is already in the ledger). The repair puts the
//! Graphics value back with two verified attempts, then always ends the bottle's wineserver session so the game
//! starts fresh on the restored driver, and clears the marker only when both held. Every wine step goes
//! through the [`crate::ports::WineRunner`] port with its bound; every engine call through
//! [`crate::ports::BridgeEngine`].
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
use serde_json::{json, Map, Value};

use super::ledger::{read_ledger_noted, write_ledger, DisplayDriver, Ledger, ReadNote, Settled};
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

/// What a pass answers (Q7): a status, the component labels it installed and the depot ids that failed.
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

/// A directory's parent as text (`CX_ROOT` is the bin directory's parent).
fn parent_text(dir: &str) -> String {
    Path::new(dir)
        .parent()
        .map_or_else(|| "/".to_string(), |p| p.to_string_lossy().into_owned())
}

/// Ends the bottle's wineserver session so a driver change takes effect and the game starts fresh
/// (`endPerGameBridgeBottleSession`). The wineserver is, in order: the caller's `wineserverBinDir` (a DRM
/// runner's own, Q4: `<dir>/wineserver`, `CX_ROOT` its parent); else the engine wineserver the bottle settings
/// name when it is absolute and exists, with `USER=crossover` (59-31 H2); else CrossOver's own, through
/// `engine_cx_resolve_bin_dir`. It goes through `engine_bottle_kill_wineserver` (20 s), then every survivor of
/// the prefix is reaped (`engine_bottle_reap_survivors`, scope `all`), also when no wineserver could be named.
/// `true` only when a `wineserver -k` ran to its end. Never panics; a bottle folder that is gone ends nothing.
pub(super) fn end_session(
    ctx: &RedistCtx,
    args: &RedistInstallArgs,
    bottle_name: &str,
    bottle_dir: &Path,
) -> bool {
    let app_id = args.app_id.as_str();
    if !bottle_dir.exists() {
        return false;
    }
    let mut wineserver: Option<(String, Map<String, Value>)> = None;
    if let Some(dir) = args.wineserver_bin_dir.as_deref() {
        let mut env = Map::new();
        env.insert("CX_ROOT".to_string(), json!(parent_text(dir)));
        wineserver = Some((format!("{}/wineserver", dir.trim_end_matches('/')), env));
    } else if let Some(bin) = engine_wineserver(&args.bottle_settings) {
        if Path::new(&bin).is_absolute() && Path::new(&bin).exists() {
            let mut env = Map::new();
            env.insert("USER".to_string(), json!("crossover"));
            wineserver = Some((bin, env));
        } else {
            log::warn!(
                "Steam {app_id}: ignoring an unusable engine wineserver hint at the session end"
            );
        }
    }
    if wineserver.is_none() {
        let resolved = ctx.engine.op(
            "engine_cx_resolve_bin_dir",
            json!({ "hintWineBins": crossover_hints(&args.bottle_settings) }),
        );
        match resolved {
            Ok(Value::String(dir)) if !dir.is_empty() => {
                let mut env = Map::new();
                env.insert("CX_ROOT".to_string(), json!(parent_text(&dir)));
                wineserver = Some((format!("{}/wineserver", dir.trim_end_matches('/')), env));
            }
            _ => log::warn!("Steam {app_id}: no CrossOver install found, skipping wineserver -k"),
        }
    }
    let killed = match wineserver {
        Some((bin, env)) => matches!(
            ctx.engine.op(
                "engine_bottle_kill_wineserver",
                json!({
                    "bottleName": bottle_name,
                    "wineserverBin": bin,
                    "extraEnv": env,
                    "timeoutMs": SESSION_END_TIMEOUT_MS,
                }),
            ),
            Ok(Value::Bool(true))
        ),
        None => false,
    };
    // `-k` reaches the bottle's server only: end what a dead server left behind.
    if ctx
        .engine
        .op(
            "engine_bottle_reap_survivors",
            json!({ "bottleName": bottle_name, "scope": "all" }),
        )
        .is_err()
    {
        log::warn!("Steam {app_id}: could not reap the bottle's leftover processes");
    }
    killed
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

    if cancel.is_cancelled() {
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
    // The per-component labels are wired by 95.1-16 (the port's `on_component`); nothing here reads them.
    let reply = match ctx.download.download(&download_args, cancel, &|_| {}) {
        Ok(reply) => narrow_reply(&reply),
        Err(word) => {
            log::warn!(
                "Steam {app_id}: the shared redist download failed ({word}), will retry next launch"
            );
            return PassOutcome::bare(if cancel.is_cancelled() {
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
            return PassOutcome::bare(if cancel.is_cancelled() {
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
    stop: bool,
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

    /// One bounded wine step in the game's bottle.
    fn wine(&self, parts: Vec<String>, bound: Duration) -> WineOutcome {
        self.ctx.wine.run(
            &reg_command(parts, &self.args.bottle_settings),
            bound,
            self.cancel,
        )
    }

    /// Writes the ledger; a failure is a logged reason word and `false` (the TypeScript's write threw).
    fn write(&self) -> bool {
        match write_ledger(self.bottle_dir, &self.ledger) {
            Ok(()) => true,
            Err(e) => {
                log::warn!(
                    "Steam {}: could not write the shared redist ledger ({})",
                    self.app_id(),
                    e.reason()
                );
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

    /// The `finally` of the entry loop: a bottle this pass switched is put back.
    fn restore_window(&mut self) {
        if self.window_prior.take().is_some() {
            self.restore();
        }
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
                if self.cancel.is_cancelled() {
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
        if self.ledger.done.contains_key(&key) {
            // 95.1-13: an owed HasRunKey mark is retried here.
            return;
        }
        // 95.1-13: an entry rejected at this manifest and one backed off after repeated failures are skipped here.

        if let Some(has_run_key) = entry.has_run_key.as_deref() {
            let Ok(parts) = build_has_run_key_query_parts(has_run_key, &entry.name) else {
                // The TypeScript's builder threw: the entry failed (95.1-13 records it).
                self.fail_entry(&key);
                return;
            };
            let q = self.wine(parts, REG_TIMEOUT);
            if q.cancelled {
                self.stop = true;
                return;
            }
            if nothing_ran(&q) {
                // The TypeScript saw the step throw: the entry failed (95.1-13 records it).
                self.fail_entry(&key);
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

        let status = json!({
            "appName": app_id,
            "runner": "steam",
            "status": "redist",
            "context": depot.label,
        });
        self.ctx.frontend.emit("gameStatusUpdate", status.clone());
        self.ctx.frontend.bus("gameStatusUpdate", status);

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
            // 95.1-13: record the rejection at this manifest GID. Until then the pass never settles.
            self.any_failed = true;
            return;
        }

        self.open_null_display();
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
                return;
            }
            if r.timed_out {
                log::warn!(
                    "Steam {app_id}: {} installer timed out; it may keep running in the bottle, no further redists this launch",
                    depot.label
                );
                // 95.1-13: record the timeout and back off.
                self.stop = true;
                self.fail_entry(&key);
                return;
            }
            if nothing_ran(&r) || !is_redist_success_exit(depot.kind, r.code.map(i64::from)) {
                log::warn!(
                    "Steam {app_id}: {} installer did not succeed, will retry",
                    depot.label
                );
                // 95.1-13: count the failure and back off.
                self.fail_entry(&key);
                return;
            }
        }

        // The installer succeeded, so the entry is done whatever happens to the mark; a failed mark is
        // retried next launch and blocks settling (IN-01).
        let marked = match entry.has_run_key.as_deref() {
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

    /// An entry that did not install: the pass stays unsettled and the ledger key is answered as failed.
    fn fail_entry(&mut self, key: &str) {
        self.any_failed = true;
        if !self.failed.iter().any(|k| k == key) {
            self.failed.push(key.to_string());
        }
    }

    /// Settles when every declared depot downloaded, nothing stopped or failed and no mark is owed: writes
    /// `settled` and answers `settled`. Otherwise the pass answers `unsettled`, or `cancelled` after a cancel.
    fn settle(mut self, opt_in: &[String], reply: &RedistReply) -> PassOutcome {
        let marks_pending = !self.ledger.mark_pending.is_empty();
        let cancelled = self.cancel.is_cancelled();
        let mut status = if cancelled {
            PassStatus::Cancelled
        } else {
            PassStatus::Unsettled
        };
        if reply.failed.is_empty() && !self.stop && !self.any_failed && !marks_pending && !cancelled
        {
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
