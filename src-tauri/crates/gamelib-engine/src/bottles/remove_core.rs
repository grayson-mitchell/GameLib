//! The one bottle-removal core (Phase 95.1, OD-1, D-02): the order every bottle removal follows,
//! behind a guard seam so each caller (the non-Steam per-game removal here, the Steam bridge's in
//! 95.1-11) runs the same steps and the guard can be scripted in a test.
//!
//! - **Order:** the guard's check before any spawn (a refusal touches nothing); an absent bottle is
//!   already removed; from there a shutdown registrant is held through every step, the guarded delete and
//!   the final existence check included. A bottle that is a link is only unlinked (D-15: a wineserver stop
//!   or a `cxbottle` run would follow the link into its referent); otherwise the bottle's wineserver is
//!   stopped (bounded, [`KILL_TIMEOUT_MS`]), `cxbottle --bottle <name> --delete --force` runs as a capped
//!   helper spawn ([`CXBOTTLE_DELETE_CAP`]) when the plan's [`CxbottlePolicy`] says so, then the guarded
//!   `remove_tree` takes whatever is left, on tokio's blocking pool, and a final existence check answers.
//!   After the wineserver stop the survivors of the bottle are reaped (scope all: the stop already ended
//!   the session, so what still holds the prefix is an orphan such as a `winedevice.exe`); after
//!   `cxbottle` the guard is asked again (WR-09), because the verdict can change while it runs, and an
//!   objection ends the removal with [`CoreOutcome::GuardObjectsAfterCxbottle`] and no delete.
//! - **The seam:** the core reaches `gamelib_safety` only through [`RemovalGuard`]; [`SafetyGuard`] is
//!   the production guard (`check_removal` / `remove_tree`, `CaseMode::Auto`).
//! - **The core never picks a bottle.** The caller names one `RemovalPlan`; the core deletes, stops and
//!   runs `cxbottle` against that bottle only and never follows a link into its referent.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::process::ProcSpec;
use gamelib_safety::remove::{check_removal, remove_tree};
use gamelib_safety::safe_path::CaseMode;
use gamelib_safety::wire::{Outcome, Reason, RemoveReply, Reply, Request};

use crate::bottles::lifecycle::{
    dirname, kill_bottle_wineserver, CX_CREATE_CAP_MS, KILL_TIMEOUT_MS,
};
use crate::bottles::marker::{self, EngineKind};
use crate::bottles::paths::{basename, is_inside};
use crate::bottles::reap::{
    reap_bottle_survivors, ProcTerminator, Scope, Terminator, DEFAULT_GRACE_MS,
};
use crate::ctx::EngineCtx;
use crate::engines::read_bottle_engine_marker_kind;
use crate::jsutil::path_join;
use crate::offline::MarkerKind;

/// The cap on `cxbottle --delete --force`: half of the create cap (the delete has no template to
/// unpack), and never above it.
pub const CXBOTTLE_DELETE_CAP: Duration = Duration::from_millis(CX_CREATE_CAP_MS / 2);

/// The guard's answer to a check.
pub type CheckReply = Reply;
/// The guard's answer to a delete.
pub type RemoveAnswer = RemoveReply;

/// The seam to the removal guard: what the core may ask, and the only way it reaches `gamelib_safety`.
/// It also names the terminator the survivor reap signals with, so a replay can name the pids it would
/// end instead of ending them; the production answer is [`ProcTerminator`].
pub trait RemovalGuard: Send + Sync {
    /// Whether `req` may be removed, deciding nothing and touching nothing.
    fn check(&self, req: &Request) -> CheckReply;
    /// Removes `req`'s targets after the guard has checked them again.
    fn remove(&self, req: &Request) -> RemoveAnswer;
    /// The signalling half of the survivor reap.
    fn terminator(&self) -> Arc<dyn Terminator> {
        Arc::new(ProcTerminator)
    }
}

/// The production guard: `gamelib_safety`'s check and `remove_tree`, `CaseMode::Auto`.
#[derive(Debug, Clone, Copy, Default)]
pub struct SafetyGuard;

impl RemovalGuard for SafetyGuard {
    fn check(&self, req: &Request) -> CheckReply {
        check_removal(req, CaseMode::Auto)
    }

    fn remove(&self, req: &Request) -> RemoveAnswer {
        remove_tree(req, CaseMode::Auto)
    }
}

/// When the core runs `cxbottle --delete`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CxbottlePolicy {
    /// Only when the bottle's engine marker says CrossOver (the non-Steam per-game removal).
    MarkerCrossover,
    /// Whenever CrossOver is found, whatever the marker says (the Steam bridge removal, as the TS did).
    /// A bottle with no marker is stopped with CrossOver's own wineserver; a bottle with one is stopped
    /// by the marker, which is never obeyed outside the engine's root.
    WhenCrossoverFound,
}

