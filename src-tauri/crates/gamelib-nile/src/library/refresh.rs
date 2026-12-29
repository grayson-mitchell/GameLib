//! `NileLibraryManager.refresh` and its siblings (library.ts 225-244, 303-373), 92.2-17, D-13: the library sync, the
//! reload of nile's files, the list of games that can update.
//!
//! **Refresh.** [`refresh`] answers its default (an empty result) without a word when nobody is signed in. Otherwise it logs
//! `Refreshing library...`, runs `nile library sync` under the abort id `nile-refresh` (its output watched, bounded), settles
//! the sign-in verdict (below), reloads `installed.json` and `library.json`, writes the whole list to `nile_library` and
//! logs `Game list updated, got <n> games`. A sync that could not run, failed or was aborted still ends in the reload and the
//! write: the list on disk is what nile last wrote.
//!
//! **Single flight (T-92.2-39, delta `nile-refresh-is-single-flight`).** The TS `refresh()` had no flight: two callers
//! started two `library sync` runs, two reloads, two writes and two verdicts, and two syncs of one library race on
//! `library.json`. Rust joins a caller that arrives while a refresh runs to it: one run, one reload, one write, one verdict,
//! and every caller gets the one answer. The flight is over before its answer is handed out, so a caller that arrives next
//! refreshes anew. Differs on `refresh-concurrent--*` only.
//!
//! **The verdict.** The sync already proves the Amazon credential on every successful run, so it carries the sign-in latch's
//! only clear path (quick 261016-n7s): the output is classified (`classify_nile_library_sync`, never `expired`; two cases are added
//! to it, see `nile-sync-undecryptable-token-is-expired` and `nile-sync-missing-token-is-expired`). The sign-in epoch is captured before the run; a sign-in or sign-out that lands meanwhile makes the verdict stale and it is not sent.
//! A non-stale verdict goes out as the `nileSignInChanged` frame (`verdict`) and nothing else: the crate never writes the
//! `expired` flag itself. The shell's sign-in owner (D-19, 92.3-14) is the one writer: it applies the verdict to the flag
//! behind its epoch fence and records and publishes the outcome (92.3 CR-01, delta `nile-latch-clear-is-the-shell-owners`).
//! A crate that also cleared the flag left the owner seeing an already-cleared flag, so it answered `unchanged` and the
//! renderer kept `nile: expired` after a healthy sync.
//!
//! **Delta `nile-verdict-log-line-is-the-ts-owners`.** The TS `applySignInVerdict` logged `[signInProbe] nile
//! verdict=<unchanged|cleared|stale>` under the Backend prefix. The verdict's bookkeeping stays with the TS owner until
//! 92.3, so Rust writes no such line. Differs on every recorded refresh that ran a sync, in that one log line only.
//!
//! **Delta `nile-sync-error-line-is-not-a-proven-session`.** The TS judged a sync by its success line alone: nile prints
//! `ERROR [..]` lines and still exits 0, and a sync whose output held both would clear the latch. Rust is `unknown` for any
//! sync whose output holds an ERROR line, so only a clean sync carrying `Successfully synced the library` clears it. Differs
//! on no recorded case: `refresh-sync-fails` holds an ERROR line and no success line, which is `unknown` in the TS too.
//!
//! **Delta `nile-sync-undecryptable-token-is-expired`.** A sync that crashes because nile cannot decrypt its stored token
//! (`auth::probe::token_is_undecryptable`) was `unknown`, which latches nothing. The sign-in probe catches the same crash, but
//! only when an Amazon game is installed: with none, `list-updates` exits 0 before it reads the token, and Amazon went on
//! reading as signed in with every sync failing. Rust answers `expired` for that one shape. Differs on no recorded case.
//!
//! **Delta `nile-sync-missing-token-is-expired`.** With an account file and no token file the sync crashes on the empty
//! values, which was `unknown`. A sync that is not `healthy` while the token file is missing
//! (`user::token_file_missing`) is `expired`. Differs on no recorded case.
//!
//! **Delta `nile-unresolvable-nile-makes-no-recorded-call`.** With no nile binary the TS recorded the call it attempted
//! before `runRunnerCommand` rejected; Rust resolves the binary first and makes none. Both swallow the failure and go on.
//! Differs on `refresh-runner-rejects--*` in `runnerCalls` only.

use std::sync::Arc;

use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_log::Level;
use gamelib_signin::SignInProbeOutcome;
use serde_json::{json, Value};
use tokio::sync::OnceCell;

use super::commit;
use super::load::{load_games_inner, refresh_installed_inner};
use super::log;
use super::stores;
use crate::auth::frame::{send_sign_in_change, NileSignInChange};
use crate::auth::probe::{token_is_undecryptable, ProbeCapture};
use crate::auth::{epoch, user};
use crate::command::NileCommand;
use crate::ctx::NileCtx;
use crate::parse::classify::{classify_nile_library_sync, ClassifierInput};
use crate::parse::json::parse_list_updates;
use crate::parse::lines::has_error_line;
use crate::runner::{run_nile, RunOptions};

/// The refresh in flight: every caller that arrives while it runs awaits it.
pub(crate) type RefreshFlight = Arc<OnceCell<()>>;

/// `defaultExecResult`: what `refresh` answers (an empty run result).
pub fn default_exec_result() -> Value {
    json!({ "stderr": "", "stdout": "" })
}

