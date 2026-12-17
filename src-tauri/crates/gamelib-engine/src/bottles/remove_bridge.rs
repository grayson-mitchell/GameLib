//! Removing a Steam game's own per-game bridge bottle (Phase 95.1, D-02, OD-1, STM-03): the Rust twin of
//! `removePerGameBridgeBottle`, the second caller of the one shared removal core
//! ([`remove_core`](crate::bottles::remove_core)). The non-Steam per-game removal is the first, so the
//! two cannot drift.
//!
//! - **The name rule (this caller's, before anything is touched):** macOS only; the appId is digits
//!   only (`^\d+$`, ASCII), the name is `GameLibSteamBridge-<appId>` and never anything else, it is not
//!   in the protected set (the Steam bottle's default name plus the caller's `protectedNames`: the stored
//!   Phase 17 bottle name and the shared CrossOver bottle), and its directory is a direct child of the
//!   Bottles root. The bare shared `GameLibSteamBridge` bottle is retired and can never be a target: its
//!   name has no `-<digits>` tail, so no appId produces it.
//! - **The order, run by the core:** the guard's check before any spawn; then, unless the bottle is a
//!   link (only unlinked, D-15), the wineserver stop, the survivor reap (scope all), a capped
//!   `cxbottle --bottle <name> --delete --force` whenever CrossOver is found
//!   ([`CxbottlePolicy::WhenCrossoverFound`], as the TS did), the guard asked again (WR-09: an objection
//!   after `cxbottle` answers `failed` with `guard-objects-after-cxbottle`, never `removed`), the guarded
//!   `remove_tree`, and a final existence check.
//! - **No `in-use` refusal.** The TS bridge removal had none (A7 / Q5) and neither does this one.
//! - **The list is the guard's input** (`knownInstalls`): an absent list reads as "could not be read" and
//!   the guard refuses (`known-installs-unreadable`); it is never read as "no installs" (Pitfall 8).
//! - **Words, not texts.** Every reason is a closed word. The TS answered with error texts that carried
//!   paths; those are not part of this contract (T-28-04).

use std::sync::Arc;

use gamelib_safety::wire::{Known, Request, Target, TargetKind};
use serde_json::{json, Value};

use crate::bottles::lifecycle::direct_child_dir;
use crate::bottles::paths::{is_clean_bottle_name, BOTTLES_REL, STEAM_BOTTLE_DEFAULT_NAME};
use crate::bottles::remove_core::{
    remove_bottle_dir, CoreOutcome, CxbottlePolicy, RemovalGuard, RemovalPlan, SafetyGuard,
};
use crate::ctx::{EngineCtx, Platform};
use crate::jsutil::path_join;

/// The per-game prefix: a bridge bottle is `GameLibSteamBridge-<appId>`. The per-game form only; the bare
/// name is the retired shared bottle and is never spelled here. The shell tests (95.1-14) pin this equal
/// to `bridge_facts::DEFAULT_BRIDGE_BOTTLE_NAME` plus `-`, because `gamelib-engine` cannot depend on the
/// steam crates.
pub const BRIDGE_BOTTLE_PREFIX: &str = "GameLibSteamBridge-";

/// The argument of the bridge removal. Strict (D-14): an unknown key is a decode error.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RemoveBridgeRequest {
    /// The Steam appId; only digits name a bottle.
    pub app_id: String,
    /// Every library entry that has an install location. Absent: the guard answers unknown and refuses.
    #[serde(default)]
    pub known_installs: Option<Vec<Known>>,
    /// The key of the game being removed; its own entry is not a sibling.
    #[serde(default)]
    pub self_key: Option<String>,
    #[serde(default)]
    pub protected_roots: Vec<String>,
    /// Bottle names that are never a target: the stored Phase 17 bottle name and the shared CrossOver
    /// bottle (`wineCrossoverBottle`), as the caller reads them. The Steam bottle's default name is
    /// always protected on top of these.
    #[serde(default)]
    pub protected_names: Vec<String>,
}

