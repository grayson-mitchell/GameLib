//! The compatibility-mark channels (Phase 98.1, 98.1-10): the "Runs for me" record.
//!
//! The replies are pinned by goldens recorded from the TypeScript handlers
//! (`crates/gamelib-app/tests/fixtures/golden/compat/`).

use gamelib_launch::funnel::playtime::RunsForMeIo;
use serde_json::Value;

/// `getRunsForMeMap`: the persisted map with every value outside the three states dropped.
fn runs_for_me_reply(_io: &dyn RunsForMeIo) -> Result<Value, String> {
    Err("getRunsForMeMap: not implemented".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Map};
    use std::path::Path;
    use std::sync::Mutex;

    /// The fewest goldens of one channel the replay accepts, so an emptied folder cannot pass it.
    const GET_CASES: usize = 7;

    /// The store document and the renderer, in memory: `doc` is the file's content without its envelope.
    #[derive(Default)]
    struct FakeIo {
        doc: Mutex<Map<String, Value>>,
        pushes: Mutex<Vec<Value>>,
    }

    impl FakeIo {
        fn seeded(doc: &Value) -> FakeIo {
            FakeIo {
                doc: Mutex::new(doc.as_object().expect("the seed is a document").clone()),
                ..FakeIo::default()
            }
        }

        fn doc(&self) -> Value {
            Value::Object(self.doc.lock().unwrap().clone())
        }

        fn pushes(&self) -> Value {
            Value::Array(self.pushes.lock().unwrap().clone())
        }
    }

    impl RunsForMeIo for FakeIo {
        fn read_games(&self) -> Result<Value, &'static str> {
            Ok(self
                .doc
                .lock()
                .unwrap()
                .get("games")
                .cloned()
                .unwrap_or_else(|| json!({})))
        }

        fn write_games(&self, games: &Value) -> Result<(), &'static str> {
            self.doc
                .lock()
                .unwrap()
                .insert("games".to_string(), games.clone());
            Ok(())
        }

        fn push(&self, games: &Value) -> Result<(), &'static str> {
            self.pushes
                .lock()
                .unwrap()
                .push(json!(["runsForMeChanged", games]));
            Ok(())
        }
    }

    /// Every golden of `channel` as `(id, json)`.
    fn goldens(channel: &str) -> Vec<(String, Value)> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("crates/gamelib-app/tests/fixtures/golden/compat");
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

    #[test]
    fn compat_native_get_runs_for_me_map_replays_every_recorded_case() {
        let cases = goldens("getRunsForMeMap");
        assert!(cases.len() >= GET_CASES, "{} cases", cases.len());
        for (id, golden) in cases {
            let io = FakeIo::seeded(&golden["seed"]);
            assert_eq!(
                runs_for_me_reply(&io),
                Ok(golden["reply"].clone()),
                "{id}"
            );
            assert_eq!(io.doc(), golden["after"], "{id}: the store");
            assert_eq!(io.pushes(), golden["pushes"], "{id}: the pushes");
        }
    }

    #[test]
    fn compat_native_a_stored_value_that_is_not_an_object_or_a_state_answers_nothing() {
        for games in [json!(["auto"]), json!("auto"), json!(7), json!(null)] {
            let io = FakeIo::seeded(&json!({ "games": games }));
            assert_eq!(runs_for_me_reply(&io), Ok(json!({})), "{games}");
        }
        let io = FakeIo::seeded(&json!({ "games": { "a_gog": "AUTO", "b_gog": "auto" } }));
        assert_eq!(runs_for_me_reply(&io), Ok(json!({ "b_gog": "auto" })));
    }
}
