//! `GOGGame.update` (games.ts 1420-1730) and `getCommandParameters`: an update of an installed GOG title through
//! `gogdl update`, the install record refreshed from the new install info, the DLC the caller dropped removed through their
//! uninstallers, and `setup` (without the redistributables) or the Linux post-install script after it. A setup that fails then
//! is a warning and the update still answers done (`gog-update-setup-failure-is-a-warning`); one a retry can cure also takes
//! the game out of the bottle's `installed_games` ([`super::setup_retry`]).
//!
//! The run goes under the app name's abort id, observed, with the per-game `update` log writer. A run that failed answers
//! `error` after a `done` status update; an aborted run answers `abort` (quirk (a) of 92-11, delta
//! `gog-update-abort-answers-abort`: the TS answered `done`). The `gog-redist` entry is not a game: its update downloads the required
//! redistributables through [`crate::redist::update_redist`] with its own progress sink.
//!
//! **A native Linux game** is updated only when GOG answers its data first ([`super::linux_update_check`]), and
//! with links to its files until the download starts ([`super::linux_update_keep`]): gogdl deletes the game otherwise.
//!
//! **DLC removal** reads the install folder for `unins[0-9]{3}\.ini` files (unanchored, as the TS pattern was; scanned in name
//! order, [`uninstaller_product_ids`]), takes each one's `[InstallSettings]` `productID`, and runs the uninstaller of a
//! product the caller removed: elevated through [`crate::elevation::run_elevated_steps`] (with the DLC removal notice and its
//! lead) on Windows, else through the Wine command port. Only a `productID` the caller asked to remove is ever run
//! (T-92-113): the file name that is run is the matched `.ini`'s own name with `ini` replaced, never a string from the ini.

use std::path::Path;
use std::sync::Arc;

use gamelib_core::helper_output::{FailCause, Helper};
use gamelib_launch::runner::call_runner::{claim_abort_id, join_path, RunnerHost};
use gamelib_launch::runner::watched::WatchedSink;
use gamelib_log::Level;
use gamelib_store::json::{Json, Obj};
use regex::Regex;
use serde_json::Value;

use super::install::{failed_run, log};
use super::linux_update_check::gog_answers;
use super::linux_update_keep::{recover, Keep, KeepSink, Settled};
use super::proof::ManifestBefore;
use super::setup_retry::settle_setup_mark;
use super::uninstall::{installed_list, is_app};
use super::{
    disk_size, file_size_text, log_writer, run_settings, send_game_status, InstallPorts, Status,
    UpdateOverwrites,
};
use crate::auth::credentials;
use crate::command::{GogdlCommand, Secret, UpdateArgs};
use crate::ctx::{GogCtx, Platform};
use crate::elevation::{gog_uninstaller_switches, run_elevated_steps, ElevatedStep};
use crate::library::branches::password_of;
use crate::library::install_info::{install_info, InstallOptions};
use crate::library::overlay::{refresh_installed, REDIST_APP_NAME};
use crate::library::reads::{game_info_or_stub, installers_of, product_api};
use crate::library::updates::meta_response;
use crate::library::{installed_edit, write_installed};
use crate::parse::progress::Action;
use crate::progress_sink::{clear_baseline, end_failed_run, ProgressSink};
use crate::redist::{required_redist_list, update_redist, RedistStatus};
use crate::runner::{run_gogdl, RunOptions, REPORTED_FAILURE, SILENT_RUN};
use crate::setup::{
    announce_dlc_removal_elevation, setup, wait_for_permission_notice, SetupGameInfo, SetupInstall,
    SetupRequest, WineCommand,
};

/// The fixed text of an update the TS would have thrown out of (its rejection).
pub const FAILED: &str = "gog_update:failed";

/// The language gogdl is asked for when neither the caller nor the install names one.
const DEFAULT_LANGUAGE: &str = "en-US";

pub(crate) fn text_of(value: Option<&Json>) -> Option<String> {
    match value {
        Some(Json::Str(text)) if !text.is_empty() => Some(text.clone()),
        _ => None,
    }
}

pub(crate) fn string_list(value: Option<&Json>) -> Vec<String> {
    value
        .and_then(Json::as_array)
        .unwrap_or(&[])
        .iter()
        .filter_map(|item| item.as_str().map(str::to_string))
        .collect()
}

