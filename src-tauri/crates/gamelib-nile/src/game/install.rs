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
//! **A run that exits 0 is not taken at its word** (quick 261228-8i2). nile 1.2.0 can lose a file on a full disk or a dropped
//! connection, say `Download complete`, write its record and exit 0. So after a run that was not aborted GameLib judges it:
//! an error of the run, a line by which nile says it gave up ([`gamelib_core::helper_output`]) or a file of the stored
//! manifest that is missing or of another size ([`super::files`]) is a failure. Whole files and `Download complete` are done.
//! Everything else, a manifest that cannot be read among it, is done and `unconfirmed`.
//!
//! - **install** writes nothing itself while nile runs: nile writes `installed.json`. A failed one is forgotten
//!   ([`super::before`]), its files kept. Any other is followed by the Windows setup (`setup.rs`), the install state (so a
//!   withdrawn install is never recorded as installed) and the install-end line.
//! - **update** is the same run with `update`, then the `done` status update. Only the files that differ between the old and
//!   the new manifest are checked, so a settings file or a mod the update does not touch never fails it. An update that
//!   changes nothing (nile says `Game is up to date`, also after a quit that came between nile's record and GameLib's check)
//!   has every size checked, and a file that differs is `unconfirmed`, never a failure. A failed update gets the old record
//!   and manifest back, so it is offered again.
//! - **repair** (Verify) compares the contents of every file with the installed version's manifest. When all match, nile is
//!   not started. Otherwise it is `nile verify` over the install path, unobserved (no progress), and then the damaged files
//!   are read again: nile never says whether it repaired anything, so the answer carries both counts
//!   ([`gamelib_core::helper_output::FileCheck`]) beside the run's `ExecResult`. `nile verify` stores the newest version's
//!   manifest over the installed one, so that is read before the run and put back after it ([`super::before`]). Without a
//!   manifest that can be compared with, nile runs alone and the answer has no counts.
//!   nile asks for free space for every file of the installed version, however few are damaged, and stops when there is
//!   less. The answer then carries that size ([`NEEDED_BYTES_FIELD`]).
//! - **stop** ends the run registered under the app name, and a Verify that is reading files.
//!
//! **Cancel, pause and quit** end a run as before. An abort is read first and writes nothing. A quit drops the op, and the
//! check of the files, on its blocking thread, stops at its next file or block. This is the shutdown contract: the op holds
//! its one `nile` registrant only while it works, so a quit that drops the op releases it at once, and the thread that is
//! still reading writes nothing and holds no registrant, so the exit never waits for it. A Stop of a Verify cancels the one
//! token the reading looks at, a child of the shutdown token ([`crate::ctx::NileCtx::watch_verify`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::helper_output::{
    FailCause, FileCheck, Heard, Helper, OutputWatch, FILE_CHECK_FIELD, NEEDED_BYTES_FIELD,
};
use gamelib_core::process::Pipe;
use gamelib_launch::runner::call_runner::{claim_abort_id, ExecResult, RunnerHost};
use gamelib_launch::runner::stream::NullSink;
use gamelib_launch::runner::watched::WatchedSink;
use gamelib_log::Level;
use gamelib_store::json::Json;
use serde_json::{json, Value};

use super::before::{show_not_installed, RunBefore};
use super::files::{self, NO_SPACE_LEFT};
use super::progress_sink::ProgressSink;
use super::{game_info_or_stub, log_writer, run_settings, InstallArgs, Status};
use crate::command::NileCommand;
use crate::ctx::{NileCtx, Platform};
use crate::library::install_info::install_state;
use crate::library::load::{get_game_info, get_install_metadata, remove_from_installed_config};
use crate::library::log;
use crate::manifest::{self, ManifestFile};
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

/// The error of a run in which nile says it gave up and still exits 0.
const NILE_FAILED: &str = "nile reported a failed download";
/// The error of a run after which a file is missing or not what the manifest says.
const FILES_DAMAGED: &str = "some files are missing or incomplete";
/// The error of a run after which `installed.json` has no record of the game in the folder it was to be in, or cannot be read.
/// nile writes that file last and exits 0 also when a full disk cut it off.
const NOT_RECORDED: &str = "nile left no record of the game in its folder";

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
    take_out_record(ctx, app_name);
    log(
        ctx,
        Level::Warning,
        &format!(
            "Amazon setup did not finish for {title} failedPrograms={blocking_failures} so it is not marked installed; its downloaded files were left in place"
        ),
    );
    Status::error(SETUP_NOT_FINISHED.to_string())
}

