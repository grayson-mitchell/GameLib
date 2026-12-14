//! The overlay preparation's two ports (Phase 97.2-04).
//!
//! [`OverlaySteps`] is every effect the TypeScript `prepareTcpOverlay` reaches that is neither a file of the overlay's own
//! tree nor the clone core: the title's stored overlay choice and its known fixes (the policy's two inputs), the CrossOver
//! locator, the bridge bottle settings read again after a registration or a runner clear, and the wineserver end. The
//! clone goes through 97.1's [`crate::clone`] core over its own tool port, and the overlay's files are read directly
//! (`overlay::inputs`, `overlay::input_fix`), so neither is a step.
//!
//! [`OverlayStatePort`] is the two engine pushes the in-app notices need: the setup-failure notice
//! (`publish_overlay_notice`) and the abnormal-exit notice (`publish_overlay_exit_notice`, 97.2-07). Both re-push the last
//! engine state with a fresh sequence number, runner `steam`.
//!
//! Both are ports so the preparation is a function over scripted answers (`golden_overlay_prepare`), and so the production
//! fills (97.2-05) are the only code that reaches the engine, the settings and the wineserver stop.
//!
//! **Fixed words.** An `Err` of a read is a fixed word: nothing a port answers carries a path or a thrown error's text
//! (T-28-04).

use std::path::PathBuf;

use gamelib_core::process::BoxFuture;
use gamelib_wine::wine_cmd::env::GameSettingsView;
use serde_json::Value;

use super::notice::OverlayStep;
use crate::bottle::BottleFacts;

/// The wineserver end of a bottle's session, the policy's inputs, the CrossOver locator and the bridge bottle settings.
pub trait OverlaySteps: Send + Sync {
    /// `readStoredOverlayOverride`: the title's stored `steamOverlayOverride` as the file holds it (unvalidated: only the
    /// strings `on` and `off` count). `None` for a title with none; `Err` when the read itself failed, which makes the
    /// policy fail open (`overlay policy failed`).
    fn stored_override(&self, app_id: &str) -> Result<Option<Value>, &'static str>;

    /// Whether a known fix of the title sets `steamGameOverlay` to `off` (`readKnownFixes(..)?.steamGameOverlay === 'off'`).
    /// `Err` when the read itself failed.
    fn known_fix_overlay_off(&self, app_id: &str) -> Result<bool, &'static str>;

    /// Where CrossOver's `bin` directory is (`defaultResolveBinDir`): the engine's locator, `None` when it finds none or
    /// fails.
    fn crossover_bin_dir(&self) -> BoxFuture<Option<String>>;

    /// `getBridgeBottleSettings`: the settings a bridged launch of `app_id` starts from now, a registered runner winning.
    /// `Err` is the TypeScript's throw (a bad app id, or settings with no wine).
    fn bridge_bottle_settings(&self, app_id: &str) -> Result<GameSettingsView, &'static str>;

    /// `endPerGameBridgeBottleSessionWith`: ends the wineserver of `runner_bin_dir` (the stock CrossOver's when `None`)
    /// for `bottle`, within `timeout_ms`. Never fails: a kill that ran or one that did not is the same to the caller.
    fn end_session_with(
        &self,
        app_id: String,
        bottle: Option<String>,
        facts: Option<BottleFacts>,
        runner_bin_dir: Option<PathBuf>,
        timeout_ms: u64,
    ) -> BoxFuture<()>;
}

/// An engine push that could not be made at all (the TypeScript's `publishOverlayNotice` rejecting), as opposed to one
/// that was made and said it published nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PushRefused;

/// The two engine pushes (`publish_overlay_notice`, `publish_overlay_exit_notice`), both for runner `steam`.
pub trait OverlayStatePort: Send + Sync {
    /// The in-app notice of an overlay setup failure. `Ok(published)` is whether the engine pushed it.
    fn publish_overlay_notice(
        &self,
        app_id: String,
        step: OverlayStep,
    ) -> BoxFuture<Result<bool, PushRefused>>;

    /// The in-app notice of an overlay launch that exited abnormally. `Ok(published)` is whether the engine pushed it.
    fn publish_overlay_exit_notice(&self, app_id: String) -> BoxFuture<Result<bool, PushRefused>>;
}
