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
use gamelib_app::connectivity::ConnectivityStatus;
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
    /// One `gamelib-legendary` op, in process.
    fn legendary_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String>;
    /// Whether the Epic status page says the Epic Games Store is down.
    fn epic_offline(&self) -> Result<bool, String>;
    /// Whether the app is online.
    fn online(&self) -> bool;
    /// `legendary --version` as `<version> <codename>`, or `invalid`.
    fn legendary_version(&self) -> Result<Value, String>;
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

    fn legendary_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String> {
        crate::legendary_dispatch::rpc_legendary_op(op, args)
    }

    fn epic_offline(&self) -> Result<bool, String> {
        crate::launch_dispatch::rpc_launch_epic_service_offline(&[Value::Null])
            .map(|answer| truthy(Some(&answer)))
    }

    fn online(&self) -> bool {
        crate::connectivity_native::owner()
            .is_some_and(|owner| owner.snapshot().status == ConnectivityStatus::Online)
    }

    fn legendary_version(&self) -> Result<Value, String> {
        let ctx = crate::legendary_dispatch::legendary_ctx()
            .ok_or_else(|| "legendary_version:not-ready".to_string())?;
        gamelib_legendary::dispatch_sync(
            "legendary_version",
            &[crate::launch_dispatch::runner_host()],
            ctx,
        )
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

/// `syncSaves`'s decoded request.
struct SyncRequest {
    app_name: String,
    runner: RunnerName,
    /// The sync direction as the runner's op takes it: `""` when left out.
    arg: Value,
    path: String,
}

/// `getLegendaryVersion` takes no argument.
fn parse_version(_args: &[Value]) -> Result<(), String> {
    Err("not implemented".to_string())
}

/// `syncSaves`'s arguments: `[{ arg?, path, appName, runner }]`.
fn parse_sync(_args: &[Value]) -> Result<SyncRequest, String> {
    Err("not implemented".to_string())
}

/// `getAchievements`'s arguments: `[appName, runner, lang?]`.
fn parse_achievements(_args: &[Value]) -> Result<(String, RunnerName, String), String> {
    Err("not implemented".to_string())
}

fn version_reply(_ops: &dyn RunnerOps) -> Result<Value, String> {
    Err("not implemented".to_string())
}

fn sync_reply(_ops: &dyn RunnerOps, _request: &SyncRequest) -> Result<Value, String> {
    Err("not implemented".to_string())
}

fn achievements_reply(
    _ops: &dyn RunnerOps,
    _app_name: &str,
    _runner: RunnerName,
    _lang: &str,
) -> Result<Value, String> {
    Err("not implemented".to_string())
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
    const ACHIEVEMENT_CASES: usize = 8;
    const SYNC_CASES: usize = 16;
    const VERSION_CASES: usize = 13;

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

        fn legendary_op(&self, op: &'static str, args: &[Value]) -> Result<Value, String> {
            self.answer(op, args)
        }

        fn epic_offline(&self) -> Result<bool, String> {
            // The TypeScript passed `[service?]` with no service: one `null` on the wire.
            self.answer("launch_epic_service_offline", &[Value::Null])
                .map(|answer| truthy(Some(&answer)))
        }

        fn online(&self) -> bool {
            self.golden["online"].as_bool().expect("online is recorded")
        }

        /// What the crate's `legendary_version` answers for the recorded probe (the crate replays these through the op).
        fn legendary_version(&self) -> Result<Value, String> {
            self.calls
                .lock()
                .unwrap()
                .push(json!(["legendary_version"]));
            let probe = &self.golden["probe"];
            if probe["throws"] == true {
                return Err("legendary_version:failed".to_string());
            }
            let ran = probe["code"] == 0 && probe["timedOut"] == false;
            let parsed = ran
                .then(|| probe["stdout"].as_str())
                .flatten()
                .and_then(gamelib_legendary::version::parse_version);
            Ok(json!(parsed.unwrap_or_else(|| "invalid".to_string())))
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

    /// Replays every golden of `channel` through `run`, comparing the reply and the calls.
    fn replay(
        channel: &str,
        floor: usize,
        run: impl Fn(&dyn RunnerOps, &[Value]) -> Result<Value, String>,
    ) {
        let cases = goldens(channel);
        assert!(cases.len() >= floor, "{channel}: {} cases", cases.len());
        for (id, golden) in cases {
            let ops = FakeOps::new(&golden);
            let reply = run(&ops, golden["args"].as_array().unwrap());
            // NAMED DELTA (98.1-11): Steam has no save sync, and the sidecar answered a stale Phase 2 sentence.
            let want = if id == "sync-steam-online" {
                Ok(json!(""))
            } else {
                recorded(&golden)
            };
            assert_eq!(reply, want, "{id}");
            assert_eq!(ops.calls(), golden["calls"], "{id}: the calls");
        }
    }

    #[test]
    fn runner_misc_native_version_replays_every_recorded_case() {
        replay("getLegendaryVersion", VERSION_CASES, |ops, args| {
            parse_version(args)?;
            version_reply(ops)
        });
    }

    #[test]
    fn runner_misc_native_sync_saves_replays_every_recorded_case() {
        replay("syncSaves", SYNC_CASES, |ops, args| {
            sync_reply(ops, &parse_sync(args)?)
        });
    }

    #[test]
    fn runner_misc_native_achievements_replays_every_recorded_case() {
        replay("getAchievements", ACHIEVEMENT_CASES, |ops, args| {
            let (app_name, runner, lang) = parse_achievements(args)?;
            achievements_reply(ops, &app_name, runner, &lang)
        });
    }

    /// A reply of the wrong shape is refused, as the router's zod parse refused it.
    #[test]
    fn runner_misc_native_refuses_a_reply_of_the_wrong_shape() {
        let golden = json!({
            "online": true,
            "answers": { "gog_achievements": "none", "gog_sync_saves": null }
        });
        let ops = FakeOps::new(&golden);
        assert_eq!(
            achievements_reply(&ops, "the.game", RunnerName::Gog, "en-US"),
            Err("gog_achievements:bad-reply".to_string())
        );
        let request = SyncRequest {
            app_name: "the.game".to_string(),
            runner: RunnerName::Gog,
            arg: json!(""),
            path: String::new(),
        };
        assert_eq!(
            sync_reply(&ops, &request),
            Err("gog_sync_saves:bad-reply".to_string())
        );
    }
}
