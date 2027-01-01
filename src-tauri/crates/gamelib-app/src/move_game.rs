//! Move install (98.2-18, 98.2-19): what the `moveInstall` handler and the routers' `moveInstall` did, over ports. Pinned
//! to `tests/fixtures/golden/move/`, recorded from the real TypeScript. The Steam arm is [`steam`].
//!
//! A move deletes the old folder after the copy, in the store's own crate (Steam: in the Steam client). This module writes
//! and deletes nothing: it asks a port for the store's move op with the arguments that op takes, and only the Steam arm's
//! folder checks read the disk. The protected roots in the args come from the app's settings and paths, never from the
//! folder being moved to, and the census of the other installs is the shell's to put into them.

use serde_json::{json, Value};

use crate::files::{is_plausible_absolute_path, Flavour};
use crate::import::{DialogText, Text};
use crate::uninstall::{Runner, StatusUpdate};

pub mod steam;

use steam::SteamMovePorts;

/// One Move press, as the renderer sends it.
#[derive(Debug, Clone)]
pub struct MoveRequest {
    pub app_name: String,
    pub runner: Runner,
    /// The folder the game moves into.
    pub path: String,
}

/// The path failed the shape guard.
pub const PATH_REJECTED: DialogText = DialogText {
    title: Text {
        key: "gamelib:installFlows.pathRejectedTitle",
        default: "Can't use that location",
    },
    message: Text {
        key: "gamelib:installFlows.pathRejectedBodyMove",
        default: "GameLib couldn't move this game there. The destination has to be a full folder path with no \"..\" steps in it. Pick the destination folder again.",
    },
};

/// The move answered an error; the message takes `{{error}}`.
pub const MOVE_ERROR: DialogText = DialogText {
    title: Text {
        key: "box.error.title",
        default: "Error",
    },
    message: Text {
        key: "box.error.moving",
        default: "Error Moving Game {{error}}",
    },
};

pub const MOVING: Text = Text {
    key: "notify.moving",
    default: "Moving Game",
};

pub const MOVE_FAILED: Text = Text {
    key: "notify.error.move",
    default: "Error Moving Game",
};

/// The TypeScript asked for this key with no inline default; this is the catalogue's English text.
pub const MOVED: Text = Text {
    key: "notify.moved",
    default: "Finished Moving",
};

/// How a logged line is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveLevel {
    Error,
    Warning,
    Info,
}

/// One line the move logs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveLine {
    pub level: MoveLevel,
    pub message: String,
}

/// Everything a move reads and does outside this module, for the one game being moved.
pub trait MovePorts: SteamMovePorts {
    /// Whether GameLib's exit has begun.
    fn exiting(&self) -> bool;
    /// The path rules of the host.
    fn flavour(&self) -> Flavour;
    /// The game's display title, never empty (`resolveGameTitle`).
    fn title(&self) -> String;
    /// The protected roots from settings and app paths, never from the game or the folder being moved to.
    fn protected_roots(&self) -> Vec<String>;
    fn send_status(&self, update: &StatusUpdate);
    fn notify(&self, title: &str, body: &Text);
    /// An `ERROR` dialog; `error` is the message's `{{error}}`, empty when the store gave none.
    fn show_dialog(&self, dialog: &DialogText, error: Option<&str>);
    fn log(&self, line: &MoveLine);
    /// The store's move op with its arguments. The shell puts the census of the other installs into them before the store's
    /// crate reads them. `Err` is a call that did not answer.
    fn run_move(&self, op: &'static str, args: Vec<Value>) -> Result<Value, String>;
}

/// The line a rejected path logs: never the path (T-34.6-32).
const REJECTED_LINE: &str =
    "moveInstall: rejected a renderer-supplied path that is not a plausible absolute filesystem path";
/// How a store's move ended.
enum MoveEnd {
    Done,
    /// The store's error text, when it gave one.
    Failed(Option<String>),
    /// A cancelled Steam move, or a store's move that GameLib's exit ended: only the terminal status is sent.
    Aborted,
}

/// Why the shape guard refuses `path`, in the words the TypeScript threw, `None` when it passes.
fn rejection(path: &str, flavour: Flavour) -> Option<&'static str> {
    if is_plausible_absolute_path(path, flavour) {
        return None;
    }
    if path.contains('\0') {
        return Some("contains a NUL byte");
    }
    if path.trim().is_empty() {
        return Some("empty");
    }
    // Absolute without its `..` segments: the segments were the fault. A relative path is said to be relative first.
    let without_dots = path
        .replace('\\', "/")
        .split('/')
        .filter(|segment| *segment != "..")
        .collect::<Vec<_>>()
        .join("/");
    Some(if is_plausible_absolute_path(&without_dots, flavour) {
        "contains a \"..\" segment"
    } else {
        "not absolute"
    })
}

