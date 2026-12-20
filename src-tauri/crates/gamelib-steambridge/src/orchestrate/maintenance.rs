//! The bridge verify and update drivers (98.3-05): `driveBridgeVerify` and `driveBridgeUpdate` of
//! `bridgeMaintenanceDriver.ts`, in their order, over the orchestrator's ports.

use serde_json::Value;

use super::OrchestrateCtx;

/// Verifies one bridge game.
pub async fn run_verify(_ctx: &OrchestrateCtx, _app_id: &str) -> Result<Value, String> {
    Err("not ported".to_string())
}
