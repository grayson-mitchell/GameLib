//! Verify (the `repair` channel, 98.3-08): what `dispatch.repair` and each router's `repair` did, over ports.
//!
//! An offline app does nothing. Otherwise the tile is told `repairing` with a zero progress (so it does not read the
//! last operation's 100%), the store's own verify runs, and the tile is told `done` whatever happened. Only a verify
//! that ran to its end and did not fail says so in a notification. Pinned to `tests/fixtures/golden/repair/`, recorded
//! from the real TypeScript.
//!
//! Where this departs from the TypeScript, `golden/repair/deltas.json` names it: a store answer that carries an error is
//! a failure, not a finished repair, and a notification that could not be shown does not strand the tile (a port's
//! [`RepairPorts::notify`] cannot fail).
//!
//! The Steam arm: the bridge's own verify for a title installed in its bridge bottle, else Mac Steam's validate for a
//! title with a native manifest, else a refusal. Both are asked only for a numeric app id.

use serde::Serialize;
use serde_json::{json, Value};

use crate::uninstall::{Runner, StatusUpdate};

const REPAIRING: &str = "repairing";
const DONE: &str = "done";

/// A translation key and the English text it stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Text {
    pub key: &'static str,
    pub default: &'static str,
}

/// The verify did not finish.
pub const FAILED: Text = Text {
    key: "notify.error.reparing",
    default: "Error Repairing",
};

/// The bridge verify put damaged files right.
pub const REPAIRED: Text = Text {
    key: "gamelib:steam.verify.repaired",
    default: "Repaired damaged files",
};

/// The bridge verify found nothing to repair.
pub const CLEAN: Text = Text {
    key: "gamelib:steam.verify.clean",
    default: "All files verified",
};

/// A verify that does not say whether it repaired anything.
pub const FINISHED: Text = Text {
    key: "notify.finished.reparing",
    default: "Finished Repairing",
};

/// One Verify press.
#[derive(Debug, Clone)]
pub struct RepairRequest {
    pub app_name: String,
    pub runner: Runner,
}

/// The zero progress.
#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub percent: u8,
    pub bytes: &'static str,
    pub eta: &'static str,
}

/// A `progressUpdate` payload.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressUpdate {
    pub app_name: String,
    pub runner: &'static str,
    pub status: &'static str,
    pub progress: Progress,
}

/// How loud a log line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepairLevel {
    Info,
    Warning,
    Error,
}

/// Whose line it is: the app's, or the store's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineSource {
    App,
    Store,
}

/// One log line. Fixed words, the app name, and the text a failed verify answered.
#[derive(Debug, Clone)]
pub struct RepairLine {
    pub level: RepairLevel,
    pub source: LineSource,
    pub message: String,
}

/// What a repair reaches. Every method may block; the caller runs [`repair`] on a plain thread.
pub trait RepairPorts {
    fn is_online(&self) -> bool;
    fn send_status(&self, update: &StatusUpdate);
    fn send_progress(&self, update: &ProgressUpdate);
    /// The game's title, for the notification.
    fn title(&self) -> String;
    /// Shows an OS notification. It cannot fail: an implementation that could not show one says so itself.
    fn notify(&self, title: &str, body: &Text);
    fn log(&self, line: &RepairLine);
    /// The GOG, Epic or Amazon crate's own `repair`: its answer, or the text of a call that did not answer one.
    fn store_repair(&self) -> Result<Value, String>;
    /// Whether the title's bridge bottle holds its install.
    fn bridge_install(&self) -> bool;
    /// The bridge verify (`orchestrate::run_verify`).
    fn bridge_verify(&self) -> Result<Value, String>;
    /// Whether Mac Steam's library has a readable manifest for the title.
    fn acf_listed(&self) -> bool;
    /// `steaminstall_validate`: Mac Steam verifies the title.
    fn steam_validate(&self) -> Result<Value, String>;
}

/// How a store's verify ended.
enum Ended {
    /// It ran to its end. `Some` when it says whether it repaired anything.
    Finished(Option<bool>),
    HandedToSteam,
    Stopped,
    /// `Some` text is logged; `None` when the store's own line already said it.
    Failed(Option<String>),
}

