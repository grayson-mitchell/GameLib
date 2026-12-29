//! The `game` op slice: install, update, repair and stop (92.2-18), and uninstall, import, move and force-uninstall (92.2-20). In
//! 92.2 every op here was CLI-only (D-20); 92.3-01 gave each a shell arm and moved it to `ops`. A new op goes in `cli_only_ops`
//! until its channel lands.
//!
//! To add an op, put its name in `cli_only_ops` (and in `runner_host_ops` when its arguments end in the runner host), each
//! list sorted and `nile_`-prefixed, and add its `"nile_..." => {` arm to [`route`]. Nothing outside this module changes:
//! `lib.rs` already lists [`SLICE`], and `tests/scaffold.rs` checks the lists against the arms.
//!
//! Every flow answers a [`Status`] (the TS `{ status, error? }`) or, for a repair, the run's `ExecResult`. An `Err(text)` is
//! only where the op could not run at all, and its text is fixed (`<op>:already-running`): never an OS message, a path or an
//! input.
//!
//! **Left to the launcher** (as GOG's `addShortcuts`): the shortcuts a finished install adds. 92.3 runs them after the op
//! answers (delta `nile-install-shortcuts-run-after-the-op`).

pub mod before;
pub mod files;
pub mod import;
pub mod install;
pub mod move_install;
pub mod progress_sink;
pub mod uninstall;

use gamelib_core::helper_output::FailCause;
use gamelib_engine::jsutil::js_truthy;
use gamelib_launch::move_install::LaunchMover;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_launch::runner::stream::LogHandOff;
use gamelib_log::frame::FrameTarget;
use gamelib_log::Level;
use gamelib_store::json::Json;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::ctx::NileCtx;
use crate::library::load::get_game_info;
use crate::library::log;
use crate::setup::SetupPorts;
use crate::{decode, OpSlice, RouteFuture};
use move_install::MoveInputs;

pub const SLICE: OpSlice = OpSlice {
    module: "game",
    ops: &[
        "nile_force_uninstall",
        "nile_import",
        "nile_install",
        "nile_move_install",
        "nile_repair",
        "nile_stop",
        "nile_uninstall",
        "nile_update",
    ],
    cli_only_ops: &[],
    runner_host_ops: &[
        "nile_import",
        "nile_install",
        "nile_repair",
        "nile_uninstall",
        "nile_update",
    ],
    route,
};

/// What a flow resolves to: the TS `{ status: 'done' | 'error' | 'abort', error?: string }`, and what GameLib's own check
/// of the files adds to it (quick 261228-8i2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub status: &'static str,
    pub error: Option<String>,
    /// Why a failed download failed, where GameLib knows.
    pub cause: Option<FailCause>,
    /// A done run that nothing confirms: the files could not be checked, or nile never said it ended.
    pub unconfirmed: bool,
}

impl Status {
    pub fn done() -> Status {
        Status {
            status: "done",
            error: None,
            cause: None,
            unconfirmed: false,
        }
    }

    pub fn abort() -> Status {
        Status {
            status: "abort",
            error: None,
            cause: None,
            unconfirmed: false,
        }
    }

    pub fn error(error: String) -> Status {
        Status {
            status: "error",
            error: Some(error),
            cause: None,
            unconfirmed: false,
        }
    }

    pub fn with_cause(mut self, cause: Option<FailCause>) -> Status {
        self.cause = cause;
        self
    }

    /// The object the op answers: `error` is absent unless the TS set it, `cause` unless a failure has one, `unconfirmed` only
    /// when it is true.
    pub fn to_value(&self) -> Value {
        let mut out = Map::new();
        out.insert("status".into(), Value::from(self.status));
        if let Some(error) = &self.error {
            out.insert("error".into(), Value::from(error.clone()));
        }
        if let Some(cause) = self.cause {
            out.insert("cause".into(), Value::from(cause.as_str()));
        }
        if self.unconfirmed {
            out.insert("unconfirmed".into(), Value::from(true));
        }
        Value::Object(out)
    }
}

/// `createGameLogWriter(app, 'nile', kind, { disableLogs, verboseLogs: false })` as the runner is handed it: the typed target
/// and the writer's switch. `rotate` is whether the writer still owes its rotation: the first run of a flow.
pub fn log_writer(app_name: &str, kind: &str, disabled: bool, rotate: bool) -> LogHandOff {
    LogHandOff {
        target: FrameTarget {
            kind: "game".to_string(),
            app_name: Some(app_name.to_string()),
            runner: Some("nile".to_string()),
            log_type: Some(kind.to_string()),
        },
        disabled,
        rotate: rotate && !disabled,
    }
}