/// What one removal is about: one bottle, the guard's request for it, and the `cxbottle` policy.
#[derive(Debug, Clone)]
pub struct RemovalPlan {
    /// The bottle's name (a clean single segment, already chosen by the caller).
    pub name: String,
    /// The bottle's directory, the Bottles root's direct child of that name.
    pub dir: String,
    /// The guard's request for the directory.
    pub request: Request,
    pub cxbottle: CxbottlePolicy,
}

/// What the core answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreOutcome {
    /// The bottle is gone (an absent one counts: there was nothing to remove).
    Removed,
    /// Nothing was deleted: the reason is a closed word.
    Refused {
        reason: &'static str,
        other_key: Option<String>,
    },
    /// The guard allowed it and a step failed.
    Failed { reason: &'static str },
    /// The guard allowed the removal, then objected after `cxbottle` returned (WR-09): nothing more
    /// was deleted. Each caller words this its own way.
    GuardObjectsAfterCxbottle,
}

/// The closed word of a guard reason (the same spelling the wire carries).
pub(crate) fn reason_word(reason: Reason) -> &'static str {
    match reason {
        Reason::Ok => "ok",
        Reason::NotAbsolute => "not-absolute",
        Reason::DotSegment => "dot-segment",
        Reason::NulByte => "nul-byte",
        Reason::IsProtectedRoot => "is-protected-root",
        Reason::IsTrustRoot => "is-trust-root",
        Reason::OutsideTrustRoot => "outside-trust-root",
        Reason::NoTrustRoot => "no-trust-root",
        Reason::NestedKnownInstall => "nested-known-install",
        Reason::InsideKnownInstall => "inside-known-install",
        Reason::KnownInstallsUnreadable => "known-installs-unreadable",
        Reason::CanonicalizeFailed => "canonicalize-failed",
        Reason::NotAPrefix => "not-a-prefix",
        Reason::FolderLooksShared => "folder-looks-shared",
        Reason::DeleteFailed => "delete-failed",
    }
}

fn warn(ctx: &EngineCtx, line: &str) {
    if let Some(log) = ctx.log.as_deref() {
        log.warn(line);
    }
}

/// The wineserver the bottle's engine marker names and may be trusted to run, with the extra
/// environment it needs; `bin_dir` is CrossOver's `bin` directory when CrossOver is found. `None` for a
/// bottle with no marker, a CrossOver bottle with no CrossOver present, and a marker naming a wineserver
/// outside the engine's own root (a hand-edited marker is never obeyed, T-59-60).
fn wineserver_for(
    ctx: &EngineCtx,
    name: &str,
    dir: &str,
    bin_dir: Option<&str>,
) -> Option<(String, Vec<(String, String)>)> {
    match read_bottle_engine_marker_kind(ctx, name)? {
        MarkerKind::Crossover => Some(crossover_wineserver(bin_dir?)),
        MarkerKind::NonCrossover => {
            if let Some(pinned) = marker::read_marker_summary(ctx, name)?.pin_wineserver_bin {
                return Some((pinned, Vec::new()));
            }
            let marker = marker::read(ctx, dir)?;
            let tools = ctx.paths.tools_path.to_string_lossy();
            (marker.kind == EngineKind::WineManager
                && is_inside(&tools, &marker.wineserver_bin)
                && basename(&marker.wineserver_bin) == "wineserver")
                .then(|| (marker.wineserver_bin, Vec::new()))
        }
    }
}

/// CrossOver's own wineserver and the `CX_ROOT` it needs, from CrossOver's `bin` directory.
fn crossover_wineserver(bin_dir: &str) -> (String, Vec<(String, String)>) {
    (
        path_join(&[bin_dir, "wineserver"]),
        vec![("CX_ROOT".to_string(), dirname(bin_dir))],
    )
}

/// `cxbottle --bottle <name> --delete --force` as a capped helper spawn. Best effort: a run that
/// failed or hit its cap is logged and the guarded delete follows.
async fn cxbottle_delete(ctx: &EngineCtx, name: &str, bin_dir: &str) {
    let mut spec = ProcSpec::new("engine-cxbottle-delete", path_join(&[bin_dir, "cxbottle"]));
    spec.argv = ["--bottle", name, "--delete", "--force"]
        .map(str::to_string)
        .to_vec();
    spec.timeout = Some(CXBOTTLE_DELETE_CAP);
    let out = ctx.proc.run(spec, None).await;
    if out.code != Some(0) {
        warn(
            ctx,
            &format!(
                "removeBottle: cxbottle --delete did not finish cleanly for \"{name}\" (guarded delete follows)"
            ),
        );
    }
}

