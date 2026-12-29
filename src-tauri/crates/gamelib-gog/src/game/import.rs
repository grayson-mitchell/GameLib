//! `GOGGame.importGame` (games.ts 270-331) over `GOGLibrary.importGame` (library.ts 1155-1199): imports a game that is already on
//! disk (`gogdl import <folder>`) and records it as installed.
//!
//! `gogdl import <folder>` takes no app-id argument, so the parse and the identity check here are the only place a mismatched
//! folder can be caught (260907-ppy): a folder that holds another GOG product answers the TS refusal text before anything is
//! written. A re-import keeps the fields of the previous record that this flow does not set (`versionEtag`, `pinnedVersion`,
//! `branch`, ...), and the import-owned fields always win.
//!
//! The answer is the run's `ExecResult` (`error` set when the import failed or was refused) plus, when the redistributables
//! need an update, `redistQueue`: the download-queue element the TS pushed itself. The queue, `addShortcuts` and the Steam
//! entry stay in the TS caller (Decision 5, `gog-lifecycle-post-steps-run-in-ts`).
//!
//! **No runtime text.** Where the TS carried a V8 or OS message into a log line or the answer (`Unexpected token ...`), the
//! text here is the fixed category (`gog-import-failures-carry-no-runtime-text`).

use std::sync::Arc;

use gamelib_launch::runner::call_runner::{claim_abort_id, ExecResult, RunnerHost};
use gamelib_launch::runner::stream::NullSink;
use gamelib_log::Level;
use gamelib_safety::safe_path::lexical_check;
use gamelib_store::json::{Json, Obj};
use serde_json::Value;

use super::install::{failed_run, log};
use super::uninstall::installed_list;
use crate::boot::init::redist_check;
use crate::command::GogdlCommand;
use crate::ctx::GogCtx;
use crate::library::install_info::install_info;
use crate::library::manifest::create_missing_gogdl_manifest;
use crate::library::overlay::{game_info, refresh_installed};
use crate::library::reads::game_info_or_stub;
use crate::library::{installed_edit, write_installed};
use crate::parse::output::{import_data, ImportData};
use crate::redist::{queue_element, GOG_REDIST};
use crate::runner::{run_gogdl, RunOptions};

/// The fixed text of an import the TS would have thrown out of (a `null` import answer).
pub const FAILED: &str = "gog_import:failed";

/// The fixed text of a folder that is not an absolute path without dot segments.
pub const BAD_ARGS: &str = "gog_import:bad-args";

/// Why `GOGLibrary.importGame` threw, as the fixed category the answer and the log carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Failure {
    /// The import answer holds no list of DLC (the TS read `data.dlcs.length`).
    DlcListMissing,
    /// The library holds no entry for the game (the TS wrote `install` of `undefined`).
    NotInLibrary,
    /// The install info cannot be had (signed out, offline with nothing cached, an unknown product, a failed `gogdl info`): the TS
    /// returned without a record and the caller answered done (`gog-import-without-install-info-answers-an-error`).
    InstallInfoUnavailable,
}

impl Failure {
    fn text(self) -> &'static str {
        match self {
            Failure::DlcListMissing => "the import answer has no list of DLC",
            Failure::NotInLibrary => "the game is not in the library",
            Failure::InstallInfoUnavailable => "no install info",
        }
    }
}

