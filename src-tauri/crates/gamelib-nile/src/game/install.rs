//! `NileGame.install`, `update`, `repair` and the cancel (`nile/games.ts` 223-383, 612-656, 683-734; 92.2-18, D-12, D-13, D-17).
//!
//! Each flow runs nile under the app name's abort id (the command's own), through [`crate::runner::run_nile`] and so
//! `call_runner` (a `SpawnClass::Helper` that holds its own shutdown registrant), holding the app's abort claim for the whole
//! of the op: a second install, update or repair of the same app answers the fixed `<op>:already-running` instead of
//! registering over the first run, and one cancel by the app name ends the one run the op has. The op itself holds a
//! `Shutdown` registrant through `guarded`, and a cancelled token ends it (the child is reaped by the runner).
//!
//! Progress is nile's output read by [`crate::parse::progress::ProgressParser`] (the TS `onInstallOrUpdateOutput`) through the
//! [`ProgressSink`] each run is given, and sent as the TS sent it.
//!
//! - **install** writes nothing itself: nile writes `installed.json`, and a clean run is followed by the Windows setup
//!   (`setup.rs`), the install state (so a withdrawn install is never recorded as installed) and the install-end line.
//!   Only the exit status is a failure signal: an `ERROR` line on an exit-0 run is not one (`install-error-line`).
//! - **update** is the same run with `update`, then the `done` status update.
//! - **repair** is `nile verify` over the install path, unobserved (no progress), answering the run's `ExecResult`.
//! - **stop** ends the run registered under the app name.

use std::sync::Arc;

use gamelib_launch::runner::call_runner::{claim_abort_id, ExecResult, RunnerHost};
use gamelib_launch::runner::stream::NullSink;
use gamelib_log::Level;
use gamelib_store::json::Json;
use serde_json::{json, Value};

use super::progress_sink::ProgressSink;
use super::{game_info_or_stub, log_writer, run_settings, InstallArgs, Status};
use crate::command::NileCommand;
use crate::ctx::{NileCtx, Platform};
use crate::library::install_info::install_state;
use crate::library::load::{
    get_game_info, get_install_metadata, refresh_installed, remove_from_installed_config,
};
use crate::library::log;
use crate::parse::progress::Action;
use crate::runner::{run_nile, RunOptions};
use crate::setup::{setup, SetupPorts};

/// The fixed text of an install of an app whose install, update or repair is in flight.
pub const INSTALL_ALREADY_RUNNING: &str = "nile_install:already-running";
/// The fixed text of an update of an app whose install, update or repair is in flight.
pub const UPDATE_ALREADY_RUNNING: &str = "nile_update:already-running";
/// The fixed text of a repair of an app whose install, update or repair is in flight.
pub const REPAIR_ALREADY_RUNNING: &str = "nile_repair:already-running";

/// What a setup that did not finish answers (`withdrawNileInstallAfterSetupFailure`).
pub const SETUP_NOT_FINISHED: &str =
    "Amazon setup did not finish (a setup program did not start or reported an error)";

/// The result a run that could not even start answers: its fixed text is the error.
pub(super) fn failed_run(text: &str) -> ExecResult {
    ExecResult {
        stdout: String::new(),
        stderr: String::new(),
        full_command: String::new(),
        error: Some(text.to_string()),
        abort: None,
    }
}

/// `withdrawNileInstallAfterSetupFailure`: an install whose Windows setup did not finish (a post-install program did not
/// start or reported an error, and the user chose Cancel) is not an installed game. Takes its entry back out of nile's
/// `installed.json`, reads the other installed games back (the removal clears the whole in-memory map), drops the cached
/// install info and refreshes the library. The downloaded files stay on disk, so Install again runs the setup again.
pub fn withdraw_nile_install_after_setup_failure(
    ctx: &NileCtx,
    app_name: &str,
    title: &str,
    blocking_failures: usize,
) -> Status {
    remove_from_installed_config(ctx, app_name);
    refresh_installed(ctx);
    install_state(ctx, app_name, false);
    ctx.emitter().emit("refreshLibrary", vec![json!("nile")]);
    log(
        ctx,
        Level::Warning,
        &format!(
            "Amazon setup did not finish for {title} failedPrograms={blocking_failures} so it is not marked installed; its downloaded files were left in place"
        ),
    );
    Status::error(SETUP_NOT_FINISHED.to_string())
}

/// The record's `path` (`getInstallMetadata(...)?.path`).
fn metadata_path(ctx: &NileCtx, app_name: &str) -> Option<String> {
    match get_install_metadata(ctx, app_name)?.get("path") {
        Some(Json::Str(path)) => Some(path.clone()),
        _ => None,
    }
}

/// `NileGame.install`. `Err` is only an install or update of the app that is already in flight (a fixed text).
pub async fn install(
    ctx: &NileCtx,
    host: &RunnerHost,
    args: &InstallArgs,
    ports: &SetupPorts,
) -> Result<Status, String> {
    let claim = claim_abort_id(&ctx.launch, &args.app_name)
        .ok_or_else(|| INSTALL_ALREADY_RUNNING.to_string())?;
    Ok(claim.scope(install_claimed(ctx, host, args, ports)).await)
}

