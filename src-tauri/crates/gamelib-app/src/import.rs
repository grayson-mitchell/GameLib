//! Importing a game that is already on disk (98.2-12): the order of the TypeScript `importGame` handler and of the store
//! routers' `importGame`, over ports. The shell adapts it in `import_native.rs`. Pinned to `tests/fixtures/golden/import/`.
//!
//! The order: the path shape guard, the Epic status check (legendary only), the `importing` status, the store's import
//! and what its router did after it, the engine or Wine choice, the imported notification, the `done` status.
//!
//! Three named departures from the TypeScript (`golden/import/deltas.json`): a run that answered an error answers
//! `error` and an aborted one answers `abort` (the TypeScript answered `done` for both), and an aborted legendary import
//! adds no shortcuts.
//!
//! The path and the engine and Wine choices are renderer input. Nothing here puts a path or a title in a log line.

use serde_json::{json, Map, Value};

use crate::files::{is_plausible_absolute_path, Flavour};
use crate::uninstall::{Runner, StatusUpdate};

/// One Import press, as the renderer sends it.
#[derive(Debug, Clone)]
pub struct ImportRequest {
    pub app_name: String,
    pub runner: Runner,
    /// The folder the game is in.
    pub path: String,
    /// The platform word, passed to legendary as sent.
    pub platform: String,
    pub wine_prefix: Option<String>,
    pub wine_version: Option<Value>,
    pub wine_crossover_bottle: Option<String>,
    /// The engine chosen at import (Phase 61 D-17); it replaces the Wine choice when it is writable.
    pub engine_override: Option<String>,
}

/// A translation key and the English text it stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Text {
    pub key: &'static str,
    pub default: &'static str,
}

/// One of the import's `ERROR` dialogs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DialogText {
    pub title: Text,
    pub message: Text,
}

/// The path failed the shape guard.
pub const PATH_REJECTED: DialogText = DialogText {
    title: Text {
        key: "gamelib:installFlows.pathRejectedTitle",
        default: "Can't use that location",
    },
    message: Text {
        key: "gamelib:installFlows.pathRejectedBodyImport",
        default: "GameLib couldn't import from that location. The source has to be a full folder path with no \"..\" steps in it. Pick the game's folder again.",
    },
};

/// Epic's status page reports an outage.
pub const EPIC_OFFLINE: DialogText = DialogText {
    title: Text {
        key: "box.warning.title",
        default: "Warning",
    },
    message: Text {
        key: "box.warning.epic.import",
        default: "Epic Servers are having major outage right now, the game cannot be imported!",
    },
};

/// The game was imported but the engine or Wine choice was not stored. The message takes `title`.
pub const SETTINGS_SAVE_FAILED: DialogText = DialogText {
    title: Text {
        key: "gamelib:installFlows.settingsSaveFailedTitle",
        default: "Settings not saved",
    },
    message: Text {
        key: "gamelib:installFlows.importSettingsSaveFailedMessage",
        default: "GameLib imported {{title}}, but couldn't save the engine or Wine choice you made for it. Check the game's settings before you play. The log has the details.",
    },
};

/// The notification of an import that failed or was aborted.
pub const IMPORT_FAILED: Text = Text {
    key: "notify.import.failed",
    default: "Importing Failed",
};

/// The notification of an import that worked.
pub const IMPORTED: Text = Text {
    key: "notify.install.imported",
    default: "Game Imported",
};

/// What a rejected path answers: a fixed text, never the path (T-34.6-32).
pub const REJECTED_PATH: &str = "importGame: rejected path";

/// The store's own import, with what it is handed. Sideloaded and Steam games have none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunnerImport<'a> {
    Legendary {
        app_name: &'a str,
        folder_path: &'a str,
        platform: &'a str,
    },
    Gog {
        app_name: &'a str,
        folder_path: &'a str,
    },
    Nile {
        app_name: &'a str,
        folder_path: &'a str,
    },
}

