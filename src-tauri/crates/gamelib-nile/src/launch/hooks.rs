//! `NileHooks`: the nile half of the launch funnel's `ManagerHooks` (92.2-19, D-13, D-16, D-17), and the wire layer that answers
//! the shell's `launchManagerCall` frames from it (`launchManagerCallUnion` and `answerFunnelHook`, ported).
//!
//! The funnel asks its store manager for a handful of things (`launch_facts`, `launch`, `game_title`, `force_uninstall`,
//! `sync_saves`, the presence pair, the playtime post and the Wine settings write). This type answers the ones nile has from Rust
//! and adds no logic of its own: the launch is [`super::nile_launch`], the two reads are [`super::game_title`] and
//! [`super::launch_facts`]. The rest keep what the TS answered:
//!
//! - `force_uninstall` drops the game from nile's `installed.json` (`removeFromInstalledConfig`) and answers success;
//! - `sync_saves` is not implemented on the nile manager (Amazon has no cloud saves here): it answers success and does nothing;
//! - `set_presence`, `clear_presence`, `persist_bottle_wine_version` and `update_gog_playtime` have no nile hook: they keep the
//!   trait default (`unavailable`), which the wire answers `false`, as the TS did. `persist_bottle_wine_version` answers `false`
//!   for a malformed wine too (the TS never narrowed it), so the refusal case `refusal--persist-bad-wine` is no refusal;
//! - `wine_settings_write`: the two writes go through the source's [`LaunchSource::set_wine_version`] seam, global first.
//!   The shell implements the seam over the Rust settings writer (98.1-08); its router records the launch's own write-back
//!   itself, without asking a runner's hooks.
//!
//! The crate reads no process fact of its own, so the shell supplies them through [`LaunchSource`], per call. A hook that fails
//! answers the fixed category `failed` (T-88.2-14): no error text crosses into the funnel.
//!
//! **Which hooks are guarded.** A hook that is a short piece of work runs under [`crate::guarded`]: it holds a `Shutdown`
//! registrant for exactly its lifetime and ends with the token. `launch` runs for as long as the game does and is not wrapped:
//! the funnel races the whole launch against the shutdown token, so the future is dropped at the exit and the game, a
//! `SpawnClass::Game` process, does not go with it.

use std::sync::Arc;

use gamelib_core::process::BoxFuture;
use gamelib_launch::funnel::log::{LogHandOffWire, LogTargetWire};
use gamelib_launch::hooks::{
    GlobalFacts, HookError, LaunchFacts as SeamLaunchFacts, LaunchHookArgs, LaunchHookReply,
    ManagerHooks, SyncDirection, SyncSavesArgs, WineSettingsWrite,
};
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::RunnerName;
use serde_json::{json, Map, Value};

use super::{
    game_title, launch_facts, nile_launch, GamelibLaunchSteps, LaunchArguments, LaunchHosts,
    LaunchRequest, LaunchSteps,
};
use crate::ctx::NileCtx;

/// Which settings a `wineVersion` write is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WineScope<'a> {
    /// The global settings (`config.setSetting`).
    Global,
    /// One game's settings (`gameConfigs.get(appName).setSetting`).
    Game(&'a str),
}

/// What the shell knows that a sideload hook may not read for itself.
pub trait LaunchSource: Send + Sync {
    /// The nile context, or `None` before the shell installed it (every hook then answers `unavailable`).
    fn ctx(&self) -> Option<Arc<NileCtx>>;

    /// The process facts a launch runs under (its environment and `PATH`, the prepare step's host and the tool facts), read
    /// now, never held: the environment a launch sees is the one at the launch.
    fn hosts(&self) -> LaunchHosts;

    /// `isCLINoGui`: the process was started with `--no-gui`.
    fn cli_no_gui(&self) -> bool;

    /// The launcher steps one call goes through. Production is [`GamelibLaunchSteps`] over the context; a test answers its own.
    fn steps(&self, ctx: &Arc<NileCtx>, hosts: LaunchHosts) -> Arc<dyn LaunchSteps> {
        Arc::new(GamelibLaunchSteps::new((**ctx).clone(), hosts))
    }

    /// Writes the `wineVersion` setting (the only key `wine_settings_write` ever writes). The shell overrides it with the Rust
    /// settings writer; a source that writes nothing answers `unavailable`.
    fn set_wine_version(&self, _scope: WineScope<'_>, _value: &Value) -> Result<(), HookError> {
        Err(HookError("unavailable"))
    }
}

