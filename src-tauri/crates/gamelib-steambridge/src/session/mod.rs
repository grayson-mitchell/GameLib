//! The bridged launch session, in Rust (Phase 96.2, STM-04).
//!
//! A **session** is one bridged Play, from the Rust launch op to its end. Phase 96.2 owns it: the registry in
//! [`registry`] is the one Rust answer to "which bridged session is live" (D-05, "the session registry"), and in
//! later plans it replaces the TypeScript `bridgeLaunchBottles`, the session half of `bridgeLaunchesInFlight` and
//! `NoLiveBottleMonitors` for the bridge. D-07: the quit dialog still asks first through `isBridgeHosting`, which is
//! now answered from helpers or sessions ([`crate::helper::ops::hosting_op`], 96.2 plan-time decision Q4).
//!
//! The context is a slot like the bottle context's ([`crate::bottle::install`]): [`SessionCtx::new`] and
//! [`install`] do no I/O, start no task and build no runtime. Later plans add ports to [`SessionCtx`] as fields
//! with `with_*` overrides, as `BottleCtx` does.
//!
//! **The lock rule.** The registry lock is never held across an await, a spawn, a sleep or an engine call, and two
//! appIds share no lock while they run (D-51-01, D-51-03).
//!
//! **Session tasks** run on the dedicated, lazily built `steambridge-session` runtime ([`runtime`], 96.2 plan-time
//! decision Q7), never at boot and never on the two-worker helper runtime. A session task never calls
//! `BridgeEngine::op` on a runtime worker (Pitfall 5: `dispatch_sync` answers `wrong-thread` there): it goes
//! through `spawn_blocking`.

use std::sync::{Arc, RwLock};

use gamelib_core::shutdown::Shutdown;

/// The `gamelib_bridge.cfg` writer: byte-equal to the TypeScript, contained, atomic, mode 0600 (96.2-02).
pub mod cfg;
/// The per-appId registry of live sessions, with a generation id and a registrant each (96.2-01).
pub mod registry;
/// The dedicated, lazily built runtime session tasks run on (96.2 plan-time decision Q7).
pub mod runtime;

/// What a session runs against. Built through [`SessionCtx::new`], never as a literal: later 96.2 plans add ports.
/// It derives no `Debug` (T-28-04): the registry's records hold paths.
#[derive(Clone)]
pub struct SessionCtx {
    /// The app-wide shutdown a session registers with, as [`crate::bottle::BottleCtx::shutdown`] does.
    pub shutdown: Shutdown,
    /// The live sessions, by appId. Shared by every clone.
    pub registry: Arc<registry::Registry>,
}

impl SessionCtx {
    /// A context with an empty registry. Does no I/O.
    pub fn new(shutdown: Shutdown) -> SessionCtx {
        SessionCtx {
            shutdown,
            registry: Arc::new(registry::Registry::new()),
        }
    }
}

static SLOT: RwLock<Option<Arc<SessionCtx>>> = RwLock::new(None);

/// Installs the process's one session context. Installing does no I/O. `false` when one is already installed
/// (the first stays).
pub fn install(ctx: Arc<SessionCtx>) -> bool {
    let mut slot = SLOT.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return false;
    }
    *slot = Some(ctx);
    true
}

/// The installed context, `None` before the shell's boot installed it.
pub fn current() -> Option<Arc<SessionCtx>> {
    SLOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Replaces the installed context (a test's own).
pub fn install_for_test(ctx: Arc<SessionCtx>) {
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
    use std::time::Duration;

    use super::registry::Phase;
    use super::*;
    use crate::bottle::BottleFacts;

    /// The slot is process-wide, so every slot assertion lives in this one test.
    #[test]
    fn install_keeps_the_first_and_a_session_runs_through_the_installed_context() {
        let _turn = slot_turn();
        reset_for_test();
        assert!(current().is_none(), "before install there is no context");

        let first = Arc::new(SessionCtx::new(Shutdown::new()));
        assert!(install(first.clone()));
        assert!(!install(Arc::new(SessionCtx::new(Shutdown::new()))));
        let ctx = current().expect("installed");
        assert!(Arc::ptr_eq(&ctx, &first));

        let g = ctx
            .registry
            .begin(
                &ctx.shutdown,
                "206060",
                "GameLibSteamBridge-206060",
                BottleFacts::default(),
            )
            .generation;
        assert_eq!(ctx.registry.phase("206060"), Some(Phase::Launching));
        assert_eq!(
            ctx.shutdown.drain(Duration::ZERO),
            vec!["steambridge-session"]
        );
        assert!(ctx.registry.end_if_current("206060", g).is_some());
        assert!(ctx.shutdown.drain(Duration::ZERO).is_empty());

        let replacement = Arc::new(SessionCtx::new(Shutdown::new()));
        install_for_test(replacement.clone());
        assert!(Arc::ptr_eq(&current().expect("replaced"), &replacement));
        reset_for_test();
        assert!(current().is_none());
    }
}
