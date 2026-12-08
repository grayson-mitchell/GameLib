//! The shared-redistributable runner (Phase 95.1, STM-03): the context the runner's ops run against.
//!
//! The runner downloads a game's declared shared redistributables (the 228980 depots) into a shared cache and
//! runs each component's installer inside the game's bridge bottle. This module holds its seams only; 95.1-03
//! lays them and the later plans fill the ops.
//!
//! Layering. Ports only, and Rust never calls TS (D-03). Everything the runner needs from outside the crate is
//! a port the shell fills at boot, with no I/O: the wine step ([`WineRunner`], gamelib-proc's helper class
//! through gamelib-wine), the engine's string ops ([`BridgeEngine`]), the in-process download
//! ([`RedistDownload`]), the known-fix opt-in ([`RedistOptIn`]), the install crate's [`Frontend`] for progress
//! and a core [`Clock`]. The cache directory, the user home and the platform are plain facts.
//!
//! The context lives in its own slot, not in [`crate::ports::BridgeCtx`]: that struct is built as a literal in
//! eleven places, and a runner that only the redist ops use does not belong in all of them. Before
//! [`install`] ran, a redist op answers [`crate::ops::NOT_READY`].
//!
//! Secret hygiene (T-28-04): no port derives `Debug`, and nothing here formats an argument, a path or a record.

pub mod ledger;
pub mod pure;

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use gamelib_core::clock::Clock;
use gamelib_core::shutdown::Shutdown;
use gamelib_steaminstall::ports::Frontend;

use crate::ports::{BridgeEngine, RedistDownload, RedistOptIn, WineRunner};

/// Everything a redist op runs against.
#[derive(Clone)]
pub struct RedistCtx {
    /// One wine step in a bottle, bounded and cancellable.
    pub wine: Arc<dyn WineRunner>,
    /// The engine's string ops (the session end).
    pub engine: Arc<dyn BridgeEngine>,
    /// The shared-redist depot download, in process.
    pub download: Arc<dyn RedistDownload>,
    /// The known-fix `steamSharedRedists` opt-in.
    pub opt_in: Arc<dyn RedistOptIn>,
    /// What the renderer and the app-runtime bus see (progress, the install log).
    pub frontend: Arc<dyn Frontend>,
    pub clock: Arc<dyn Clock>,
    /// The shared cache's `steamapps` directory: `<userData>/steam_store/sharedRedist/steamapps`.
    pub cache_steamapps_dir: PathBuf,
    /// The user's home directory (CrossOver's bottles live under it).
    pub user_home: PathBuf,
    /// `darwin`, `linux` or `win32`, as the install crate's context carries it.
    pub platform: &'static str,
    /// The app-wide shutdown a redist op registers with, as [`crate::ports::BridgeCtx::shutdown`] does.
    pub shutdown: Shutdown,
}

static SLOT: RwLock<Option<Arc<RedistCtx>>> = RwLock::new(None);

/// Installs the process's one redist context. Installing does no I/O. `false` when one is already installed
/// (the first stays).
pub fn install(ctx: Arc<RedistCtx>) -> bool {
    let mut slot = SLOT.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return false;
    }
    *slot = Some(ctx);
    true
}

/// The installed context, `None` before the shell's boot installed it.
pub fn current() -> Option<Arc<RedistCtx>> {
    SLOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Replaces the installed context (a test's own).
pub fn install_for_test(ctx: Arc<RedistCtx>) {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = Some(ctx);
}

/// Empties the slot.
pub fn reset_for_test() {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::WineOutcome;
    use gamelib_core::clock::SystemClock;
    use gamelib_steaminstall::plan::CancelToken;
    use serde_json::Value;
    use std::sync::Mutex;
    use std::time::Duration;

    struct Nothing;

    impl WineRunner for Nothing {
        fn run(&self, _: &Value, _: Duration, _: &CancelToken) -> WineOutcome {
            WineOutcome::default()
        }
    }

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

    fn ctx() -> Arc<RedistCtx> {
        Arc::new(RedistCtx {
            wine: Arc::new(Nothing),
            engine: Arc::new(Nothing),
            download: Arc::new(Nothing),
            opt_in: Arc::new(Nothing),
            frontend: Arc::new(Nothing),
            clock: Arc::new(SystemClock),
            cache_steamapps_dir: PathBuf::from("/cache/steamapps"),
            user_home: PathBuf::from("/home/u"),
            platform: "darwin",
            shutdown: Shutdown::new(),
        })
    }

    /// The slot is process-wide: tests that touch it take turns.
    static GUARD: Mutex<()> = Mutex::new(());

    #[test]
    fn the_slot_is_empty_until_installed_and_the_first_install_stays() {
        let _turn = GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        assert!(current().is_none());
        assert!(install(ctx()));
        let first = current().expect("installed");
        assert!(!install(ctx()), "a second install is refused");
        assert!(Arc::ptr_eq(&first, &current().expect("still installed")));
        reset_for_test();
        assert!(current().is_none());
    }

    #[test]
    fn install_for_test_replaces_the_context() {
        let _turn = GUARD.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        install_for_test(ctx());
        let replaced = ctx();
        install_for_test(replaced.clone());
        assert!(Arc::ptr_eq(&current().expect("installed"), &replaced));
        reset_for_test();
    }
}