/// `ManagerHooks` for the nile runner.
pub struct NileHooks {
    source: Arc<dyn LaunchSource>,
}

impl NileHooks {
    pub fn new(source: Arc<dyn LaunchSource>) -> NileHooks {
        NileHooks { source }
    }
}

/// The funnel's `launch` frame as the crate's request: the arguments as the TS passed them, `isCLINoGui`, the log hand-off, the
/// launch option the link carried (an alternative executable nile cannot honour, which the launch warns about) and the runner
/// host.
pub fn launch_request(
    app_name: &str,
    args: LaunchHookArgs,
    host: RunnerHost,
    no_gui: bool,
) -> LaunchRequest {
    LaunchRequest {
        app_name: app_name.to_string(),
        launch_arguments: args
            .launch_arguments
            .and_then(|option| serde_json::from_value::<LaunchArguments>(option).ok()),
        args: args.args.unwrap_or_default(),
        no_gui,
        log: args.log.to_runner_hand_off(),
        host,
    }
}

/// `narrowWine`: a wine installation the shell sent (`bin`, `name` and `type` strings), or `None`.
pub fn narrow_wine(value: &Value) -> Option<&Value> {
    let object = value.as_object()?;
    ["bin", "name", "type"]
        .iter()
        .all(|key| object.get(*key).is_some_and(Value::is_string))
        .then_some(value)
}

/// The guarded work of a hook: `Ok` is the hook's answer, anything else the fixed `failed`.
async fn hook_work<F>(op: &str, ctx: &NileCtx, work: F) -> Result<(), HookError>
where
    F: std::future::Future<Output = Result<(), HookError>>,
{
    match crate::guarded(op, ctx, async move {
        work.await
            .map(|()| Value::Null)
            .map_err(|e| e.0.to_string())
    })
    .await
    {
        Ok(_) => Ok(()),
        Err(_) => Err(HookError("failed")),
    }
}