/// The answer: the run's result, `error` set when there is one, and the redistributables queue element when one is due.
fn answer(res: &ExecResult, error: Option<&str>, redist: Option<Value>) -> Result<Value, String> {
    let mut out = serde_json::to_value(res).map_err(|_| FAILED.to_string())?;
    if let Some(error) = error {
        out["error"] = Value::from(error);
    }
    if let Some(element) = redist {
        out["redistQueue"] = element;
    }
    Ok(out)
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

/// The fixed text of an import of an app whose install, update, repair, import, move or uninstall is in flight
/// (`gog-lifecycle-refuses-an-app-in-flight`).
pub const ALREADY_RUNNING: &str = "gog_import:already-running";

/// `GOGGame.importGame(folderPath)`. `Err` is a bad folder argument, an app in flight or where the TS rejected (a fixed text).
pub async fn import_game(
    ctx: &GogCtx,
    host: &RunnerHost,
    app: &str,
    folder_path: &str,
) -> Result<Value, String> {
    let claim = claim_abort_id(&ctx.launch, app).ok_or_else(|| ALREADY_RUNNING.to_string())?;
    claim
        .scope(import_claimed(ctx, host, app, folder_path))
        .await
}

/// The body of `import_game` that runs holding the app's abort claim.
async fn import_claimed(
    ctx: &GogCtx,
    host: &RunnerHost,
    app: &str,
    folder_path: &str,
) -> Result<Value, String> {
    // The folder is checked lexically before anything runs: an absolute path with no dot segment and no NUL.
    if lexical_check(folder_path).is_err() {
        return Err(BAD_ARGS.to_string());
    }
    let res = run_gogdl(
        ctx,
        &GogdlCommand::Import {
            folder: folder_path.to_string(),
        },
        RunOptions {
            abort_id: Some(app.to_string()),
            log_message_prefix: Some(format!("Importing {app}")),
            ..RunOptions::default()
        },
        host,
        Arc::new(NullSink),
    )
    .await
    .unwrap_or_else(|e| failed_run(e.text()));

    if res.abort == Some(true) {
        return answer(&res, None, None);
    }
    if let Some(error) = &res.error {
        log(
            ctx,
            Level::Error,
            &format!("Failed to import {app}: {error}"),
        );
        return answer(&res, None, None);
    }

    // 260907-ppy: this parse and identity check are the only place a mismatched folder can be caught.
    let Ok(data) = import_data(&res.stdout) else {
        let message = format!("Failed to import {app}: could not parse gogdl import output");
        log(ctx, Level::Error, &message);
        return answer(&res, Some(&message), None);
    };
    let found = data.app_name_text().map_err(|_| FAILED.to_string())?;
    if found != app {
        let message = format!(
            "Refusing to import: the chosen folder contains GOG product {found}, but the selected game is {app}"
        );
        log(ctx, Level::Error, &message);
        return answer(&res, Some(&message), None);
    }

    match import_into_library(ctx, host, app, &data, folder_path).await {
        Ok(redist) => answer(&res, None, redist),
        Err(failure) => {
            let message = format!("Failed to import {app}: {}", failure.text());
            log(ctx, Level::Error, &message);
            answer(&res, Some(&message), None)
        }
    }
}

/// `GOGLibrary.importGame(data, executablePath)`: the install info, the record, the library, the manifest, the redistributables
/// check and the push. `Ok(Some(element))` is the redistributables queue element. A game whose install info cannot be had is
/// left as it was and the import answers an error, where the TS answered done (`gog-import-without-install-info-answers-an-error`).
async fn import_into_library(
    ctx: &GogCtx,
    host: &RunnerHost,
    app: &str,
    data: &ImportData,
    folder_path: &str,
) -> Result<Option<Value>, Failure> {
    let Some(info) = install_info(ctx, host, app, None, None).await else {
        return Err(Failure::InstallInfoUnavailable);
    };
    let field = |key: &str| -> Option<Json> {
        data.field(key)
            .ok()
            .flatten()
            .map(|value| Json::from(value.to_value()))
    };
    let dlcs = match field("dlcs") {
        Some(Json::Arr(list)) => list,
        _ => return Err(Failure::DlcListMissing),
    };

    // 260907-ppy: the previous record first, so fields this flow does not own survive a re-import; the import-owned ones win.
    let previous = ctx.library().lock().installed_games.get(app).cloned();
    let mut record = match previous {
        Some(Json::Obj(previous)) => previous,
        _ => Obj::new(),
    };
    let disk_size = info
        .get("manifest")
        .and_then(|manifest| manifest.get("disk_size"))
        .and_then(Json::as_f64)
        .unwrap_or(f64::NAN);
    set_or_drop(&mut record, "appName", Some(Json::Str(app.to_string())));
    set_or_drop(
        &mut record,
        "install_path",
        Some(Json::Str(folder_path.to_string())),
    );
    set_or_drop(
        &mut record,
        "executable",
        Some(Json::Str(folder_path.to_string())),
    );
    set_or_drop(
        &mut record,
        "install_size",
        Some(Json::Str(gamelib_info::sysinfo::format::filesize(
            disk_size, true,
        ))),
    );
    set_or_drop(&mut record, "is_dlc", Some(Json::Bool(false)));
    set_or_drop(&mut record, "version", field("versionName"));
    set_or_drop(&mut record, "platform", field("platform"));
    set_or_drop(&mut record, "buildId", field("buildId"));
    set_or_drop(&mut record, "language", field("installedLanguage"));
    set_or_drop(&mut record, "installedDLCs", Some(Json::Arr(dlcs.clone())));
    set_or_drop(
        &mut record,
        "installedWithDLCs",
        Some(Json::Bool(!dlcs.is_empty())),
    );
    if game_info(ctx, app).is_none() {
        return Err(Failure::NotInLibrary);
    }

    let record = Json::Obj(record);
    {
        let _edit = installed_edit();
        let mut list = installed_list(ctx);
        match list
            .iter()
            .position(|entry| entry.get("appName").and_then(Json::as_str) == Some(app))
        {
            Some(at) => list[at] = record.clone(),
            None => list.push(record.clone()),
        }
        write_installed(ctx, list);
    }
    refresh_installed(ctx);
    create_missing_gogdl_manifest(ctx, host, app, None).await;
    // `checkForRedistUpdates`: the queue element when an update is due, built as the TS built it (the library's own entry for
    // the redistributables, or its stand-in when the library has none).
    let redist = redist_check(ctx)
        .await
        .map(|_| queue_element(ctx, &game_info_or_stub(ctx, GOG_REDIST).to_value()));
    let mut game = game_info_or_stub(ctx, app).to_value();
    game["install"] = record.to_value();
    game["is_installed"] = Value::Bool(true);
    ctx.emitter().emit("pushGameToLibrary", vec![game]);
    Ok(redist)
}