/// The body of `install` that runs holding the app's abort claim.
async fn install_claimed(
    ctx: &NileCtx,
    host: &RunnerHost,
    args: &InstallArgs,
    ports: &SetupPorts,
) -> Status {
    let app = args.app_name.as_str();
    let settings = run_settings(ctx, args.max_workers);
    let command = NileCommand::Install {
        base_path: args.path.clone(),
        max_workers: settings.max_workers,
        app: app.to_string(),
    };
    let progress = Arc::new(ProgressSink::new(ctx, app, Action::Installing));
    let res = run_nile(
        ctx,
        &command,
        RunOptions {
            log_targets: vec![log_writer(app, "install", settings.disable_logs, true)],
            ..RunOptions::default()
        },
        host,
        progress,
    )
    .await
    .unwrap_or_else(|e| failed_run(e.text()));

    if res.abort == Some(true) {
        return Status::abort();
    }
    if let Some(error) = res.error {
        if !error.contains("signal") {
            log(
                ctx,
                Level::Error,
                &format!("Failed to install {app} {error}"),
            );
        }
        return Status::error(error);
    }
    let path = metadata_path(ctx, app);

    if ctx.platform == Platform::Windows {
        let blocking = match setup(ctx, ports, app, path.as_deref()).await {
            Ok(outcome) => outcome.blocking_failures,
            // The TS let a setup rejection reject the install; here it is the install's error, in a fixed word.
            Err(error) => return Status::error(error.category().to_string()),
        };
        if blocking > 0 {
            let title = match game_info_or_stub(ctx, app).get("title") {
                Some(Json::Str(title)) => title.clone(),
                _ => app.to_string(),
            };
            return withdraw_nile_install_after_setup_failure(ctx, app, &title, blocking);
        }
    }

    // After the setup check, so a withdrawn install is never recorded as installed and creates no shortcut. `install_state`
    // also brings the library entry and the stored entry in step. (The shortcut itself is the launcher's, after the answer.)
    install_state(ctx, app, true);

    // Diagnostic for 90.3-10 (todo 23): where the installed state goes stale after an install. The appName and one boolean
    // only, no path or account detail.
    let installed = get_game_info(ctx, app, false)
        .is_some_and(|info| matches!(info.get("is_installed"), Some(Json::Bool(true))));
    log(
        ctx,
        Level::Info,
        &format!("install end for {app}: library says installed={installed}"),
    );
    Status::done()
}

/// `NileGame.update`. `Err` is only an install, update or repair of the app that is already in flight.
pub async fn update(
    ctx: &NileCtx,
    host: &RunnerHost,
    app: &str,
    max_workers: Option<u32>,
) -> Result<Status, String> {
    let claim =
        claim_abort_id(&ctx.launch, app).ok_or_else(|| UPDATE_ALREADY_RUNNING.to_string())?;
    Ok(claim
        .scope(update_claimed(ctx, host, app, max_workers))
        .await)
}

async fn update_claimed(
    ctx: &NileCtx,
    host: &RunnerHost,
    app: &str,
    max_workers: Option<u32>,
) -> Status {
    let settings = run_settings(ctx, max_workers);
    let command = NileCommand::Update {
        max_workers: settings.max_workers,
        app: app.to_string(),
    };
    let progress = Arc::new(ProgressSink::new(ctx, app, Action::Updating));
    let res = run_nile(
        ctx,
        &command,
        RunOptions {
            log_targets: vec![log_writer(app, "update", settings.disable_logs, true)],
            ..RunOptions::default()
        },
        host,
        progress,
    )
    .await
    .unwrap_or_else(|e| failed_run(e.text()));

    if res.abort == Some(true) {
        return Status::abort();
    }
    if let Some(error) = res.error {
        if !error.contains("signal") {
            log(
                ctx,
                Level::Error,
                &format!("Failed to update {app} {error}"),
            );
        }
        return Status::error(error);
    }
    ctx.emitter().emit(
        "gameStatusUpdate",
        vec![json!({ "appName": app, "runner": "nile", "status": "done" })],
    );
    Status::done()
}

/// `NileGame.repair`: `nile verify --path <install path> <app>`. Always an answer, except for an app in flight: a game with no
/// install path answers its own error without running nile, and a run that could not start is the result's `error`.
pub async fn repair(ctx: &NileCtx, host: &RunnerHost, app: &str) -> Result<Value, String> {
    let claim =
        claim_abort_id(&ctx.launch, app).ok_or_else(|| REPAIR_ALREADY_RUNNING.to_string())?;
    claim.scope(repair_claimed(ctx, host, app)).await
}

async fn repair_claimed(ctx: &NileCtx, host: &RunnerHost, app: &str) -> Result<Value, String> {
    let game = game_info_or_stub(ctx, app);
    let install_path = match game.get("install").and_then(|i| i.get("install_path")) {
        Some(Json::Str(path)) if !path.is_empty() => path.clone(),
        _ => {
            let error = format!("Could not find install path for {app}");
            log(ctx, Level::Error, &error);
            return Ok(json!({ "stderr": "", "stdout": "", "error": error }));
        }
    };
    log(
        ctx,
        Level::Debug,
        &format!("{app} is installed at {install_path}"),
    );
    let settings = run_settings(ctx, None);
    let command = NileCommand::Verify {
        path: install_path,
        app: app.to_string(),
    };
    let res = run_nile(
        ctx,
        &command,
        RunOptions {
            log_targets: vec![log_writer(app, "repair", settings.disable_logs, true)],
            ..RunOptions::default()
        },
        host,
        Arc::new(NullSink),
    )
    .await
    .unwrap_or_else(|e| failed_run(e.text()));
    if let Some(error) = &res.error {
        log(
            ctx,
            Level::Error,
            &format!("Failed to repair {app}: {error}"),
        );
    }
    serde_json::to_value(&res).map_err(|_| "nile_repair:failed".to_string())
}

/// Ends the install, update or repair running under the app name. `true` when a run was registered to end; the run answers
/// `{ abort: true }` and the op answers `abort`. A game that is running is not this op's: ending it is the launch op's.
pub fn stop(ctx: &NileCtx, app: &str) -> bool {
    ctx.runner().abort_run(&ctx.launch, app)
}