impl ManagerHooks for NileHooks {
    fn game_title(
        &self,
        runner: RunnerName,
        app_name: &str,
    ) -> BoxFuture<Result<String, HookError>> {
        let source = Arc::clone(&self.source);
        let app_name = app_name.to_string();
        Box::pin(async move {
            if runner != RunnerName::Nile {
                return Err(HookError("unavailable"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            Ok(game_title(&ctx, &app_name))
        })
    }

    fn force_uninstall(
        &self,
        runner: RunnerName,
        app_name: &str,
    ) -> BoxFuture<Result<(), HookError>> {
        let source = Arc::clone(&self.source);
        let app_name = app_name.to_string();
        Box::pin(async move {
            if runner != RunnerName::Nile {
                return Err(HookError("unavailable"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            hook_work("nile_hook_force_uninstall", &ctx, async {
                // `NileGame.forceUninstall`: the game is dropped from nile's own `installed.json` and the library's map, through
                // the same function the `nile_force_uninstall` op answers with.
                crate::game::uninstall::force_uninstall(&ctx, &app_name);
                Ok(())
            })
            .await
        })
    }

    fn launch_facts(
        &self,
        runner: RunnerName,
        app_name: &str,
    ) -> BoxFuture<Result<SeamLaunchFacts, HookError>> {
        let source = Arc::clone(&self.source);
        let app_name = app_name.to_string();
        Box::pin(async move {
            if runner != RunnerName::Nile {
                return Err(HookError("unavailable"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            let steps = source.steps(&ctx, source.hosts());
            // An app the library lacks fails the hook (the TS carried on with an empty entry, `deltas.json`).
            let facts = launch_facts(&ctx, steps.as_ref(), &app_name, source.cli_no_gui())
                .ok_or(HookError("failed"))?;
            Ok(SeamLaunchFacts {
                game_info: facts.game_info,
                settings: facts.settings,
                is_native: facts.is_native,
                global: GlobalFacts {
                    minimize_on_launch: facts.minimize_on_launch,
                    no_tray_icon: facts.no_tray_icon,
                    disable_logs: facts.disable_logs,
                    disable_playtime_sync: facts.disable_playtime_sync,
                },
                cli_no_gui: facts.cli_no_gui,
            })
        })
    }

    fn launch(
        &self,
        runner: RunnerName,
        app_name: &str,
        args: LaunchHookArgs,
    ) -> BoxFuture<Result<LaunchHookReply, HookError>> {
        let source = Arc::clone(&self.source);
        let app_name = app_name.to_string();
        Box::pin(async move {
            if runner != RunnerName::Nile {
                return Err(HookError("unavailable"));
            }
            // The name becomes the positional word of `nile launch` and the abort id: a name that is not a plain app name
            // (one starting with `-` would read as an option) is refused before anything runs, as every other op refuses it
            // (92.2 review WR-06).
            if !crate::game::plain_app_name(&app_name) {
                return Err(HookError("failed"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            // An app the library does not know is not launched (the `launch_facts` hook refuses it too, and the `launch` frame
            // can arrive without it).
            if crate::library::load::get_game_info(&ctx, &app_name, false).is_none() {
                return Err(HookError("failed"));
            }
            let hosts = source.hosts();
            let request =
                launch_request(&app_name, args, hosts.runner.clone(), source.cli_no_gui());
            let steps = source.steps(&ctx, hosts);
            let outcome = nile_launch(&ctx, steps.as_ref(), request).await;
            Ok(LaunchHookReply {
                launched: outcome.launched,
                rotated: outcome.rotated,
            })
        })
    }

    fn sync_saves(
        &self,
        runner: RunnerName,
        _app_name: &str,
        _args: SyncSavesArgs,
    ) -> BoxFuture<Result<(), HookError>> {
        let source = Arc::clone(&self.source);
        Box::pin(async move {
            if runner != RunnerName::Nile {
                return Err(HookError("unavailable"));
            }
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            // Not implemented on the nile manager: the TS answered success without doing anything.
            hook_work("nile_hook_sync_saves", &ctx, async { Ok(()) }).await
        })
    }

    fn wine_settings_write(
        &self,
        _app_name: &str,
        write: WineSettingsWrite,
    ) -> BoxFuture<Result<(), HookError>> {
        let source = Arc::clone(&self.source);
        let app_name = _app_name.to_string();
        Box::pin(async move {
            let ctx = source.ctx().ok_or(HookError("unavailable"))?;
            // Both values are narrowed before either is written, so a refusal writes nothing.
            let global = match write.global.as_ref() {
                None => None,
                Some(value) => Some(narrow_wine(value).ok_or(HookError("failed"))?),
            };
            let game = match write.game.as_ref() {
                None => None,
                Some(value) => Some(narrow_wine(value).ok_or(HookError("failed"))?),
            };
            hook_work("nile_hook_wine_settings_write", &ctx, async {
                // The global one came first in the TS: the default wine was set when it was downloaded. Only `wineVersion` is
                // written.
                if let Some(value) = global {
                    source.set_wine_version(WineScope::Global, value)?;
                }
                if let Some(value) = game {
                    source.set_wine_version(WineScope::Game(&app_name), value)?;
                }
                Ok(())
            })
            .await
        })
    }
}

// ---------------------------------------------------------------------------------------------------------
// The wire
// ---------------------------------------------------------------------------------------------------------

/// The op names these hooks answer: `LAUNCH_MANAGER_OPS`, and `wine_settings_write`, which the shell no longer sends to the
/// sidecar (98.1-08).
pub const WIRE_OPS: &[&str] = &[
    "game_title",
    "force_uninstall",
    "launch_facts",
    "launch",
    "sync_saves",
    "set_presence",
    "clear_presence",
    "persist_bottle_wine_version",
    "update_gog_playtime",
    "wine_settings_write",
];

/// `[A-Za-z0-9_-]` only, the first 32 characters, anything else shown as `?`: all a refusal ever says of a frame (T-88.3-19).
fn named(op: &str) -> String {
    op.chars()
        .take(32)
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '?'
            }
        })
        .collect()
}

/// `hookRefusal(op)`: why a frame of a known op was refused.
pub fn hook_refusal(op: &str) -> String {
    format!("launchManagerCall: bad arguments for {}", named(op))
}

/// `managerCallRefusal(args)`: why a frame was refused at the boundary.
fn refusal(op: &str) -> String {
    if WIRE_OPS.contains(&op) {
        hook_refusal(op)
    } else {
        format!("launchManagerCall: unknown op '{}'", named(op))
    }
}

/// A strict object (`z.strictObject`): nothing but the named keys.
fn strict<'a>(value: &'a Value, allowed: &[&str]) -> Option<&'a Map<String, Value>> {
    let object = value.as_object()?;
    object
        .keys()
        .all(|key| allowed.contains(&key.as_str()))
        .then_some(object)
}

fn runner_of(object: &Map<String, Value>) -> Option<RunnerName> {
    match object.get("runner")?.as_str()? {
        "gog" => Some(RunnerName::Gog),
        "legendary" => Some(RunnerName::Legendary),
        "nile" => Some(RunnerName::Nile),
        "sideload" => Some(RunnerName::Sideload),
        "steam" => Some(RunnerName::Steam),
        _ => None,
    }
}

/// `nonEmptyString(256)`.
fn app_name_of(object: &Map<String, Value>, key: &str) -> Option<String> {
    let text = object.get(key)?.as_str()?;
    (1..=256)
        .contains(&text.encode_utf16().count())
        .then(|| text.to_string())
}

/// One ISO instant, as `Date.prototype.toISOString` writes it (and the offset forms a `Date` reads).
fn is_instant(text: &str) -> bool {
    let bytes = text.as_bytes();
    // An instant is ASCII: anything else is refused before a byte index can land inside a character (a slice there panics).
    if !text.is_ascii() || text.len() > 64 || bytes.len() < 20 {
        return false;
    }
    let digits = |from: usize, to: usize| bytes[from..to].iter().all(u8::is_ascii_digit);
    let separators = bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && bytes[16] == b':';
    let Some(rest) = text.get(19..) else {
        return false;
    };
    let zone = rest.strip_prefix('.').map_or(rest, |fraction| {
        fraction.trim_start_matches(|c: char| c.is_ascii_digit())
    });
    separators
        && digits(0, 4)
        && digits(5, 7)
        && digits(8, 10)
        && digits(11, 13)
        && digits(14, 16)
        && digits(17, 19)
        && (zone == "Z"
            || (zone.len() == 6
                && (zone.starts_with('+') || zone.starts_with('-'))
                && zone.as_bytes()[3] == b':'
                && zone[1..3].bytes().all(|b| b.is_ascii_digit())
                && zone[4..].bytes().all(|b| b.is_ascii_digit())))
}

fn game_of(payload: &Value) -> Option<(RunnerName, String)> {
    let object = strict(payload, &["runner", "appName"])?;
    Some((runner_of(object)?, app_name_of(object, "appName")?))
}

fn launch_args_of(payload: &Value) -> Option<(RunnerName, String, LaunchHookArgs)> {
    let object = strict(
        payload,
        &[
            "runner",
            "appName",
            "launchArguments",
            "args",
            "skipVersionCheck",
            "log",
        ],
    )?;
    let runner = runner_of(object)?;
    let app_name = app_name_of(object, "appName")?;
    // `.optional()`: absent, never null.
    let launch_arguments = match object.get("launchArguments") {
        None => None,
        Some(Value::Object(map)) => Some(Value::Object(map.clone())),
        Some(_) => return None,
    };
    let args = match object.get("args") {
        None => None,
        Some(Value::Array(list)) if list.len() <= 4096 => Some(
            list.iter()
                .map(|v| v.as_str().filter(|s| s.encode_utf16().count() <= 32768))
                .collect::<Option<Vec<_>>>()?
                .into_iter()
                .map(str::to_string)
                .collect(),
        ),
        Some(_) => return None,
    };
    let skip_version_check = match object.get("skipVersionCheck") {
        None => None,
        Some(Value::Bool(flag)) => Some(*flag),
        Some(_) => return None,
    };
    let log = strict(object.get("log")?, &["target", "disabled", "rotate"])?;
    let target = strict(log.get("target")?, &["kind", "appName", "runner", "type"])?;
    if target.get("kind")?.as_str()? != "game" || target.get("type")?.as_str()? != "launch" {
        return None;
    }
    let target_app = app_name_of(target, "appName")?;
    let target_runner = runner_of(target)?;
    // The refinement: the log is this game's.
    if target_runner != runner || target_app != app_name {
        return None;
    }
    let wire = LogHandOffWire {
        target: LogTargetWire {
            kind: "game",
            app_name: target_app,
            runner: target_runner.as_str(),
            log_type: "launch",
        },
        disabled: log.get("disabled")?.as_bool()?,
        rotate: log.get("rotate")?.as_bool()?,
    };
    Some((
        runner,
        app_name,
        LaunchHookArgs {
            launch_arguments,
            args,
            skip_version_check,
            log: wire,
        },
    ))
}

fn sync_args_of(payload: &Value) -> Option<(RunnerName, String, SyncSavesArgs)> {
    let object = strict(
        payload,
        &["runner", "appName", "direction", "savesPath", "gogSaves"],
    )?;
    let direction = match object.get("direction")?.as_str()? {
        "--skip-upload" => SyncDirection::SkipUpload,
        "--skip-download" => SyncDirection::SkipDownload,
        _ => return None,
    };
    // `.nullable()`: present, a string or null.
    let saves_path = match object.get("savesPath")? {
        Value::Null => Value::Null,
        Value::String(text) if text.encode_utf16().count() <= 32768 => Value::String(text.clone()),
        _ => return None,
    };
    let saves = object
        .get("gogSaves")?
        .as_array()
        .filter(|l| l.len() <= 256)?;
    for save in saves {
        let save = save.as_object()?;
        let name = save.get("name")?.as_str()?;
        let location = save.get("location")?.as_str()?;
        if name.encode_utf16().count() > 4096 || location.encode_utf16().count() > 32768 {
            return None;
        }
    }
    Some((
        runner_of(object)?,
        app_name_of(object, "appName")?,
        SyncSavesArgs {
            direction,
            saves_path,
            gog_saves: object.get("gogSaves")?.clone(),
        },
    ))
}

/// The hook's answer on the wire: `unavailable` is a hook the nile manager does not define (`false`), anything else the
/// fixed `failed`.
fn flag(done: Result<(), HookError>, answer: Value) -> Result<Value, String> {
    match done {
        Ok(()) => Ok(answer),
        Err(HookError("unavailable")) => Ok(Value::Bool(false)),
        Err(error) => Err(error.0.to_string()),
    }
}

/// Answers one `launchManagerCall` frame (`launchManagerCallUnion`, then `answerFunnelHook`): the frame is validated strictly,
/// per op, before any hook is touched. `Err` is a refusal (`launchManagerCall: ...`, which names the op and nothing else) or
/// the fixed `failed` of a hook that could not answer.
pub async fn answer(hooks: &dyn ManagerHooks, op: &str, payload: &Value) -> Result<Value, String> {
    let refused = || Err(refusal(op));
    match op {
        "game_title" | "force_uninstall" => {
            let Some((runner, app_name)) = game_of(payload) else {
                return refused();
            };
            if op == "game_title" {
                hooks
                    .game_title(runner, &app_name)
                    .await
                    .map(Value::String)
                    .or_else(|e| flag(Err(e), Value::Null))
            } else {
                flag(hooks.force_uninstall(runner, &app_name).await, json!(true))
            }
        }
        "launch_facts" => {
            let Some((runner, app_name)) = game_of(payload) else {
                return refused();
            };
            match hooks.launch_facts(runner, &app_name).await {
                Ok(facts) => Ok(json!({
                    "gameInfo": facts.game_info,
                    "settings": facts.settings,
                    "isNative": facts.is_native,
                    "global": {
                        "minimizeOnLaunch": facts.global.minimize_on_launch,
                        "noTrayIcon": facts.global.no_tray_icon,
                        "disableLogs": facts.global.disable_logs,
                        "disablePlaytimeSync": facts.global.disable_playtime_sync,
                    },
                    "cliNoGui": facts.cli_no_gui,
                })),
                Err(error) => flag(Err(error), Value::Null),
            }
        }
        "launch" => {
            let Some((runner, app_name, args)) = launch_args_of(payload) else {
                return refused();
            };
            match hooks.launch(runner, &app_name, args).await {
                Ok(reply) => Ok(json!({ "launched": reply.launched, "rotated": reply.rotated })),
                Err(error) => flag(Err(error), Value::Null),
            }
        }
        "sync_saves" => {
            let Some((runner, app_name, args)) = sync_args_of(payload) else {
                return refused();
            };
            flag(hooks.sync_saves(runner, &app_name, args).await, json!(true))
        }
        "set_presence" => {
            let Some((runner, app_name)) = game_of(payload) else {
                return refused();
            };
            flag(hooks.set_presence(runner, &app_name).await, json!(true))
        }
        "clear_presence" => {
            let Some(object) = strict(payload, &["runner"]) else {
                return refused();
            };
            let Some(runner) = runner_of(object) else {
                return refused();
            };
            flag(hooks.clear_presence(runner).await, json!(true))
        }
        "persist_bottle_wine_version" => {
            let Some(object) = strict(payload, &["runner", "appName", "wine"]) else {
                return refused();
            };
            let (Some(runner), Some(app_name)) =
                (runner_of(object), app_name_of(object, "appName"))
            else {
                return refused();
            };
            let wine = object.get("wine").cloned().unwrap_or(Value::Null);
            // Nile has no hook, so the TS answered before it narrowed the wine (`false` for a bad one too).
            flag(
                hooks
                    .persist_bottle_wine_version(runner, &app_name, wine)
                    .await,
                json!(true),
            )
        }
        "update_gog_playtime" => {
            let Some(object) = strict(payload, &["appName", "start", "end"]) else {
                return refused();
            };
            let (Some(app_name), Some(start), Some(end)) = (
                app_name_of(object, "appName"),
                object
                    .get("start")
                    .and_then(Value::as_str)
                    .filter(|t| is_instant(t)),
                object
                    .get("end")
                    .and_then(Value::as_str)
                    .filter(|t| is_instant(t)),
            ) else {
                return refused();
            };
            flag(
                hooks.update_gog_playtime(&app_name, start, end).await,
                json!(true),
            )
        }
        "wine_settings_write" => {
            let Some(object) = strict(payload, &["appName", "global", "game"]) else {
                return refused();
            };
            let Some(app_name) = app_name_of(object, "appName") else {
                return refused();
            };
            // `z.unknown().optional()`: absent is none, a present value (null too) is narrowed.
            let global = object.get("global").cloned();
            let game = object.get("game").cloned();
            if global.as_ref().is_some_and(|v| narrow_wine(v).is_none())
                || game.as_ref().is_some_and(|v| narrow_wine(v).is_none())
            {
                return refused();
            }
            flag(
                hooks
                    .wine_settings_write(&app_name, WineSettingsWrite { global, game })
                    .await,
                json!(true),
            )
        }
        _ => refused(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A source whose context must never be read: a frame for another runner is refused before any hook touches it.
    struct NoContext;

    impl LaunchSource for NoContext {
        fn ctx(&self) -> Option<Arc<NileCtx>> {
            panic!("a frame for another runner reached the nile context")
        }

        fn hosts(&self) -> LaunchHosts {
            panic!("a frame for another runner reached the launch hosts")
        }

        fn cli_no_gui(&self) -> bool {
            false
        }
    }

    fn block<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(future)
    }

    #[test]
    fn is_instant_refuses_a_multi_byte_character_instead_of_panicking() {
        // 18 ASCII bytes, then a two-byte character over bytes 18 and 19: byte 19 is not a character boundary.
        assert!(!is_instant("2024-01-01T00:00:0\u{e9}"));
        assert!(!is_instant("2024-01-01T00:00:00\u{e9}Z"));
        assert!(!is_instant("2024-01-01T00:00:00.5\u{e9}"));
        assert!(!is_instant(
            "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}"
        ));
        assert!(is_instant("2024-01-01T00:00:00.000Z"));
        assert!(is_instant("2024-01-01T00:00:00+02:00"));
    }

    #[test]
    fn an_update_gog_playtime_frame_with_a_multi_byte_instant_is_refused() {
        let hooks = NileHooks::new(Arc::new(NoContext));
        let frame = json!({
            "appName": "app",
            "start": "2024-01-01T00:00:0\u{e9}",
            "end": "2024-01-01T00:00:00.000Z",
        });
        assert!(block(answer(&hooks, "update_gog_playtime", &frame)).is_err());
    }

    #[test]
    fn a_launch_of_a_name_that_is_not_a_plain_app_name_fails_before_the_context() {
        let hooks = NileHooks::new(Arc::new(NoContext));
        for app in ["--wine-prefix=/x", "-x", ".hidden", "a b", "app;rm"] {
            let frame = json!({
                "runner": "nile",
                "appName": app,
                "log": {
                    "target": { "kind": "game", "runner": "nile", "appName": app, "type": "launch" },
                    "disabled": false,
                    "rotate": true,
                },
            });
            assert_eq!(
                block(answer(&hooks, "launch", &frame)),
                Err("failed".to_string()),
                "{app:?} is refused"
            );
        }
    }

    #[test]
    fn the_sideload_wire_runner_is_the_sideload_runner() {
        let frame = json!({ "runner": "sideload" });
        assert_eq!(
            runner_of(frame.as_object().unwrap()),
            Some(RunnerName::Sideload)
        );
    }

    #[test]
    fn nile_hooks_answer_a_sideload_frame_unavailable_without_touching_nile() {
        let hooks = NileHooks::new(Arc::new(NoContext));
        let frame = json!({ "runner": "sideload", "appName": "sideload-app" });
        for op in ["force_uninstall", "launch_facts", "game_title"] {
            assert_eq!(
                block(answer(&hooks, op, &frame)),
                Ok(Value::Bool(false)),
                "{op}: a sideload frame is not an Amazon game"
            );
        }
    }
}