/// One move, from the path guard to the terminal status. `Err` is what the TypeScript threw: a rejected path.
pub fn move_game<P: MovePorts>(request: &MoveRequest, ports: &P) -> Result<(), String> {
    let status = |status: &'static str| {
        ports.send_status(&StatusUpdate {
            app_name: request.app_name.clone(),
            runner: request.runner.as_str(),
            status,
        });
    };
    let log = |level: MoveLevel, message: String| ports.log(&MoveLine { level, message });

    if let Some(reason) = rejection(&request.path, ports.flavour()) {
        log(MoveLevel::Error, REJECTED_LINE.to_string());
        ports.show_dialog(&PATH_REJECTED, None);
        status("done");
        return Err(format!("moveInstall: rejected path ({reason})"));
    }

    status("moving");
    let title = ports.title();
    ports.notify(&title, &MOVING);
    let (app_name, path) = (&request.app_name, &request.path);
    match run_store(request, ports) {
        MoveEnd::Done => {
            ports.notify(&title, &MOVED);
            log(
                MoveLevel::Info,
                format!("Finished moving {app_name} to {path}."),
            );
        }
        MoveEnd::Failed(error) => {
            ports.notify(&title, &MOVE_FAILED);
            let said = error.as_deref().unwrap_or("undefined");
            log(
                MoveLevel::Error,
                format!("Error while moving {app_name} to {path}: {said} "),
            );
            ports.show_dialog(&MOVE_ERROR, error.as_deref());
        }
        MoveEnd::Aborted => {}
    }
    status("done");
    Ok(())
}

/// The router's part: the store's move, with the arguments that store's op takes. The census goes into the object argument
/// (the first of Epic's, the third of GOG's and Amazon's); Epic's crate builds its own protected roots.
fn run_store<P: MovePorts>(request: &MoveRequest, ports: &P) -> MoveEnd {
    let (app_name, path) = (&request.app_name, &request.path);
    let guarded = |op: &'static str| {
        let removal = json!({ "protectedRoots": ports.protected_roots() });
        run_op(ports, op, vec![json!(app_name), json!(path), removal])
    };
    match request.runner {
        Runner::Legendary => run_op(
            ports,
            "legendary_move_install",
            vec![json!({ "appName": app_name, "newInstallPath": path })],
        ),
        Runner::Gog => guarded("gog_move_install"),
        Runner::Nile => guarded("nile_move_install"),
        Runner::Sideload => {
            ports.log(&MoveLine {
                level: MoveLevel::Warning,
                message: format!(
                    "moveInstall not implemented on Sideload Game Manager. called for ID = {app_name}"
                ),
            });
            MoveEnd::Failed(None)
        }
        Runner::Steam => steam::move_registered(request, ports),
    }
}

/// One store move op and what its answer (`{ status, error? }`) means: as the routers read it, anything they can read
/// that is not `error` is done (no store's move answers `abort`). A call that did not answer, or answered something
/// unreadable, is a failed move and never leaves the game moving (the TypeScript rejected there, `deltas.json`).
fn run_op<P: MovePorts>(ports: &P, op: &'static str, args: Vec<Value>) -> MoveEnd {
    match answer_of(ports, op, args) {
        // The user was asked and chose to quit, so this is no failure to report: the move's record offers to finish it at the
        // next start. What the store answers then depends on what the exit ended first, the op or its copy, so the
        // answer's text does not decide.
        MoveEnd::Failed(error) if ports.exiting() => {
            ports.log(&MoveLine {
                level: MoveLevel::Info,
                message: format!(
                    "The move was stopped because GameLib is closing ({}).",
                    error.as_deref().unwrap_or("no answer")
                ),
            });
            MoveEnd::Aborted
        }
        end => end,
    }
}

/// What the store's move op answered.
fn answer_of<P: MovePorts>(ports: &P, op: &'static str, args: Vec<Value>) -> MoveEnd {
    let reply = match ports.run_move(op, args) {
        Ok(reply) => reply,
        Err(error) => return MoveEnd::Failed(Some(error)),
    };
    let unreadable = || MoveEnd::Failed(Some(format!("{op}:bad-reply")));
    let error = match reply.get("error") {
        None => None,
        Some(Value::String(error)) => Some(error.clone()),
        Some(_) => return unreadable(),
    };
    match reply.get("status").and_then(Value::as_str) {
        Some("done" | "abort") => MoveEnd::Done,
        Some("error") => MoveEnd::Failed(error),
        _ => unreadable(),
    }
}
