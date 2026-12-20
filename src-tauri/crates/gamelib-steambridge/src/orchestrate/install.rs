//! The bridge install driver (98.3-02).

use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::OrchestrateCtx;

/// What the download queue hands a bridge install.
pub struct RunArgs {
    /// The queue's install args, passed to the op as they are.
    pub install_args: Map<String, Value>,
    /// The title was forced onto the bridge by the user's Windows choice.
    pub force_windows_via_bottle: bool,
}

/// Runs one bridge install and answers its `InstallResult`.
pub async fn run_install(
    _ctx: &OrchestrateCtx,
    _app_id: &str,
    _args: RunArgs,
    _token: CancellationToken,
) -> Value {
    json!({ "status": "error", "error": "not implemented" })
}