pub(crate) fn is_truthy(value: Option<&Json>) -> bool {
    match value {
        None | Some(Json::Null) => false,
        Some(Json::Bool(b)) => *b,
        Some(Json::Str(text)) => !text.is_empty(),
        Some(Json::Num(_)) => value.and_then(Json::as_f64).is_some_and(|n| n != 0.0),
        Some(Json::Arr(_) | Json::Obj(_)) => true,
    }
}

/// `productID` of an uninstaller's ini: the value of that key in the `[InstallSettings]` section, trimmed, a trailing
/// `;` comment dropped and one pair of quotes removed (what the `ini` package reads). `None` when there is none.
fn product_id_of(ini: &str) -> Option<String> {
    let mut in_section = false;
    for line in ini.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            in_section = name == "InstallSettings";
            continue;
        }
        if !in_section {
            continue;
        }
        let (key, value) = line.split_once('=')?;
        if key.trim() != "productID" {
            continue;
        }
        let value = value.split(';').next().unwrap_or("").trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(value);
        return Some(value.to_string());
    }
    None
}

/// The uninstallers of an install folder: each file whose name holds `unins` and three digits and `.ini` (unanchored, as
/// the TS pattern was), in name order, with the `productID` of its `[InstallSettings]` section. A file that cannot be read
/// or has no such section is left out. `Err` is a folder that cannot be listed.
pub fn uninstaller_product_ids(install_path: &Path) -> std::io::Result<Vec<(String, String)>> {
    let pattern = Regex::new(r"unins[0-9]{3}\.ini").expect("a fixed pattern");
    let mut names: Vec<String> = std::fs::read_dir(install_path)?
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| pattern.is_match(name))
        .collect();
    names.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    let mut found = Vec::new();
    for name in names {
        let Ok(bytes) = std::fs::read(install_path.join(&name)) else {
            continue;
        };
        if let Some(product_id) = product_id_of(&String::from_utf8_lossy(&bytes)) {
            found.push((name, product_id));
        }
    }
    Ok(found)
}

/// `getLinuxInstallerInfo(appName)`: the version of GOG's first Linux installer, `None` when GOG did not answer or lists none.
pub(crate) async fn linux_installer_version(ctx: &GogCtx, app_name: &str) -> Option<Json> {
    let response = product_api(ctx, app_name, &["downloads"], None).await?;
    installers_of(&response)
        .iter()
        .find(|installer| installer.get("os").and_then(Json::as_str) == Some("linux"))
        .map(|installer| installer.get("version").cloned().unwrap_or(Json::Null))
}

/// Sets `key` to `value`, or drops it when there is none (a JS property assigned `undefined` is not written).
fn set_or_drop(record: &mut Obj, key: &str, value: Option<Json>) {
    match value {
        Some(value) => {
            record.insert_js(key, value);
        }
        None => {
            record.remove(key);
        }
    }
}

/// Runs file work off the async threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> std::io::Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(std::io::Error::other)?
}

/// Logs what became of the links of a Linux game's files. Answers whether gogdl had emptied its manifest.
fn settle_links(ctx: &GogCtx, app: &str, settled: std::io::Result<Settled>) -> bool {
    match settled {
        Ok(settled) => {
            if settled.restored > 0 {
                log(
                    ctx,
                    Level::Warning,
                    &format!(
                        "Put back {} files of {app} that a failed update had deleted",
                        settled.restored
                    ),
                );
            }
            settled.emptied
        }
        Err(_) => {
            log(
                ctx,
                Level::Error,
                &format!(
                    "Could not settle the links to the files of {app}; the next update tries again"
                ),
            );
            false
        }
    }
}

/// The fixed text of an update of an app whose install or update is in flight (`gog-install-refuses-an-app-in-flight`).
pub const ALREADY_RUNNING: &str = "gog_update:already-running";

/// `GOGGame.update`. `Err` is where the TS rejected (a fixed text: no path, input or OS message), or the install or update
/// of the app is already in flight.
pub async fn update(
    ctx: &GogCtx,
    host: &RunnerHost,
    app: &str,
    overwrites: Option<&UpdateOverwrites>,
    ports: &InstallPorts,
) -> Result<Status, String> {
    // The abort id is claimed for the whole op, as an install claims it.
    let claim = claim_abort_id(&ctx.launch, app).ok_or_else(|| ALREADY_RUNNING.to_string())?;
    claim
        .scope(update_claimed(ctx, host, app, overwrites, ports))
        .await
}

