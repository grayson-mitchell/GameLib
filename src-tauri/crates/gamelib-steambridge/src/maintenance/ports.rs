//! The seams the bridge update, verify and uninstall ops run over (Phase 95.3, D-03).
//!
//! The TypeScript ops reached the world through `rustInvoke` channels (`steaminstall_*`, `steamlib_*`) and
//! the renderer's `t()`. In Rust none of those is a call into TS: each effect sits behind a port the shell
//! fills at boot with no I/O, and a golden replay fills with a scripted recording (`tests/common`). The
//! argument and answer shapes are the JSON the TypeScript sent and narrowed, so a recording reads straight
//! across.
//!
//! Secret hygiene (T-28-04): no port derives `Debug`, and an `Err` is a fixed word, never a message that
//! could name a path or an argument.

use gamelib_steaminstall::plan::CancelToken;
use serde_json::{Map, Value};

/// The depot side of the maintenance ops: the update context and estimate, the delta (update) job, the verify
/// job and the three reads they need (the ACF's installed depots, the free disk bytes, the default Steam path).
///
/// The production fill calls the `gamelib-steaminstall` functions directly, in process, on the per-call
/// context the shell provides (the profile-language catalogue, G-95.2-3), never through a `steaminstall_*` op
/// name.
pub trait MaintenanceDepot: Send + Sync + 'static {
    /// `resolveBridgeUpdateContext`: where the bridge install lives and what it holds, or `{ error }`.
    fn update_context(&self, app_id: &str) -> Value;
    /// `estimateBridgeUpdate`: the `SteamUpdateEstimate`, or `{ error }`. `args` is `{ appId, timeoutMs?,
    /// chosenOptInDlc? }`.
    fn estimate(&self, args: Value, cancel: &CancelToken) -> Value;
    /// The update (delta) job: `downloadSteamDepotsRust` as the bridge calls it. `args` is `{ appId, opts }`;
    /// the answer is the `DepotDownloadOutcome`.
    fn download_depots(&self, args: Value, cancel: &CancelToken) -> Value;
    /// The verify job: `verifyInstalledDepotsRust`. `args` is `{ appId, opts, installed }`; the answer is the
    /// `DepotDownloadOutcome` (`repaired` set on a done verify).
    fn verify(&self, args: Value, cancel: &CancelToken) -> Value;
    /// `readAcfInstalledDepots`: the buildid and installed depots of one app's ACF, `None` when it cannot be
    /// read.
    fn installed_depots(&self, steamapps_dir: &str, app_id: &str) -> Option<Value>;
    /// The free bytes on the volume holding `path`, `None` when it cannot be read.
    fn disk_free_bytes(&self, path: &str) -> Option<f64>;
    /// The `defaultSteamPath` setting, read now.
    fn default_steam_path(&self) -> String;
}

/// The owner's library, as the maintenance ops use it: the cached update state (a read), the update
/// invalidation and the uninstall observation (writes).
pub trait MaintenanceLibrary: Send + Sync + 'static {
    /// The last update state decided for the app (`steamlib_update_state`'s `state`), `None` when there is none.
    fn update_state(&self, app_id: &str) -> Option<Value>;
    /// Forgets the app's update state and PICS time (`steamlib_update_invalidate`).
    fn update_invalidate(&self, app_id: &str) -> Result<(), String>;
    /// One look at an uninstall in progress (`steamlib_uninstall_observe`): `source` is `native`, `bottle` or
    /// `bridge`; `roots` is `{ steamRoot, bottleSteamappsRoot?, bridgeSteamappsRoot? }`.
    fn uninstall_observe(
        &self,
        app_id: &str,
        source: &str,
        roots: &Value,
        bridge_authoritative: bool,
    ) -> Result<(), String>;
}

/// The catalogue copy the maintenance ops show, rendered in the profile's language at the call. `t` escapes
/// its params (the `ERROR` frame's `decodeHTML` turns them back); `t_unescaped` places them verbatim (a plain
/// text surface).
pub trait Copies: Send + Sync + 'static {
    fn t(&self, key: &str, default: &str, params: &Map<String, Value>) -> String;
    fn t_unescaped(&self, key: &str, default: &str, params: &Map<String, Value>) -> String;
}
