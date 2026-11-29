//! Handlers for the `steamlib_*` rustInvoke channels (Phase 89 plan 12, D-19). Each validates through its
//! generated Args struct, then calls the Tauri-free `gamelib-steamlib` dispatch on the calling worker
//! thread (`steamlib_reconcile` blocks on the owner's runtime and answers `wrong-thread` if called from
//! inside one). The owner is installed by plan 89-13; until then every channel answers `{op}:no-owner`.
//! There is no sidecar fallback for these channels. Nothing here formats an argument, path or title into
//! a log line (T-28-04).

use super::*;

pub(crate) fn rpc_steamlib_apply_enrichment(args: &[Value]) -> Result<Value, String> {
    SteamlibApplyEnrichmentArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_apply_enrichment", args)
}

pub(crate) fn rpc_steamlib_apply_refresh(args: &[Value]) -> Result<Value, String> {
    SteamlibApplyRefreshArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_apply_refresh", args)
}

pub(crate) fn rpc_steamlib_bridge_failed(args: &[Value]) -> Result<Value, String> {
    SteamlibBridgeFailedArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_bridge_failed", args)
}

pub(crate) fn rpc_steamlib_bridge_installed(args: &[Value]) -> Result<Value, String> {
    SteamlibBridgeInstalledArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_bridge_installed", args)
}

pub(crate) fn rpc_steamlib_bridge_uninstalled(args: &[Value]) -> Result<Value, String> {
    SteamlibBridgeUninstalledArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_bridge_uninstalled", args)
}

pub(crate) fn rpc_steamlib_install_clear(args: &[Value]) -> Result<Value, String> {
    SteamlibInstallClearArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_install_clear", args)
}

pub(crate) fn rpc_steamlib_install_set(args: &[Value]) -> Result<Value, String> {
    SteamlibInstallSetArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_install_set", args)
}

pub(crate) fn rpc_steamlib_mac_arch(args: &[Value]) -> Result<Value, String> {
    SteamlibMacArchArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_mac_arch", args)
}

pub(crate) fn rpc_steamlib_reconcile(args: &[Value]) -> Result<Value, String> {
    SteamlibReconcileArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_reconcile", args)
}

pub(crate) fn rpc_steamlib_resume(args: &[Value]) -> Result<Value, String> {
    SteamlibResumeArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_resume", args)
}

pub(crate) fn rpc_steamlib_session_native(args: &[Value]) -> Result<Value, String> {
    SteamlibSessionNativeArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_session_native", args)
}

pub(crate) fn rpc_steamlib_snapshot(args: &[Value]) -> Result<Value, String> {
    SteamlibSnapshotArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_snapshot", args)
}

pub(crate) fn rpc_steamlib_uninstall_observe(args: &[Value]) -> Result<Value, String> {
    SteamlibUninstallObserveArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_uninstall_observe", args)
}

pub(crate) fn rpc_steamlib_update_invalidate(args: &[Value]) -> Result<Value, String> {
    SteamlibUpdateInvalidateArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_update_invalidate", args)
}

pub(crate) fn rpc_steamlib_update_needs_pics(args: &[Value]) -> Result<Value, String> {
    SteamlibUpdateNeedsPicsArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_update_needs_pics", args)
}

pub(crate) fn rpc_steamlib_update_observe(args: &[Value]) -> Result<Value, String> {
    SteamlibUpdateObserveArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_update_observe", args)
}

pub(crate) fn rpc_steamlib_update_set_estimate(args: &[Value]) -> Result<Value, String> {
    SteamlibUpdateSetEstimateArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_update_set_estimate", args)
}
