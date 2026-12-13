//! The scripted ports of the bridge launch head (97-07; 97-08 to 97-10 add theirs), answering each call from a recording and
//! recording what Rust asked.
//!
//! [`ReplayKnownFixPorts`] is the `KnownFixPorts` fill a `known_fixes` replay runs the applier over. Every call across
//! the TypeScript-to-Rust boundary (`wine_winetricks_install`, `knownfix_apply_registry`, `knownfix_resolve_overlay_env`,
//! `scan_pe_imported_dlls`) is asserted against the step's next recorded `rust` entry through [`Scripted`] (channel and
//! arguments, in order) and answered with its recorded reply or rejection; a call the recording lacks is a problem that
//! [`Scripted::finish`] reports by channel. The status frames go to the same [`Scripted`] as `emits` and `bus`.
//!
//! The wine commands the applier runs itself (the `runInPrefix` entries, the DLL-override `reg add`) are not `rust`
//! entries in a recording: they are `result.wineCommands`, with the settings they ran under in the rig's reduced form (the
//! wine installation, the bottle, the prefix as `null` when empty, the user's env). The port records each in that shape,
//! and a recording holds no reply for them, so the replay answers from [`WineScript`], which mirrors the `wine:` member
//! of each TypeScript case (the exit code a case scripted; `0` for the rest).
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_core::process::BoxFuture;
use gamelib_engine::sinks::EngineLog;
use gamelib_i18n::Catalog;
use gamelib_steambridge::head::notices::notify_line;
use gamelib_steambridge::head::ports::{KnownFixPorts, NoticePorts, WineRun};
use gamelib_steaminstall::ports::Frontend;
use serde_json::{json, Map, Value};

use crate::common::Scripted;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// An [`EngineLog`] that keeps every line as `(level, line)`, in order.
#[derive(Default)]
pub struct ReplayLog {
    lines: Mutex<Vec<(String, String)>>,
}

impl ReplayLog {
    pub fn new() -> Arc<ReplayLog> {
        Arc::new(ReplayLog::default())
    }

    /// The lines logged since the last take, oldest first.
    pub fn take(&self) -> Vec<(String, String)> {
        std::mem::take(&mut *locked(&self.lines))
    }

    fn push(&self, level: &str, line: &str) {
        locked(&self.lines).push((level.to_string(), line.to_string()));
    }
}

impl EngineLog for ReplayLog {
    fn info(&self, line: &str) {
        self.push("info", line);
    }

    fn warn(&self, line: &str) {
        self.push("warn", line);
    }

    fn error(&self, line: &str) {
        self.push("error", line);
    }
}

/// What a case scripted a wine command to answer (the `wine:` member of the TypeScript case): by the command's parts.
pub type WineScript = Box<dyn Fn(&[String]) -> WineRun + Send + Sync>;

/// A wine command that exits 0 with nothing on stderr.
pub fn wine_ok(_parts: &[String]) -> WineRun {
    WineRun {
        code: Some(0),
        stderr: String::new(),
    }
}

/// The scripted [`KnownFixPorts`] a `known_fixes` replay runs over.
pub struct ReplayKnownFixPorts {
    scripted: Arc<Scripted>,
    wine: WineScript,
    commands: Mutex<Vec<Value>>,
}

impl ReplayKnownFixPorts {
    pub fn new(scripted: Arc<Scripted>, wine: WineScript) -> ReplayKnownFixPorts {
        ReplayKnownFixPorts {
            scripted,
            wine,
            commands: Mutex::new(Vec::new()),
        }
    }

    /// The wine commands run since the last take, in the recording's shape (`<HOME>` is the caller's to normalise).
    pub fn take_wine_commands(&self) -> Vec<Value> {
        std::mem::take(&mut *locked(&self.commands))
    }
}

/// The rig's `reducedSettings`: the wine installation, the bottle, the prefix (`null` when empty) and the user's env.
fn reduced_settings(settings: &Value) -> Value {
    json!({
        "wineVersion": settings["wineVersion"],
        "wineCrossoverBottle": settings["wineCrossoverBottle"],
        "winePrefix": match settings.get("winePrefix").and_then(Value::as_str) {
            Some(prefix) if !prefix.is_empty() => json!(prefix),
            _ => Value::Null,
        },
        "env": settings.get("enviromentOptions").cloned().unwrap_or_else(|| json!([])),
    })
}

