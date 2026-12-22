//! The bridge drivers in Rust (Phase 98.3): the order the TypeScript `bridgeInstallDriver.ts` and
//! `bridgeMaintenanceDriver.ts` ran the lease, the engine facts, the ops and their tails in, over ports, so no
//! sidecar is needed to run them.
//!
//! The context lives in its own slot, as the maintenance context does. Installing does no I/O, and before
//! [`install`] ran, [`current`] is `None`.
//!
//! Secret hygiene (T-28-04): no type here derives `Debug`, and a log line holds an appId and fixed words only.

/// One cancel per app (98.3-02).
pub mod cancel;
/// The bridge install driver (98.3-02).
pub mod install;
/// One depot flight per app (98.3-02).
pub mod joined;
/// The bridge verify and update drivers (98.3-05).
pub mod maintenance;
/// The seams (98.3-02).
pub mod ports;
/// The creation of a missing bridge bottle (98.3-04).
mod provision;
#[cfg(test)]
pub(crate) mod test_fakes;

use std::sync::{Arc, RwLock};

use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::Catalog;

use crate::head::ports::{EnginePorts, SettingsSource};
use ports::{
    BottleSettings, Bottles, EngineCreation, FanOut, InstallOps, Leases, MaintenanceOps,
    RemovalSource, RunEvents, RunVerdicts, SessionPhases,
};

/// Everything the drivers run against.
///
/// No `Debug` derive (T-28-04): the ports are not for a log line.
#[derive(Clone)]
pub struct OrchestrateCtx {
    pub leases: Arc<dyn Leases>,
    pub ops: Arc<dyn InstallOps>,
    pub maintenance: Arc<dyn MaintenanceOps>,
    pub phases: Arc<dyn SessionPhases>,
    /// The engine facts, from the launch head's own ports.
    pub engine: Arc<dyn EnginePorts>,
    pub settings: Arc<dyn SettingsSource>,
    pub bottle_settings: Arc<dyn BottleSettings>,
    pub creation: Arc<dyn EngineCreation>,
    pub bottles: Arc<dyn Bottles>,
    pub removal: Arc<dyn RemovalSource>,
    pub events: Arc<dyn RunEvents>,
    pub verdicts: Arc<dyn RunVerdicts>,
    pub fan_out: Arc<dyn FanOut>,
    /// The catalogue the refusal and failure copy is rendered from.
    pub catalog: Arc<Catalog>,
    pub shutdown: Shutdown,
}

static SLOT: RwLock<Option<Arc<OrchestrateCtx>>> = RwLock::new(None);

/// Installs the process's one orchestrator context. Installing does no I/O. `false` when one is already installed
/// (the first stays).
pub fn install(ctx: Arc<OrchestrateCtx>) -> bool {
    let mut slot = SLOT.write().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return false;
    }
    *slot = Some(ctx);
    true
}

/// The installed context, `None` before the shell's boot installed it.
pub fn current() -> Option<Arc<OrchestrateCtx>> {
    SLOT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Replaces the installed context (a test's own).
pub fn install_for_test(ctx: Arc<OrchestrateCtx>) {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = Some(ctx);
}

/// Empties the slot.
pub fn reset_for_test() {
    *SLOT.write().unwrap_or_else(|e| e.into_inner()) = None;
}
