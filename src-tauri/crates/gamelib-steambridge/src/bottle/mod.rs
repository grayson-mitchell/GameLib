//! The per-game bridge bottle's lifecycle, in Rust (Phase 96.1, STM-04).
//!
//! The TypeScript `bridgeBottleLifecycle.ts` stopped, provisioned, removed and ended the session of a
//! `GameLibSteamBridge-<appId>` bottle. This module is its Rust home, built up by 96.1's plans: the guard chain and the
//! one session end first (96.1-02), the rest on top of them: stop and the end-of-session kills (96.1-03), provision
//! and discard (96.1-04), the typed reap, the exit settle and the shared-redist step's adapter (96.1-05).
//!
//! OD-1 (SC2 = same primitives): Stop and the end-of-session kill reuse the engine primitives the removal core uses.
//! There is one session end, [`session_end::kill_and_reap`], and the redist runner's `end_session` calls it; there is
//! no second copy of the wineserver choice (Pitfall 6).
//!
//! Inputs are data (D-06). The caller names the app id, the protected bottle names and the engine hints; this module
//! reads none of them from a store, and Rust never calls TS. Every effect on a bottle goes through
//! [`crate::ports::BridgeEngine::op`] (the engine's existing string ops): nothing under this module spawns, signals or
//! deletes itself, and `meta/__tests__/rustSourceRules.test.ts` holds that as a source rule.
//!
//! The context is a slot like the redist runner's: [`install`] does no I/O. The shell installs it at boot (96.1-06),
//! beside the redist and helper contexts, and the stop family and the exit settle are on the wire as
//! `steambridge_bottle_stop` and `steambridge_bottle_settle` ([`ops`]).
//!
//! Secret hygiene (T-28-04): no log line carries a path or a setting.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use gamelib_core::shutdown::Shutdown;
use serde::Deserialize;

use crate::ports::BridgeEngine;

/// The per-game bottle guard chain (96.1-02): the Rust port of `guardPerGameBridgeBottleName`.
pub mod guard;
/// The wire ops over the exit settle, the provision and the discard (96.1-06, 96.1-07): `steambridge_bottle_settle` and the rest.
pub mod ops;
/// Bottle creation and reuse (96.1-04): the Rust port of `provisionBridgeBottle`.
pub mod provision;
/// The typed, never-failing reap (96.1-05): the Rust port of `reapBottleSurvivors`.
pub mod reap;
/// The shared-redist step's adapter logic (96.1-05): what `installBridgeSharedRedists` did around the op.
pub mod redist_step;
/// The one session end: choose the bottle's wineserver, kill it, reap what it left (96.1-02, OD-1).
pub mod session_end;
/// The 6 s exit settle and its per-app registry (96.1-05, D-05).
pub mod settle;
/// Stop, the deadline kill and the two end-of-session kills (96.1-03), over the guard and the one session end.
pub mod stop;

/// The facts the caller sends with a bottle op (D-06): everything the TypeScript read from its own stores. The
/// recorded `input.facts` of the `bottle_lifecycle` goldens and, from 96.1-06, the wire decode into this one type.
///
/// Nothing here is read from a store by Rust. A member the sender left out is empty or `None`; a member nobody
/// defined is an error (`deny_unknown_fields`), so a typo on the wire fails loudly instead of protecting nothing.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BottleFacts {
    /// Bottle names no per-game op may touch besides `GameLibSteam`: the Phase 17 stored name and the shared
    /// CrossOver bottle (CR-01). Each is trimmed by the guard.
    #[serde(default)]
    pub protected_names: Vec<String>,
    /// A registered DRM runner's wineserver bin directory.
    #[serde(default)]
    pub drm_runner_bin_dir: Option<String>,
    /// The registered non-CrossOver engine's wineserver. Input data and not a registry read: see
    /// [`stop::kill`] for why.
    #[serde(default)]
    pub registered_wineserver_bin: Option<String>,
    /// The wine binaries that hint where a CrossOver install is.
    #[serde(default)]
    pub hint_wine_bins: Vec<String>,
}

