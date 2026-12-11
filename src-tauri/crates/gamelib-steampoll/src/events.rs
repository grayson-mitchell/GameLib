//! State-event schema: what a poll tells the library owner when it changes library state.
//!
//! Every event carries the FULL resulting state, never a delta. The owner applies it in process
//! through [`crate::host::StateSink::apply`] (Phase 89, D-08): there is no wire, so no sequence
//! number, no ack and no replay.

use serde::{Deserialize, Serialize};

/// A surviving install copy on another root (uninstall poll).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Survivor {
    /// `native` | `bottle` | `bridge`
    pub source: String,
    pub install_path: String,
    pub size_on_disk: String,
    pub buildid: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum StateEvent {
    /// Install poll saw the manifest fully installed.
    #[serde(rename = "installed", rename_all = "camelCase")]
    Installed {
        app_id: String,
        source: String,
        install_path: String,
        size_on_disk: String,
        buildid: Option<String>,
    },
    /// Bottle install finalized at the handoff flags: mark it incomplete and resumable (R5).
    #[serde(rename = "installIncomplete", rename_all = "camelCase")]
    InstallIncomplete { app_id: String },
    /// Update poll finished. `completed` => the owner also pushes the existing entry.
    #[serde(rename = "updateDone", rename_all = "camelCase")]
    UpdateDone { app_id: String, completed: bool },
    /// Uninstall poll confirmed the manifest absent. `survivor` is a copy still on another root
    /// (badge stays installed, install_path re-resolved); `None` => fully uninstalled.
    #[serde(rename = "uninstalled", rename_all = "camelCase")]
    Uninstalled {
        app_id: String,
        /// The root whose copy was removed.
        source: String,
        survivor: Option<Survivor>,
    },
    /// D-11: a bridge uninstall completed.
    #[serde(rename = "bridgeUninstalled", rename_all = "camelCase")]
    BridgeUninstalled { app_id: String },
    /// D-17: clear the forced-Windows verdict on a confirmed-absent bottle or bridge tick.
    #[serde(rename = "forcedWindowsViaBottleCleared", rename_all = "camelCase")]
    ForcedWindowsViaBottleCleared { app_id: String },
    /// R6: the Mac arch probe's verdict (`"32"` | `"64"`), applied by the owner.
    #[serde(rename = "macArchVerdict", rename_all = "camelCase")]
    MacArchVerdict { app_id: String, verdict: String },
    /// D-07: Steam adopted (or has not adopted) a GameLib-written install; `signedIn` is the
    /// latest signed-in reading, None when unknown. `steamRunning` is the tick's own pid-list
    /// reading (G-90.4-2), None when the probe could not answer; a change in it alone is emitted.
    #[serde(rename = "adoptionState", rename_all = "camelCase")]
    AdoptionState {
        app_id: String,
        adopted: bool,
        signed_in: Option<bool>,
        steam_running: Option<bool>,
    },
}

impl StateEvent {
    pub fn kind(&self) -> &'static str {
        match self {
            StateEvent::Installed { .. } => "installed",
            StateEvent::InstallIncomplete { .. } => "installIncomplete",
            StateEvent::UpdateDone { .. } => "updateDone",
            StateEvent::Uninstalled { .. } => "uninstalled",
            StateEvent::BridgeUninstalled { .. } => "bridgeUninstalled",
            StateEvent::ForcedWindowsViaBottleCleared { .. } => "forcedWindowsViaBottleCleared",
            StateEvent::MacArchVerdict { .. } => "macArchVerdict",
            StateEvent::AdoptionState { .. } => "adoptionState",
        }
    }

    pub fn app_id(&self) -> &str {
        match self {
            StateEvent::Installed { app_id, .. }
            | StateEvent::InstallIncomplete { app_id, .. }
            | StateEvent::UpdateDone { app_id, .. }
            | StateEvent::Uninstalled { app_id, .. }
            | StateEvent::BridgeUninstalled { app_id, .. }
            | StateEvent::ForcedWindowsViaBottleCleared { app_id, .. }
            | StateEvent::MacArchVerdict { app_id, .. }
            | StateEvent::AdoptionState { app_id, .. } => app_id,
        }
    }
}
