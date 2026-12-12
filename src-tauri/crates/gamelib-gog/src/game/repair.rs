//! `GOGGame.repair` (games.ts 1065-1121) over `getCommandParameters` (1697-1730): `gogdl repair` of an installed title.
//!
//! The answer is the run's own `ExecResult` (`{stdout, stderr, fullCommand, error?, abort?}`; the runner's `fullCommand` has the
//! branch password redacted). A game with no credentials answers `{stderr: 'Unable to repair game, no credentials', stdout: ''}`
//! with no run. The run goes under the app name's abort id with the message prefix `Repairing <app>` and the per-game `repair`
//! log writer, and it is not observed: the TS passed no output handler (games.ts:1107-1114), so a repair sends the renderer no
//! progress (Decision 3, flagged against the outline row). A failed run is logged (`Failed to repair <app>: <error>`).
//!
//! **Secrets.** The branch password reaches gogdl only as a [`Secret`](crate::command::Secret) after `--password`: it is in no
//! log line, no frame, no answer and no error.

use std::sync::Arc;

use gamelib_launch::runner::call_runner::{claim_abort_id, join_path, RunnerHost};
use gamelib_launch::runner::stream::NullSink;
use gamelib_log::Level;
use gamelib_store::json::Json;
use serde_json::{json, Value};

use super::install::{failed_run, log};
use super::update::{is_truthy, text_of};
use super::{log_writer, run_settings};
use crate::auth::credentials;
use crate::command::{GogdlCommand, RepairArgs};
use crate::ctx::{GogCtx, Platform};
use crate::library::branches::password_of;
use crate::library::reads::game_info_or_stub;
use crate::runner::{run_gogdl, RunOptions};

/// What the TS answered a repair with no credentials.
const NO_CREDENTIALS: &str = "Unable to repair game, no credentials";

/// What a repair of a game with no install record answers (the TS ran gogdl with `undefined` for each missing word).
const NOT_INSTALLED: &str = "Unable to repair game, it is not installed";

/// `'-b=' + gameData.install.buildId`: the build as JavaScript writes it into a string.
fn js_text(value: Option<&Json>) -> String {
    match value {
        None => "undefined".to_string(),
        Some(Json::Null) => "null".to_string(),
        Some(Json::Str(text)) => text.clone(),
        Some(Json::Bool(flag)) => flag.to_string(),
        Some(number @ Json::Num(_)) => number
            .as_f64()
            .map_or_else(|| "NaN".to_string(), crate::parse::js::number_text),
        Some(Json::Arr(_) | Json::Obj(_)) => "[object Object]".to_string(),
    }
}

/// The fixed text of a repair of an app whose install, update, repair, import, move or uninstall is in flight
/// (`gog-lifecycle-refuses-an-app-in-flight`).
pub const ALREADY_RUNNING: &str = "gog_repair:already-running";

/// `GOGGame.repair`. Always an answer, except for an app in flight: a run that could not start is the result's `error` (the fixed
/// text), as an install's.
pub async fn repair(ctx: &GogCtx, host: &RunnerHost, app: &str) -> Result<Value, String> {
    let claim = claim_abort_id(&ctx.launch, app).ok_or_else(|| ALREADY_RUNNING.to_string())?;
    claim.scope(repair_claimed(ctx, host, app)).await
}

/// The body of `repair` that runs holding the app's abort claim.
async fn repair_claimed(ctx: &GogCtx, host: &RunnerHost, app: &str) -> Result<Value, String> {
    let settings = run_settings(ctx);
    let game = game_info_or_stub(ctx, app);
    let install = game.get("install");
    let credentials = credentials::get(ctx, host).await;
    if credentials.is_none() {
        return Ok(json!({ "stderr": NO_CREDENTIALS, "stdout": "" }));
    }
    let password = password_of(ctx, app);
    let platform = text_of(install.and_then(|i| i.get("platform")));
    let path = text_of(install.and_then(|i| i.get("install_path")));
    let (Some(platform), Some(path)) = (platform, path) else {
        return Ok(json!({ "stderr": NOT_INSTALLED, "stdout": "" }));
    };
    let dlc_count = install
        .and_then(|i| i.get("installedDLCs"))
        .and_then(Json::as_array)
        .map_or(0, <[Json]>::len);
    let with_dlcs = is_truthy(install.and_then(|i| i.get("installedWithDLCs"))) || dlc_count > 0;
    let command = GogdlCommand::Repair(RepairArgs {
        app: app.to_string(),
        platform,
        path,
        support: join_path(
            ctx.platform == Platform::Windows,
            &ctx.paths.gog_support_path.to_string_lossy(),
            app,
        ),
        with_dlcs,
        lang: text_of(install.and_then(|i| i.get("language")))
            .unwrap_or_else(|| "en-US".to_string()),
        build_id: js_text(install.and_then(|i| i.get("buildId"))),
        max_workers: settings.max_workers,
        password,
    });
    let res = run_gogdl(
        ctx,
        &command,
        RunOptions {
            abort_id: Some(app.to_string()),
            log_message_prefix: Some(format!("Repairing {app}")),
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
    serde_json::to_value(&res).map_err(|_| "gog_repair:failed".to_string())
}