/// What a download reads from the global settings (`config.getSettings()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunSettings {
    /// `maxWorkers`: the TS `maxWorkers ? [...] : []` read of it; a count that is not a positive whole number adds nothing.
    pub max_workers: Option<u32>,
    pub disable_logs: bool,
}

/// A worker count as `--max-workers` takes it: a positive whole number that fits.
fn workers_of(value: &Value) -> Option<u32> {
    value
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 1.0 && n.fract() == 0.0 && *n <= f64::from(u32::MAX))
        .map(|n| n as u32)
}

/// Reads the two settings a download uses. A count the caller passed wins over the global one (the shell hands the count the
/// download manager holds; the CLI leaves it out).
pub fn run_settings(ctx: &NileCtx, max_workers: Option<u32>) -> RunSettings {
    let settings = gamelib_engine::config::global_settings(&ctx.launch.engine);
    RunSettings {
        max_workers: max_workers
            .filter(|n| *n != 0)
            .or_else(|| settings.get("maxWorkers").and_then(workers_of)),
        disable_logs: settings.get("disableLogs").is_some_and(js_truthy),
    }
}

/// `NileGame.getGameInfo()`: the library entry, or (with the error line the TS logs) the empty object it answers instead.
pub(crate) fn game_info_or_stub(ctx: &NileCtx, app_name: &str) -> Json {
    if let Some(info) = get_game_info(ctx, app_name, false) {
        return info;
    }
    log(
        ctx,
        Level::Error,
        &format!(
            "Could not get game info for {app_name}, returning empty object. Something is probably gonna go wrong soon"
        ),
    );
    Json::from(json!({
        "app_name": "",
        "runner": "nile",
        "art_cover": "",
        "art_square": "",
        "install": {},
        "is_installed": false,
        "title": "",
        "canRunOffline": false,
    }))
}

/// What an Amazon app name may be where it becomes an argv word or an abort id: ASCII letters and digits, `-`, `_` and `.`
/// (an id is `amzn1.adg.product.<uuid>`), up to 128, starting with a letter or digit (so never a flag), and never the fixed abort id of a run that is no game's.
pub fn plain_app_name(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
        && name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !crate::command::FIXED_ABORT_IDS.contains(&name)
}

/// `nile_install`'s first argument: the fields of `InstallArgs` the download queue passes that nile reads, plus the app name
/// (the TS manager held it), and `maxWorkers` (the TS read it from the global settings).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InstallArgs {
    pub app_name: String,
    /// The base path nile installs under (`--base-path`).
    pub path: String,
    /// `Windows` for every Amazon game; nile reads none of it.
    #[serde(default)]
    pub platform_to_install: Option<String>,
    #[serde(default)]
    pub max_workers: Option<u32>,
}

/// `[{appName, path, ...}, RunnerHost]`, strictly: a bad app name or an empty path is the fixed `<op>:bad-args`.
pub fn decode_install(op: &str, args: &[Value]) -> Result<(InstallArgs, RunnerHost), String> {
    let (install, host) = decode::<(InstallArgs, RunnerHost)>(op, args)?;
    if !plain_app_name(&install.app_name) || install.path.is_empty() {
        return Err(format!("{op}:bad-args"));
    }
    Ok((install, host))
}

/// `[appName, RunnerHost]`, strictly (`nile_repair`).
pub fn decode_app_host(op: &str, args: &[Value]) -> Result<(String, RunnerHost), String> {
    let (app, host) = decode::<(String, RunnerHost)>(op, args)?;
    if !plain_app_name(&app) {
        return Err(format!("{op}:bad-args"));
    }
    Ok((app, host))
}

/// `[appName, maxWorkers?, RunnerHost]` (`nile_update`): the worker count may be `null` or left out.
pub fn decode_update(
    op: &str,
    args: &[Value],
) -> Result<(String, Option<u32>, RunnerHost), String> {
    let (app, workers, host) = match args {
        [_, _] => {
            let (app, host) = decode::<(String, RunnerHost)>(op, args)?;
            (app, None, host)
        }
        _ => decode::<(String, Option<u32>, RunnerHost)>(op, args)?,
    };
    if !plain_app_name(&app) {
        return Err(format!("{op}:bad-args"));
    }
    Ok((app, workers, host))
}