/// What the removal answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoveBridgeOutcome {
    /// The bottle is gone.
    Removed,
    /// There was nothing on disk to remove; no spawn, no guard call.
    Absent,
    /// The guard declined; nothing was deleted. The reason is a closed word.
    Refused {
        reason: &'static str,
        other_key: Option<String>,
    },
    /// The request does not name a bridge bottle this removal may touch: `bad-app-id`, `unsafe-name`,
    /// `protected-name`, `outside-bottles-root`, `unsupported-platform`. Nothing was touched.
    Invalid { reason: &'static str },
    /// The guard allowed it and a step failed: `delete-failed`, `guard-objects-after-cxbottle`,
    /// `still-present`.
    Failed { reason: &'static str },
}

impl RemoveBridgeOutcome {
    /// `{outcome, reason?, otherKey?}`.
    pub fn to_value(&self) -> Value {
        match self {
            RemoveBridgeOutcome::Removed => json!({"outcome": "removed"}),
            RemoveBridgeOutcome::Absent => json!({"outcome": "absent"}),
            RemoveBridgeOutcome::Refused { reason, other_key } => {
                let mut out = json!({"outcome": "refused", "reason": reason});
                if let Some(key) = other_key {
                    out["otherKey"] = json!(key);
                }
                out
            }
            RemoveBridgeOutcome::Invalid { reason } => {
                json!({"outcome": "invalid", "reason": reason})
            }
            RemoveBridgeOutcome::Failed { reason } => {
                json!({"outcome": "failed", "reason": reason})
            }
        }
    }
}

fn warn(ctx: &EngineCtx, line: &str) {
    if let Some(log) = ctx.log.as_deref() {
        log.warn(line);
    }
}

/// The Bottles directory under the profile's home: the trust root of the removal.
fn bottles_root(ctx: &EngineCtx) -> String {
    path_join(&[&ctx.paths.user_home.to_string_lossy(), BOTTLES_REL])
}

/// The guard's request for one bridge bottle directory. The profile's home is always a protected root:
/// added only when the caller did not already send it.
fn guard_request(ctx: &EngineCtx, req: &RemoveBridgeRequest, dir: String) -> Request {
    let home = ctx.paths.user_home.to_string_lossy().into_owned();
    let mut protected_roots = req.protected_roots.clone();
    if !protected_roots.contains(&home) {
        protected_roots.push(home);
    }
    Request {
        targets: vec![Target {
            id: "bottle".to_string(),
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

/// The per-game bridge bottle `req` names and its directory, or the word that says why it names none.
fn target(ctx: &EngineCtx, req: &RemoveBridgeRequest) -> Result<(String, String), &'static str> {
    if ctx.platform != Platform::Mac {
        return Err("unsupported-platform");
    }
    if req.app_id.is_empty() || !req.app_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err("bad-app-id");
    }
    let name = format!("{BRIDGE_BOTTLE_PREFIX}{}", req.app_id);
    if !is_clean_bottle_name(&name) {
        return Err("unsafe-name");
    }
    if name == STEAM_BOTTLE_DEFAULT_NAME || req.protected_names.iter().any(|p| p.trim() == name) {
        return Err("protected-name");
    }
    let dir = direct_child_dir(ctx, &name).ok_or("outside-bottles-root")?;
    Ok((name, dir))
}

/// Removes the per-game bridge bottle of `req.app_id`, or says why it did not.
pub async fn remove_bridge_bottle(
    ctx: &EngineCtx,
    req: &RemoveBridgeRequest,
) -> RemoveBridgeOutcome {
    remove_bridge_bottle_with(ctx, req, Arc::new(SafetyGuard)).await
}

/// [`remove_bridge_bottle`] with the removal guard handed in, so a test or a replay can script the
/// guard's answers. The name rule and the absent answer are this caller's; every step after them is the
/// shared core's ([`remove_bottle_dir`]).
pub async fn remove_bridge_bottle_with(
    ctx: &EngineCtx,
    req: &RemoveBridgeRequest,
    guard: Arc<dyn RemovalGuard>,
) -> RemoveBridgeOutcome {
    let (name, dir) = match target(ctx, req) {
        Ok(found) => found,
        Err(reason) => {
            warn(
                ctx,
                &format!(
                    "removePerGameBridgeBottle: not a bridge bottle this may remove ({reason})"
                ),
            );
            return RemoveBridgeOutcome::Invalid { reason };
        }
    };

    // Nothing on disk (a link, even a dangling one, is something): nothing to do, nothing asked.
    if std::fs::symlink_metadata(&dir).is_err() {
        return RemoveBridgeOutcome::Absent;
    }

    let plan = RemovalPlan {
        request: guard_request(ctx, req, dir.clone()),
        name,
        dir,
        cxbottle: CxbottlePolicy::WhenCrossoverFound,
    };
    match remove_bottle_dir(ctx, &plan, guard).await {
        CoreOutcome::Removed => RemoveBridgeOutcome::Removed,
        CoreOutcome::Refused { reason, other_key } => {
            RemoveBridgeOutcome::Refused { reason, other_key }
        }
        CoreOutcome::Failed { reason } => RemoveBridgeOutcome::Failed { reason },
        CoreOutcome::GuardObjectsAfterCxbottle => RemoveBridgeOutcome::Failed {
            reason: "guard-objects-after-cxbottle",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 96.3-06 (Pitfall 7): the shared Steam bottle's name is `paths`' one definition, and no per-game name this removal
    /// builds (`GameLibSteamBridge-<digits>`) can equal it: it is only ever a prefix of one, which is the look-alike the
    /// `name == STEAM_BOTTLE_DEFAULT_NAME` refusal in [`target`] stands guard against.
    #[test]
    fn the_shared_steam_bottle_name_is_the_one_paths_definition_and_never_a_bridge_name() {
        assert_eq!(STEAM_BOTTLE_DEFAULT_NAME, "GameLibSteam");
        assert!(BRIDGE_BOTTLE_PREFIX.starts_with(STEAM_BOTTLE_DEFAULT_NAME));
        for app_id in ["0", "4242", "4294967295"] {
            let name = format!("{BRIDGE_BOTTLE_PREFIX}{app_id}");
            assert_ne!(name, STEAM_BOTTLE_DEFAULT_NAME);
            assert!(is_clean_bottle_name(&name));
        }
        // The shared name itself is a clean name: only the appId rule and the protected-name refusal keep it a non-target.
        assert!(is_clean_bottle_name(STEAM_BOTTLE_DEFAULT_NAME));
        assert!(!is_clean_bottle_name(" GameLibSteam "));
    }
}
