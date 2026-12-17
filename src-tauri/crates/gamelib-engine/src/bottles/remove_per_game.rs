//! Removing a non-Steam game's own per-game bottle (Phase 87, SVC-02, finding F5, D-19, FND-02).
//!
//! One op, decided in Rust from the facts the caller can read and cannot be trusted to combine:
//! `{runner, appName, stored, knownInstalls, selfKey, protectedRoots}`. The bottle name is **never an
//! argument**.
//!
//! - **The target rule (the twin of the uninstall dialog's rule in 87-67, both reading the same two
//!   facts):** the target is `per_game_bottle_name(runner, appName)`, and only when the game's stored
//!   `wineCrossoverBottle` equals that name exactly. The shared `GameLib` bottle, another game's
//!   bottle and a game with no stored bottle are never targets; they answer `not-bottle-backed` and
//!   the caller keeps its stored-prefix path. So does a host that is not macOS and a Steam
//!   bottle-runtime title (its bottles are the Steam bridge's, removed by its own route).
//! - **The directory** is the Bottles root's child named by [`direct_child_dir`]; the delete is
//!   `gamelib_safety::remove::remove_tree` over a `Bottle` target with the Bottles root as its trust
//!   root, so a link, a `..`, a sibling and the root itself delete nothing (D-19).
//! - **Order (D-17, D-19), run by the shared core (`remove_core`, 95.1-10):** the running check (the
//!   ledger or a live selection: `in-use`), then the guard's check before any spawn, so a refusal
//!   touches nothing; then the bottle's wineserver is stopped (bounded, `KILL_TIMEOUT_MS`), the
//!   bottle's survivors are reaped (scope all), and, for a CrossOver bottle with CrossOver present,
//!   `cxbottle --bottle <name> --delete --force` runs as a capped helper spawn (`ctx.proc`, the one
//!   `gamelib-proc` seam) under a shutdown registrant; the guard is asked again (WR-09: an objection
//!   answers `failed` with `guard-objects-after-cxbottle` and deletes nothing more); then the guarded
//!   `remove_tree` takes whatever is left. A bottle that is a link is only unlinked: nothing is spawned
//!   for it, because a wineserver stop or a `cxbottle` run would follow the link into its referent.
//! - **The list is the guard's input** (`knownInstalls`): an absent list reads as "could not be read"
//!   and refuses, it is never read as "no installs".

use std::sync::Arc;

use gamelib_safety::wire::{Known, Request, Target, TargetKind};
use serde_json::{json, Map, Value};

use crate::bottles::lifecycle::direct_child_dir;
use crate::bottles::remove_core::{
    remove_bottle_dir, CoreOutcome, CxbottlePolicy, RemovalGuard, RemovalPlan, SafetyGuard,
};
use crate::ctx::{EngineCtx, Platform};
use crate::game_engine::per_game_bottle_name;
use crate::key::{engine_key_for, uses_bottle_runtime};

pub use crate::bottles::remove_core::CXBOTTLE_DELETE_CAP;

/// The argument of op `engine_bottle_remove_per_game`. Strict (D-14): an unknown key is a decode error.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RemovePerGameRequest {
    pub runner: String,
    pub app_name: String,
    /// The game's stored settings; only `wineCrossoverBottle` is read.
    pub stored: Map<String, Value>,
    /// Every library entry that has an install location. Absent: the guard answers unknown.
    #[serde(default)]
    pub known_installs: Option<Vec<Known>>,
    /// The key of the game being removed; its own entry is not a sibling.
    #[serde(default)]
    pub self_key: Option<String>,
    #[serde(default)]
    pub protected_roots: Vec<String>,
}

/// What the op answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemovePerGameOutcome {
    /// The bottle is gone (an absent one counts: there was nothing to remove).
    Removed,
    /// The game has no per-game bottle of its own to remove; nothing was touched.
    NotBottleBacked,
    /// Nothing was deleted: the reason is a closed word.
    Refused {
        reason: &'static str,
        other_key: Option<String>,
    },
    /// The guard allowed it and a step failed.
    Failed { reason: &'static str },
}

impl RemovePerGameOutcome {
    /// `{outcome, reason?, otherKey?}`.
    pub fn to_value(&self) -> Value {
        match self {
            RemovePerGameOutcome::Removed => json!({"outcome": "removed"}),
            RemovePerGameOutcome::NotBottleBacked => json!({"outcome": "not-bottle-backed"}),
            RemovePerGameOutcome::Refused { reason, other_key } => {
                let mut out = json!({"outcome": "refused", "reason": reason});
                if let Some(key) = other_key {
                    out["otherKey"] = json!(key);
                }
                out
            }
            RemovePerGameOutcome::Failed { reason } => {
                json!({"outcome": "failed", "reason": reason})
            }
        }
    }
}