/// Answers this slice's ops. A name no arm routes answers the fixed `<op>:unrouted`.
pub fn route<'a>(op: &'a str, args: &'a [Value], ctx: &'a NileCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            // `NileGame.install`. Arguments `[{appName, path, platformToInstall?, maxWorkers?}, RunnerHost]`. Answers
            // `{status, error?}`; an app whose install or update is in flight is the fixed `nile_install:already-running`.
            "nile_install" => {
                let (install_args, host): (InstallArgs, RunnerHost) = decode_install(op, args)?;
                let ports = SetupPorts::production(ctx, &host);
                install::install(ctx, &host, &install_args, &ports)
                    .await
                    .map(|status| status.to_value())
            }
            // `NileGame.update`. Arguments `[appName, maxWorkers | null, RunnerHost]` (the worker count may be left out).
            "nile_update" => {
                let (app, workers, host): (String, Option<u32>, RunnerHost) =
                    decode_update(op, args)?;
                install::update(ctx, &host, &app, workers)
                    .await
                    .map(|status| status.to_value())
            }
            // `NileGame.repair`. Arguments `[appName, RunnerHost]`. Answers the run's `ExecResult`.
            "nile_repair" => {
                let (app, host): (String, RunnerHost) = decode_app_host(op, args)?;
                install::repair(ctx, &host, &app).await
            }
            // The download manager's cancel of a run: ends the install, update or repair running under the app name.
            // Arguments `[appName]`. Answers `{ aborted }`.
            "nile_stop" => {
                let (app,) = decode::<(String,)>(op, args)?;
                if !plain_app_name(&app) {
                    return Err(format!("{op}:bad-args"));
                }
                Ok(json!({ "aborted": install::stop(ctx, &app) }))
            }
            // `NileGame.uninstall`. Arguments `[appName, RunnerHost]`. Answers the run's `ExecResult`; the shortcut steps of the TS
            // are the shim's (`uninstall` module doc).
            "nile_uninstall" => {
                let (app, host): (String, RunnerHost) = decode_app_host(op, args)?;
                uninstall::uninstall(ctx, &host, &app).await
            }
            // `NileGame.importGame`. Arguments `[appName, folder, RunnerHost]`. Answers the run's `ExecResult`, its `error` set
            // from the `ERROR [IMPORT]` line when nile printed one. `addShortcuts` is the shim's (`import` module doc).
            "nile_import" => {
                let (app, folder, host): (String, String, RunnerHost) =
                    decode::<(String, String, RunnerHost)>(op, args)?;
                if !plain_app_name(&app) || folder.is_empty() {
                    return Err(format!("{op}:bad-args"));
                }
                import::nile_import(ctx, &host, &app, &folder).await
            }
            // `NileGame.forceUninstall`. Arguments `[appName]`. Drops the game from nile's `installed.json`; answers `null`.
            "nile_force_uninstall" => {
                let (app,) = decode::<(String,)>(op, args)?;
                if !plain_app_name(&app) {
                    return Err(format!("{op}:bad-args"));
                }
                Ok(uninstall::force_uninstall(ctx, &app))
            }
            // `NileGame.moveInstall`. Arguments `[appName, newInstallPath, {knownInstalls, protectedRoots, knownTitles}]`: the
            // census is the caller's (`knownInstalls: null` is a census that could not be read, and nothing moves). Answers `{status, error?}`.
            "nile_move_install" => {
                let (app, new_path, inputs): (String, String, MoveInputs) =
                    decode::<(String, String, MoveInputs)>(op, args)?;
                if !plain_app_name(&app) || new_path.is_empty() {
                    return Err(format!("{op}:bad-args"));
                }
                let mover = LaunchMover::new(ctx.launch.clone());
                move_install::nile_move_install(ctx, &app, &new_path, &inputs, &mover)
                    .await
                    .map(|status| status.to_value())
            }
            _ => Err(format!("{op}:unrouted")),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::plain_app_name;
    use crate::command::{NileCommand, FIXED_ABORT_IDS};

    #[test]
    fn no_app_is_named_like_a_run_that_is_no_games() {
        assert!(plain_app_name(
            "amzn1.adg.product.1d092246-e48f-40f6-834f-a10e499e2d00"
        ));
        for command in [
            NileCommand::Version,
            NileCommand::LibrarySync,
            NileCommand::ListUpdates,
            NileCommand::SignInProbe,
            NileCommand::LoginData,
            NileCommand::Logout,
        ] {
            assert!(
                FIXED_ABORT_IDS.contains(&command.abort_id().as_str()),
                "{} is missing from the list",
                command.abort_id()
            );
        }
        for id in FIXED_ABORT_IDS {
            assert!(!plain_app_name(id), "{id}");
        }
    }
}