/// Everything an import reads and does outside this module, for the one game being imported.
pub trait ImportPorts {
    /// The path rules of the host.
    fn flavour(&self) -> Flavour;
    /// The game's display title, never empty (`resolveGameTitle`).
    fn title(&self) -> String;
    /// Whether Epic's status page reports an outage.
    fn epic_offline(&self) -> Result<bool, String>;
    /// The store's import op; `Err` is a run that never answered.
    fn run_import(&self, call: &RunnerImport<'_>) -> Result<Value, String>;
    /// The download queue, `{ elements, .. }`.
    fn queue_info(&self) -> Result<Value, String>;
    /// Hands one element to the download queue.
    fn enqueue(&self, element: &Value) -> Result<(), String>;
    /// Adds the store's shortcuts for the game. A failure is the port's to report; it never fails the import.
    fn add_shortcuts(&self);
    /// The settings an engine choice stores (`importEngineSettings`), `None` when the id is not writable or absent.
    fn engine_settings(&self, request: &ImportRequest) -> Option<Map<String, Value>>;
    /// Merges `config`, and nothing else, into the game's stored settings.
    fn write_settings(&self, config: &Map<String, Value>) -> Result<(), String>;
    fn send_status(&self, update: &StatusUpdate);
    /// An `ERROR` dialog; `title_param` is the message's `{{title}}`.
    fn show_dialog(&self, dialog: &DialogText, title_param: Option<&str>);
    fn notify(&self, title: &str, body: &Text);
    /// One warning line of fixed words.
    fn warn(&self, line: &str);
}

/// How an import that reached its store ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Imported {
    Done,
    Error,
    Abort,
}

impl Imported {
    /// The channel's answer, `{ "status": .. }`.
    pub fn reply(self) -> Value {
        let status = match self {
            Imported::Done => "done",
            Imported::Error => "error",
            Imported::Abort => "abort",
        };
        json!({ "status": status })
    }
}

/// What a store's import op answered, read as the routers read it.
#[derive(Debug, Default)]
struct Answer {
    abort: bool,
    error: bool,
    /// GOG only: the redistributables update to queue.
    redist: Option<Value>,
}

/// The app name a queue element is keyed on.
fn queued_app(element: &Value) -> Option<&str> {
    element.get("params")?.get("appName")?.as_str()
}

/// `execAnswer`: string `stdout` and `stderr`, an optional string `error`, an optional boolean `abort`, and for GOG an
/// optional queue element. `None` is an answer the router would have refused.
fn read_answer(reply: &Value, gog: bool) -> Option<Answer> {
    let map = reply.as_object()?;
    map.get("stdout")?.as_str()?;
    map.get("stderr")?.as_str()?;
    let error = match map.get("error") {
        None => false,
        Some(error) => !error.as_str()?.is_empty(),
    };
    let abort = match map.get("abort") {
        None => false,
        Some(abort) => abort.as_bool()?,
    };
    let redist = match map.get("redistQueue") {
        Some(element) if gog && !element.is_null() => {
            queued_app(element)?;
            Some(element.clone())
        }
        _ => None,
    };
    Some(Answer {
        abort,
        error,
        redist,
    })
}

/// Hands the redistributables update to the queue unless the queue already holds one for that app (`queueRedist`).
fn queue_redist<P: ImportPorts>(ports: &P, element: &Value) {
    let queued = ports.queue_info().and_then(|info| {
        let app = queued_app(element);
        let held = info
            .get("elements")
            .and_then(Value::as_array)
            .ok_or_else(|| "queue:unreadable".to_string())?
            .iter()
            .any(|other| queued_app(other) == app);
        match held {
            true => Ok(()),
            false => ports.enqueue(element),
        }
    });
    if queued.is_err() {
        ports.warn("import: could not queue the redistributables update");
    }
}