/// Takes the game's record out and shows it as not installed. The manifest stays, so that Install again only runs the setup.
fn take_out_record(ctx: &NileCtx, app_name: &str) {
    remove_from_installed_config(ctx, app_name);
    show_not_installed(ctx, app_name);
}

/// The record's `path` (`getInstallMetadata(...)?.path`).
fn metadata_path(ctx: &NileCtx, app_name: &str) -> Option<String> {
    match get_install_metadata(ctx, app_name)?.get("path") {
        Some(Json::Str(path)) => Some(path.clone()),
        _ => None,
    }
}

/// The manifest nile has stored for the game; `None` when there is none or it cannot be read.
fn stored_manifest(ctx: &NileCtx, app_name: &str) -> Option<Vec<ManifestFile>> {
    let bytes = std::fs::read(ctx.paths.manifest(app_name)?).ok()?;
    manifest::read(&bytes)
}

/// Which files of the manifest a run had to bring.
enum Scope<'a> {
    /// An install: every file.
    Install,
    /// An update: those that differ from the manifest nile had stored before it (`None`: it had none).
    Update(Option<&'a [u8]>),
}

/// The files to look at after a run.
struct Look {
    files: Vec<ManifestFile>,
    /// The whole new manifest.
    manifest: Vec<ManifestFile>,
    /// Whether a damaged file among `files` means the run failed. Not so where an update changed nothing that can be named:
    /// a file the update lost and one that the user or the game edited then look the same.
    damage_is_failure: bool,
}

/// The files a run is judged by; `None` when a manifest it needs is missing or cannot be read.
fn look(ctx: &NileCtx, app_name: &str, scope: Scope<'_>) -> Option<Look> {
    let manifest = stored_manifest(ctx, app_name)?;
    let old = match scope {
        Scope::Install | Scope::Update(None) => None,
        Scope::Update(Some(bytes)) => Some(manifest::read(bytes)?),
    };
    let changed = files::changed(old.as_deref(), &manifest);
    Some(Look {
        damage_is_failure: !changed.is_empty(),
        files: if changed.is_empty() {
            manifest.clone()
        } else {
            changed
        },
        manifest,
    })
}

/// Why nothing confirms a run, as the warning says it.
const NOT_CHECKED: &str = "its files could not be checked";
/// The same for an update that changed nothing that can be named and left a file that differs.
const SIZES_DIFFER: &str = "not every file has its expected size";

