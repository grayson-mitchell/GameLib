//! The update check and the auto-update (Phase 98, 98.2-21): the TypeScript `checkGameUpdates`, `autoUpdate` and the
//! Steam library's two update lists as one pure orchestration over ports, held to goldens recorded from them
//! (`tests/golden_updates.rs`).
//!
//! The order is the TypeScript's: the stores in library order, and for each one its list of games with an update, then
//! (with `autoUpdateGames` on) its candidates queued as unattended updates. One store's list failure is a warning and
//! leaves the others. One game's failure is a warning and leaves the others. The games are handled one at a time.
//!
//! Steam has one detection pass for both of its lists: every stale title gets a badge, and only a stale bridge title
//! that was not already tried for its target build is a candidate. An unattended Steam update is recorded as tried when
//! it is queued (the TypeScript recorded it later, when the bridge ran it).

use serde_json::Value;

use crate::refresh::RUNNERS;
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
    /// Records that an unattended update of this Steam app was queued for `target_build`.
    fn note_auto_update_attempt(&self, app_id: &str, target_build: Option<&str>);
    /// Whether nothing more may be started (the app is exiting).
    fn stopped(&self) -> bool;
    fn log(&self, line: &Line);
}

/// One Steam title's update state, as far as a check reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SteamState {
    app_id: String,
    /// A title the bridge installed: the only kind queued without a click.
    bridge: bool,
    stale: bool,
    target_build: Option<String>,
}

/// One state of the detection reply, or `None` when it is not one.
fn steam_state(value: &Value) -> Option<SteamState> {
    let text = |key: &str| value.get(key).and_then(Value::as_str);
    let bridge = match text("kind")? {
        "bridge" => true,
        "registered" => false,
        _ => return None,
    };
    let stale = match text("state")? {
        "stale" => true,
        "current" | "unknown" => false,
        _ => return None,
    };
    let app_id = text("appId")?.to_string();
    text("installedBuild")?;
    text("branch")?;
    value.get("checkedAt")?.as_f64()?;
    let target_build = match value.get("targetBuild") {
        None => None,
        Some(build) => Some(build.as_str()?.to_string()),
    };
    Some(SteamState {
        app_id,
        bridge,
        stale,
        target_build,
    })
}

/// The states of a detection reply. A reply that is not a list of states is no states at all.
fn steam_states(reply: &Value) -> Vec<SteamState> {
    reply
        .as_array()
        .and_then(|list| list.iter().map(steam_state).collect())
        .unwrap_or_default()
}

fn say(ports: &dyn UpdatePorts, level: Level, scope: Scope, message: String, error: Option<&str>) {
    ports.log(&Line {
        level,
        scope,
        message,
        error: error.map(str::to_string),
    });
}

/// Queues one candidate as an unattended update, unless the game ignores updates, is not on disk or is already queued.
/// Answers whether it was queued.
fn auto_update(ports: &dyn UpdatePorts, runner: Runner, app_id: &str) -> bool {
    let scope = Scope::Store(runner);
    let refused = |title: &str, error: &str| {
        let line = format!("Auto-update could not queue {title}: {error}");
        say(ports, Level::Warning, scope, line, None);
    };
    let info = match ports.game_info(runner, app_id) {
        Ok(info) => info,
        Err(error) => {
            refused(app_id, &error);
            return false;
        }
    };
    let title = info.get("title").and_then(Value::as_str).unwrap_or(app_id);
    let read = ports
        .ignores_updates(runner, app_id)
        .and_then(|ignored| Ok((ignored, ports.is_available(runner, app_id)?)));
    let wanted = match read {
        Ok((ignored, available)) => !ignored && available,
        Err(error) => {
            refused(title, &error);
            return false;
        }
    };
    let queued = match wanted.then(|| ports.is_queued(runner, app_id)) {
        Some(Ok(queued)) => queued,
        Some(Err(error)) => {
            refused(title, &error);
            return false;
        }
        None => false,
    };
    // An enqueue replaces an element in place, so queueing a held game again would turn a user's attended update into an
    // unattended one (74 review WR-03).
    if queued {
        let line = format!("Skipping auto-update for {title}: already in the download queue");
        say(ports, Level::Info, scope, line, None);
    } else if wanted {
        say(
            ports,
            Level::Info,
            scope,
            format!("Auto-Updating {title}"),
            None,
        );
        match ports.enqueue(app_id, &info) {
            Ok(()) => return true,
            Err(error) => refused(title, &error),
        }
    } else {
        let line = format!("Skipping auto-update for {title}");
        say(ports, Level::Info, scope, line, None);
    }
    false
}

