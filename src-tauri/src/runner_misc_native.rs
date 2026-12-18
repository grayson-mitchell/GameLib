//! The runner channels (Phase 98.1, 98.1-11): a title's playtime on its store's servers.
//!
//! The replies are pinned by goldens recorded from the TypeScript handlers
//! (`crates/gamelib-app/tests/fixtures/golden/runner_misc/`).

use serde_json::{Map, Value};

/// What the runner channels reach outside their own arguments.
pub(crate) trait RunnerOps: Send + Sync {
    /// The global settings over the factory defaults (`config.getSettings()`).
    fn global_settings(&self) -> Result<Map<String, Value>, String>;
    /// One `gamelib-gog` op, in process.
    fn gog_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String>;
}

/// `getPlaytimeFromRunner`: GOG's total for the title, `null` for every other runner and when playtime sync is off.
fn playtime_reply(_ops: &dyn RunnerOps, _runner: &str, _app_name: &str) -> Result<Value, String> {
    Err("getPlaytimeFromRunner: not implemented".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::Path;
    use std::sync::Mutex;

    /// The fewest goldens of one channel the replay accepts, so an emptied folder cannot pass it.
    const PLAYTIME_CASES: usize = 10;

    /// The scripted side of one golden: its settings and answers, and the calls made.
    struct FakeOps {
        golden: Value,
        calls: Mutex<Vec<Value>>,
    }

    impl FakeOps {
        fn new(golden: &Value) -> FakeOps {
            FakeOps {
                golden: golden.clone(),
                calls: Mutex::new(Vec::new()),
            }
        }

        fn calls(&self) -> Value {
            Value::Array(self.calls.lock().unwrap().clone())
        }

        /// Records the call and answers the golden's answer for `op`: `{ reject }` is a refused call.
        fn answer(&self, op: &str, args: &[Value]) -> Result<Value, String> {
            let mut call = vec![json!(op)];
            call.extend(args.iter().cloned());
            self.calls.lock().unwrap().push(Value::Array(call));
            let answer = self.golden["answers"]
                .get(op)
                .unwrap_or_else(|| panic!("unscripted op {op}"));
            match answer.get("reject").and_then(Value::as_str) {
                Some(why) => Err(why.to_string()),
                None => Ok(answer.clone()),
            }
        }
    }

    impl RunnerOps for FakeOps {
        fn global_settings(&self) -> Result<Map<String, Value>, String> {
            Ok(self.golden["settings"]
                .as_object()
                .expect("the settings are a document")
                .clone())
        }

        fn gog_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String> {
            self.answer(op, args)
        }
    }

    /// Every golden of `channel` as `(id, json)`.
    fn goldens(channel: &str) -> Vec<(String, Value)> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/gamelib-app/tests/fixtures/golden/runner_misc");
        let mut cases: Vec<(String, Value)> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .filter(|path| path.file_stem().is_some_and(|stem| stem != "MANIFEST"))
            .map(|path| {
                let id = path.file_stem().unwrap().to_string_lossy().into_owned();
                let golden: Value =
                    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
                (id, golden)
            })
            .filter(|(_, golden)| golden["channel"] == channel)
            .collect();
        cases.sort_by(|a, b| a.0.cmp(&b.0));
        cases
    }

    /// The reply the golden recorded: its value, or the text the handler rejected with.
    fn recorded(golden: &Value) -> Result<Value, String> {
        match golden.get("error").and_then(Value::as_str) {
            Some(error) => Err(error.to_string()),
            None => Ok(golden["reply"].clone()),
        }
    }

    #[test]
    fn runner_misc_native_playtime_replays_every_recorded_case() {
        let cases = goldens("getPlaytimeFromRunner");
        assert!(cases.len() >= PLAYTIME_CASES, "{} cases", cases.len());
        for (id, golden) in cases {
            let ops = FakeOps::new(&golden);
            let runner = golden["args"][0].as_str().unwrap();
            let app_name = golden["args"][1].as_str().unwrap();
            assert_eq!(
                playtime_reply(&ops, runner, app_name),
                recorded(&golden),
                "{id}"
            );
            assert_eq!(ops.calls(), golden["calls"], "{id}: the calls");
        }
    }
}
