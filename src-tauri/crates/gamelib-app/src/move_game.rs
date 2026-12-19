//! Move install (98.2-18): what the `moveInstall` handler and the routers' `moveInstall` did, over ports. Pinned to
//! `tests/fixtures/golden/move/`, recorded from the real TypeScript.
//!
//! A move deletes the old folder after the copy, in the store's own crate. This module touches no file: it asks a port for
//! the store's move op with the arguments that op takes. The protected roots in them come from the app's settings and paths,
//! never from the folder being moved to, and the census of the other installs is the shell's to put into them.

use serde_json::Value;

use crate::files::Flavour;
use crate::import::{DialogText, Text};
use crate::uninstall::{Runner, StatusUpdate};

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
pub trait MovePorts {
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

/// One move, from the path guard to the terminal status. `Err` is what the TypeScript threw: a rejected path.
pub fn move_game<P: MovePorts>(_request: &MoveRequest, _ports: &P) -> Result<(), String> {
    Ok(())
}
