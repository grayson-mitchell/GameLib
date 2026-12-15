//! Stand-ins for the four ports a bottled Play reads (96.3-02): the Steam bottle's config row, the library's install
//! path, the global settings and the CrossOver locator. The replay (`golden_bottled_launch`), the two-kinds proof
//! (`two_sessions`) and the quit proof (`shutdown_bottled`) build their `BottledCtx` from these.
//!
//! Nothing here reads a path or spawns a process, and nothing derives `Debug` (T-28-04).
#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_steambridge::bottled::{
    BottleConfig, BottledLibrary, CrossoverLocator, GlobalSettings,
};
use serde_json::Value;

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The Steam bottle row, backed by a map. Every write is kept in order, so a test sees what a Play persisted.
#[derive(Default)]
pub struct Row {
    values: Mutex<HashMap<String, Value>>,
    sets: Mutex<Vec<String>>,
}

impl Row {
    pub fn new(pairs: impl IntoIterator<Item = (String, Value)>) -> Arc<Row> {
        let row = Row::default();
        locked(&row.values).extend(pairs);
        Arc::new(row)
    }

    /// The keys written since the row was made, in order.
    pub fn sets(&self) -> Vec<String> {
        locked(&self.sets).clone()
    }
}

impl BottleConfig for Row {
    fn get(&self, key: &str) -> Option<Value> {
        locked(&self.values).get(key).cloned()
    }

    fn set(&self, key: &str, value: Value) -> Result<(), String> {
        locked(&self.sets).push(key.to_string());
        locked(&self.values).insert(key.to_string(), value);
        Ok(())
    }
}

/// A library that knows one install path for every app.
pub struct Library(pub Option<String>);

impl BottledLibrary for Library {
    fn install_path(&self, _app_id: &str) -> Option<String> {
        self.0.clone()
    }
}

/// The global settings object.
pub struct Global(pub Value);

impl GlobalSettings for Global {
    fn settings(&self) -> Value {
        self.0.clone()
    }
}

/// A CrossOver locator that finds nothing.
pub struct NoCrossover;

impl CrossoverLocator for NoCrossover {
    fn wine(&self, _hints: &[String]) -> Option<Value> {
        None
    }
}
