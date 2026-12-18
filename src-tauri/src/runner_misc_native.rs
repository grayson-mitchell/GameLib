//! The runner channels (Phase 98.1, 98.1-11): a title's playtime on its store's servers.
//!
//! The replies are pinned by goldens recorded from the TypeScript handlers
//! (`crates/gamelib-app/tests/fixtures/golden/runner_misc/`).
//!
//! **Rust shutdown contract.** A channel's work runs on a plain thread holding a `gamelib_core::shutdown::global()`
//! `Registrant` for exactly that long (the ops refuse a tokio context). Nothing here spawns a process itself or starts
//! a timer.

use crate::compat_native::held;
use crate::gog_native::check_text;
use crate::native_router::{invalid_args, NativeCtx, NativeFuture};
use crate::settings_native::settings_barrier;
use gamelib_launch::runner::RunnerName;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::sync::Arc;

/// The longest app name, in UTF-16 units (the retired schema's bound).
const APP_NAME_MAX: usize = 4096;

/// What the runner channels reach outside their own arguments.
pub(crate) trait RunnerOps: Send + Sync {
    /// The global settings over the factory defaults (`config.getSettings()`).
    fn global_settings(&self) -> Result<Map<String, Value>, String>;
    /// One `gamelib-gog` op, in process.
    fn gog_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String>;
}

/// The real reaches: the engine context's settings and the GOG slice.
struct ProdOps;

impl RunnerOps for ProdOps {
    fn global_settings(&self) -> Result<Map<String, Value>, String> {
        let engine = crate::engine_dispatch::engine_ctx()
            .ok_or_else(|| "global-settings:not-ready".to_string())?;
        Ok(gamelib_engine::config::global_settings_merged(
            engine,
            &crate::settings_native::boot_facts(),
        ))
    }

    fn gog_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String> {
        crate::gog_dispatch::rpc_gog_op(op, args)
    }
}

/// A setting as the TypeScript `if` read it: absent, `null`, `false`, `0` and `""` are off.
fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(on)) => *on,
        Some(Value::Number(number)) => number.as_f64() != Some(0.0),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(_) | Value::Object(_)) => true,
    }
}

/// `getPlaytimeFromRunner`: GOG's total for the title, `null` for every other runner and when playtime sync is off.
fn playtime_reply(
    ops: &dyn RunnerOps,
    runner: RunnerName,
    app_name: &str,
) -> Result<Value, String> {
    if truthy(ops.global_settings()?.get("disablePlaytimeSync")) || runner != RunnerName::Gog {
        return Ok(Value::Null);
    }
    let answer = ops.gog_op("gog_playtime_get", &[json!(app_name)])?;
    Ok(if answer.is_number() {
        answer
    } else {
        Value::Null
    })
}

/// A runner argument: one of the five names.
fn parse_runner(channel: &str, path: &str, value: &Value) -> Result<RunnerName, String> {
    if !value.is_string() {
        return Err(invalid_args(channel, &[path], &["invalid_type"]));
    }
    RunnerName::deserialize(value).map_err(|_| invalid_args(channel, &[path], &["invalid_value"]))
}

/// The refusal of a call with the wrong number of arguments.
fn wrong_count(channel: &str, given: usize, wanted: usize) -> String {
    let code = if given > wanted {
        "too_big"
    } else {
        "too_small"
    };
    invalid_args(channel, &["(args)"], &[code])
}

/// `getPlaytimeFromRunner`'s arguments: `[runner, appName]`.
fn parse_playtime(args: &[Value]) -> Result<(RunnerName, String), String> {
    const CHANNEL: &str = "getPlaytimeFromRunner";
    let [runner, app_name] = args else {
        return Err(wrong_count(CHANNEL, args.len(), 2));
    };
    let runner = parse_runner(CHANNEL, "0", runner)?;
    let app_name = check_text(CHANNEL, "1", app_name, 1, APP_NAME_MAX)?;
    Ok((runner, app_name.to_string()))
}

/// `getPlaytimeFromRunner` (invoke): the total played on the store's servers. It reads the settings after every write
/// sent before it.
pub(crate) fn get_playtime_from_runner(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        let (runner, app_name) = parse_playtime(&args)?;
        settings_barrier(&ctx).await?;
        held("runner-playtime", move || {
            playtime_reply(&ProdOps, runner, &app_name)
        })
        .await
    })
}

#[cfg(test)]
mod tests {
    use super::*;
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
            let args = golden["args"].as_array().unwrap();
            let (runner, app_name) = parse_playtime(args).expect(&id);
            assert_eq!(
                playtime_reply(&ops, runner, &app_name),
                recorded(&golden),
                "{id}"
            );
            assert_eq!(ops.calls(), golden["calls"], "{id}: the calls");
        }
    }
}