/// The store's list of games with an update.
fn listed(ports: &dyn UpdatePorts, runner: Runner) -> Result<Vec<String>, String> {
    if runner == Runner::Sideload {
        let line = "listUpdateableGames not implemented on Sideload Library Manager".to_string();
        say(ports, Level::Warning, Scope::General, line, None);
        return Ok(Vec::new());
    }
    let reply = ports.list_updateable(runner)?;
    reply
        .as_array()
        .and_then(|list| {
            list.iter()
                .map(|app| app.as_str().map(str::to_string))
                .collect()
        })
        .ok_or_else(|| "the update list was not a list of app names".to_string())
}

/// Epic, GOG, Amazon and sideload: the badge list is also the candidate list.
fn check_store(ports: &dyn UpdatePorts, runner: Runner, auto: bool) -> Vec<String> {
    let badges = match listed(ports, runner) {
        Ok(badges) => badges,
        Err(error) => {
            let line = format!(
                "checkGameUpdates: {} failed to list updateable games:",
                runner.as_str()
            );
            say(ports, Level::Warning, Scope::Backend, line, Some(&error));
            return Vec::new();
        }
    };
    if auto {
        for app_id in &badges {
            if ports.stopped() {
                break;
            }
            auto_update(ports, runner, app_id);
        }
    }
    badges
}

/// The candidates of a detection pass: the stale bridge titles not already tried for their target build, sorted.
fn steam_candidates<'a>(ports: &dyn UpdatePorts, states: &'a [SteamState]) -> Vec<&'a SteamState> {
    let steam = Scope::Store(Runner::Steam);
    let mut candidates = Vec::new();
    for state in states.iter().filter(|state| state.stale && state.bridge) {
        if ports.auto_update_attempted(&state.app_id, state.target_build.as_deref()) {
            let line = format!(
                "Steam: skipping auto-update for appId {}: build {} already attempted this session",
                state.app_id,
                state.target_build.as_deref().unwrap_or("?")
            );
            say(ports, Level::Info, steam, line, None);
            continue;
        }
        candidates.push(state);
    }
    let line = format!("Steam: auto-update candidates={}", candidates.len());
    say(ports, Level::Info, steam, line, None);
    candidates.sort_by(|a, b| a.app_id.cmp(&b.app_id));
    candidates
}

/// Records the queued update as this session's attempt for the state's target build, so a failed update is not queued
/// again for the same build.
fn record_attempt(ports: &dyn UpdatePorts, state: &SteamState) {
    ports.note_auto_update_attempt(&state.app_id, state.target_build.as_deref());
    let line = format!(
        "Steam: auto-update attempt recorded for appId {} (build {}); not retried for this build this session",
        state.app_id,
        state.target_build.as_deref().unwrap_or("*")
    );
    say(ports, Level::Info, Scope::Store(Runner::Steam), line, None);
}

/// Steam: one detection pass answers both lists. A failed pass is no update, and never the store's failure.
fn check_steam(ports: &dyn UpdatePorts, auto: bool) -> Vec<String> {
    let detection = ports.detect_steam_updates();
    let failed = |error: &str| {
        let line = "Steam update detection failed:".to_string();
        let steam = Scope::Store(Runner::Steam);
        say(ports, Level::Warning, steam, line, Some(error));
    };
    let states = match &detection {
        Ok(reply) => steam_states(reply),
        Err(error) => {
            failed(error);
            Vec::new()
        }
    };
    let mut badges: Vec<String> = states
        .iter()
        .filter(|state| state.stale)
        .map(|state| state.app_id.clone())
        .collect();
    badges.sort();
    if auto {
        // Each list reported the failed pass it read.
        match &detection {
            Err(error) => failed(error),
            Ok(_) => {
                for state in steam_candidates(ports, &states) {
                    if ports.stopped() {
                        break;
                    }
                    if auto_update(ports, Runner::Steam, &state.app_id) {
                        record_attempt(ports, state);
                    }
                }
            }
        }
    }
    badges
}

/// One update check: the games with an update, in library order. With `autoUpdateGames` on, each store's candidates are
/// queued as unattended updates before the next store is asked.
pub fn check_updates(ports: &dyn UpdatePorts) -> Vec<String> {
    let auto = ports.auto_update_games();
    if !auto {
        let line = "checkGameUpdates: auto-update skipped: autoUpdateGames off".to_string();
        say(ports, Level::Info, Scope::Backend, line, None);
    }
    let mut all = Vec::new();
    for runner in RUNNERS {
        if ports.stopped() {
            break;
        }
        all.extend(match runner {
            Runner::Steam => check_steam(ports, auto),
            _ => check_store(ports, runner, auto),
        });
    }
    all
}
