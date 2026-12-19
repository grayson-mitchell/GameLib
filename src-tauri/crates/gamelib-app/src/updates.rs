//! The update check and the auto-update (Phase 98, 98.2-21): the TypeScript `checkGameUpdates`, `autoUpdate` and the
//! Steam library's two update lists as one pure orchestration over ports, held to goldens recorded from them
//! (`tests/golden_updates.rs`).
//!
//! The order is the TypeScript's: the stores in library order, and for each one its list of games with an update, then
//! (with `autoUpdateGames` on) its candidates queued as unattended updates. One store's list failure is a warning and
//! leaves the others. One game's failure is a warning and leaves the others. The games are handled one at a time.
//!
//! Steam has one detection pass for both of its lists: every stale title gets a badge, and only a stale bridge title
//! that was not already tried for its target build is a candidate.

use serde_json::Value;

use crate::uninstall::Runner;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warning,
}

/// What a log line is prefixed with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    General,
    Backend,
    Store(Runner),
}

/// One log line of a check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub level: Level,
    pub scope: Scope,
    pub message: String,
    /// The failure the line reports.
    pub error: Option<String>,
}

/// Everything a check calls.
pub trait UpdatePorts {
    /// The global `autoUpdateGames` setting.
    fn auto_update_games(&self) -> bool;
    /// Epic, GOG and Amazon: the store's list of installed games with an update (a list of app names).
    fn list_updateable(&self, runner: Runner) -> Result<Value, String>;
    /// One Steam update-detection pass: a list of update states.
    fn detect_steam_updates(&self) -> Result<Value, String>;
    /// Whether an unattended update of this Steam app was already tried for `target_build` this session.
    fn auto_update_attempted(&self, app_id: &str, target_build: Option<&str>) -> bool;
    /// The game's `ignoreGameUpdates` setting.
    fn ignores_updates(&self, runner: Runner, app_id: &str) -> Result<bool, String>;
    /// The game's library entry, `{}` for one the library lacks.
    fn game_info(&self, runner: Runner, app_id: &str) -> Result<Value, String>;
    /// Whether the game is installed and its files are on disk.
    fn is_available(&self, runner: Runner, app_id: &str) -> Result<bool, String>;
    /// Whether the download queue already holds this game.
    fn is_queued(&self, runner: Runner, app_id: &str) -> Result<bool, String>;
    /// Queues an unattended update of the game.
    fn enqueue(&self, app_id: &str, game_info: &Value) -> Result<(), String>;
    /// Whether nothing more may be started (the app is exiting).
    fn stopped(&self) -> bool;
    fn log(&self, line: &Line);
}

/// One update check: the games with an update, in library order.
pub fn check_updates(_ports: &dyn UpdatePorts) -> Vec<String> {
    Vec::new()
}
