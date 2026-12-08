//! The seams the bridge crate fills against, and the [`BridgeCtx`] that bundles them (95-01).
//!
//! The crate reads the stored `.bridge` record and, from later 95 plans, writes it. Both go through
//! [`BridgeStore`], whose production impl (`prod.rs`) touches only the `.bridge` sub-record of the
//! `steam_metadata` entry, never the whole entry (Pitfall 5). The user home and the built shims are
//! plain facts the shell fills ([`BridgePaths`]); nothing here reads the environment.
//!
//! Secret hygiene (T-28-04): no trait here derives `Debug`, and no argument or reply is ever formatted
//! into a log line or an error.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;

/// The persisted `.bridge` record of one title (the scan verdict), read and written through the
/// gamelib-steamlib owner in production.
pub trait BridgeStore: Send + Sync + 'static {
    /// The `.bridge` member of the app's `steam_metadata` entry (the scan verdict record).
    fn bridge_record(&self, app_id: &str) -> Option<Value>;
    /// Replaces the `.bridge` member of an existing `steam_metadata` entry, or drops it on `None`.
    /// `Ok(false)` when the app has no entry (nothing is written).
    fn replace_bridge_record(&self, app_id: &str, record: Option<Value>) -> Result<bool, String>;
}

/// The host paths the bridge ops read. Filled by the shell at boot with no I/O.
#[derive(Clone, Debug)]
pub struct BridgePaths {
    /// The user's home directory (CrossOver's bottles live under it).
    pub user_home: PathBuf,
    /// The built 32-bit bridge shim (`<public>/bin/<arch>/darwin/steam_api.dll`). Unlike
    /// `LaunchPaths`, which carries the 64-bit one only.
    pub built_shim86: PathBuf,
    /// The built 64-bit bridge shim (`<public>/bin/<arch>/darwin/steam_api64.dll`).
    pub built_shim64: PathBuf,
}

/// Everything a bridge op runs against.
#[derive(Clone)]
pub struct BridgeCtx {
    pub store: Arc<dyn BridgeStore>,
    pub paths: BridgePaths,
}
