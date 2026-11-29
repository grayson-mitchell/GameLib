//! Handlers for the `steamlib_*` rustInvoke channels (Phase 89 plan 12, D-19). Each validates through its
//! generated Args struct, then calls the Tauri-free `gamelib-steamlib` dispatch on the calling worker
//! thread. The owner is installed by plan 89-13; until then every channel answers `{op}:no-owner`.
//! There is no sidecar fallback for these channels. Nothing here formats an argument, path or title into
//! a log line (T-28-04).

use super::*;

pub(crate) fn rpc_steamlib_install_set(args: &[Value]) -> Result<Value, String> {
    SteamlibInstallSetArgs::from_args(args)?;
    gamelib_steamlib::dispatch::dispatch("steamlib_install_set", args)
}