/// What GameLib makes of a run that was not aborted.
enum Verdict {
    /// The files are whole and nile said it ended.
    Confirmed,
    /// Nothing says it failed, and nothing says it worked: the warning's reason.
    Unconfirmed(&'static str),
    Failed {
        error: String,
        cause: Option<FailCause>,
    },
    /// A shutdown ended the check of the files.
    Stopped,
}

/// Whether next to no space is left on the disk of `folder`.
fn no_space(ctx: &NileCtx, folder: &Path) -> bool {
    ctx.free_bytes(folder)
        .is_some_and(|free| free < NO_SPACE_LEFT)
}

/// The cause of a failed run: a full disk when nile says so, or when files are damaged and next to no space is left in the
/// game's folder; else, with damaged files, that they are incomplete.
fn cause_of(ctx: &NileCtx, heard: Heard, damaged: u64, folder: Option<&Path>) -> Option<FailCause> {
    if heard.disk_full {
        return Some(FailCause::DiskFull);
    }
    if damaged == 0 {
        return None;
    }
    Some(if folder.is_some_and(|folder| no_space(ctx, folder)) {
        FailCause::DiskFull
    } else {
        FailCause::Incomplete
    })
}

/// Judges a run from how it ended, what nile printed and the files in the folder of the record (`None`: the run left no
/// record of the game where it was to be, which is a failure whatever its exit status says).
async fn verdict(
    ctx: &NileCtx,
    app_name: &str,
    res: &ExecResult,
    heard: Heard,
    folder: Option<&Path>,
    scope: Scope<'_>,
) -> Verdict {
    if let Some(error) = &res.error {
        return Verdict::Failed {
            error: error.clone(),
            cause: cause_of(ctx, heard, 0, folder),
        };
    }
    let Some(folder) = folder else {
        let error = if heard.failed {
            NILE_FAILED
        } else {
            NOT_RECORDED
        };
        let full = heard.disk_full || no_space(ctx, &ctx.paths.nile_config);
        return Verdict::Failed {
            error: error.to_string(),
            cause: full.then_some(FailCause::DiskFull),
        };
    };
    // The damaged files among those looked at, and whether they mean a failure.
    let damaged = match look(ctx, app_name, scope) {
        Some(look) => {
            let token = ctx.shutdown().token();
            let damaged = files::check_sizes(
                folder.to_path_buf(),
                look.files,
                look.manifest,
                token.clone(),
            )
            .await;
            if damaged.is_none() && token.is_cancelled() {
                return Verdict::Stopped;
            }
            damaged.map(|damaged| (damaged, look.damage_is_failure))
        }
        None => None,
    };
    let lost = match damaged {
        Some((damaged, true)) => damaged,
        _ => 0,
    };
    let error = if heard.failed {
        NILE_FAILED
    } else if lost > 0 {
        FILES_DAMAGED
    } else {
        return match damaged {
            Some((0, _)) if heard.finished => Verdict::Confirmed,
            Some((1.., false)) => Verdict::Unconfirmed(SIZES_DIFFER),
            _ => Verdict::Unconfirmed(NOT_CHECKED),
        };
    };
    Verdict::Failed {
        error: error.to_string(),
        cause: cause_of(ctx, heard, lost, Some(folder)),
    }
}

/// The folder nile recorded for the game.
fn game_folder(ctx: &NileCtx, app_name: &str) -> Option<PathBuf> {
    metadata_path(ctx, app_name)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
}

/// The done answer of a run, with its one warning when nothing confirms it. `done` is the warning's first word.
fn done_with(ctx: &NileCtx, done: &str, app_name: &str, doubt: Option<&str>) -> Status {
    let Some(why) = doubt else {
        return Status::done();
    };
    log(
        ctx,
        Level::Warning,
        &format!("{done} {app_name}, but {why}"),
    );
    Status {
        unconfirmed: true,
        ..Status::done()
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
    let before = RunBefore::read(ctx, app);
    let progress = Arc::new(ProgressSink::new(ctx, app, Action::Installing));
    let watched = WatchedSink::new(Helper::Nile, progress);
    let res = run_nile(
        ctx,
        &command,
        RunOptions {
            log_targets: vec![log_writer(app, "install", settings.disable_logs, true)],
            ..RunOptions::default()
        },
        host,
        watched.clone(),
    )
    .await
    .unwrap_or_else(|e| failed_run(e.text()));

    if res.abort == Some(true) {
        return Status::abort();
    }
    // Before the setup, which may rewrite files of the game.
    let folder = game_folder(ctx, app);
    let heard = watched.heard();
    let doubt = match verdict(ctx, app, &res, heard, folder.as_deref(), Scope::Install).await {
        Verdict::Confirmed => None,
        Verdict::Unconfirmed(why) => Some(why),
        Verdict::Stopped => return Status::abort(),
        Verdict::Failed { error, cause } => {
            if !error.contains("signal") {
                log(
                    ctx,
                    Level::Error,
                    &format!("Failed to install {app} {error}"),
                );
            }
            before.forget(ctx);
            return Status::error(error).with_cause(cause);
        }
    };

    if ctx.platform == Platform::Windows {
        let path = metadata_path(ctx, app);
        let blocking = match setup(ctx, ports, app, path.as_deref()).await {
            Ok(outcome) => outcome.blocking_failures,
            // The TS let a setup rejection reject the install; here it is the install's error, in a fixed word, and the
            // game is not recorded, as after a withdrawal.
            Err(error) => {
                take_out_record(ctx, app);
                return Status::error(error.category().to_string());
            }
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
    done_with(ctx, "Installed", app, doubt)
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
    // The files an update did not change are in no way checked, so a folder that is gone must not be filled with the others.
    let Some(folder) = game_folder(ctx, app).filter(|folder| folder.is_dir()) else {
        let error = format!("Could not find install path for {app}");
        log(ctx, Level::Error, &error);
        return Status::error(error);
    };
    let settings = run_settings(ctx, max_workers);
    let command = NileCommand::Update {
        path: folder.to_string_lossy().into_owned(),
        max_workers: settings.max_workers,
        app: app.to_string(),
    };
    let before = RunBefore::read(ctx, app);
    let progress = Arc::new(ProgressSink::new(ctx, app, Action::Updating));
    let watched = WatchedSink::new(Helper::Nile, progress);
    let res = run_nile(
        ctx,
        &command,
        RunOptions {
            log_targets: vec![log_writer(app, "update", settings.disable_logs, true)],
            ..RunOptions::default()
        },
        host,
        watched.clone(),
    )
    .await
    .unwrap_or_else(|e| failed_run(e.text()));

    if res.abort == Some(true) {
        return Status::abort();
    }
    let heard = watched.heard();
    let folder = game_folder(ctx, app).filter(|now| *now == folder);
    let scope = Scope::Update(before.manifest());
    let doubt = match verdict(ctx, app, &res, heard, folder.as_deref(), scope).await {
        Verdict::Confirmed => None,
        Verdict::Unconfirmed(why) => Some(why),
        Verdict::Stopped => return Status::abort(),
        Verdict::Failed { error, cause } => {
            if !error.contains("signal") {
                log(
                    ctx,
                    Level::Error,
                    &format!("Failed to update {app} {error}"),
                );
            }
            before.put_back(ctx);
            return Status::error(error).with_cause(cause);
        }
    };
    ctx.emitter().emit(
        "gameStatusUpdate",
        vec![json!({ "appName": app, "runner": "nile", "status": "done" })],
    );
    done_with(ctx, "Updated", app, doubt)
}

/// `NileGame.repair`: `nile verify --path <install path> <app>`. Always an answer, except for an app in flight: a game with no
/// install path answers its own error without running nile, and a run that could not start is the result's `error`.
pub async fn repair(ctx: &NileCtx, host: &RunnerHost, app: &str) -> Result<Value, String> {
    let claim =
        claim_abort_id(&ctx.launch, app).ok_or_else(|| REPAIR_ALREADY_RUNNING.to_string())?;
    claim.scope(repair_claimed(ctx, host, app)).await
}

/// What a Verify that was stopped answers.
fn stopped_verify() -> Value {
    json!({ "stderr": "", "stdout": "", "abort": true })
}

/// Whether a finished run's output names a full disk.
fn named_full_disk(res: &ExecResult) -> bool {
    let mut watch = OutputWatch::new(Helper::Nile);
    watch.chunk(Pipe::Stderr, &res.stderr);
    watch.heard().disk_full
}

/// The size of every file of a manifest: the free space `nile verify` asks for.
fn whole_size(manifest: &[u8]) -> Option<u64> {
    manifest::read(manifest)?
        .iter()
        .try_fold(0u64, |sum, file| sum.checked_add(file.size))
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
    // For the whole of the op, so that a Stop ends the reading as it ends the run.
    let watch = ctx.watch_verify(app);
    let folder = PathBuf::from(&install_path);
    // Read before the run, which replaces the stored manifest.
    let before = RunBefore::read(ctx, app);
    let listed = before
        .manifest()
        .and_then(manifest::read)
        .filter(|files| files.iter().all(|file| file.sha256.is_some()));
    let damaged = match listed {
        Some(listed) => {
            files::damaged_by_contents(folder.clone(), listed, watch.token.clone()).await
        }
        None => None,
    };
    if watch.token.is_cancelled() {
        return Ok(stopped_verify());
    }
    if damaged.as_ref().is_some_and(Vec::is_empty) {
        log(ctx, Level::Info, &format!("All files of {app} match"));
        let check = FileCheck {
            damaged: 0,
            left: 0,
        };
        let mut answer = json!({ "stderr": "", "stdout": "" });
        answer[FILE_CHECK_FIELD] = check.to_value();
        return Ok(answer);
    }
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
    // Whatever the run answered: an aborted one wrote at the end of its run or not at all.
    before.put_back_after_verify(ctx);
    if let Some(error) = &res.error {
        log(
            ctx,
            Level::Error,
            &format!("Failed to repair {app}: {error}"),
        );
    }
    let mut answer = serde_json::to_value(&res).map_err(|_| "nile_repair:failed".to_string())?;
    if named_full_disk(&res) {
        if let Some(needed) = before.manifest().and_then(whole_size) {
            answer[NEEDED_BYTES_FIELD] = json!(needed);
        }
    }
    if let Some(damaged) = damaged.filter(|_| res.error.is_none() && res.abort != Some(true)) {
        let count = damaged.len() as u64;
        let left = files::damaged_by_contents(folder, damaged, watch.token.clone()).await;
        if let Some(left) = left {
            let check = FileCheck {
                damaged: count,
                left: left.len() as u64,
            };
            answer[FILE_CHECK_FIELD] = check.to_value();
        }
    }
    if watch.token.is_cancelled() {
        return Ok(stopped_verify());
    }
    Ok(answer)
}

/// Ends the install, update or repair running under the app name: the run, and a Verify's reading of the files. `true` when
/// either was there to end; a run answers `{ abort: true }` and the op answers `abort`. A game that is running is not this
/// op's: ending it is the launch op's.
pub fn stop(ctx: &NileCtx, app: &str) -> bool {
    let reading = ctx.stop_verify(app);
    let running = ctx.runner().abort_run(&ctx.launch, app);
    reading || running
}
