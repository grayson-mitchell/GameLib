//! `GOGGame.install` (games.ts 429-641): a first download of a GOG title through `gogdl download`, then the install record.
//!
//! The run goes under the app name's abort id, observed (the progress parser sees every chunk and the run is never joined to
//! an identical one), with the per-game `install` log writer, through [`crate::runner::run_gogdl`]. The result is `abort` for
//! an aborted run (the resume baseline stays, so a resumed download counts the bytes finished before the pause), `error`
//! (logged, baseline cleared but its saved total kept for a retry) for a failed one, and, for a finished one, the install record written to `installed.json`
//! (the TS key order) and the in-memory installed map refreshed (`library::overlay::refresh_installed`).
//!
//! **Secrets.** The branch password reaches gogdl only as a [`Secret`](crate::command::Secret) after `--password`: it is in
//! no log line, no frame, no answer and no error. A thrown text is the fixed `gog_install:failed`.

use std::path::Path;
use std::sync::Arc;

use gamelib_core::helper_output::{FailCause, Helper};
use gamelib_launch::runner::call_runner::{claim_abort_id, join_path, ExecResult, RunnerHost};
use gamelib_launch::runner::watched::WatchedSink;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;

use super::proof::ManifestBefore;
use super::update::linux_installer_version;
use super::{
    disk_size, file_size_text, gog_platform, log_writer, run_settings, InstallArgs, InstallPorts,
    Status,
};
use crate::auth::credentials;
use crate::command::{Dlcs, DownloadArgs, GogdlCommand};
use crate::ctx::{GogCtx, Platform};
use crate::library::branches::password_of;
use crate::library::install_info::{install_info, InstallOptions};
use crate::library::overlay::refresh_installed;
use crate::library::reads::{game_info_or_stub, object_of};
use crate::library::write_installed;
use crate::parse::progress::Action;
use crate::progress_sink::{clear_baseline, end_failed_run, ProgressSink};
use crate::runner::{run_gogdl, RunOptions, REPORTED_FAILURE, SILENT_RUN};
use crate::setup::{
    setup, withdraw_install_after_setup_failure, SetupGameInfo, SetupInstall, SetupRequest,
    SETUP_NOT_RUN_ERROR,
};
use crate::stores::{store, GogStore};

/// The fixed text of an install the TS would have thrown out of (its rejection).
pub const FAILED: &str = "gog_install:failed";

/// The line and the answer of a finished download whose game has no folder name (so no install folder to record).
const FOLDER_UNDEFINED: &str = "game info folder is undefined in GOG install";

/// The language gogdl is asked for when the caller named none.
const DEFAULT_LANGUAGE: &str = "en-US";

pub(crate) fn log(ctx: &GogCtx, level: Level, message: &str) {
    ctx.launch.log_sink.general(Prefix::Gog, level, message);
}

/// The result a run that could not start answers: its fixed text is the error.
pub(crate) fn failed_run(text: &str) -> ExecResult {
    ExecResult {
        stdout: String::new(),
        stderr: String::new(),
        full_command: String::new(),
        error: Some(text.to_string()),
        abort: None,
    }
}

/// The fixed text of an install of an app whose install or update is in flight (`gog-install-refuses-an-app-in-flight`).
pub const ALREADY_RUNNING: &str = "gog_install:already-running";

/// `GOGGame.install`. `Err` is where the TS rejected (a fixed text: no path, input or OS message), or the install or update
/// of the app is already in flight.
pub async fn install(
    ctx: &GogCtx,
    host: &RunnerHost,
    args: &InstallArgs,
    ports: &InstallPorts,
) -> Result<Status, String> {
    // One run per app: the claim is taken before the first run and held to the end of the op, so a second install or an
    // update of the app answers the fixed text instead of registering over the first run (one cancel by the app name then
    // ends only the later run). The op's own runs (the download, the install info) register under the app name; a read of the
    // same app made from anywhere else while this op is in flight does not.
    let claim =
        claim_abort_id(&ctx.launch, &args.app_name).ok_or_else(|| ALREADY_RUNNING.to_string())?;
    claim.scope(install_claimed(ctx, host, args, ports)).await
}

