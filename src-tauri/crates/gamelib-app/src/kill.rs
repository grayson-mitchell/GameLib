//! Stop (the `kill` channel, 98.3-09): what `dispatch.kill` and each router's `stop` did, over ports.
//!
//! The app's run (a download, a maintenance job, a runner launch that answers to the app name) is aborted first. A miss
//! is the normal case for a running game and is an info line, never an error. Then the store's own stop ends the game:
//! Steam's three steps ([`stop_cascade`]); GOG's and Epic's tracked kill, then the wine shutdown when the game is not
//! native; Amazon's `stop` and `stop_game`; sideload's `stop`. Pinned to `tests/fixtures/golden/kill/`, recorded from
//! the real TypeScript.
//!
//! Where this departs from the TypeScript, `golden/kill/deltas.json` names it: the delegated-install probe is not run
//! (it only chose the level of the abort's miss line, which is info either way here), and a Steam Stop also cancels the
//! app's bridge run, which the TypeScript abort no longer reached once the Verify moved to Rust (98.3-08).

use crate::uninstall::Runner;

/// One Stop press.
#[derive(Debug, Clone)]
pub struct KillRequest {
    pub app_name: String,
    pub runner: Runner,
}

/// How loud a log line is. Stop writes no error line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KillLevel {
    Info,
    Warning,
}

/// Whose line it is: the app's, or the store's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KillSource {
    App,
    Store,
}

/// One log line: fixed words, the app name, and the text of a step that failed.
#[derive(Debug, Clone)]
pub struct KillLine {
    pub level: KillLevel,
    pub source: KillSource,
    pub message: String,
}

/// The three steps of a Steam Stop, in the order of the TypeScript router's `stop`. The download queue's Stop runs the
/// same cascade.
pub trait StopSteps {
    /// Rust's before-bridge phase. `true` when it stopped something.
    fn before_bridge(&self) -> bool;
    /// The bridge session's own Stop. `true` when it ended a session, `Err` when it could not answer.
    fn session_stop(&self) -> Result<bool, String>;
    /// The session's Stop could not answer; `word` says why.
    fn session_stop_rejected(&self, word: &str);
    /// Rust's after-bridge phase.
    fn after_bridge(&self);
}

/// Each step that stopped something ends the cascade. A session Stop that could not answer stopped nothing, as
/// `parseSessionStopReply` read a rejection.
pub fn stop_cascade(steps: &dyn StopSteps) {
    if steps.before_bridge() {
        return;
    }
    match steps.session_stop() {
        Ok(true) => return,
        Ok(false) => {}
        Err(word) => steps.session_stop_rejected(&word),
    }
    steps.after_bridge();
}

/// What a Stop reaches. Every method may block; the caller runs [`kill`] on a plain thread. A port that answers `Err`
/// answers the text of the call that failed, and writes no line of its own about it.
pub trait KillPorts {
    /// Aborts whatever answers to the app name. `false` when nothing did; [`kill`] writes that line, so the port must
    /// not.
    fn abort(&self) -> bool;
    /// Steam only: cancels the app's bridge install, update or verify (`orchestrate::cancel::cancel_app`).
    fn cancel_bridge_run(&self);
    /// Steam only: the whole Stop of the game ([`stop_cascade`] over the installed launch path and session).
    fn steam_stop(&self) -> Result<(), String>;
    /// GOG and Epic: ends the game's tracked run.
    fn tracked_kill(&self) -> Result<(), String>;
    /// GOG and Epic: whether the host runs the installed build as it is, so there is no wine to shut down.
    fn is_native(&self) -> bool;
    /// GOG and Epic: `gamelib_launch::wine_shutdown` over the game's launch settings. `Err` when the settings could not
    /// be read.
    fn shutdown_wine(&self) -> Result<(), String>;
    /// Amazon: ends the run of the app name (`nile_stop`).
    fn nile_stop(&self) -> Result<(), String>;
    /// Amazon: ends the game and its wine server (`nile_stop_game`, stopping wine).
    fn nile_stop_game(&self) -> Result<(), String>;
    /// Sideload: ends the game and, under wine, its wine run and wineserver (`sideload_stop`).
    fn sideload_stop(&self) -> Result<(), String>;
    fn log(&self, line: &KillLine);
}

/// Stops the game. `Err` only when the Steam Stop could not run or a GOG or Epic game's launch settings could not be
/// read, as the TypeScript `kill` rejected; every other failed step is a warning and stopping goes on.
pub fn kill<P: KillPorts>(request: &KillRequest, ports: &P) -> Result<(), String> {
    if !ports.abort() {
        ports.log(&KillLine {
            level: KillLevel::Info,
            source: KillSource::App,
            message: format!(
                "No abort controller for {} - nothing to abort",
                request.app_name
            ),
        });
    }
    match request.runner {
        Runner::Steam => {
            // Only Steam has bridge runs, and they are keyed by app id: a GOG id is also a number.
            ports.cancel_bridge_run();
            ports.steam_stop()?;
        }
        Runner::Gog | Runner::Legendary => {
            best_effort(ports, ports.tracked_kill());
            if !ports.is_native() {
                ports.shutdown_wine()?;
            }
        }
        Runner::Nile => {
            best_effort(ports, ports.nile_stop());
            best_effort(ports, ports.nile_stop_game());
        }
        Runner::Sideload => best_effort(ports, ports.sideload_stop()),
    }
    Ok(())
}

/// A step that fails is a warning, and stopping goes on.
fn best_effort<P: KillPorts>(ports: &P, step: Result<(), String>) {
    if let Err(error) = step {
        ports.log(&KillLine {
            level: KillLevel::Warning,
            source: KillSource::Store,
            message: format!("Ending the tracked run failed; stopping goes on: {error}"),
        });
    }
}