/// The store's import and what its router did after it. `Err` is a run that never answered or answered something unreadable.
fn run_store<P: ImportPorts>(request: &ImportRequest, ports: &P) -> Result<Answer, String> {
    let (app_name, folder_path) = (request.app_name.as_str(), request.path.as_str());
    let call = match request.runner {
        Runner::Legendary => RunnerImport::Legendary {
            app_name,
            folder_path,
            platform: &request.platform,
        },
        Runner::Gog => RunnerImport::Gog {
            app_name,
            folder_path,
        },
        Runner::Nile => RunnerImport::Nile {
            app_name,
            folder_path,
        },
        // Their routers answer a clean run and do nothing.
        Runner::Sideload | Runner::Steam => return Ok(Answer::default()),
    };
    let reply = ports.run_import(&call)?;
    let answer = read_answer(&reply, request.runner == Runner::Gog)
        .ok_or_else(|| "import:unreadable-answer".to_string())?;
    if !answer.abort && !answer.error {
        if let Some(element) = &answer.redist {
            queue_redist(ports, element);
        }
        ports.add_shortcuts();
    }
    Ok(answer)
}

/// The settings the import stores: the engine choice when there is one, else the Wine choice when both the prefix and the
/// version were sent. Only those keys (D-981-01).
fn chosen_settings<P: ImportPorts>(
    request: &ImportRequest,
    ports: &P,
) -> Option<Map<String, Value>> {
    if let Some(engine) = ports.engine_settings(request) {
        return Some(engine);
    }
    let prefix = request.wine_prefix.as_deref().filter(|p| !p.is_empty())?;
    let version = request.wine_version.as_ref().filter(|v| !v.is_null())?;
    let mut chosen = Map::new();
    chosen.insert("winePrefix".to_string(), json!(prefix));
    chosen.insert("wineVersion".to_string(), version.clone());
    if let Some(bottle) = &request.wine_crossover_bottle {
        chosen.insert("wineCrossoverBottle".to_string(), json!(bottle));
    }
    Some(chosen)
}

/// Imports the game `request` names. `Err` is what the TypeScript threw: a rejected path, or an Epic status check that
/// could not be made.
pub fn import<P: ImportPorts>(request: &ImportRequest, ports: &P) -> Result<Imported, String> {
    let status = |status: &'static str| {
        ports.send_status(&StatusUpdate {
            app_name: request.app_name.clone(),
            runner: request.runner.as_str(),
            status,
        });
    };
    if !is_plausible_absolute_path(&request.path, ports.flavour()) {
        ports.warn("import: rejected a path that is not a plausible absolute filesystem path");
        ports.show_dialog(&PATH_REJECTED, None);
        status("done");
        return Err(REJECTED_PATH.to_string());
    }
    if request.runner == Runner::Legendary && ports.epic_offline()? {
        ports.show_dialog(&EPIC_OFFLINE, None);
        return Ok(Imported::Error);
    }

    let title = ports.title();
    status("importing");
    let failed = |answered: Imported| {
        ports.notify(&title, &IMPORT_FAILED);
        status("done");
        Ok(answered)
    };
    match run_store(request, ports) {
        Ok(answer) if answer.abort => return failed(Imported::Abort),
        Ok(answer) if answer.error => return failed(Imported::Error),
        Ok(_) => {}
        Err(_) => {
            ports.warn("import: the store's import did not answer");
            return failed(Imported::Error);
        }
    }

    let mut imported = Imported::Done;
    if let Some(chosen) = chosen_settings(request, ports) {
        if ports.write_settings(&chosen).is_err() {
            // The game is imported either way; the lost choice is shown and answered as an error (98.1 WR-01).
            ports.warn("import: the settings write failed");
            ports.show_dialog(&SETTINGS_SAVE_FAILED, Some(&title));
            imported = Imported::Error;
        }
    }
    ports.notify(&title, &IMPORTED);
    status("done");
    Ok(imported)
}