/// The body of `install` that runs holding the app's abort claim.
async fn install_claimed(
    ctx: &GogCtx,
    host: &RunnerHost,
    args: &InstallArgs,
    ports: &InstallPorts,
) -> Result<Status, String> {
    let app = args.app_name.as_str();
    let windows_paths = ports.windows_paths;
    let settings = run_settings(ctx);
    let password = password_of(ctx, app);
    let platform = gog_platform(&args.platform_to_install).ok_or_else(|| FAILED.to_string())?;

    if credentials::get(ctx, host).await.is_none() {
        log(
            ctx,
            Level::Error,
            &format!("Failed to install {app}: No credentials"),
        );
        return Ok(Status::error(None));
    }

    let language = args
        .install_language
        .clone()
        .unwrap_or_else(|| DEFAULT_LANGUAGE.to_string());
    let command = GogdlCommand::Download(DownloadArgs {
        app: app.to_string(),
        platform: platform.to_string(),
        path: args.path.clone(),
        support: join_path(
            windows_paths,
            &ctx.paths.gog_support_path.to_string_lossy(),
            app,
        ),
        dlcs: Dlcs::from_ids(args.install_dlcs.clone().unwrap_or_default()),
        lang: language.clone(),
        build: args.build.clone(),
        branch: args.branch.clone(),
        max_workers: settings.max_workers,
        password,
    });

    // gogdl prints no success line: the manifest it writes during the run is the proof.
    let folder_before = match game_info_or_stub(ctx, app).get("folder_name") {
        Some(Json::Str(name)) if !name.is_empty() => {
            Some(join_path(windows_paths, &args.path, name))
        }
        _ => None,
    };
    let manifest = ManifestBefore::of(ctx, app, platform, folder_before.as_deref());

    let progress = Arc::new(ProgressSink::new(ctx, app, Action::Installing));
    // The lines are read as they stream: a result keeps only the end of a long run's output.
    let watched = WatchedSink::new(Helper::Gogdl, progress.clone());
    let res = run_gogdl(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(app.to_string()),
            log_message_prefix: Some(format!("Installing {app}")),
            log_targets: vec![log_writer(app, "install", settings.disable_logs, true)],
            observe: true,
            ..RunOptions::default()
        },
        host,
        watched.clone(),
    )
    .await;
    progress.finish();
    let res = res.unwrap_or_else(|e| failed_run(e.text()));

    if res.abort == Some(true) {
        return Ok(Status::abort());
    }
    let heard = watched.heard();
    // Read now, before anything of GameLib's own could write a manifest.
    let written = manifest.written_since();
    let reported = || heard.failed.then(|| REPORTED_FAILURE.to_string());
    let silent = || (watched.silent() && !written).then(|| SILENT_RUN.to_string());
    if let Some(error) = res.error.or_else(reported).or_else(silent) {
        log(
            ctx,
            Level::Error,
            &format!("Failed to install GOG game  {app}: {error}"),
        );
        end_failed_run(ctx, app);
        let cause = heard.disk_full.then_some(FailCause::DiskFull);
        return Ok(Status::error(Some(error)).with_cause(cause));
    }
    let confirmed = written || heard.finished;
    clear_baseline(ctx, app);

    // Installation succeeded: save the new game info to the installed games store.
    let options = InstallOptions {
        branch: args.branch.clone(),
        build: args.build.clone(),
    };
    let Some(info) = install_info(ctx, host, app, Some(platform), Some(&options)).await else {
        log(
            ctx,
            Level::Error,
            "install info is undefined in GOG install",
        );
        return Ok(Status::error(None));
    };
    let game = game_info_or_stub(ctx, app);
    let is_linux_native = platform == "linux";
    let additional = if is_linux_native {
        linux_installer_version(ctx, app).await
    } else {
        None
    };

    let folder = match game.get("folder_name") {
        Some(Json::Str(name)) if !name.is_empty() => name.clone(),
        _ => {
            log(ctx, Level::Error, FOLDER_UNDEFINED);
            // The answer says why (`gog-install-folder-name-error-says-why`): the TS answered an error with no text.
            return Ok(Status::error(Some(FOLDER_UNDEFINED.to_string())));
        }
    };
    let install_path = join_path(windows_paths, &args.path, &folder);
    let on_disk = match disk_size(Path::new(&install_path)).await {
        Ok(bytes) => bytes,
        Err(_) => {
            log(
                ctx,
                Level::Error,
                "Failed to read the size of the install folder in GOG install",
            );
            return Err(FAILED.to_string());
        }
    };

    let installed = object_of(vec![
        ("platform", Some(Json::Str(platform.to_string()))),
        ("executable", Some(Json::Str(String::new()))),
        ("install_path", Some(Json::Str(install_path.clone()))),
        ("install_size", Some(Json::Str(file_size_text(on_disk)))),
        ("is_dlc", Some(Json::Bool(false))),
        (
            "version",
            additional.or_else(|| info.get("game").and_then(|g| g.get("version")).cloned()),
        ),
        ("appName", Some(Json::Str(app.to_string()))),
        (
            "installedDLCs",
            args.install_dlcs
                .as_ref()
                .map(|ids| Json::Arr(ids.iter().cloned().map(Json::Str).collect())),
        ),
        ("language", Some(Json::Str(language))),
        (
            "versionEtag",
            if is_linux_native {
                Some(Json::Str(String::new()))
            } else {
                info.get("manifest")
                    .and_then(|m| m.get("versionEtag"))
                    .cloned()
            },
        ),
        (
            "buildId",
            if is_linux_native {
                Some(Json::Str(String::new()))
            } else {
                info.get("game").and_then(|g| g.get("buildId")).cloned()
            },
        ),
        (
            "pinnedVersion",
            Some(Json::Bool(
                args.build.as_deref().is_some_and(|b| !b.is_empty()),
            )),
        ),
        // The channel an update stays on (`gog-install-records-the-branch`).
        (
            "branch",
            args.branch
                .clone()
                .filter(|b| !b.is_empty() && !is_linux_native)
                .map(Json::Str),
        ),
    ]);
    let mut list = match store(ctx, GogStore::Installed)
        .ok()
        .and_then(|store| store.get("installed"))
    {
        Some(Json::Arr(list)) => list,
        _ => Vec::new(),
    };
    list.push(installed.clone());
    write_installed(ctx, list);
    refresh_installed(ctx);

    if ctx.platform == Platform::Windows {
        log(
            ctx,
            Level::Info,
            "Windows os, running setup instructions on install",
        );
        let record = installed.to_value();
        let mut game_value = game_info_or_stub(ctx, app).to_value();
        game_value["install"] = record.clone();
        let request = SetupRequest {
            app_name: app.to_string(),
            game_info: serde_json::from_value::<SetupGameInfo>(game_value).ok(),
            install_info: serde_json::from_value::<SetupInstall>(record).ok(),
            install_redist: true,
            windows_paths,
        };
        let failed = match setup(ctx, &*ports.steps, &*ports.elevated, request).await {
            Ok(outcome) => outcome.failed_elevated_steps,
            Err(error) => {
                let title = match game.get("title") {
                    Some(Json::Str(title)) => title.clone(),
                    _ => "undefined".to_string(),
                };
                log(
                    ctx,
                    Level::Warning,
                    &format!(
                        "Failed to run setup instructions on install for {title} Error: {}",
                        error.category()
                    ),
                );
                0
            }
        };
        if failed > 0 {
            let mut game_value = game_info_or_stub(ctx, app).to_value();
            withdraw_install_after_setup_failure(ctx, app, &mut game_value, failed);
            // The in-memory installed map follows the store the withdrawal wrote.
            refresh_installed(ctx);
            return Ok(Status::error(Some(SETUP_NOT_RUN_ERROR.to_string())));
        }
    } else if is_linux_native {
        run_post_install(ctx, ports, &install_path).await;
    }
    Ok(Status {
        unconfirmed: !confirmed,
        ..Status::done()
    })
}

/// `support/postinst.sh` of a native Linux install, when the install has one (the TS `existsSync` then `spawnAsync`). A
/// script that cannot be started is one fixed line; its exit code is not read. Neither line names the path.
pub(crate) async fn run_post_install(ctx: &GogCtx, ports: &InstallPorts, install_path: &str) {
    let script = join_path(false, install_path, "support/postinst.sh");
    if !Path::new(&script).exists() {
        return;
    }
    log(ctx, Level::Info, "Running the Linux installer script");
    if ports.post_install.run(&script).await.is_err() {
        log(
            ctx,
            Level::Error,
            "Failed to run the Linux installer script",
        );
    }
}
