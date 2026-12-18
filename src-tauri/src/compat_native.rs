//! The compatibility-mark channels (Phase 98.1, 98.1-10): the "Runs for me" record.
//!
//! The replies are pinned by goldens recorded from the TypeScript handlers
//! (`crates/gamelib-app/tests/fixtures/golden/compat/`). The record itself (its store, its three states and the
//! `runsForMeChanged` push) is `gamelib-launch`'s `funnel::playtime`, which the game launch writes too.
//!
//! **Rust shutdown contract.** Nothing here spawns a process or starts a timer. A channel's work runs on a plain
//! thread ([`on_plain_thread`]) holding a `gamelib_core::shutdown::global()` `Registrant` for exactly that long.

use crate::native_router::{invalid_args, on_plain_thread, NativeCtx, NativeFuture};
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::funnel::playtime::{
    runs_for_me_map, CtxRunsForMe, RunsForMeIo, RunsForMeState,
};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The renderer reply shape of the record: `{ <appName>_<runner>: state }`.
fn map_reply(map: &BTreeMap<String, RunsForMeState>) -> Value {
    let mut out = Map::new();
    for (key, state) in map {
        out.insert(key.clone(), Value::from(state.as_str()));
    }
    Value::Object(out)
}

/// `getRunsForMeMap`: the persisted map with every value outside the three states dropped.
fn runs_for_me_reply(io: &dyn RunsForMeIo) -> Result<Value, String> {
    let games = io
        .read_games()
        .map_err(|why| format!("getRunsForMeMap: {why}"))?;
    Ok(map_reply(&runs_for_me_map(&games)))
}

/// The installed launch context, which owns the record's store and the renderer emitter.
fn launch_context(channel: &str) -> Result<Arc<LaunchCtx>, String> {
    crate::launch_dispatch::launch_ctx()
        .cloned()
        .ok_or_else(|| format!("{channel}:not-ready"))
}

/// Runs `work` on a plain thread, holding a shutdown registrant for exactly as long as it runs.
async fn held<T: Send + 'static>(
    name: &'static str,
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let registrant = gamelib_core::shutdown::global().register(name);
    let answer = on_plain_thread(name, work).await;
    drop(registrant);
    answer?
}

/// The refusal of a channel that takes no argument and got one.
fn no_args(channel: &str, args: &[Value]) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(invalid_args(channel, &["(args)"], &["too_big"]))
    }
}

/// `getRunsForMeMap` (invoke): the "Runs for me" marks.
pub(crate) fn get_runs_for_me_map(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        no_args("getRunsForMeMap", &args)?;
        let launch = launch_context("getRunsForMeMap")?;
        held("compat-runs-for-me-read", move || {
            runs_for_me_reply(&CtxRunsForMe::new(&launch))
        })
        .await
    })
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
            assert_eq!(runs_for_me_reply(&io), Ok(golden["reply"].clone()), "{id}");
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
