//! The seams the bridge install op runs over (Phase 95.2, D-03).
//!
//! The TypeScript `installBridgeGame` reached the world through `rustInvoke` channels, a toast, a known-fix
//! report and the engine. In Rust none of those is a call into TS: each effect sits behind a port the shell
//! fills at boot with no I/O, and a golden replay fills with a scripted recording (`tests/common`). The port
//! names follow the channel they replace so a recording reads straight across.
//!
//! Secret hygiene (T-28-04): no port derives `Debug`, and an `Err` is a fixed word, never a message that
//! could name a path or an argument.

use serde_json::Value;

use crate::place::PlaceArgs;
use crate::redist::RedistInstallArgs;

/// The in-process depot install (`steaminstall_install`). `args` is that op's one argument object; the answer
/// is its `{ result, handoff? }` object, or the op's own fixed word.
pub trait DepotInstall: Send + Sync + 'static {
    fn install(&self, args: Value) -> Result<Value, String>;
}

/// The two steampoll ops the install reaches by name (`steampoll_bridge_finalized`, `steampoll_install_stop`).
pub trait InstallPollOps: Send + Sync + 'static {
    fn op(&self, op: &str, args: Value) -> Result<Value, String>;
}

/// The owner's library, as the install writes it: the installed record (`steamlib_bridge_installed`), the
/// bridge-failed mark (`steamlib_bridge_failed`) and the title the toast and the log read.
pub trait InstallLibrary: Send + Sync + 'static {
    /// Writes the install group for `app_id` (`install_path`, platform `Windows`). An app with no entry stays
    /// absent and is not an error.
    fn bridge_installed(&self, app_id: &str, install_path: &str) -> Result<(), String>;
    /// Marks (`mark`) or clears the app's bridge-failed flag.
    fn bridge_failed(&self, app_id: &str, mark: bool) -> Result<(), String>;
    /// The game's title, `None` when it is not known.
    fn title(&self, app_id: &str) -> Option<String>;
}

/// The three ops the TypeScript reached by channel (`steambridge_resolve_launch_exe`, `steambridge_place_shim`,
/// `steambridge_redist_install`), run in process here.
pub trait InstallSteps: Send + Sync + 'static {
    /// The game's Windows launch executable, `None` when it cannot be resolved (or is not UTF-8).
    fn resolve_launch_exe(&self, app_id: &str) -> Option<String>;
    /// Places the shim; the answer is the `PlaceShimResult` object.
    fn place_shim(&self, args: &PlaceArgs) -> Value;
    /// The shared-redist pass; the answer is `{ status, installed, failed }`. An `Err` should be a fixed word; the
    /// flow logs it only when the whole string is one (`^[a-z0-9:_-]{1,64}$`), else it logs `failed`.
    fn redist(&self, args: &RedistInstallArgs) -> Result<Value, String>;
}

/// The known-fix report for a detected CEG title (`key: "drm"`, `op: add`, `detector: "ceg"`), fire and forget.
/// Whether it leaves the machine is the shell's `shareDetectedFixes` check, not this crate's (T-89-17).
pub trait FixReporter: Send + Sync + 'static {
    fn report_ceg(&self, app_id: &str);
}

/// The one toast the install shows: the game's title and a catalogue key with its English default. A `None` title is
/// shown as the catalogue's text for a game nobody can name, never as an app id.
pub trait Notifier: Send + Sync + 'static {
    fn notify(&self, title: Option<&str>, body_key: &'static str, body_default: &'static str);
}
