//! The library refresh (Phase 98, 98.2-15): the TypeScript `refreshLibrary` handler as a pure orchestration over a
//! per-runner port, held to goldens recorded from it (`tests/golden_refresh.rs`).
//!
//! The order is the handler's: the Steam refresh trigger is noted first, then either one store is refreshed or every
//! store side by side. One store's failure is the call's error; in the all-runners branch failures are only counted.
//! A refresh that included Steam and reached the end is followed by the Humble ownership recompute, whose failure is
//! only logged.
//!
//! Nothing here starts a thread: the shell's [`RefreshPorts::refresh_together`] runs the stores side by side.

use serde_json::Value;

use crate::uninstall::Runner;

/// The stores in the order the TypeScript manager table held them: the order the all-runners branch starts them in.
pub const RUNNERS: [Runner; 5] = [
    Runner::Sideload,
    Runner::Gog,
    Runner::Legendary,
    Runner::Nile,
    Runner::Steam,
];

/// The runner word that means every store.
const ALL: &str = "all";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warning,
}

/// One log line of a refresh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub level: Level,
    /// The store the line is prefixed with; `None` is the backend's own prefix.
    pub store: Option<Runner>,
    pub message: String,
    /// The failure the line reports.
    pub error: Option<String>,
}

/// Everything a refresh calls.
pub trait RefreshPorts {
    /// Notes the trigger this refresh implies and arms Steam's one-shot logon grant. `runner` and `origin` are the
    /// renderer's own. A note that fails is the port's to log: it never fails a refresh.
    fn note_trigger(&self, runner: Option<&str>, origin: Option<&str>);
    /// One store's library refresh.
    fn refresh(&self, runner: Runner) -> Result<(), String>;
    /// Every one of `runners` side by side; the answers come back in the order given.
    fn refresh_together(&self, runners: &[Runner]) -> Vec<Result<(), String>>;
    /// The Humble ownership recompute.
    fn recompute_humble(&self) -> Result<(), String>;
    fn log(&self, line: &Line);
}

/// A store's reply to its refresh: `{ stdout, stderr }`, both strings. Anything else (no reply, a partial one) is a
/// failed refresh, as it was in the TypeScript. `op` names the call in the error.
pub fn exec_reply(op: &str, exec: Option<&Value>) -> Result<(), String> {
    let text = |key: &str| {
        exec.and_then(|exec| exec.get(key))
            .is_some_and(Value::is_string)
    };
    if text("stdout") && text("stderr") {
        Ok(())
    } else {
        Err(format!("{op} answered a malformed reply"))
    }
}

fn say(
    ports: &dyn RefreshPorts,
    level: Level,
    store: Option<Runner>,
    message: String,
    error: Option<&str>,
) {
    ports.log(&Line {
        level,
        store,
        message,
        error: error.map(str::to_string),
    });
}

/// Runs one refresh. No runner (absent or `null`) and `all` mean every store and never fail; a single runner must be
/// one of the five store names, matched exactly, and its failure is the error.
pub fn refresh(
    runner: Option<&str>,
    origin: Option<&str>,
    ports: &dyn RefreshPorts,
) -> Result<(), String> {
    ports.note_trigger(runner, origin);
    match runner {
        Some(word) if word != ALL => refresh_one(word, ports),
        _ => {
            refresh_all(ports);
            Ok(())
        }
    }
}

fn refresh_one(word: &str, ports: &dyn RefreshPorts) -> Result<(), String> {
    let Some(runner) = Runner::parse(word) else {
        say(
            ports,
            Level::Warning,
            None,
            format!("refreshLibrary failed runner={word}: unknown runner"),
            None,
        );
        return Err(format!("refreshLibrary: unknown runner '{word}'"));
    };
    let store = Some(runner);
    if let Err(error) = ports.refresh(runner) {
        say(
            ports,
            Level::Warning,
            store,
            format!("refreshLibrary failed runner={word}:"),
            Some(&error),
        );
        return Err(error);
    }
    say(
        ports,
        Level::Info,
        store,
        format!("refreshLibrary complete runner={word} managers=1"),
        None,
    );
    if runner == Runner::Steam {
        recompute_humble(ports);
    }
    Ok(())
}

fn refresh_all(ports: &dyn RefreshPorts) {
    let results = ports.refresh_together(&RUNNERS);
    let failed = results.iter().filter(|result| result.is_err()).count();
    if failed > 0 {
        say(
            ports,
            Level::Warning,
            None,
            format!(
                "refreshLibrary: {failed}/{} manager(s) failed during runner=all refresh",
                RUNNERS.len()
            ),
            None,
        );
    }
    say(
        ports,
        Level::Info,
        None,
        format!(
            "refreshLibrary complete runner=all managers={}",
            RUNNERS.len()
        ),
        None,
    );
    recompute_humble(ports);
}

fn recompute_humble(ports: &dyn RefreshPorts) {
    if let Err(error) = ports.recompute_humble() {
        say(
            ports,
            Level::Warning,
            None,
            "Humble ownership recompute after Steam refresh failed:".to_string(),
            Some(&error),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn refresh_exec_reply_wants_both_strings() {
        let ok = json!({ "stdout": "3 games synced", "stderr": "" });
        assert_eq!(exec_reply("gog_refresh", Some(&ok)), Ok(()));
        for bad in [
            None,
            Some(json!(null)),
            Some(json!({})),
            Some(json!({ "stdout": "" })),
            Some(json!({ "stdout": 1, "stderr": "" })),
            Some(json!({ "stdout": "", "stderr": null })),
        ] {
            assert_eq!(
                exec_reply("gog_refresh", bad.as_ref()),
                Err("gog_refresh answered a malformed reply".to_string()),
                "{bad:?}"
            );
        }
    }
}
