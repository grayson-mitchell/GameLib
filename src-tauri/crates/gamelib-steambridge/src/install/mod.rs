//! The bridge install op (Phase 95.2, STM-03): the Rust twin of `installBridgeGame`
//! (`gameInstallBridge.ts`), built part by part. 95.2-03 lands the two pure derivations the op needs
//! ([`root`]); 95.2-05 lays the seams it runs over ([`ports`], [`InstallCtx`] and its slot); the op and its
//! other parts land in 95.2-06 to 95.2-10 (D-03).
//!
//! The context lives in its own slot, not in [`crate::ports::BridgeCtx`] (built as a literal in eleven places),
//! as the redist context does. Before [`install`] ran, [`current`] is `None`.

/// The seams the op runs over (95.2-05).
pub mod ports;
/// The game's install root from the resolved exe, and the bridge mode from the DRM signal (95.2-03).
pub mod root;

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use gamelib_core::shutdown::Shutdown;
use gamelib_steaminstall::ports::Frontend;

use crate::ports::BridgeEngine;
use ports::{DepotInstall, FixReporter, InstallLibrary, InstallPollOps, InstallSteps, Notifier};

/// The finished toast's catalogue key.
pub const INSTALL_FINISHED_KEY: &str = "notify.install.finished";

/// The finished toast's English default.
pub const INSTALL_FINISHED_DEFAULT: &str = "Installation Finished";

/// The job-context word the finishing stage logs under.
pub const FINISHING_CONTEXT: &str = "steam-bridge-finishing";

/// Everything the install op runs against.
///
/// No `Debug` derive (T-28-04): the ports and the home path are not for a log line.
#[derive(Clone)]
pub struct InstallCtx {
    /// The in-process depot install.
    pub depot: Arc<dyn DepotInstall>,
    /// The steampoll ops, by name.
    pub poll: Arc<dyn InstallPollOps>,
    /// The owner's library.
    pub library: Arc<dyn InstallLibrary>,
    /// The resolve, place and redist steps, in process.
    pub steps: Arc<dyn InstallSteps>,
    /// The engine's string ops (the bridge removal).
    pub engine: Arc<dyn BridgeEngine>,
    /// The known-fix report.
    pub fixes: Arc<dyn FixReporter>,
    /// The finished toast.
    pub notifier: Arc<dyn Notifier>,
    /// What the renderer and the app-runtime bus see (`gameStatusUpdate`).
    pub frontend: Arc<dyn Frontend>,
    /// The user's home directory.
    pub user_home: PathBuf,
    /// `darwin`, `linux` or `win32`, as the install crate's context carries it.
    pub platform: &'static str,
    /// The app-wide shutdown the install registers with.
    pub shutdown: Shutdown,
}

static SLOT: RwLock<Option<Arc<InstallCtx>>> = RwLock::new(None);

/// Serialises the unit tests that touch the slot.
#[cfg(test)]
pub(crate) static SLOT_TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Installs the process's one install context. Installing does no I/O. `false` when one is already installed
/// (the first stays).
pub fn install(ctx: Arc<InstallCtx>) -> bool {
    let mut slot = SLOT.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return false;
    }
    *slot = Some(ctx);
    true
}

/// The installed context, `None` before the shell's boot installed it.
pub fn current() -> Option<Arc<InstallCtx>> {
    SLOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Replaces the installed context (a test's own).
pub fn install_for_test(ctx: Arc<InstallCtx>) {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = Some(ctx);
}

/// Empties the slot.
pub fn reset_for_test() {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// Every port, answering nothing.
    struct Nothing;

    impl DepotInstall for Nothing {
        fn install(&self, _: Value) -> Result<Value, String> {
            Err("none".to_string())
        }
    }
    impl InstallPollOps for Nothing {
        fn op(&self, _: &str, _: Value) -> Result<Value, String> {
            Err("none".to_string())
        }
    }
    impl InstallLibrary for Nothing {
        fn bridge_installed(&self, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn bridge_failed(&self, _: &str, _: bool) -> Result<(), String> {
            Ok(())
        }
        fn title(&self, _: &str) -> Option<String> {
            None
        }
    }
    impl InstallSteps for Nothing {
        fn resolve_launch_exe(&self, _: &str) -> Option<String> {
            None
        }
        fn place_shim(&self, _: &crate::place::PlaceArgs) -> Value {
            Value::Null
        }
        fn redist(&self, _: &crate::redist::RedistInstallArgs) -> Result<Value, String> {
            Err("none".to_string())
        }
    }
    impl BridgeEngine for Nothing {
        fn op(&self, _: &str, _: Value) -> Result<Value, String> {
            Err("none".to_string())
        }
    }
    impl FixReporter for Nothing {
        fn report_ceg(&self, _: &str) {}
    }
    impl Notifier for Nothing {
        fn notify(&self, _: &str, _: &'static str, _: &'static str) {}
    }
    impl Frontend for Nothing {
        fn emit(&self, _: &str, _: Value) {}
        fn bus(&self, _: &str, _: Value) {}
    }

    fn ctx(platform: &'static str) -> Arc<InstallCtx> {
        let n = Arc::new(Nothing);
        Arc::new(InstallCtx {
            depot: n.clone(),
            poll: n.clone(),
            library: n.clone(),
            steps: n.clone(),
            engine: n.clone(),
            fixes: n.clone(),
            notifier: n.clone(),
            frontend: n,
            user_home: PathBuf::from("/gamelib-steambridge-test-home"),
            platform,
            shutdown: Shutdown::new(),
        })
    }

    #[test]
    fn the_slot_is_empty_before_install_and_keeps_the_first_context() {
        let _turn = SLOT_TURN.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_test();
        assert!(current().is_none());
        assert!(install(ctx("darwin")));
        assert!(!install(ctx("linux")), "the second install is refused");
        assert_eq!(current().expect("installed").platform, "darwin");
        install_for_test(ctx("win32"));
        assert_eq!(current().expect("replaced").platform, "win32");
        reset_for_test();
        assert!(current().is_none());
    }

    #[test]
    fn the_toast_constants_are_the_catalogue_key_and_its_english_default() {
        assert_eq!(INSTALL_FINISHED_KEY, "notify.install.finished");
        assert_eq!(INSTALL_FINISHED_DEFAULT, "Installation Finished");
        assert_eq!(FINISHING_CONTEXT, "steam-bridge-finishing");
    }
}
