//! One shared-redist pass over one bottle (95.1-07): the Rust twin of `run` in `sharedRedistInstall.ts`, up to
//! the download boundary.
//!
//! The order is the TypeScript's: read the ledger through the version gate, work out the known-fix opt-in,
//! answer `settled` when the ledger already settled at that opt-in, else clear a stale `settled` mark. 95.1-08
//! puts the display-driver marker repair in front of the fast path; 95.1-12 replaces the boundary at the end
//! with the download and the entry loop. Until then a pass that is not settled answers `unsettled` and runs
//! nothing: no download, no installer.
//!
//! Locking. A pass writes the ledger (the stale-settled clear here, the entry marks later) through
//! [`write_ledger`], whose temp file has a fixed name, so two passes on one bottle must never write at once.
//! The caller ([`super::install_op`]) holds the per-bottle lock for the whole pass, as the TypeScript
//! in-flight map did; nothing here takes it, and nothing here may be called without it.
//!
//! Secret hygiene (T-28-04): a log line carries the app id and a reason word, never a path or a ledger key.

use std::path::Path;

use gamelib_steaminstall::plan::CancelToken;
use serde_json::{json, Value};

use super::ledger::{read_ledger_noted, write_ledger, ReadNote};
use super::pure::normalise_shared_redist_opt_in;
use super::{RedistCtx, RedistInstallArgs};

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

/// Runs one pass over `bottle_dir`, the per-game bottle `args.app_id` names, up to the download boundary. The
/// caller holds the bottle's lock and a [`gamelib_steaminstall::ops::track_op`] registration whose token is
/// `cancel`.
pub fn run_pass(
    ctx: &RedistCtx,
    args: &RedistInstallArgs,
    bottle_dir: &Path,
    cancel: &CancelToken,
) -> PassOutcome {
    let app_id = args.app_id.as_str();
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

    // A leftover display-driver marker is repaired before anything else (95.1-08). Until then the pass stops
    // here without touching the ledger, so the marker survives for that repair.
    if ledger.display_driver.is_some() {
        return PassOutcome::bare(PassStatus::Unsettled);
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