/// The body of `update` that runs holding the app's abort claim.
async fn update_claimed(
    ctx: &GogCtx,
    host: &RunnerHost,
    app: &str,
    overwrites: Option<&UpdateOverwrites>,
    ports: &InstallPorts,
) -> Result<Status, String> {
    if app == REDIST_APP_NAME {
        return update_redist_entry(ctx, host, overwrites).await;
    }
    let windows_host = ctx.platform == Platform::Windows;
    let settings = run_settings(ctx);
    let game = game_info_or_stub(ctx, app);
    let install = game.get("install");
    let platform = text_of(install.and_then(|i| i.get("platform")));
    let installed_dlcs = string_list(install.and_then(|i| i.get("installedDLCs")));
    let with_dlcs =
        is_truthy(install.and_then(|i| i.get("installedWithDLCs"))) || !installed_dlcs.is_empty();
    let stored_branch = text_of(install.and_then(|i| i.get("branch")));
    let stored_language = text_of(install.and_then(|i| i.get("language")));
    let install_path = text_of(install.and_then(|i| i.get("install_path")));
    let password = password_of(ctx, app);
    let credentials = credentials::get(ctx, host).await;
    let (Some(platform), Some(credentials)) = (platform, credentials) else {
        return Ok(Status::error(None));
    };
    let Some(install_path) = install_path else {
        log(
            ctx,
            Level::Error,
            &format!("Failed to update {app}: not installed"),
        );
        return Ok(Status::error(None));
    };

    // The caller dropped DLC: run the uninstaller of each one (a Windows build, with a prefix that exists on a host that is
    // not Windows).
    if let Some(wanted) = overwrites.and_then(|o| o.dlcs.as_ref()) {
        let removed: Vec<&String> = installed_dlcs
            .iter()
            .filter(|dlc| !wanted.contains(dlc))
            .collect();
        let game_settings = ports.steps.game_settings(app);
        let prefix_exists = game_settings
            .get("winePrefix")
            .and_then(Value::as_str)
            .is_some_and(|prefix| !prefix.is_empty() && Path::new(prefix).exists());
        if !removed.is_empty() && platform == "windows" && (windows_host || prefix_exists) {
            let uninstallers = uninstaller_product_ids(Path::new(&install_path))
                .map_err(|_| FAILED.to_string())?;
            for (ini_file, product_id) in uninstallers {
                if !removed.iter().any(|dlc| **dlc == product_id) {
                    continue;
                }
                let exe = ini_file.replacen("ini", "exe", 1);
                if windows_host {
                    // Each uninstaller is its own prompt, so each gets the notice and its lead.
                    let title = match game.get("title") {
                        Some(Json::Str(title)) => title.clone(),
                        _ => String::new(),
                    };
                    if announce_dlc_removal_elevation(ctx, &title)
                        && !wait_for_permission_notice(ctx).await
                    {
                        return Err(FAILED.to_string());
                    }
                    let step = ElevatedStep {
                        file_path: exe,
                        args: gog_uninstaller_switches(&product_id),
                        working_directory: Some(install_path.clone()),
                    };
                    run_elevated_steps(ctx, &*ports.elevated, &[step])
                        .await
                        .map_err(|_| FAILED.to_string())?;
                } else {
                    let mut parts = vec![exe];
                    parts.extend(gog_uninstaller_switches(&product_id));
                    let _ = ports
                        .steps
                        .run_wine_command(WineCommand {
                            command_parts: parts,
                            game_settings: game_settings.clone(),
                            wait: false,
                            proton_verb: "run".to_string(),
                            game_install_path: None,
                            skip_prefix_check: false,
                            start_folder: Some(install_path.clone()),
                        })
                        .await;
                }
            }
        }
    }

    let language = overwrites
        .and_then(|o| o.language.clone())
        .filter(|l| !l.is_empty())
        .or(stored_language)
        .unwrap_or_else(|| DEFAULT_LANGUAGE.to_string());
    let (dlc_switch, dlc_ids) = match overwrites.and_then(|o| o.dlcs.as_ref()) {
        Some(wanted) => (
            !wanted.is_empty(),
            if wanted.is_empty() {
                installed_dlcs.clone()
            } else {
                wanted.clone()
            },
        ),
        None => (with_dlcs, installed_dlcs.clone()),
    };
    // The branch the update is for: the one the caller named (an empty one is GOG's default channel, so the game leaves the
    // one it is on), else the one the game is installed on (`gog-update-keeps-the-installed-branch`).
    let named_branch = overwrites.and_then(|o| o.branch.clone());
    let branch_is_named = named_branch.is_some();
    let effective_branch = named_branch.or(stored_branch).filter(|b| !b.is_empty());
    // gogdl deletes the files of a native Linux game when GOG answers it an error, so ask GOG first and do not start it then.
    let mut keep = None;
    if platform == "linux" {
        let folder = std::path::PathBuf::from(&install_path);
        settle_links(ctx, app, blocking(move || recover(&folder)).await);
        let token = credentials.access_token().map(Secret::new);
        if let Err(reason) = gog_answers(ctx, app, token.as_ref(), dlc_switch).await {
            log(
                ctx,
                Level::Error,
                &format!(
                    "Failed to update {app}: {reason}; the installed files are left as they are"
                ),
            );
            send_game_status(ctx, app, "done");
            return Ok(Status::error(None));
        }
        let folder = std::path::PathBuf::from(&install_path);
        keep = blocking(move || Keep::make(&folder))
            .await
            .unwrap_or_else(|_| {
                log(
                    ctx,
                    Level::Warning,
                    &format!("Updating {app} without links to its files: they could not be made"),
                );
                None
            });
    }
    let command = GogdlCommand::Update(UpdateArgs {
        app: app.to_string(),
        platform: platform.clone(),
        path: install_path.clone(),
        support: join_path(
            windows_host,
            &ctx.paths.gog_support_path.to_string_lossy(),
            app,
        ),
        with_dlcs: dlc_switch,
        lang: language.clone(),
        dlcs: dlc_ids,
        max_workers: settings.max_workers,
        build: overwrites.and_then(|o| o.build.clone()),
        branch: effective_branch.clone(),
        password,
    });

    // gogdl prints no success line: a manifest it rewrites during the run is the proof.
    let manifest = ManifestBefore::of(ctx, app, &platform, Some(&install_path));
    let progress = Arc::new(ProgressSink::new(ctx, app, Action::Updating));
    // The lines are read as they stream: a result keeps only the end of a long run's output.
    let watched = WatchedSink::new(Helper::Gogdl, progress.clone());
    let guarded = KeepSink::new(watched.clone(), keep);
    let res = run_gogdl(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(app.to_string()),
            log_message_prefix: Some(format!("Updating {app}")),
            log_targets: vec![log_writer(app, "update", settings.disable_logs, true)],
            observe: true,
            ..RunOptions::default()
        },
        host,
        guarded.clone(),
    )
    .await;
    progress.finish();
    let res = res.unwrap_or_else(|e| failed_run(e.text()));

    let heard = watched.heard();
    // Read now, before anything of GameLib's own could write a manifest.
    let written = manifest.written_since();
    let silent = watched.silent() && !written;
    let failed = res.error.is_some() || res.abort == Some(true) || heard.failed || silent;
    let emptied = settle_links(ctx, app, guarded.settle(failed).await);

    // The abort is read before the error (`gog-update-abort-answers-abort`): the run the user ended answers `abort`, as an
    // aborted install does, so the download manager does not mark an update it never finished as done. The resume baseline
    // stays, for the resume.
    if res.abort == Some(true) {
        return Ok(Status::abort());
    }
    let reported = || (heard.failed || emptied).then(|| REPORTED_FAILURE.to_string());
    let nothing_done = || silent.then(|| SILENT_RUN.to_string());
    if let Some(error) = res.error.or_else(reported).or_else(nothing_done) {
        log(
            ctx,
            Level::Error,
            &format!("Failed to update {app}: {error}"),
        );
        send_game_status(ctx, app, "done");
        // Its baseline is dropped and the saved total kept: a retry may continue the download.
        end_failed_run(ctx, app);
        let cause = heard.disk_full.then_some(FailCause::DiskFull);
        return Ok(Status::error(None).with_cause(cause));
    }
    let confirmed = written || heard.finished;
    // A run that finished is no pause: its baseline is spent (`gog-update-clears-the-resume-baseline`).
    clear_baseline(ctx, app);

    let not_installed = || {
        log(
            ctx,
            Level::Error,
            &format!("Failed to update {app}: not found in installed store"),
        );
        send_game_status(ctx, app, "done");
        Ok(Status::error(None))
    };
    let Some(record) = installed_list(ctx)
        .into_iter()
        .find(|entry| is_app(entry, app))
    else {
        return not_installed();
    };
    if !matches!(record, Json::Obj(_)) {
        return Ok(Status::error(None));
    }
    // What the update changes, put on the record as it stands once everything slow is done.
    let mut changes: Vec<(&str, Option<Json>)> = Vec::new();

    if platform != "linux" {
        let options = InstallOptions {
            branch: effective_branch.clone(),
            build: overwrites.and_then(|o| o.build.clone()),
        };
        let info = install_info(ctx, host, app, Some(&platform), Some(&options)).await;
        let etag = info
            .as_ref()
            .and_then(|i| i.get("manifest"))
            .and_then(|m| m.get("versionEtag"))
            .and_then(Json::as_str)
            .map(str::to_string);
        // The build list names the newest build only. A build the caller named keeps its own etag, so an older one is still
        // offered its update (`gog-update-to-a-named-build-records-its-etag`).
        let named_build = overwrites
            .and_then(|o| o.build.as_deref())
            .is_some_and(|build| !build.is_empty());
        let etag = if named_build {
            etag
        } else {
            // The TS asked the CDN before it looked at whether the install info was there.
            meta_response(ctx, app, &platform, etag.as_deref(), None)
                .await
                .map_err(|_| {
                    log(
                        ctx,
                        Level::Error,
                        "Failed to update: the build list could not be had",
                    );
                    FAILED.to_string()
                })?
                .etag
        };
        let Some(info) = info else {
            return Ok(Status::error(None));
        };
        let game_part = info.get("game");
        changes.push(("buildId", game_part.and_then(|g| g.get("buildId")).cloned()));
        changes.push(("version", game_part.and_then(|g| g.get("version")).cloned()));
        // The record keeps the branch it was installed on unless the caller named another one.
        if branch_is_named {
            changes.push(("branch", effective_branch.map(Json::Str)));
        }
        changes.push(("language", Some(Json::Str(language))));
        changes.push(("versionEtag", etag.map(Json::Str)));
    } else {
        let Some(version) = linux_installer_version(ctx, app).await else {
            return Ok(Status::error(None));
        };
        changes.push(("version", Some(version)));
    }
    if let Some(wanted) = overwrites.and_then(|o| o.dlcs.as_ref()) {
        changes.push((
            "installedDLCs",
            Some(Json::Arr(wanted.iter().cloned().map(Json::Str).collect())),
        ));
    }
    let record_path = text_of(record.get("install_path")).unwrap_or(install_path);
    let on_disk = disk_size(Path::new(&record_path)).await.map_err(|_| {
        log(
            ctx,
            Level::Error,
            "Failed to read the size of the install folder in GOG update",
        );
        FAILED.to_string()
    })?;
    changes.push(("install_size", Some(Json::Str(file_size_text(on_disk)))));
    let edit = installed_edit();
    let mut list = installed_list(ctx);
    let Some(Json::Obj(stored)) = list.iter_mut().find(|entry| is_app(entry, app)) else {
        return not_installed();
    };
    for (key, value) in changes {
        set_or_drop(stored, key, value);
    }
    let record = stored.clone();
    write_installed(ctx, list);
    drop(edit);
    refresh_installed(ctx);

    // A prefix that exists, or a Windows host: the setup an update may owe (without the redistributables). The update is done
    // once the files and record are written: a setup failure after that is reported, not the update's answer (WR-28).
    let game_settings = ports.steps.game_settings(app);
    let prefix_exists = game_settings
        .get("winePrefix")
        .and_then(Value::as_str)
        .is_some_and(|prefix| !prefix.is_empty() && Path::new(prefix).exists());
    let record_platform = text_of(record.get("platform"));
    if record_platform.as_deref() == Some("windows") && (windows_host || prefix_exists) {
        let record_value = Json::Obj(record.clone()).to_value();
        let mut game_value = game_info_or_stub(ctx, app).to_value();
        game_value["install"] = record_value.clone();
        let request = SetupRequest {
            app_name: app.to_string(),
            game_info: serde_json::from_value::<SetupGameInfo>(game_value).ok(),
            install_info: serde_json::from_value::<SetupInstall>(record_value).ok(),
            install_redist: false,
            windows_paths: ports.windows_paths,
        };
        let result = setup(ctx, &*ports.steps, &*ports.elevated, request).await;
        if let Err(error) = &result {
            log(
                ctx,
                Level::Warning,
                &format!(
                    "Failed to run setup instructions on update: {}",
                    error.category()
                ),
            );
        }
        // A setup owed another run gives up its mark, so the next Play runs it (WR-30).
        settle_setup_mark(ctx, app, &game_settings, result.err());
    } else if record_platform.as_deref() == Some("linux") {
        super::install::run_post_install(ctx, ports, &record_path).await;
    }
    send_game_status(ctx, app, "done");
    ctx.emitter().emit(
        "pushGameToLibrary",
        vec![game_info_or_stub(ctx, app).to_value()],
    );
    Ok(Status {
        unconfirmed: !confirmed,
        ..Status::done()
    })
}

