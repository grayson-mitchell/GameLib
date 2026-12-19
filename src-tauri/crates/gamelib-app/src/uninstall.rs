//! The uninstall orchestration (98.2-08): what `uninstallGameCallback` and the routers' `uninstall` did, over ports.
//!
//! Pinned to `tests/fixtures/golden/uninstall/`, recorded from the real TypeScript.

use serde::Serialize;
use serde_json::Value;

/// The store an uninstall is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runner {
    Sideload,
}

impl Runner {
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "sideload" => Some(Runner::Sideload),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Runner::Sideload => "sideload",
        }
    }
}

/// One Uninstall press.
#[derive(Debug, Clone)]
pub struct UninstallRequest {
    pub app_name: String,
    pub runner: Runner,
    pub should_remove_prefix: bool,
    pub should_remove_setting: bool,
}

/// Another installed game, which no removal may overlap.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KnownInstall {
    pub key: String,
    pub path: String,
}

/// One thing the guard is asked about.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub id: &'static str,
    pub path: String,
    pub kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trust_root: Option<String>,
}

/// A guard request.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyRequest {
    pub targets: Vec<Target>,
    /// `None` when the census could not be read: the guard then refuses.
    pub known_installs: Option<Vec<KnownInstall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub self_key: Option<String>,
    pub protected_roots: Vec<String>,
}

/// What the per-game bottle removal is asked.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BottleRequest {
    pub runner: &'static str,
    pub app_name: String,
    /// The game's stored settings.
    pub stored: Value,
    pub known_installs: Option<Vec<KnownInstall>>,
    pub self_key: String,
    pub protected_roots: Vec<String>,
}

/// Why the guard objected: the first item that was not `yes`.
#[derive(Debug, Clone, PartialEq)]
pub struct Blocked {
    pub reason: Option<String>,
    pub other_key: Option<String>,
}

/// How a guarded delete ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Removal {
    Removed,
    /// Nothing was attempted.
    Refused(Blocked),
    /// A delete ran and its effect is not confirmed clean.
    Failed(Blocked),
}

/// The store's own uninstall, with what it is handed.
#[derive(Debug, Clone)]
pub enum RunnerCall {
    Sideload {
        app_name: String,
        protected_roots: Vec<String>,
    },
}

/// A `gameStatusUpdate` payload.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusUpdate {
    pub app_name: String,
    pub runner: &'static str,
    pub status: &'static str,
}

/// A `removalRefusedNotice` payload.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refusal {
    pub kind: &'static str,
    pub outcome: &'static str,
    pub reason: String,
    pub title: String,
    pub app_name: String,
    pub runner: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_title: Option<String>,
}

/// Everything an uninstall reads and does outside this module, for the one game being uninstalled.
pub trait UninstallPorts {
    /// The game as the library holds it at one moment; the shortcut removals read their inputs from it.
    type Game;

    /// The game's display title, never empty (`resolveGameTitle`).
    fn title(&self) -> String;
    /// The game as the library holds it now.
    fn game(&self) -> Self::Game;
    /// The game's stored settings, `None` when they cannot be read.
    fn stored_settings(&self) -> Option<Value>;
    /// The global default Wine prefix.
    fn default_wine_prefix(&self) -> Option<String>;
    /// Every installed game across every store except `excluding`; `None` when a store could not be listed.
    fn known_installs(&self, excluding: Option<&str>) -> Option<Vec<KnownInstall>>;
    /// The protected roots from settings and app paths, never from the game being removed.
    fn protected_roots(&self) -> Vec<String>;
    /// The title of the game a `<runner>:<appName>` key names.
    fn known_title(&self, key: &str) -> Option<String>;
    /// The folder of the per-game settings and logs.
    fn games_config_dir(&self) -> String;
    /// The folder of the downloaded fix files.
    fn fixes_dir(&self) -> String;
    /// Whether an app-data file exists (a settings document written but not yet on disk counts).
    fn app_data_present(&self, path: &str) -> bool;

    fn send_status(&self, update: &StatusUpdate);
    fn push_refusal(&self, refusal: &Refusal);
    fn notify_uninstalled(&self, title: &str);
    fn notify_uninstall_error(&self, title: &str);
    /// One warning line of fixed words.
    fn warn(&self, line: &str);
    /// Read-only. `Ok` is the only answer that permits a delete.
    fn check_removal(&self, request: &SafetyRequest) -> Result<(), Blocked>;
    /// Checks again and deletes.
    fn remove_tree(&self, request: &SafetyRequest) -> Removal;
    /// `engine_bottle_remove_per_game`: the raw reply, or that the call did not answer.
    fn remove_game_bottle(&self, request: &BottleRequest) -> Result<Value, String>;
    /// The store's uninstall: its raw reply, or that the call failed.
    fn run_uninstall(&self, call: &RunnerCall) -> Result<Value, String>;
    fn remove_shortcuts(&self, game: &Self::Game) -> Result<(), String>;
    fn remove_steam_shortcut(&self, game: &Self::Game) -> Result<(), String>;
    /// Drops the cached copy of a deleted settings document.
    fn drop_settings_doc(&self, path: &str);
    fn forget_game_config(&self, app_name: &str);
}

/// One uninstall, from the `uninstalling` status to the terminal one.
pub fn uninstall<P: UninstallPorts>(_request: &UninstallRequest, _ports: &P) {}
