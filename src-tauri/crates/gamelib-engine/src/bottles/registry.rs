//! The session-scoped engine registry (Phase 59, D-07, ported from `engineRegistry.ts`).
//!
//! The engine chosen for a title lives only in this in-memory map: set per launch by the launch path,
//! cleared when the game stops, on the launch deadline path and on the launch-error path. Nothing is
//! persisted, so falling back is never stored state. The map is empty at construction.
//!
//! Each real set and each real clear writes one info line through the log it is given
//! (`Engine: <key> uses <label>`, `Engine: <key> selection cleared (was <label>)`); a refused set and a
//! clear of nothing write nothing. The line carries only the key and the fixed [`EngineSelection::log_label`]
//! text (engine kind, name, version, build, reason), never a path, URL, query or token (the `sinks.rs`
//! rule). The TS registry logged no clear, so a replay of a TS registry op passes no log.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use crate::engines::NonCrossoverEngine;
use crate::key::is_engine_key;
use crate::sinks::EngineLog;

/// The engine a launch uses (`EngineSelection`): CrossOver, a pinned fallback engine or a Wine Manager
/// build. A non-CrossOver selection carries the engine's binaries and its DXVK, if any.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum EngineSelection {
    #[serde(rename_all = "camelCase")]
    Crossover {
        reason: String,
        crossover_build: Option<String>,
        bin_dir: String,
    },
    #[serde(rename_all = "camelCase")]
    Pinned {
        pin_id: String,
        reason: String,
        #[serde(flatten)]
        engine: NonCrossoverEngine,
    },
    #[serde(rename_all = "camelCase")]
    WineManager {
        manager_version: String,
        reason: String,
        #[serde(flatten)]
        engine: NonCrossoverEngine,
    },
}

impl EngineSelection {
    /// The binaries of a non-CrossOver selection (`isNonCrossover`).
    pub fn engine(&self) -> Option<&NonCrossoverEngine> {
        match self {
            EngineSelection::Crossover { .. } => None,
            EngineSelection::Pinned { engine, .. }
            | EngineSelection::WineManager { engine, .. } => Some(engine),
        }
    }

    /// `engineLogLabel`: the exact engine and version launch-log line (D-14).
    pub fn log_label(&self) -> String {
        match self {
            EngineSelection::Crossover {
                reason,
                crossover_build,
                ..
            } => format!(
                "engine=crossover build={} reason={reason}",
                crossover_build.as_deref().unwrap_or("unknown")
            ),
            EngineSelection::Pinned { reason, engine, .. } => format!(
                "engine=pinned name=\"{}\" version={} reason={reason}",
                engine.label, engine.version
            ),
            EngineSelection::WineManager { reason, engine, .. } => format!(
                "engine=wine-manager name=\"{}\" version={} reason={reason}",
                engine.label, engine.version
            ),
        }
    }
}

/// Called with the key and its new selection (`None`: cleared) whenever the registry changes on its own,
/// that is through [`Registry::set_engine_selection`] or [`Registry::clear_engine_selection`] and not
/// through a `quiet` variant. The shell no longer wires it to a frame (the `engineSelectionChanged` frame was retired in 97.3-16).
pub type ChangeHook = Arc<dyn Fn(&str, Option<&EngineSelection>) + Send + Sync>;

/// The selection of every running title, by engine key.
#[derive(Default)]
pub struct Registry {
    selections: Mutex<HashMap<String, EngineSelection>>,
    hook: Mutex<Option<ChangeHook>>,
}