/// The update of the `gog-redist` entry: the required redistributables plus the requested dependencies, downloaded through
/// `gogdl redist`, with the entry's own progress sink.
async fn update_redist_entry(
    ctx: &GogCtx,
    host: &RunnerHost,
    overwrites: Option<&UpdateOverwrites>,
) -> Result<Status, String> {
    let mut redist = required_redist_list(ctx).map_err(|_| FAILED.to_string())?;
    for dependency in overwrites
        .and_then(|o| o.dependencies.as_ref())
        .into_iter()
        .flatten()
    {
        if !redist.contains(dependency) {
            redist.push(dependency.clone());
        }
    }
    let progress = Arc::new(ProgressSink::new(ctx, REDIST_APP_NAME, Action::Updating));
    let status = update_redist(ctx, &redist, host, progress.clone()).await;
    progress.finish();
    Ok(redist_status(status))
}

/// The download manager's answer for a redist update: an aborted run is `abort`, never `done` (WR-01).
fn redist_status(status: RedistStatus) -> Status {
    match status {
        RedistStatus::Done => Status::done(),
        RedistStatus::Error => Status::error(None),
        RedistStatus::Abort => Status::abort(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_redist_update_answers_abort_for_an_aborted_run_and_keeps_done_and_error() {
        assert_eq!(redist_status(RedistStatus::Abort), Status::abort());
        assert_eq!(redist_status(RedistStatus::Done), Status::done());
        assert_eq!(redist_status(RedistStatus::Error), Status::error(None));
    }

    #[test]
    fn the_product_id_is_the_install_settings_one() {
        let ini =
            "[Other]\nproductID=1\n[InstallSettings]\n; a comment\nproductID = 2088 ; trailing\n";
        assert_eq!(product_id_of(ini), Some("2088".to_string()));
        assert_eq!(product_id_of("[InstallSettings]\nname=x\n"), None);
        assert_eq!(product_id_of("productID=7\n"), None);
        assert_eq!(
            product_id_of("[InstallSettings]\nproductID=\"55\"\n"),
            Some("55".to_string())
        );
    }

    #[test]
    fn uninstallers_are_found_unanchored_in_name_order_with_only_a_product_id() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
        write("unins001.ini", "[InstallSettings]\nproductID=22\n");
        write("unins000.ini", "[InstallSettings]\nproductID=11\n");
        write("xunins002.ini", "[InstallSettings]\nproductID=33\n");
        write("unins003.ini", "[Other]\nproductID=44\n");
        write("unins00.ini", "[InstallSettings]\nproductID=55\n");
        write("unins004.exe", "");
        let found = uninstaller_product_ids(dir.path()).unwrap();
        assert_eq!(
            found,
            vec![
                ("unins000.ini".to_string(), "11".to_string()),
                ("unins001.ini".to_string(), "22".to_string()),
                ("xunins002.ini".to_string(), "33".to_string()),
            ]
        );
    }
}