/// The Bottles directory under the profile's home: the trust root of the removal.
fn bottles_root(ctx: &EngineCtx) -> String {
    crate::jsutil::path_join(&[
        &ctx.paths.user_home.to_string_lossy(),
        crate::bottles::paths::BOTTLES_REL,
    ])
}

/// The guard's request for one bottle directory.
fn guard_request(ctx: &EngineCtx, req: &RemovePerGameRequest, name: &str, dir: String) -> Request {
    let mut protected_roots = req.protected_roots.clone();
    protected_roots.push(ctx.paths.user_home.to_string_lossy().into_owned());
    Request {
        targets: vec![Target {
            id: name.to_string(),
            path: dir,
            kind: TargetKind::Bottle,
            trust_root: Some(bottles_root(ctx)),
            executable: None,
        }],
        known_installs: req.known_installs.clone(),
        self_key: req.self_key.clone(),
        protected_roots,
    }
}

/// The game's own per-game bottle name when the host and the stored settings make it a target:
/// the target rule of the module header. `None` is `not-bottle-backed`.
fn target_name(ctx: &EngineCtx, req: &RemovePerGameRequest) -> Option<String> {
    if ctx.platform != Platform::Mac || uses_bottle_runtime(&req.runner) {
        return None;
    }
    let name = per_game_bottle_name(&req.runner, &req.app_name)?;
    let stored = req.stored.get("wineCrossoverBottle")?.as_str()?;
    (stored == name).then_some(name)
}

fn warn(ctx: &EngineCtx, line: &str) {
    if let Some(log) = ctx.log.as_deref() {
        log.warn(line);
    }
}

/// Removes the game's own per-game bottle, or says why it did not.
pub async fn remove_per_game_bottle(
    ctx: &EngineCtx,
    req: &RemovePerGameRequest,
) -> RemovePerGameOutcome {
    remove_per_game_bottle_with(ctx, req, Arc::new(SafetyGuard)).await
}

/// [`remove_per_game_bottle`] with the removal guard handed in, so a test can script the guard's
/// answers. The target rule and the `in-use` refusal are this caller's; every step after them is the
/// shared core's ([`remove_bottle_dir`]).
pub async fn remove_per_game_bottle_with(
    ctx: &EngineCtx,
    req: &RemovePerGameRequest,
    guard: Arc<dyn RemovalGuard>,
) -> RemovePerGameOutcome {
    let Some(name) = target_name(ctx, req) else {
        return RemovePerGameOutcome::NotBottleBacked;
    };
    let Some(dir) = direct_child_dir(ctx, &name) else {
        warn(
            ctx,
            &format!("removePerGameBottle: refusing unsafe bottle \"{name}\""),
        );
        return RemovePerGameOutcome::Refused {
            reason: "unsafe-name",
            other_key: None,
        };
    };

    // A game running in the bottle, or one starting on a chosen engine, keeps its bottle.
    let key = engine_key_for(&req.runner, &req.app_name);
    let selected = key
        .as_deref()
        .is_some_and(|k| ctx.registry.get_engine_selection(k).is_some());
    if selected || !ctx.ledger.games_running_in(&name).is_empty() {
        warn(
            ctx,
            &format!("removePerGameBottle: \"{name}\" is in use, not removing it"),
        );
        return RemovePerGameOutcome::Refused {
            reason: "in-use",
            other_key: None,
        };
    }

    let plan = RemovalPlan {
        request: guard_request(ctx, req, &name, dir.clone()),
        name,
        dir,
        cxbottle: CxbottlePolicy::MarkerCrossover,
    };
    match remove_bottle_dir(ctx, &plan, guard).await {
        CoreOutcome::Removed => RemovePerGameOutcome::Removed,
        CoreOutcome::Refused { reason, other_key } => {
            RemovePerGameOutcome::Refused { reason, other_key }
        }
        CoreOutcome::Failed { reason } => RemovePerGameOutcome::Failed { reason },
        CoreOutcome::GuardObjectsAfterCxbottle => RemovePerGameOutcome::Failed {
            reason: "guard-objects-after-cxbottle",
        },
    }
}
