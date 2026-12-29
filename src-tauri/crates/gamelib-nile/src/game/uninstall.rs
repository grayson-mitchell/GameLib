//! `NileGame.uninstall` and `NileGame.forceUninstall` (`nile/games.ts` 655-682, 726-728; 92.2-20, D-12, D-13, D-17).
//!
//! **uninstall** runs `nile uninstall <app>` under the app name's abort id with the log prefix `Uninstalling <app>`, holding the
//! app's abort claim for the whole op (a second install, update, repair, import, move or uninstall of the app answers the fixed
//! `nile_uninstall:already-running`, as `install` does). Nile removes the install folder and its own `installed.json` record; this
//! op then brings the library in step: the install state is written `false` only when the run neither failed nor was aborted
//! (the TS `else if (!res.abort)` after the error check), and the renderer is sent `refreshLibrary` whatever the run did. The
//! answer is the run's own `ExecResult`.
//!
//! **What stays in TypeScript** (T-92.2-46, the `gamelib-gog` precedent `gog-lifecycle-post-steps-run-in-ts`): `removeShortcuts`
//! and `removeNonSteamGame`, the two steps the TS ran between a clean run and the state write. 92.3's shim runs them after a done
//! uninstall; `golden/lifecycle/uninstall-done--*` records them by name in `postSteps`. They read the game's install path to find
//! the shortcuts, so the shim must read its inputs BEFORE it calls `nile_uninstall`: afterwards the library says the game has no
//! install path (delta `nile-uninstall-post-steps-are-the-shims`).
//!
//! **force uninstall** drops the game from nile's own `installed.json` and the library's installed map
//! (`removeFromInstalledConfig`) and runs no process; [`force_uninstall`] is the one function the `nile_force_uninstall` op and
//! the funnel's [`NileHooks::force_uninstall`](crate::launch::hooks::NileHooks) both answer through.

use gamelib_launch::runner::call_runner::{claim_abort_id, RunnerHost};
use gamelib_launch::runner::stream::NullSink;
use gamelib_log::Level;
use serde_json::{json, Value};
use std::sync::Arc;

use super::before::show_not_installed;
use super::install::failed_run;
use crate::command::NileCommand;
use crate::ctx::NileCtx;
use crate::library::install_info::install_state;
use crate::library::load::remove_from_installed_config;
use crate::library::log;
use crate::runner::{run_nile, RunOptions};

/// The fixed text of an uninstall of an app whose install, update, repair, import, move or uninstall is in flight.
pub const UNINSTALL_ALREADY_RUNNING: &str = "nile_uninstall:already-running";

/// `NileGame.uninstall`. `Err` is only an app that is already in flight (a fixed text); a run that could not start answers its
/// own `error`, as `call_runner` does.
pub async fn uninstall(ctx: &NileCtx, host: &RunnerHost, app: &str) -> Result<Value, String> {
    let claim =
        claim_abort_id(&ctx.launch, app).ok_or_else(|| UNINSTALL_ALREADY_RUNNING.to_string())?;
    claim.scope(uninstall_claimed(ctx, host, app)).await
}

async fn uninstall_claimed(ctx: &NileCtx, host: &RunnerHost, app: &str) -> Result<Value, String> {
    let command = NileCommand::Uninstall {
        app: app.to_string(),
    };
    let res = run_nile(
        ctx,
        &command,
        RunOptions::default(),
        host,
        Arc::new(NullSink),
    )
    .await
    .unwrap_or_else(|e| failed_run(e.text()));

    if let Some(error) = &res.error {
        log(
            ctx,
            Level::Error,
            &format!("Failed to uninstall {app}: {error}"),
        );
    } else if res.abort != Some(true) {
        // `removeShortcuts` and `removeNonSteamGame` ran here in the TS; the shim runs them (module doc).
        install_state(ctx, app, false);
    }
    ctx.emitter().emit("refreshLibrary", vec![json!("nile")]);
    serde_json::to_value(&res).map_err(|_| "nile_uninstall:failed".to_string())
}

/// `NileGame.forceUninstall`: the game is dropped from nile's `installed.json` and shown as not installed. No process runs; the
/// answer is `null` (the TS returned nothing). Dropping the record empties the whole installed map, so the map is read again
/// here: without that every other Amazon game would look not installed until the next refresh.
pub fn force_uninstall(ctx: &NileCtx, app: &str) -> Value {
    remove_from_installed_config(ctx, app);
    show_not_installed(ctx, app);
    Value::Null
}
