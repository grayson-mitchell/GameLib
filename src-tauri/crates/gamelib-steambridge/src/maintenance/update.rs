//! The bridge update op (95.3-08, STM-03): the Rust twin of `updateBridgeGame` (`updateBridge.ts`).
//!
//! RED stub: the flow is not written yet; the golden replay fails against it.

use serde::Deserialize;
use serde_json::Value;

use super::MaintenanceCtx;
use crate::install::InstallCtx;
use crate::ports::BridgeCtx;

/// `steambridge_update`'s channel name.
pub const UPDATE_OP: &str = "steambridge_update";

/// The hero's status context for the pre-transfer stretch.
pub const PLANNING_CONTEXT: &str = "steam-update-planning";

/// The owner's PICS TTL: a cached estimate older than this is recomputed.
pub const PICS_TTL_MS: u64 = 600_000;

/// `steambridge_update`'s one argument object.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateArgs {
    pub app_id: String,
    pub running: bool,
    #[serde(default)]
    pub unattended: bool,
    #[serde(default)]
    pub opt_in_dlc: Option<Vec<String>>,
    #[serde(default)]
    pub bottle_settings: Option<Value>,
    #[serde(default)]
    pub wineserver_bin_dir: Option<String>,
    #[serde(default)]
    pub redist_skipped: Option<String>,
}

/// `steambridge_update` over explicit contexts.
pub fn update_op_with(
    _bridge: &BridgeCtx,
    _ictx: &InstallCtx,
    _mctx: &MaintenanceCtx,
    _args: &UpdateArgs,
) -> Result<Value, String> {
    Err(format!("{UPDATE_OP}:unimplemented"))
}