impl BottleFacts {
    /// The facts' wire bounds, in UTF-16 code units as zod's `.length` counts them: at most
    /// [`ops::PROTECTED_NAMES_MAX`] protected names of at most [`ops::BOTTLE_NAME_MAX`] units, a bin directory of at
    /// most [`ops::PATH_MAX`] units, and at most [`ops::HINT_WINE_BINS_MAX`] hint binaries of at most
    /// [`ops::PATH_MAX`] units.
    pub fn within_bounds(&self) -> bool {
        use crate::ops::utf16_len;
        let path_ok = |p: &String| utf16_len(p) <= ops::PATH_MAX;
        self.protected_names.len() <= ops::PROTECTED_NAMES_MAX
            && self
                .protected_names
                .iter()
                .all(|n| utf16_len(n) <= ops::BOTTLE_NAME_MAX)
            && self.drm_runner_bin_dir.iter().all(path_ok)
            && self.registered_wineserver_bin.iter().all(path_ok)
            && self.hint_wine_bins.len() <= ops::HINT_WINE_BINS_MAX
            && self.hint_wine_bins.iter().all(path_ok)
    }
}

/// Everything a bottle lifecycle op runs against.
///
/// Built through [`BottleCtx::new`], never as a literal: later 96.1 plans add private state to it. The `Debug` derive
/// is deliberately absent (T-28-04): the home is a path.
#[derive(Clone)]
pub struct BottleCtx {
    /// The engine's string ops, through which every kill, reap, create and delete goes (OD-1).
    pub engine: Arc<dyn BridgeEngine>,
    /// The user's home directory (CrossOver's bottles live under it).
    pub user_home: PathBuf,
    /// The app-wide shutdown a bottle op registers with, as [`crate::ports::BridgeCtx::shutdown`] does.
    pub shutdown: Shutdown,
    /// The provisions running in this process (96.1-04): how a cancel finds the one it names. Shared by every clone.
    provisions: Arc<provision::Provisions>,
    /// The delay behind an exit settle (96.1-05): the crate runtime's timer, a virtual one in a test
    /// ([`BottleCtx::with_settle_timer`]).
    pub settle_timer: Arc<dyn settle::SettleTimer>,
    /// The pending and running exit settles, by app id (96.1-05). Shared by every clone.
    settles: Arc<settle::Settles>,
}

impl BottleCtx {
    pub fn new(engine: Arc<dyn BridgeEngine>, user_home: PathBuf, shutdown: Shutdown) -> BottleCtx {
        let settle_timer = Arc::new(settle::RuntimeSettleTimer::new(shutdown.clone()));
        BottleCtx {
            engine,
            user_home,
            shutdown,
            provisions: Arc::default(),
            settle_timer,
            settles: Arc::default(),
        }
    }

    /// The same context with `timer` behind its exit settles (a test's virtual clock).
    #[must_use]
    pub fn with_settle_timer(mut self, timer: Arc<dyn settle::SettleTimer>) -> BottleCtx {
        self.settle_timer = timer;
        self
    }
}

static SLOT: RwLock<Option<Arc<BottleCtx>>> = RwLock::new(None);

/// Installs the process's one bottle context. Installing does no I/O. `false` when one is already installed
/// (the first stays).
pub fn install(ctx: Arc<BottleCtx>) -> bool {
    let mut slot = SLOT.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return false;
    }
    *slot = Some(ctx);
    true
}

/// The installed context, `None` before the shell's boot installed it.
pub fn current() -> Option<Arc<BottleCtx>> {
    SLOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Replaces the installed context (a test's own).
pub fn install_for_test(ctx: Arc<BottleCtx>) {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = Some(ctx);
}

/// Empties the slot.
pub fn reset_for_test() {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The slot is process-wide: a unit test that installs, resets or reads it takes this turn first and holds it.
#[cfg(test)]
pub(crate) fn slot_turn() -> std::sync::MutexGuard<'static, ()> {
    static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());
    TURN.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    struct Silent;

    impl BridgeEngine for Silent {
        fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
            Err("unused".to_string())
        }
    }

    fn ctx(home: &str) -> Arc<BottleCtx> {
        Arc::new(BottleCtx::new(
            Arc::new(Silent),
            PathBuf::from(home),
            Shutdown::new(),
        ))
    }

    /// The slot is process-wide, so every slot assertion lives in this one test.
    #[test]
    fn install_keeps_the_first_and_reset_empties_the_slot() {
        let _turn = slot_turn();
        reset_for_test();
        assert!(current().is_none());
        assert!(install(ctx("/first")));
        assert!(!install(ctx("/second")));
        assert_eq!(current().unwrap().user_home, PathBuf::from("/first"));
        install_for_test(ctx("/third"));
        assert_eq!(current().unwrap().user_home, PathBuf::from("/third"));
        reset_for_test();
        assert!(current().is_none());
    }
}