impl std::fmt::Debug for Registry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registry").finish_non_exhaustive()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Registry {
    pub fn new() -> Registry {
        Registry::default()
    }

    /// Installs (or removes) the change hook the notifying setters call.
    pub fn set_change_hook(&self, hook: Option<ChangeHook>) {
        *lock(&self.hook) = hook;
    }

    fn notify(&self, key: &str, selection: Option<&EngineSelection>) {
        let hook = lock(&self.hook).clone();
        if let Some(hook) = hook {
            hook(key, selection);
        }
    }

    /// `setEngineSelection`: false, storing nothing, for a key that is not an engine key and for a
    /// non-CrossOver selection whose Wine or wineserver is not on disk. A later set replaces the
    /// earlier one. The stored value is the caller's own (an owned copy, as the TS made one). A change
    /// the registry makes on its own tells the change hook; a TS-initiated op uses
    /// [`Registry::set_engine_selection_quiet`], whose reply already carries the selection.
    pub fn set_engine_selection(
        &self,
        log: Option<&dyn EngineLog>,
        key: &str,
        selection: EngineSelection,
    ) -> bool {
        let stored = self.set_engine_selection_quiet(log, key, selection.clone());
        if stored {
            self.notify(key, Some(&selection));
        }
        stored
    }

    /// [`Registry::set_engine_selection`] without telling the change hook.
    pub fn set_engine_selection_quiet(
        &self,
        log: Option<&dyn EngineLog>,
        key: &str,
        selection: EngineSelection,
    ) -> bool {
        if !is_engine_key(key) {
            return false;
        }
        if let Some(engine) = selection.engine() {
            if !Path::new(&engine.wine_bin).exists() || !Path::new(&engine.wineserver_bin).exists()
            {
                return false;
            }
        }
        if let Some(log) = log {
            log.info(&format!("Engine: {key} uses {}", selection.log_label()));
        }
        lock(&self.selections).insert(key.to_string(), selection);
        true
    }

    /// `getEngineSelection`.
    pub fn get_engine_selection(&self, key: &str) -> Option<EngineSelection> {
        lock(&self.selections).get(key).cloned()
    }

    /// `clearEngineSelection`: harmless for a key that has none. Tells the change hook when a selection
    /// was removed, and writes the one clear line (see
    /// [`Registry::clear_engine_selection_quiet`]) through `log`.
    pub fn clear_engine_selection(&self, log: Option<&dyn EngineLog>, key: &str) {
        if self.clear_engine_selection_quiet(log, key) {
            self.notify(key, None);
        }
    }

    /// [`Registry::clear_engine_selection`] without telling the change hook; true when a selection
    /// was removed. A real removal writes one info line through `log`,
    /// `Engine: <key> selection cleared (was <label>)`, where the label is the removed selection's
    /// [`EngineSelection::log_label`]. A clear of a key with no selection writes nothing, and a clear
    /// given no log still removes. The TS registry logged no clear, so a replay of a TS registry op
    /// passes `None` (quick 261128-acl: the line makes a Stop's clear observable live).
    pub fn clear_engine_selection_quiet(&self, log: Option<&dyn EngineLog>, key: &str) -> bool {
        // The map guard is a temporary of this statement: it is dropped before the log is written.
        let removed = lock(&self.selections).remove(key);
        match removed {
            Some(selection) => {
                if let Some(log) = log {
                    log.info(&format!(
                        "Engine: {key} selection cleared (was {})",
                        selection.log_label()
                    ));
                }
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::RecordingLog;
    use serde_json::json;

    #[test]
    fn a_crossover_selection_needs_no_binaries_and_round_trips_through_json() {
        let registry = Registry::new();
        let selection: EngineSelection = serde_json::from_value(json!({
            "kind": "crossover", "reason": "cx-healthy", "crossoverBuild": "26.3", "binDir": "/cx/bin"
        }))
        .unwrap();
        assert!(registry.set_engine_selection(None, "620", selection.clone()));
        assert_eq!(
            registry.get_engine_selection("620"),
            Some(selection.clone())
        );
        assert_eq!(
            serde_json::to_value(&selection).unwrap(),
            json!({"kind": "crossover", "reason": "cx-healthy", "crossoverBuild": "26.3", "binDir": "/cx/bin"})
        );
        registry.clear_engine_selection(None, "620");
        registry.clear_engine_selection(None, "620");
        assert_eq!(registry.get_engine_selection("620"), None);
    }

    fn healthy_crossover() -> EngineSelection {
        EngineSelection::Crossover {
            reason: "cx-healthy".into(),
            crossover_build: None,
            bin_dir: "/b".into(),
        }
    }

    const CROSSOVER_LABEL: &str = "engine=crossover build=unknown reason=cx-healthy";

    #[test]
    fn an_accepted_set_writes_one_line_and_a_refused_one_writes_nothing() {
        let registry = Registry::new();
        let log = RecordingLog::new();
        assert!(registry.set_engine_selection_quiet(Some(&log), "620", healthy_crossover()));
        assert_eq!(
            log.lines(),
            [("info", format!("Engine: 620 uses {CROSSOVER_LABEL}"))]
        );
        let refused = RecordingLog::new();
        assert!(!registry.set_engine_selection_quiet(Some(&refused), "abc", healthy_crossover()));
        let pinned: EngineSelection = serde_json::from_value(json!({
            "kind": "pinned", "pinId": "p", "reason": "cx-missing",
            "wineBin": "/no/such/wine", "wineserverBin": "/no/such/wineserver",
            "label": "x", "version": "1", "dxvk": null
        }))
        .unwrap();
        assert!(!registry.set_engine_selection_quiet(Some(&refused), "gog:1", pinned));
        assert_eq!(refused.lines(), [], "a refused set writes nothing");
    }

    #[test]
    fn a_real_clear_writes_one_line_and_a_clear_of_nothing_writes_none() {
        let registry = Registry::new();
        assert!(registry.set_engine_selection_quiet(None, "620", healthy_crossover()));
        let log = RecordingLog::new();
        assert!(registry.clear_engine_selection_quiet(Some(&log), "620"));
        assert_eq!(
            log.lines(),
            [(
                "info",
                format!("Engine: 620 selection cleared (was {CROSSOVER_LABEL})")
            )]
        );
        assert!(!registry.clear_engine_selection_quiet(Some(&log), "620"));
        assert_eq!(log.lines().len(), 1, "a clear of nothing writes nothing");
    }

    #[test]
    fn a_clear_given_no_log_still_removes() {
        let registry = Registry::new();
        assert!(registry.set_engine_selection_quiet(None, "620", healthy_crossover()));
        assert!(registry.clear_engine_selection_quiet(None, "620"));
        assert_eq!(registry.get_engine_selection("620"), None);
    }

    #[test]
    fn the_notifying_clear_writes_the_same_one_line_and_tells_the_hook_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let count = Arc::new(AtomicUsize::new(0));
        let registry = Registry::new();
        {
            let count = Arc::clone(&count);
            registry.set_change_hook(Some(Arc::new(move |_, _| {
                count.fetch_add(1, Ordering::SeqCst);
            })));
        }
        assert!(registry.set_engine_selection_quiet(None, "620", healthy_crossover()));
        let log = RecordingLog::new();
        registry.clear_engine_selection(Some(&log), "620");
        registry.clear_engine_selection(Some(&log), "620");
        assert_eq!(
            log.lines(),
            [(
                "info",
                format!("Engine: 620 selection cleared (was {CROSSOVER_LABEL})")
            )]
        );
        assert_eq!(count.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn clearing_a_pinned_selection_names_its_engine_in_the_line() {
        let home = gamelib_testutil::FakeHome::new("registry-pinned-");
        let wine = home.root().join("wine");
        let wineserver = home.root().join("wineserver");
        std::fs::write(&wine, b"").unwrap();
        std::fs::write(&wineserver, b"").unwrap();
        let pinned: EngineSelection = serde_json::from_value(json!({
            "kind": "pinned", "pinId": "p", "reason": "cx-missing",
            "wineBin": wine.to_string_lossy(), "wineserverBin": wineserver.to_string_lossy(),
            "label": "Pinned", "version": "11.20", "dxvk": null
        }))
        .unwrap();
        let registry = Registry::new();
        assert!(registry.set_engine_selection_quiet(None, "206060", pinned));
        let log = RecordingLog::new();
        assert!(registry.clear_engine_selection_quiet(Some(&log), "206060"));
        assert_eq!(
            log.lines(),
            [(
                "info",
                "Engine: 206060 selection cleared (was engine=pinned name=\"Pinned\" version=11.20 reason=cx-missing)"
                    .to_string()
            )]
        );
    }

    #[test]
    fn a_pinned_selection_reads_its_engine_fields_flat_and_labels_itself() {
        let selection: EngineSelection = serde_json::from_value(json!({
            "kind": "pinned", "pinId": "p", "reason": "cx-missing", "wineBin": "/w", "wineserverBin": "/ws",
            "label": "Pinned", "version": "11.20", "dxvk": null
        }))
        .unwrap();
        assert_eq!(
            selection.log_label(),
            "engine=pinned name=\"Pinned\" version=11.20 reason=cx-missing"
        );
        let back = serde_json::to_value(&selection).unwrap();
        assert_eq!(back["dxvk"], serde_json::Value::Null);
        assert_eq!(back["pinId"], "p");
    }

    #[test]
    fn a_bad_key_and_missing_binaries_are_refused() {
        let registry = Registry::new();
        let crossover = EngineSelection::Crossover {
            reason: "cx-healthy".into(),
            crossover_build: None,
            bin_dir: "/b".into(),
        };
        assert!(!registry.set_engine_selection(None, "abc", crossover.clone()));
        assert!(!registry.set_engine_selection(None, "steam:620", crossover));
        let pinned: EngineSelection = serde_json::from_value(json!({
            "kind": "pinned", "pinId": "p", "reason": "cx-missing",
            "wineBin": "/no/such/wine", "wineserverBin": "/no/such/wineserver",
            "label": "x", "version": "1", "dxvk": null
        }))
        .unwrap();
        assert!(!registry.set_engine_selection(None, "gog:1", pinned));
        assert_eq!(registry.get_engine_selection("gog:1"), None);
    }

    #[test]
    fn the_change_hook_hears_a_notifying_change_and_not_a_quiet_one() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let heard = Arc::new(Mutex::new(Vec::<(String, bool)>::new()));
        let count = Arc::new(AtomicUsize::new(0));
        let registry = Registry::new();
        {
            let heard = Arc::clone(&heard);
            let count = Arc::clone(&count);
            registry.set_change_hook(Some(Arc::new(move |key, selection| {
                count.fetch_add(1, Ordering::SeqCst);
                lock(&heard).push((key.to_string(), selection.is_some()));
            })));
        }
        let crossover = EngineSelection::Crossover {
            reason: "cx-healthy".into(),
            crossover_build: None,
            bin_dir: "/b".into(),
        };
        assert!(registry.set_engine_selection_quiet(None, "620", crossover.clone()));
        assert!(registry.clear_engine_selection_quiet(None, "620"));
        assert!(!registry.clear_engine_selection_quiet(None, "620"));
        assert_eq!(count.load(Ordering::SeqCst), 0, "quiet changes are silent");
        assert!(registry.set_engine_selection(None, "620", crossover.clone()));
        assert!(!registry.set_engine_selection(None, "abc", crossover));
        registry.clear_engine_selection(None, "620");
        registry.clear_engine_selection(None, "620");
        assert_eq!(
            *lock(&heard),
            [("620".to_string(), true), ("620".to_string(), false)],
            "a refused set and a clear of nothing say nothing"
        );
    }
}