fn line<P: RepairPorts>(ports: &P, level: RepairLevel, source: LineSource, message: String) {
    ports.log(&RepairLine {
        level,
        source,
        message,
    });
}

/// A store's answer. A stop and a hand-off finished nothing; an answer with an error failed.
fn ended(answer: &Value) -> Ended {
    if answer["handedOffToSteam"] == true {
        Ended::HandedToSteam
    } else if answer["abort"] == true {
        Ended::Stopped
    } else if error_of(answer).is_some() {
        Ended::Failed(None)
    } else {
        Ended::Finished(answer["repaired"].as_bool())
    }
}

fn error_of(answer: &Value) -> Option<&str> {
    answer["error"].as_str().filter(|error| !error.is_empty())
}

/// The Steam arm's route.
fn steam<P: RepairPorts>(app_id: &str, ports: &P) -> Result<Value, String> {
    // T-98.3-19: no bottle or manifest path is built from anything but digits.
    let numeric = !app_id.is_empty() && app_id.bytes().all(|b| b.is_ascii_digit());
    if numeric && ports.bridge_install() {
        ports.bridge_verify()
    } else if numeric && ports.acf_listed() {
        ports.steam_validate()
    } else {
        Err(format!(
            "Steam verifies this game inside its bottle (appId {app_id})"
        ))
    }
}

/// The store's verify, with the store's own log lines.
fn verify<P: RepairPorts>(request: &RepairRequest, ports: &P) -> Result<Value, String> {
    let app_name = &request.app_name;
    match request.runner {
        Runner::Steam => steam(app_name, ports),
        Runner::Sideload => {
            line(
                ports,
                RepairLevel::Warning,
                LineSource::Store,
                format!(
                    "repair not implemented on Sideload Game Manager. called for ID = {app_name}"
                ),
            );
            Ok(json!({ "stderr": "", "stdout": "" }))
        }
        Runner::Gog | Runner::Legendary => {
            let answer = ports.store_repair()?;
            if let Some(error) = error_of(&answer) {
                line(
                    ports,
                    RepairLevel::Error,
                    LineSource::Store,
                    format!("Failed to repair {app_name}: {error}"),
                );
            }
            Ok(answer)
        }
        // The Amazon crate logs its own failed run.
        Runner::Nile => ports.store_repair(),
    }
}

/// One Verify press, start to end.
pub fn repair<P: RepairPorts>(request: &RepairRequest, ports: &P) {
    let app_name = &request.app_name;
    let runner = request.runner.as_str();
    if !ports.is_online() {
        line(
            ports,
            RepairLevel::Warning,
            LineSource::App,
            format!("App offline, skipping repair for game '{app_name}'."),
        );
        return;
    }

    ports.send_status(&StatusUpdate {
        app_name: app_name.clone(),
        runner,
        status: REPAIRING,
    });
    ports.send_progress(&ProgressUpdate {
        app_name: app_name.clone(),
        runner,
        status: REPAIRING,
        progress: Progress {
            percent: 0,
            bytes: "0.00MB",
            eta: "",
        },
    });

    let title = ports.title();
    let how = match verify(request, ports) {
        Ok(answer) => ended(&answer),
        Err(error) => Ended::Failed(Some(error)),
    };
    let app = |level, message: &str| line(ports, level, LineSource::App, message.to_string());
    match how {
        Ended::HandedToSteam => app(RepairLevel::Info, "Verify handed to Steam"),
        Ended::Stopped => app(RepairLevel::Info, "Verify stopped"),
        Ended::Finished(repaired) => {
            let body = match repaired {
                Some(true) => REPAIRED,
                Some(false) => CLEAN,
                None => FINISHED,
            };
            ports.notify(&title, &body);
            app(RepairLevel::Info, "Finished repairing");
        }
        Ended::Failed(error) => {
            ports.notify(&title, &FAILED);
            if let Some(error) = error {
                app(RepairLevel::Error, &error);
            }
        }
    }

    ports.send_status(&StatusUpdate {
        app_name: app_name.clone(),
        runner,
        status: DONE,
    });
}
