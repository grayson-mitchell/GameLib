//! The native bridge helper (Phase 96, D-02): the Rust side of the long-lived arm64 host helper that
//! `bridge_helper.c` builds. The helper is a `SpawnClass::Helper` child, one per appId (D-51-01, D-51-03).
//! This module holds the foundation first: the wire codec ([`protocol`]), the stderr line grammar ([`lines`]),
//! the per-spawn secret ([`secret`]) and the ports and context slot ([`ports`]); later plans add the spawn, the
//! readiness probe, the other-session guard and the per-app registry on them.
//!
//! The context lives in its own slot, as the redist, install and maintenance contexts do, and is not widened
//! into [`crate::ports::BridgeCtx`]. Before [`install`] ran, [`current`] is `None`.
//!
//! Rust never calls TS (95 D-03): every effect is a port. The per-spawn secret never enters a log line
//! (T-28-04): it has no `Debug` or `Display`, and no type here that holds one derives either.

/// The helper's stderr line grammar and the line relay (`helperSpawn.ts` twin).
pub mod lines;
/// The seams the helper runs over, and the context that bundles them (96-02).
pub mod ports;
/// The helper's wire codec: the length-prefixed request and response frames (`protocol.ts` twin).
pub mod protocol;
/// The per-spawn secret: 32 OS-RNG bytes as 64 lowercase hex characters.
pub mod secret;

use std::sync::{Arc, RwLock};

use ports::HelperCtx;

static SLOT: RwLock<Option<Arc<HelperCtx>>> = RwLock::new(None);

/// Serialises the unit tests that touch the slot.
#[cfg(test)]
pub(crate) static SLOT_TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Installs the process's one helper context. Installing does no I/O. `false` when one is already installed
/// (the first stays).
pub fn install(ctx: Arc<HelperCtx>) -> bool {
    let mut slot = SLOT.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return false;
    }
    *slot = Some(ctx);
    true
}

/// The installed context, `None` before the shell's boot installed it.
pub fn current() -> Option<Arc<HelperCtx>> {
    SLOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Replaces the installed context (a test's own).
pub fn install_for_test(ctx: Arc<HelperCtx>) {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = Some(ctx);
}

/// Empties the slot.
pub fn reset_for_test() {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::ports::*;
    use super::*;
    use gamelib_steaminstall::ports::{Frontend, HelperOutput, HelperRun, Opener};
    use serde_json::Value;
    use std::path::PathBuf;
    use std::time::Duration;
    use tokio_util::sync::CancellationToken;

    struct Nothing;

    impl HelperSpawner for Nothing {
        fn spawn(
            &self,
            _: SpawnRequest,
            _: OnLine,
            _: OnExit,
            _: CancellationToken,
        ) -> Result<(), &'static str> {
            Err("helper:test")
        }
    }

    impl HelperProbe for Nothing {
        fn probe(&self, _: u16, _: &str) -> ProbeResult {
            ProbeResult::default()
        }
    }

    impl HelperClock for Nothing {
        fn now_ms(&self) -> u64 {
            0
        }
        fn sleep(&self, _: u64) -> Slept {
            Slept::Done
        }
    }

    impl SteamApiPin for Nothing {
        fn resolve(&self) -> Option<PathBuf> {
            None
        }
    }

    impl OfflineChoice for Nothing {
        fn wants_offline_mode(&self) -> Option<bool> {
            None
        }
    }

    impl HelperLibrary for Nothing {
        fn title(&self, _: &str) -> Option<String> {
            None
        }
    }

    impl NoticeSeq for Nothing {
        fn next(&self) -> f64 {
            0.0
        }
    }

    impl Frontend for Nothing {
        fn emit(&self, _: &str, _: Value) {}
        fn bus(&self, _: &str, _: Value) {}
    }

    impl Opener for Nothing {
        fn open(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
    }

    impl HelperRun for Nothing {
        fn run(&self, _: Vec<String>, _: Duration) -> HelperOutput {
            HelperOutput::default()
        }
    }

    fn ctx() -> Arc<HelperCtx> {
        Arc::new(HelperCtx {
            spawner: Arc::new(Nothing),
            probe: Arc::new(Nothing),
            clock: Arc::new(Nothing),
            pin: Arc::new(Nothing),
            offline: Arc::new(Nothing),
            library: Arc::new(Nothing),
            notice_seq: Arc::new(Nothing),
            frontend: Arc::new(Nothing),
            opener: Arc::new(Nothing),
            helper_run: Arc::new(Nothing),
            helper_path: None,
            state_root: PathBuf::new(),
            platform: "darwin",
            other_session_check_enabled: Arc::new(|| true),
            steam_wait: SteamWaitSchedule::DEFAULT,
            shutdown: gamelib_core::shutdown::Shutdown::new(),
        })
    }

    #[test]
    fn the_slot_is_empty_until_installed_and_keeps_the_first() {
        let _slot = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        assert!(current().is_none());
        let first = ctx();
        assert!(install(first.clone()));
        assert!(Arc::ptr_eq(&current().expect("installed"), &first));
        assert!(!install(ctx()), "a second install keeps the first");
        assert!(Arc::ptr_eq(&current().expect("installed"), &first));
        install_for_test(ctx());
        assert!(!Arc::ptr_eq(&current().expect("replaced"), &first));
        reset_for_test();
        assert!(current().is_none());
    }
}
