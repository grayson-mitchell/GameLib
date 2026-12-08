//! One shared-redist pass over one bottle (95.1-07): the Rust twin of `run` in `sharedRedistInstall.ts`, up to
//! the download boundary.
//!
//! The order is the TypeScript's: read the ledger through the version gate, work out the known-fix opt-in,
//! repair a leftover display-driver marker ([`restore_display`], 95.1-08), answer `settled` when the ledger
//! already settled at that opt-in, else clear a stale `settled` mark. 95.1-12 replaces the boundary at the end
//! with the download and the entry loop. Until then a pass that is not settled answers `unsettled` and runs
//! nothing: no download, no installer.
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

use std::path::Path;
use std::time::Duration;

use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use gamelib_steaminstall::plan::CancelToken;
use serde_json::{json, Map, Value};

use super::ledger::{read_ledger_noted, write_ledger, Ledger, ReadNote};
use super::pure::{
    build_wine_graphics_delete_parts, build_wine_graphics_query_parts,
    build_wine_graphics_set_parts, normalise_shared_redist_opt_in, parse_reg_query_graphics,
};
use super::{RedistCtx, RedistInstallArgs};
use crate::ports::WineOutcome;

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
    log::info!(
        "Steam {app_id}: a previous run left the Wine display driver switched, restoring it first"
    );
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

    // The download boundary: 95.1-12 downloads the declared depots and runs the entries from here.
    PassOutcome::bare(PassStatus::Unsettled)
}