/// Removes the bottle `plan` names, or says why it did not.
pub(crate) async fn remove_bottle_dir(
    ctx: &EngineCtx,
    plan: &RemovalPlan,
    guard: Arc<dyn RemovalGuard>,
) -> CoreOutcome {
    let name = plan.name.as_str();
    let dir = plan.dir.as_str();

    // The guard is asked before anything is spawned, so a refusal touches nothing (D-11).
    let check = guard.check(&plan.request);
    if !check.overall.allows() {
        let blocking = check.items.iter().find(|i| !i.verdict.allows());
        let reason = blocking.map_or("bad-reply", |i| reason_word(i.reason));
        warn(
            ctx,
            &format!("removeBottle: the removal guard declined \"{name}\" ({reason})"),
        );
        return CoreOutcome::Refused {
            reason,
            other_key: blocking.and_then(|i| i.other_key.clone()),
        };
    }
    let item = check.items.first();
    if item.is_some_and(|i| i.absent) {
        return CoreOutcome::Removed;
    }

    // In-flight work holds a registrant for exactly as long as it runs (D-17): from the guard's allow
    // through the guarded delete and the final existence check.
    let held = ctx.shutdown.register("engine-bottle-remove");

    // A link is only unlinked (D-15): a wineserver stop or a cxbottle run follows it into its referent.
    if !item.is_some_and(|i| i.is_link) {
        let bin_dir = (ctx.crossover_bin_dir)().await.filter(|d| !d.is_empty());
        let stop = match plan.cxbottle {
            CxbottlePolicy::MarkerCrossover => wineserver_for(ctx, name, dir, bin_dir.as_deref()),
            CxbottlePolicy::WhenCrossoverFound => {
                if read_bottle_engine_marker_kind(ctx, name).is_some() {
                    wineserver_for(ctx, name, dir, bin_dir.as_deref())
                } else {
                    bin_dir.as_deref().map(crossover_wineserver)
                }
            }
        };
        if let Some((wineserver, extra_env)) = stop {
            kill_bottle_wineserver(
                ctx,
                name,
                &wineserver,
                &extra_env,
                Duration::from_millis(KILL_TIMEOUT_MS),
            )
            .await;
        }
        // The wineserver stop ends the session but not what outlived it; an orphan holding the prefix
        // would keep the directory alive or be left running without one. Scope all, bounded by the
        // grace, and the registrant above keeps exit from waiting on it.
        reap_bottle_survivors(
            ctx,
            name,
            Scope::All,
            Duration::from_millis(DEFAULT_GRACE_MS),
            guard.terminator(),
        )
        .await;
        let run_cxbottle = match plan.cxbottle {
            CxbottlePolicy::MarkerCrossover => {
                read_bottle_engine_marker_kind(ctx, name) == Some(MarkerKind::Crossover)
            }
            CxbottlePolicy::WhenCrossoverFound => bin_dir.is_some(),
        };
        if run_cxbottle {
            match bin_dir.as_deref() {
                Some(bin_dir) => cxbottle_delete(ctx, name, bin_dir).await,
                None => warn(
                    ctx,
                    &format!(
                        "removeBottle: no CrossOver install found, skipping cxbottle --delete for \"{name}\" (guarded delete follows)"
                    ),
                ),
            }
        }

        // WR-09: the verdict can change while cxbottle runs, so the guard is asked again before
        // anything else is deleted. Only the name and the reason word are logged.
        let again = guard.check(&plan.request);
        if !again.overall.allows() {
            let reason = again
                .items
                .iter()
                .find(|i| !i.verdict.allows())
                .map_or("bad-reply", |i| reason_word(i.reason));
            warn(
                ctx,
                &format!(
                    "removeBottle: the removal guard objects to \"{name}\" after cxbottle ({reason})"
                ),
            );
            return CoreOutcome::GuardObjectsAfterCxbottle;
        }
    }

    if std::fs::symlink_metadata(Path::new(dir)).is_err() {
        return CoreOutcome::Removed;
    }
    // `remove_tree` walks a whole bottle and blocks, so it runs on the blocking pool. The registrant goes
    // with it and comes back with the answer: a caller that stops polling does not release it mid-delete.
    let deleter = Arc::clone(&guard);
    let request = plan.request.clone();
    let deleted = tokio::task::spawn_blocking(move || (deleter.remove(&request), held)).await;
    let Ok((reply, _held)) = deleted else {
        warn(
            ctx,
            &format!("removeBottle: the guarded delete of \"{name}\" did not finish"),
        );
        return CoreOutcome::Failed {
            reason: "delete-failed",
        };
    };
    match reply.outcome {
        // The final existence check: a delete that said removed and left the bottle behind is not one.
        Outcome::Removed if std::fs::symlink_metadata(Path::new(dir)).is_ok() => {
            warn(
                ctx,
                &format!("removeBottle: \"{name}\" is still present after the guarded delete"),
            );
            CoreOutcome::Failed {
                reason: "still-present",
            }
        }
        Outcome::Removed => CoreOutcome::Removed,
        Outcome::Refused => {
            let blocking = reply.items.iter().find(|i| !i.verdict.allows());
            warn(
                ctx,
                &format!("removeBottle: the removal guard now declines \"{name}\""),
            );
            CoreOutcome::Refused {
                reason: blocking.map_or("bad-reply", |i| reason_word(i.reason)),
                other_key: blocking.and_then(|i| i.other_key.clone()),
            }
        }
        Outcome::Failed => {
            warn(ctx, &format!("removeBottle: could not remove \"{name}\""));
            CoreOutcome::Failed {
                reason: "delete-failed",
            }
        }
    }
}
