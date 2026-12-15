//! The bridge update, verify and uninstall ops (Phase 95.3, STM-03): the Rust twins of the TypeScript
//! `updateBridgeGame`, `verifyBridgeGame` and `uninstallBridgeGame`, built part by part. 95.3-05 lays the seams
//! they run over ([`ports`], [`MaintenanceCtx`] and its slot); 95.3-07 (uninstall, the tracer), 95.3-08 (update)
//! and 95.3-09 (verify) add the ops on them. The crate never calls TS (D-03): every effect is a port.
//!
//! The context lives in its own slot, as the redist and install contexts do, and is not widened into
//! [`crate::ports::BridgeCtx`] or [`crate::install::InstallCtx`] (each built as a literal in several places).
//! Before [`install`] ran, [`current`] is `None`.
//!
//! Secret hygiene (T-28-04): no type here derives `Debug`, and nothing formats an argument, a path or a record.

/// The follow-ups after an update or verify, over the install's own steps (95.3-06).
pub(crate) mod followups;
/// The seams the ops run over (95.3-05).
pub mod ports;
/// The remove-all-copies sweep (96.3-12).
pub mod remove_all;
#[cfg(test)]
pub(crate) mod test_fakes;
/// The bridge uninstall op (95.3-07).
pub mod uninstall;
/// The bridge update op (95.3-08).
pub mod update;
/// The bridge verify op (95.3-09).
pub mod verify;

use std::sync::{Arc, RwLock};

use gamelib_core::clock::Clock;
use gamelib_steaminstall::ports::SafetyOps;
use ports::{Copies, MaintenanceDepot, MaintenanceLibrary};

/// Everything the update, verify and uninstall ops run against.
///
/// No `Debug` derive (T-28-04): the ports are not for a log line.
#[derive(Clone)]
pub struct MaintenanceCtx {
    /// The depot jobs and reads.
    pub depot: Arc<dyn MaintenanceDepot>,
    /// The owner's library.
    pub library: Arc<dyn MaintenanceLibrary>,
    /// The catalogue copy, in the profile's language at the call.
    pub copies: Arc<dyn Copies>,
    /// The wall clock the ops read.
    pub clock: Arc<dyn Clock>,
    /// The destructive-path guard (`safety_check_removal`): the remove-all-copies sweep asks it about each copy
    /// before the copy is removed (96.3-12). The production fill is the install crate's `SafetyWire`.
    pub safety: Arc<dyn SafetyOps>,
}

static SLOT: RwLock<Option<Arc<MaintenanceCtx>>> = RwLock::new(None);

/// Serialises the unit tests that touch the slot.
#[cfg(test)]
pub(crate) static SLOT_TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Installs the process's one maintenance context. Installing does no I/O. `false` when one is already
/// installed (the first stays).
pub fn install(ctx: Arc<MaintenanceCtx>) -> bool {
    let mut slot = SLOT.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return false;
    }
    *slot = Some(ctx);
    true
}

/// The installed context, `None` before the shell's boot installed it.
pub fn current() -> Option<Arc<MaintenanceCtx>> {
    SLOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Replaces the installed context (a test's own).
pub fn install_for_test(ctx: Arc<MaintenanceCtx>) {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = Some(ctx);
}

/// Empties the slot.
pub fn reset_for_test() {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::{Map, Value};

    struct Nothing;

    impl MaintenanceDepot for Nothing {
        fn update_context(&self, _: &str) -> Value {
            Value::Null
        }
        fn estimate(&self, _: Value, _: &gamelib_steaminstall::plan::CancelToken) -> Value {
            Value::Null
        }
        fn download_depots(&self, _: Value, _: &gamelib_steaminstall::plan::CancelToken) -> Value {
            Value::Null
        }
        fn verify(&self, _: Value, _: &gamelib_steaminstall::plan::CancelToken) -> Value {
            Value::Null
        }
        fn installed_depots(&self, _: &str, _: &str) -> Option<Value> {
            None
        }
        fn disk_free_bytes(&self, _: &str) -> Option<f64> {
            None
        }
        fn default_steam_path(&self) -> String {
            String::new()
        }
    }

    impl MaintenanceLibrary for Nothing {
        fn update_state(&self, _: &str) -> Option<Value> {
            None
        }
        fn update_invalidate(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn uninstall_observe(&self, _: &str, _: &str, _: &Value, _: bool) -> Result<(), String> {
            Ok(())
        }
    }

    impl Copies for Nothing {
        fn t(&self, _: &str, default: &str, _: &Map<String, Value>) -> String {
            default.to_string()
        }
        fn t_unescaped(&self, _: &str, default: &str, _: &Map<String, Value>) -> String {
            default.to_string()
        }
    }

    impl SafetyOps for Nothing {
        fn op(&self, _: &str, _: Value) -> Result<Value, String> {
            Err("scripted".to_string())
        }
    }

    struct Zero;

    impl Clock for Zero {
        fn now_ms(&self) -> u64 {
            0
        }
    }

    fn ctx() -> Arc<MaintenanceCtx> {
        Arc::new(MaintenanceCtx {
            depot: Arc::new(Nothing),
            library: Arc::new(Nothing),
            copies: Arc::new(Nothing),
            clock: Arc::new(Zero),
            safety: Arc::new(Nothing),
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
