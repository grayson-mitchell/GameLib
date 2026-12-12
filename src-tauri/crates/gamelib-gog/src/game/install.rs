//! `GOGGame.install` (games.ts 429-641): a first download of a GOG title through `gogdl download`, then the install record.
//!
//! The run goes under the app name's abort id, observed (the progress parser sees every chunk and the run is never joined to
//! an identical one), with the per-game `install` log writer, through [`crate::runner::run_gogdl`]. The result is `abort` for
//! an aborted run (the resume baseline stays, so a resumed download counts the bytes finished before the pause), `error`
//! (logged, baseline cleared) for a failed one, and, for a finished one, the install record written to `installed.json`
//! (the TS key order) and the in-memory installed map refreshed (`library::overlay::refresh_installed`, the frame the
//! renderer's library mirror reads).
//!
//! **Secrets.** The branch password reaches gogdl only as a [`Secret`](crate::command::Secret) after `--password`: it is in
//! no log line, no frame, no answer and no error. A thrown text is the fixed `gog_install:failed`.

use std::path::Path;
use std::sync::Arc;

use gamelib_launch::runner::call_runner::{join_path, ExecResult, RunnerHost};
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;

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
use crate::progress_sink::{clear_baseline, ProgressSink};
use crate::runner::{run_gogdl, RunOptions};
use crate::stores::{store, GogStore};

/// The fixed text of an install the TS would have thrown out of (its rejection).
pub const FAILED: &str = "gog_install:failed";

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

/// `GOGGame.install`. `Err` is where the TS rejected (a fixed text: no path, input or OS message).
pub async fn install(
    ctx: &GogCtx,
    host: &RunnerHost,
    args: &InstallArgs,
    ports: &InstallPorts,
) -> Result<Status, String> {
    let _ = ports;
    let app = args.app_name.as_str();
    let windows_host = ctx.platform == Platform::Windows;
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
            windows_host,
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

    let progress = Arc::new(ProgressSink::new(ctx, app, Action::Installing));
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
        progress.clone(),
    )
    .await;
    progress.finish();
    let res = res.unwrap_or_else(|e| failed_run(e.text()));

    if res.abort == Some(true) {
        return Ok(Status::abort());
    }
    if let Some(error) = res.error {
        log(
            ctx,
            Level::Error,
            &format!("Failed to install GOG game  {app}: {error}"),
        );
        clear_baseline(ctx, app);
        return Ok(Status::error(Some(error)));
    }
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

    let folder = match game.get("folder_name") {
        Some(Json::Str(name)) if !name.is_empty() => name.clone(),
        _ => {
            log(
                ctx,
                Level::Error,
                "game info folder is undefined in GOG install",
            );
            return Ok(Status::error(None));
        }
    };
    let install_path = join_path(windows_host, &args.path, &folder);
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
            info.get("game").and_then(|g| g.get("version")).cloned(),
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
    ]);
    let mut list = match store(ctx, GogStore::Installed)
        .ok()
        .and_then(|store| store.get("installed"))
    {
        Some(Json::Arr(list)) => list,
        _ => Vec::new(),
    };
    list.push(installed);
    write_installed(ctx, list);
    refresh_installed(ctx);
    Ok(Status::done())
}