/// `refreshNile`: the sync and what its output says about the sign-in. Nothing in it fails: the TS swallowed every error.
async fn refresh_nile(ctx: &NileCtx, host: &RunnerHost) {
    log(ctx, Level::Info, "Refreshing Amazon Games...");
    // Captured before the spawn starts: a sign-in that completes while it is in flight moves the epoch and the verdict is
    // refused (T-49-10).
    let began_at = epoch(ctx);
    let capture = Arc::new(ProbeCapture::default());
    let Ok(res) = run_nile(
        ctx,
        &NileCommand::LibrarySync,
        RunOptions::default(),
        host,
        capture.clone(),
    )
    .await
    else {
        // The captured text is never logged, not even on this path (T-49-15).
        return;
    };
    if let Some(error) = &res.error {
        log(
            ctx,
            Level::Error,
            &format!("Failed to refresh library: {error}"),
        );
    }
    let (output, observed) = capture.take();
    let input = ClassifierInput {
        output: &output,
        observed,
        errored: res.error.is_some(),
        aborted: res.abort == Some(true),
    };
    let mut outcome = classify_nile_library_sync(input);
    // delta nile-sync-error-line-is-not-a-proven-session
    if outcome == SignInProbeOutcome::Healthy && has_error_line(&output) {
        outcome = SignInProbeOutcome::Unknown;
    }
    // delta nile-sync-undecryptable-token-is-expired
    if token_is_undecryptable(input) {
        outcome = SignInProbeOutcome::Expired;
    }
    // delta nile-sync-missing-token-is-expired
    if outcome != SignInProbeOutcome::Healthy && user::token_file_missing(ctx) {
        outcome = SignInProbeOutcome::Expired;
    }
    // A stale verdict is not sent.
    if epoch(ctx) != began_at {
        return;
    }
    // delta nile-latch-clear-is-the-shell-owners: the flag is the shell sign-in owner's to write (92.3 CR-01), so the
    // verdict goes out and nothing here touches `expired`.
    send_sign_in_change(ctx, NileSignInChange::Verdict(outcome));
}

/// One refresh, run by the caller that started the flight.
async fn run_refresh(ctx: &NileCtx, host: &RunnerHost) {
    log(ctx, Level::Info, "Refreshing library...");
    // Quick 261102-s32 / F3: the sync is awaited so the list written below is the post-sync library.json.
    refresh_nile(ctx, host).await;
    let mut changed = refresh_installed_inner(ctx);
    changed |= load_games_inner(ctx);
    let entries = super::entries(ctx);
    let count = entries.len();
    let _ = stores::write_library(ctx, entries);
    log(
        ctx,
        Level::Info,
        &format!("Game list updated, got {count} games"),
    );
    commit(ctx, changed);
}

/// `refresh`: see the module comment. The answer is always [`default_exec_result`].
pub async fn refresh(ctx: &NileCtx, host: &RunnerHost) -> Value {
    if !user::is_logged_in(ctx) {
        return default_exec_result();
    }
    let (cell, _joined) = {
        let mut slot = ctx
            .library()
            .refresh_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        match slot.as_ref() {
            Some(cell) => (Arc::clone(cell), true),
            None => {
                let cell: RefreshFlight = Arc::new(OnceCell::new());
                *slot = Some(Arc::clone(&cell));
                (cell, false)
            }
        }
    };
    let mine = Arc::clone(&cell);
    cell.get_or_init(|| async {
        run_refresh(ctx, host).await;
        // The flight is over before its answer is handed out, so a caller that arrives next refreshes anew.
        let mut slot = ctx
            .library()
            .refresh_flight
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if slot.as_ref().is_some_and(|held| Arc::ptr_eq(held, &mine)) {
            *slot = None;
        }
    })
    .await;
    default_exec_result()
}

/// Why the update list could not be had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListUpdatesError {
    NotRun,
    BadOutput,
}

impl ListUpdatesError {
    pub fn text(self) -> &'static str {
        match self {
            ListUpdatesError::NotRun => "nile_list_updates:not-run",
            ListUpdatesError::BadOutput => "nile_list_updates:bad-output",
        }
    }
}

/// `listUpdateableGames`: the app names nile reports as updateable (`list-updates --json`, abort id `nile-list-updates`).
/// Nobody signed in, or nothing installed (an empty output, which `JSON.parse` could not read), is an empty list.
///
/// **Delta `nile-list-updates-errors-are-fixed-words`.** An output that is not a JSON list of names made the TS throw the
/// parser's text out of the call; Rust answers the fixed `nile_list_updates:bad-output`. No recorded case.
pub async fn list_updateable_games(
    ctx: &NileCtx,
    host: &RunnerHost,
) -> Result<Vec<String>, ListUpdatesError> {
    if !user::is_logged_in(ctx) {
        return Ok(Vec::new());
    }
    log(ctx, Level::Info, "Looking for updates...");
    let result = run_nile(
        ctx,
        &NileCommand::ListUpdates,
        RunOptions::default(),
        host,
        Arc::new(gamelib_launch::runner::stream::NullSink),
    )
    .await
    .map_err(|_| ListUpdatesError::NotRun)?;
    // Nothing installed prints nothing, which is no update (`JSON.parse` cannot read an empty string).
    let updates = parse_list_updates(&result.stdout).map_err(|_| ListUpdatesError::BadOutput)?;
    if !updates.is_empty() {
        log(
            ctx,
            Level::Info,
            &format!("Found {} games to update", updates.len()),
        );
    }
    Ok(updates)
}