impl KnownFixPorts for ReplayKnownFixPorts {
    fn run_wine(
        &self,
        settings: Value,
        command_parts: Vec<String>,
        wait: bool,
    ) -> BoxFuture<Result<WineRun, String>> {
        let run = (self.wine)(&command_parts);
        locked(&self.commands).push(json!({
            "commandParts": command_parts,
            "startFolder": Value::Null,
            "wait": wait,
            "protonVerb": "run",
            "skipPrefixCheckIKnowWhatImDoing": true,
            "gameSettings": reduced_settings(&settings),
        }));
        Box::pin(async move { Ok(run) })
    }

    fn winetricks_install(
        &self,
        settings: Value,
        app_id: String,
        verbs: Vec<String>,
    ) -> BoxFuture<Result<Vec<String>, String>> {
        let reply = self.scripted.take(
            "wine_winetricks_install",
            vec![
                json!({ "runner": "steam", "appName": app_id, "settings": settings }),
                json!(verbs),
            ],
        );
        Box::pin(async move {
            let reply = reply?;
            reply
                .as_array()
                .map(|words| {
                    words
                        .iter()
                        .filter_map(|w| w.as_str().map(str::to_string))
                        .collect()
                })
                .ok_or_else(|| "scripted:wine_winetricks_install:reply-not-a-list".to_string())
        })
    }

    fn apply_registry(
        &self,
        app_id: String,
        label: String,
        settings: Value,
        bottle_dir: Option<PathBuf>,
    ) -> BoxFuture<Result<(), String>> {
        let reply = self.scripted.take(
            "knownfix_apply_registry",
            vec![json!({
                "appId": app_id,
                "label": label,
                "gameSettings": settings,
                "bottleDir": bottle_dir.map(|p| p.to_string_lossy().into_owned()),
            })],
        );
        Box::pin(async move { reply.map(|_| ()) })
    }

    fn resolve_overlay_env(
        &self,
        app_id: String,
        label: String,
        wine_type: Option<String>,
        base_values: BTreeMap<String, String>,
    ) -> BoxFuture<Result<Value, String>> {
        let reply = self.scripted.take(
            "knownfix_resolve_overlay_env",
            vec![json!({
                "appId": app_id,
                "label": label,
                "wineType": wine_type,
                "baseValues": base_values,
            })],
        );
        Box::pin(async move { reply })
    }

    fn pe_imported_dlls(&self, exe: PathBuf) -> BoxFuture<Result<Value, String>> {
        let reply = self.scripted.take(
            "scan_pe_imported_dlls",
            vec![json!({ "exePath": exe.to_string_lossy() })],
        );
        Box::pin(async move { reply })
    }

    fn send_status(&self, payload: Value) {
        Frontend::emit(&*self.scripted, "gameStatusUpdate", payload.clone());
        Frontend::bus(&*self.scripted, "gameStatusUpdate", payload);
    }

    fn process_env(&self, _key: &str) -> Option<String> {
        // The recorder cleared the overlay base keys from its own env: a developer's shell never reaches a recording.
        None
    }
}

/// The scripted [`NoticePorts`] a `notices` replay runs the head's notices over (97-08).
///
/// The copy is the catalogue the replay hands in (the shipped English one, or the empty one whose answer is the inline
/// default); every toast goes to [`Scripted::record_notify`], so its `finish` holds the toasts to the recording, and
/// every line goes to one ordered list, `(level, line)`, the replay holds to `result.logs`.
pub struct ReplayNoticePorts {
    scripted: Arc<Scripted>,
    catalog: Catalog,
    lines: Mutex<Vec<(String, String)>>,
}

impl ReplayNoticePorts {
    pub fn new(scripted: Arc<Scripted>, catalog: Catalog) -> ReplayNoticePorts {
        ReplayNoticePorts {
            scripted,
            catalog,
            lines: Mutex::new(Vec::new()),
        }
    }

    /// The lines logged since the last take, oldest first.
    pub fn take_logs(&self) -> Vec<(String, String)> {
        std::mem::take(&mut *locked(&self.lines))
    }

    fn push(&self, level: &str, line: &str) {
        locked(&self.lines).push((level.to_string(), line.to_string()));
    }
}

impl NoticePorts for ReplayNoticePorts {
    fn copy(&self, key: &str, default: &str, params: &Map<String, Value>) -> String {
        self.catalog.t_unescaped(key, default, params)
    }

    fn info(&self, line: &str) {
        self.push("info", line);
    }

    fn warn(&self, line: &str) {
        self.push("warn", line);
    }

    fn notify(&self, title: &str, body: &str) {
        self.scripted.record_notify(title, body);
        self.push("info", &notify_line(title));
    }
}
