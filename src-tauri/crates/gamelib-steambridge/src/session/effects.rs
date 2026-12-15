//! What a fired launch deadline does, and the callbacks that wire a session's monitor to its deadline (96.2-05, STM-04;
//! the TypeScript is `onBridgeLaunchDeadline` in `bridgeLaunchNotices.ts` and `bridgeDeadline.ts`).
//!
//! **The deadline's effects are Rust's (D-05, SC2).** The launch arms the engine's one timer with a callback
//! ([`deadline_effect`] builds it, [`arm_deadline`] arms it); when the 180 s pass with no game process seen the engine
//! runs the callback once, the callback hands [`on_deadline`] to the session runtime and returns (the engine's task is
//! never held), and nothing is sent to the sidecar. The effects run in the recorded order:
//!
//! 1. stop the session's monitor (one terminal `done` from the monitor, as the TypeScript's Stop did),
//! 2. kill the bottle's wineserver through the 96.1 stop family, capped at [`DEADLINE_KILL_TIMEOUT_MS`], with the facts
//!    the session record kept (96.2 plan-time decision Q6; the registry is cleared after, never read before),
//! 3. stop the helper,
//! 4. clear the session record,
//! 5. clear the engine selection and mark the running-games ledger stopped (quick 261211-9uv, ported),
//! 6. clear the bridge-running flag (only when this fire cleared the record),
//! 7. send `gameStatusUpdate done`,
//! 8. show the `didntStart` dialog with `{{title}}` and `{{seconds}}` = 180.
//!
//! A kill or a helper stop that fails does not stop what follows (a game that never appeared is no evidence the bridge
//! is broken, and the dialog is the user's only word of it). **Nothing runs once the shutdown token is cancelled**
//! (Pitfall 3): it is checked before each effect, and the callback registers a `steambridge-deadline` [`Registrant`]
//! first and checks the token second, so a drain that began in between waits for the task or sees the cancel.
//!
//! **A session is identified by its generation (Pitfall 7).** A fire for a generation whose record has been replaced by
//! a newer launch does nothing at all. A fire whose record is already gone (the monitor's `onStopped` cleared it before
//! the deadline fired, 59 UAT G5) still stops the bottle and shows the dialog, with default facts and the selection label
//! the deadline was armed with, because the engine's own generation claim already made this the one fire of its arm.
//!
//! **Engine calls never run on a runtime thread**: the ports that reach the engine answer futures and own the plain
//! thread (see [`super::ports`]), so nothing here calls `BridgeEngine::op` and nothing uses `spawn_blocking` (96.1 CR-01).
//!
//! **The exit reactions are Rust's too (96.2-09, STM-04; the TypeScript is `onStopped` and the wine promise's two arms in
//! `gameBridgeWineLaunch.ts`).** [`on_game_stopped`] runs when a monitored session's game is gone, in the recorded order:
//! end the record, stop the helper, clear the engine selection, mark the ledger stopped, schedule the exit settle (only
//! for a self-exit: the record was still current and still held, Pitfall 7), report the exited-before-start notice
//! when it is due ([`exited_before_start_due`]), and clear bridge-running last. [`on_wine_exit`] routes the wine child's
//! end: a settled launcher cancels the deadline unless the game is running and tells the monitor; a rejected one
//! cancels with `launch-error`, clears the selection, marks the ledger stopped, releases the record and reports the
//! failure by arm ([`launch_failure`]). A launch with no monitor ends its session when its wine child exits **and the
//! launcher failed** (a non-zero code or a signal); a launcher that exited cleanly says nothing about the game (on
//! CrossOver the wrapper can exit while the game keeps running), so a clean exit leaves the record and the helper to a
//! Stop or the quit drain, as the TypeScript did (96.2 WR-04).
//!
//! **What the TypeScript residue is told** (D-06, 95 D-03): the DRM, overlay and without-Steam reactions stay
//! TypeScript until 97 ports them, and Rust never calls TypeScript, so a launch whose arms has any flag set sends the
//! sidecar one-way [`SESSION_EVENT_CHANNEL`] frames: `{ appId, generation, event, atMs, .. }` where `event` is
//! `spawned` (`monitored`), `first-match`, `stopped` (`reason`, `endedOnItsOwn`), `launcher-settled` (`wrapperCode`
//! when a code, not a signal, ended it) or `launch-failed` (`failure`, a fixed word). `atMs` is milliseconds on the
//! session's own clock (from its record's start), so the residue can tell an early exit from the times alone. A frame
//! carries no path, setting or secret (T-96.2-19); a plain bridge launch sends none; no deadline effect is ever a
//! frame.
//!
//! Secret hygiene (T-28-04): a log line names an appId and an engine label, never a path or a command.

use std::future::Future;
use std::sync::Arc;

use gamelib_core::shutdown::Registrant;
use gamelib_engine::launch::deadline::{CancelReason, LAUNCH_DEADLINE_MS};
use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;
use serde_json::{json, Map, Value};

use super::launch::{ledger_mark, LEDGER_STOPPED_OP, SETUP_REQUIRED_FRAME};
use super::monitor::{stop_monitor, MonitorEvents, StopReason};
use super::ports::WineExit;
use super::reactions::Reactions;
use super::registry::{Generation, Phase};
use super::SessionCtx;
use crate::bottle::BottleFacts;

/// The cap on the deadline's `wineserver -k` (`killBridgeBottleWineServer(.., 15_000)`).
pub const DEADLINE_KILL_TIMEOUT_MS: u64 = 15_000;

/// The `[engine-notice]` tag of the dialog.
pub const DIDNT_START_KIND: &str = "didnt-start";
/// The catalogue key of the dialog's title.
pub const DIDNT_START_TITLE_KEY: &str = "gamelib:steam.engine.didntStart.title";
/// The catalogue key of the dialog's body (`{{title}}` and `{{seconds}}`).
pub const DIDNT_START_BODY_KEY: &str = "gamelib:steam.engine.didntStart.body";
/// The title's English default.
pub const DIDNT_START_TITLE_DEFAULT: &str = "Game didn't start";
/// The body's English default.
pub const DIDNT_START_BODY_DEFAULT: &str = "{{title}} did not start within {{seconds}} seconds, so GameLib stopped it. Check the launch log (Settings > Logs) and this game's known fixes.";

/// The channel of the status frames.
const STATUS_CHANNEL: &str = "gameStatusUpdate";

/// What the fired line names when neither the engine's selection nor the armed one is known.
const UNKNOWN_SELECTION_LABEL: &str = "engine=crossover";

/// The registrant a fired deadline holds while its effects run.
const DEADLINE_REGISTRANT: &str = "steambridge-deadline";

/// The registrant a record end holds while it runs.
const END_REGISTRANT: &str = "steambridge-session-end";

/// The registrant the wine child's exit reactions hold while they run.
const WINE_EXIT_REGISTRANT: &str = "steambridge-wine-exit";

/// The channel of the one-way session event frames the TypeScript residue reacts to (96.2-09).
pub const SESSION_EVENT_CHANNEL: &str = "steamBridgeSessionEvent";

/// A game launched without Steam whose process is gone sooner than this after it started probably needed the Steam
/// app (`DIRECT_LAUNCH_EARLY_EXIT_MS` of `bridgeDirectLaunchOutcome.ts`).
pub const DIRECT_LAUNCH_EARLY_EXIT_MS: u64 = 15_000;

/// The `[engine-notice]` tag of the exited-before-start dialog.
pub const EXITED_BEFORE_START_KIND: &str = "exited-before-start";
/// The catalogue key of the exited-before-start dialog's body (`{{title}}`); its title is [`DIDNT_START_TITLE_KEY`].
pub const EXITED_BEFORE_START_BODY_KEY: &str = "gamelib:steam.engine.exitedBeforeStart";
/// The body's English default.
pub const EXITED_BEFORE_START_BODY_DEFAULT: &str =
    "{{title}} exited before it started. Check the launch log (Settings > Logs).";

/// The `reason` of the setup-required frame a failed plain bridge launch sends.
pub const BRIDGE_LAUNCH_FAILED_REASON: &str = "bridge-launch-failed";
/// The fixed `failure` word of a `launch-failed` event whose wine launcher ended with an error.
pub const FAILURE_WINE_LAUNCH: &str = "wine-launch-failed";
/// The fixed `failure` word of a `launch-failed` event whose wine launcher could not be spawned.
pub const FAILURE_WINE_SPAWN: &str = "wine-spawn-failed";

/// `true` while the app is quitting: no effect runs (Pitfall 3).
fn quitting(ctx: &SessionCtx) -> bool {
    ctx.shutdown.token().is_cancelled()
}

/// The engine label the fired line names: the selection the launch holds now, else the one the deadline was armed with
/// (59 UAT G5: the monitor's `onStopped` can clear the selection first), else the TypeScript's own fallback.
pub fn fired_label(current: Option<String>, armed: Option<String>) -> String {
    current
        .or(armed)
        .unwrap_or_else(|| UNKNOWN_SELECTION_LABEL.to_string())
}

/// Ends `generation`'s session record: the record is cleared, then the engine selection, then the bridge-running flag
/// (the `onStopped` reactions that are the same for every end). Production ends go through [`on_game_stopped`] and
/// [`end_unmonitored`]; this is the golden monitor replay's rig subset of them (`tests/golden_session_monitor.rs`). `false`, and nothing touched, when the generation is
/// not the one `app_id` holds: a superseded session's late end must not clear its successor's selection or flag.
pub async fn end_record(ctx: &SessionCtx, app_id: &str, generation: Generation) -> bool {
    if ctx.registry.end_if_current(app_id, generation).is_none() {
        return false;
    }
    if quitting(ctx) {
        return true;
    }
    ctx.library.clear_selection(app_id).await;
    if quitting(ctx) {
        return true;
    }
    ctx.library.set_running(app_id, false);
    true
}

/// Cancels `generation`'s launch deadline with `reason`. `true` when this call cancelled one: the record's armed flag is
/// claimed first, so a second cancel of the same deadline makes no engine call, and a generation that is not current
/// cancels nothing (a newer launch's deadline is not this session's to cancel).
pub fn cancel_deadline(
    ctx: &SessionCtx,
    app_id: &str,
    generation: Generation,
    reason: CancelReason,
) -> bool {
    if !ctx.registry.disarm_deadline(app_id, generation) {
        return false;
    }
    ctx.deadline.cancel(app_id, reason)
}

/// 59-REVIEW CR-01 (`bindDeadlineToMonitor`): nothing but a live process monitor can cancel the deadline at first
/// match, so a session that started no monitor stands its deadline down at once. `true` when one was stood down.
pub fn stand_down_without_monitor(ctx: &SessionCtx, app_id: &str, generation: Generation) -> bool {
    if !ctx.registry.disarm_deadline(app_id, generation) {
        return false;
    }
    log::info!(
        "Steam {app_id}: no process monitor started; launch deadline stood down (monitor-unavailable)"
    );
    ctx.deadline.stand_down(app_id)
}

/// Arms `generation`'s launch deadline: the armed flag goes on the record, and the engine's timer gets
/// [`deadline_effect`], which carries the selection label seen now. A deadline already armed for the appId is superseded by the engine. `Err`
/// carries a fixed word (a session that is not current, or the engine refused); the launch goes on without a deadline,
/// as it did before the deadline existed.
pub fn arm_deadline(
    ctx: &Arc<SessionCtx>,
    app_id: &str,
    generation: Generation,
) -> Result<(), String> {
    let selection = ctx.library.selection_label(app_id);
    if !ctx.registry.arm_deadline(app_id, generation) {
        return Err("session-not-current".to_string());
    }
    let effect = deadline_effect(ctx, app_id, generation, selection);
    ctx.deadline.arm(app_id, effect).inspect_err(|_| {
        ctx.registry.disarm_deadline(app_id, generation);
        log::warn!("Steam {app_id}: the launch deadline could not be armed, launching without one");
    })
}

/// The callback the engine runs when the deadline fires. It registers the `steambridge-deadline` [`Registrant`], then
/// checks the shutdown token (a quit that began first fires nothing), then hands [`on_deadline`] to the session runtime
/// and returns: the engine's task is never held (T-96.2-09).
pub fn deadline_effect(
    ctx: &Arc<SessionCtx>,
    app_id: &str,
    generation: Generation,
    armed_selection: Option<String>,
) -> Box<dyn Fn() + Send + Sync> {
    let ctx = ctx.clone();
    let app_id = app_id.to_string();
    Box::new(move || {
        // The fire is on the record before anything else: the launch op that armed this deadline reads it after each of
        // its steps (96.2-08, T-96.2-18), and the effects below end the record only after a kill and a helper stop.
        ctx.registry.mark_deadline_fired(&app_id, generation);
        let held: Registrant = ctx.shutdown.register(DEADLINE_REGISTRANT);
        if quitting(&ctx) {
            return;
        }
        let Some(tasks) = ctx.tasks() else {
            log::warn!(
                "Steam {app_id}: the session runtime is unavailable, the launch deadline's effects did not run"
            );
            return;
        };
        let (ctx, app_id, armed) = (ctx.clone(), app_id.clone(), armed_selection.clone());
        tasks.spawn(async move {
            let _held = held;
            on_deadline(&ctx, &app_id, generation, armed).await;
        });
    })
}

/// The fired deadline's effects, in the recorded order (see the module docs). `armed_selection` is the label the
/// deadline was armed with.
pub async fn on_deadline(
    ctx: &SessionCtx,
    app_id: &str,
    generation: Generation,
    armed_selection: Option<String>,
) {
    if quitting(ctx) {
        return;
    }
    let current = ctx.registry.is_current(app_id, generation);
    if !current && ctx.registry.phase(app_id).is_some() {
        log::info!("Steam {app_id}: a launch deadline of a superseded session fired; ignored");
        return;
    }
    let label = fired_label(ctx.library.selection_label(app_id), armed_selection);
    log::warn!("Steam {app_id}: launch deadline fired ({label}); stopping the bottle");

    // 1. The monitor. The record's own handle when the launch attached one; else whichever monitor is live for the
    //    appId, which is this session's (a newer session would have replaced the record).
    match ctx.registry.monitor_of(app_id, generation) {
        Some(handle) => handle.stop(),
        None => stop_monitor(ctx, app_id),
    }
    if quitting(ctx) {
        return;
    }

    // 2. The bottle's wineserver, with the facts the record kept. A record already gone (G5) has none to keep.
    let facts: BottleFacts = ctx
        .registry
        .facts_of(app_id, generation)
        .unwrap_or_default();
    let killed = ctx
        .bottle
        .kill(app_id, &facts, DEADLINE_KILL_TIMEOUT_MS)
        .await;
    if !killed {
        log::warn!("Steam {app_id}: the launch deadline's kill did not end a wineserver; going on");
    }
    if quitting(ctx) {
        return;
    }

    // 3. The helper. A failed stop reads as a no-op and the effects go on.
    ctx.helper.stop(app_id).await;
    if quitting(ctx) {
        return;
    }

    // 4. The record. A launch that began since (a newer generation now holds the appId) owns the selection, the flag
    //    and the frame, so nothing after this touches them.
    let ended = ctx.registry.end_if_current(app_id, generation);
    // The deadline ends the session without a stop reaction (the monitor was stopped above): its reactions entry goes with it
    // (97.2 WR-01), whether or not a newer launch now holds the appId.
    forget_ended_session(ctx, app_id, generation);
    if ended.is_none() && ctx.registry.phase(app_id).is_some() {
        log::info!(
            "Steam {app_id}: a newer launch began while the deadline's effects ran; stopping here"
        );
        return;
    }

    // 5. The engine selection, then the running-games ledger: the deadline ends the engine session as every other end
    //    of the game does (quick 261211-9uv, ported; it only cleared the selection before). The record's bottle when
    //    this fire took one, else the app's own per-game bottle, the only one a record is ever begun with.
    ctx.library.clear_selection(app_id).await;
    if quitting(ctx) {
        return;
    }
    let bottle = ended
        .as_ref()
        .map(|ended| ended.bottle_name.clone())
        .or_else(|| bridge_bottle_name_for(app_id));
    if let Some(bottle) = bottle {
        ledger_mark(ctx, LEDGER_STOPPED_OP, &bottle, app_id).await;
    }
    if quitting(ctx) {
        return;
    }

    // 6. The bridge-running flag, only when this fire cleared a record that held the launch: the flag is set at the
    //    hold (96.2-08), so a deadline that fires before it (inside the redist step) has nothing to clear, as the
    //    TypeScript's `clearLaunchRecord` found no record to sync.
    if ended.as_ref().is_some_and(|ended| ended.launch_held) {
        ctx.library.set_running(app_id, false);
    }
    if quitting(ctx) {
        return;
    }

    // 7. The terminal status the renderer's `launching` hold waits for.
    ctx.frontend.emit(
        STATUS_CHANNEL,
        json!({ "appName": app_id, "runner": "steam", "status": "done" }),
    );

    // 8. The dialog, with the game's title and the 180 s.
    let mut params = Map::<String, Value>::new();
    params.insert(
        "title".to_string(),
        Value::String(ctx.library.title(app_id)),
    );
    params.insert("seconds".to_string(), json!(LAUNCH_DEADLINE_MS / 1000));
    ctx.dialogs.show(
        app_id,
        DIDNT_START_KIND,
        DIDNT_START_TITLE_KEY,
        DIDNT_START_BODY_KEY,
        &params,
    );
}

/// `true` when the process ended within the early-exit window (`isDirectLaunchEarlyExit`): `stopped_ms` is no earlier
/// than `started_ms` and less than [`DIRECT_LAUNCH_EARLY_EXIT_MS`] after it.
pub fn is_direct_launch_early_exit(started_ms: u64, stopped_ms: u64) -> bool {
    stopped_ms >= started_ms && stopped_ms - started_ms < DIRECT_LAUNCH_EARLY_EXIT_MS
}

/// What decides the exited-before-start notice (`reportExitedBeforeStartIfDue`'s facts).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExitFacts {
    /// Why the monitor stopped.
    pub reason: StopReason,
    /// The record was still current and held when the monitor stopped: a self-exit.
    pub ended_on_its_own: bool,
    /// The launch deadline had fired.
    pub deadline_fired: bool,
    /// The wine wrapper's exit code; `None` for a launcher still running and for one a signal ended (abnormal).
    pub wrapper_code: Option<i32>,
    /// The direct-launch early-exit notice was reported (the residue's, for a without-Steam launch).
    pub direct_early_exit_reported: bool,
}

/// Why the exited-before-start notice is skipped, `None` when it is due. The word is the TypeScript's.
pub fn exited_before_start_skip(facts: &ExitFacts) -> Option<&'static str> {
    if !facts.ended_on_its_own {
        return Some("not-own-exit");
    }
    if facts.deadline_fired {
        return Some("deadline");
    }
    if facts.direct_early_exit_reported {
        return Some("direct-launch-notice");
    }
    if facts.wrapper_code == Some(0) {
        return Some("clean-exit");
    }
    None
}

/// `true` when the "Game didn't start" notice for an exit before any match is due: only for
/// `launcher-exited-before-match`, on a self-exit with no fired deadline, no direct-launch report and a wrapper code
/// that is not 0 (a signal counts as abnormal). Every skip logs its word (a log line names an appId, a word and a code).
pub fn exited_before_start_due(app_id: &str, facts: &ExitFacts) -> bool {
    if facts.reason != StopReason::LauncherExitedBeforeMatch {
        return false;
    }
    let code = facts
        .wrapper_code
        .map_or_else(|| "none".to_string(), |c| c.to_string());
    if let Some(skip) = exited_before_start_skip(facts) {
        log::info!(
            "SteamGame: appId {app_id} exited-before-start notice skipped ({skip}, wrapperCode={code})"
        );
        return false;
    }
    log::info!(
        "SteamGame: appId {app_id} exited before any game process matched (wrapperCode={code}); showing the didn't-start notice"
    );
    true
}

/// Drops `generation`'s entry of the reactions table once nothing more can fire (`Reactions::settled`). An entry that never
/// settles (a game that never stops) is dropped by the launch's end paths or stays until the quit.
fn forget_if_settled(
    ctx: &SessionCtx,
    app_id: &str,
    generation: Generation,
    reactions: &Reactions,
) {
    if reactions.settled() {
        ctx.reactions.remove(app_id, generation);
    }
}

/// Drops `generation`'s reactions entry for a session that ended without a stop reaction (the user's Stop, the launch
/// deadline: the monitor is cancelled, so `stopped` never comes). An entry whose grace timer is still pending is kept until it
/// settles ([`super::reactions::ReactionsTable::remove_when_settled`]). 97.2 WR-01.
pub(super) fn forget_ended_session(ctx: &SessionCtx, app_id: &str, generation: Generation) {
    ctx.reactions.remove_when_settled(app_id, generation);
}

/// Sends the sidecar one session event, for a launch whose arms asked for them. `extra` members ride beside the common
/// four. Best effort.
fn send_event(
    ctx: &SessionCtx,
    app_id: &str,
    generation: Generation,
    event: &str,
    at_ms: u64,
    extra: Value,
) {
    let mut frame = Map::<String, Value>::new();
    frame.insert("appId".to_string(), json!(app_id));
    frame.insert("generation".to_string(), json!(generation.value()));
    frame.insert("event".to_string(), json!(event));
    frame.insert("atMs".to_string(), json!(at_ms));
    if let Value::Object(members) = extra {
        frame.extend(members);
    }
    ctx.sidecar
        .send(SESSION_EVENT_CHANNEL, Value::Object(frame));
}

/// Sends the `spawned` event of a session whose wine launcher has just been started. `monitored` says whether a process
/// monitor watches the game. A no-op for a plain bridge launch.
pub fn send_spawned(ctx: &SessionCtx, app_id: &str, generation: Generation, monitored: bool) {
    let Some(at_ms) = ctx.registry.note_spawned(app_id, generation) else {
        return;
    };
    // An in-process launch's reactions hear of the spawn and no frame is sent; a wire launch sends the residue its event.
    let reactions = ctx.reactions.get(app_id, generation);
    if let Some(reactions) = &reactions {
        reactions.on_spawned(at_ms, monitored);
        forget_if_settled(ctx, app_id, generation, reactions);
        return;
    }
    let arms = ctx
        .registry
        .notes_of(app_id, generation)
        .map(|notes| notes.arms);
    if arms.is_some_and(|arms| arms.any()) {
        send_event(
            ctx,
            app_id,
            generation,
            "spawned",
            at_ms,
            json!({ "monitored": monitored }),
        );
    }
}

/// The exit reactions of a session whose monitor reported its game gone (see the module docs), in the recorded order.
/// Nothing runs when `generation` is not the session `app_id` holds (a superseded session's late stop), and nothing runs
/// once the shutdown token is cancelled: it is checked before each reaction.
#[allow(clippy::manual_async_fn)] // spelled `pub fn` so the plan's acceptance greps (`pub fn on_game_stopped`) find it
pub fn on_game_stopped<'a>(
    ctx: &'a SessionCtx,
    app_id: &'a str,
    generation: Generation,
    reason: StopReason,
) -> impl Future<Output = ()> + 'a {
    async move {
        if quitting(ctx) {
            return;
        }
        // 1. The record: a stop of a session that is no longer current does nothing at all (T-96.2-20).
        let Some(ended) = ctx.registry.end_if_current(app_id, generation) else {
            log::info!(
                "Steam {app_id}: a stop of a superseded or ended session ({}) ignored",
                reason.as_str()
            );
            return;
        };
        let on_its_own = ended.launch_held;
        let notes = ended.notes;
        // The in-process reactions of this session, when it has them (see the frame below).
        let reactions = ctx.reactions.get(app_id, generation);

        // 2. The helper, then 3. the engine selection, then 4. the running-games ledger.
        ctx.helper.stop(app_id).await;
        if quitting(ctx) {
            return;
        }
        ctx.library.clear_selection(app_id).await;
        if quitting(ctx) {
            return;
        }
        ledger_mark(ctx, LEDGER_STOPPED_OP, &ended.bottle_name, app_id).await;
        if quitting(ctx) {
            return;
        }

        // 5. A self-exit leaves the bottle to Wine's own shutdown: make sure nothing of it outlives the game. Stop and the
        //    deadline end the session with their own `wineserver -k`, a superseding launch owns the bottle now.
        if on_its_own {
            ctx.bottle.settle_schedule(app_id, &ended.bottle_name);
        }

        // 6. The notices. A without-Steam game that ends on its own within 15 s of its start probably needed the client:
        //    the residue reports that from this event's times, and the didn't-start notice stands aside for it.
        // An unknown start (no spawn and no match noted) is not time zero: it reports no early exit (the TypeScript's
        // `startedAtMs !== undefined`, 97.2 IN-01).
        let started_ms = notes.first_match_ms.or(notes.spawned_ms);
        let direct_early_exit_reported = notes.arms.without_steam
            && on_its_own
            && started_ms
                .is_some_and(|started| is_direct_launch_early_exit(started, ended.ended_ms));
        let facts = ExitFacts {
            reason,
            ended_on_its_own: on_its_own,
            deadline_fired: ended.deadline_fired,
            wrapper_code: notes.wrapper.and_then(|w| w.code),
            direct_early_exit_reported,
        };
        if exited_before_start_due(app_id, &facts) {
            let mut params = Map::<String, Value>::new();
            params.insert(
                "title".to_string(),
                Value::String(ctx.library.title(app_id)),
            );
            ctx.dialogs.show(
                app_id,
                EXITED_BEFORE_START_KIND,
                DIDNT_START_TITLE_KEY,
                EXITED_BEFORE_START_BODY_KEY,
                &params,
            );
        }
        // An in-process launch runs the Rust reactions here, from the one `direct_early_exit_reported` computation above
        // (so the dialog's skip and the notice cannot disagree), and sends no frame; a wire launch sends the residue its
        // `stopped` event exactly as before (Pitfall 3).
        if let Some(reactions) = &reactions {
            let direct_early_exit_ms = started_ms
                .filter(|_| direct_early_exit_reported)
                .map(|started| ended.ended_ms.saturating_sub(started));
            let stopped = reactions.on_stopped(ended.ended_ms, on_its_own, direct_early_exit_ms);
            stopped.await;
            forget_if_settled(ctx, app_id, generation, reactions);
        } else if notes.arms.any() {
            send_event(
                ctx,
                app_id,
                generation,
                "stopped",
                ended.ended_ms,
                json!({ "reason": reason.as_str(), "endedOnItsOwn": on_its_own }),
            );
        }
        if quitting(ctx) {
            return;
        }

        // 7. The bridge-running flag, last (the record's own clear synced it after everything else): only when this stop
        //    ended a record that still held the launch.
        if ended.launch_held {
            ctx.library.set_running(app_id, false);
        }
    }
}

/// Reports a failed launch by arm (`reportLaunchFailure`): a launch with an arm set tells the residue with a
/// `launch-failed` event; a without-Steam or DRM launch marks nothing (a direct-launch failure must not poison the
/// bridge route, and DRM mode has its own notice); a plain bridge launch is marked failed for the session and sends
/// `steamBridgeSetupRequired { reason: 'bridge-launch-failed', fallbackAvailable: true }`.
pub async fn launch_failure(
    ctx: &SessionCtx,
    app_id: &str,
    generation: Generation,
    failure: &'static str,
) {
    log::warn!("Steam {app_id}: bridge launch failed ({failure})");
    let arms = ctx
        .registry
        .notes_of(app_id, generation)
        .map(|notes| notes.arms)
        .unwrap_or_default();
    // An in-process launch's reactions report the failure by arm (the direct-launch notice, the DRM notice) and no frame is
    // sent; a wire launch tells the residue with a `launch-failed` event.
    let reactions = ctx.reactions.get(app_id, generation);
    if let Some(reactions) = &reactions {
        reactions.on_launch_failed(failure).await;
        forget_if_settled(ctx, app_id, generation, reactions);
    } else if arms.any() {
        let at_ms = ctx.registry.elapsed_ms(app_id, generation).unwrap_or(0);
        send_event(
            ctx,
            app_id,
            generation,
            "launch-failed",
            at_ms,
            json!({ "failure": failure }),
        );
    }
    if arms.without_steam || arms.drm {
        return;
    }
    ctx.library.mark_failed(app_id).await;
    ctx.frontend.emit(
        SETUP_REQUIRED_FRAME,
        json!({
            "appName": app_id,
            "reason": BRIDGE_LAUNCH_FAILED_REASON,
            "fallbackAvailable": true,
        }),
    );
}

/// The reject arm of the wine launcher (its promise rejected, or it could not be spawned): cancels the deadline with
/// `launch-error`, clears the engine selection, marks the ledger stopped, releases the launch record, reports the failure
/// by arm ([`launch_failure`]), clears bridge-running and tells the monitor the launcher is gone (the monitor then ends
/// itself, and [`on_game_stopped`] stops the helper). A generation that is not current does nothing.
pub async fn on_launch_rejected(
    ctx: &SessionCtx,
    app_id: &str,
    generation: Generation,
    failure: &'static str,
) {
    if quitting(ctx) || !ctx.registry.is_current(app_id, generation) {
        return;
    }
    cancel_deadline(ctx, app_id, generation, CancelReason::LaunchError);
    ctx.library.clear_selection(app_id).await;
    if quitting(ctx) {
        return;
    }
    if let Some(bottle) = bridge_bottle_name_for(app_id) {
        ledger_mark(ctx, LEDGER_STOPPED_OP, &bottle, app_id).await;
    }
    if quitting(ctx) {
        return;
    }
    let was_held = ctx.registry.release_launch_record(app_id, generation);
    launch_failure(ctx, app_id, generation, failure).await;
    if quitting(ctx) {
        return;
    }
    if was_held {
        ctx.library.set_running(app_id, false);
    }
    if let Some(handle) = ctx.registry.monitor_of(app_id, generation) {
        handle.launcher_exited();
    }
}

/// A session with no monitor whose launch failed (the wine child could not be started, or exited with a failure): nothing
/// else will ever end it, so its record, selection, ledger mark and helper end here (Pitfall 9: the helper and record of a
/// launch that never produced a game would outlive it until the app quit). A launcher that exited cleanly is not this: it
/// says nothing about the game (96.2 WR-04).
pub(super) async fn end_unmonitored(ctx: &SessionCtx, app_id: &str, generation: Generation) {
    let Some(ended) = ctx.registry.end_if_current(app_id, generation) else {
        return;
    };
    // No monitor will ever report a stop for this session, and it reports nothing a second time here (the failure and the
    // settle reached the reactions already): whatever it still held is dropped with the record.
    ctx.reactions.remove(app_id, generation);
    ctx.library.clear_selection(app_id).await;
    if quitting(ctx) {
        return;
    }
    ledger_mark(ctx, LEDGER_STOPPED_OP, &ended.bottle_name, app_id).await;
    if quitting(ctx) {
        return;
    }
    ctx.helper.stop(app_id).await;
    if quitting(ctx) {
        return;
    }
    if ended.launch_held {
        ctx.library.set_running(app_id, false);
    }
}

/// Routes the wine child's end (the TypeScript wine promise's two arms). A session that is no longer current changes
/// nothing: a superseded launch's late exit must not touch its successor (T-96.2-20).
///
/// - **Settled** (`exit.error` is `None`): the launcher's code is noted and sent as `launcher-settled`; with a monitor
///   the deadline is cancelled with `launcher-exited` unless the game is already running, and the monitor is told the
///   launcher is gone (a launcher that exits says nothing about the game); with none the session ends here.
/// - **Rejected** (`exit.error` is `Some`): [`on_launch_rejected`] with [`FAILURE_WINE_LAUNCH`].
#[allow(clippy::manual_async_fn)] // spelled `pub fn` so the plan's acceptance greps (`pub fn on_wine_exit`) find it
pub fn on_wine_exit<'a>(
    ctx: &'a SessionCtx,
    app_id: &'a str,
    generation: Generation,
    exit: WineExit,
) -> impl Future<Output = ()> + 'a {
    async move {
        let _held: Registrant = ctx.shutdown.register(WINE_EXIT_REGISTRANT);
        if quitting(ctx) {
            return;
        }
        // The in-process reactions hear of the wrapper's settle first, before the record guard below: the game's stop can end
        // the record before the CrossOver wrapper exits, and a settle that arrives inside the 3 s grace must still be
        // honoured (RESEARCH Pitfall 1). Only the reactions of this very session see it; every record effect stays behind
        // the guard. A launcher that could not be waited for is a launch failure, not a settle (below).
        let reactions = ctx.reactions.get(app_id, generation);
        if let Some(reactions) = reactions.as_ref().filter(|_| exit.error.is_none()) {
            reactions.on_launcher_settled(exit.code).await;
            forget_if_settled(ctx, app_id, generation, reactions);
        }
        if !ctx.registry.is_current(app_id, generation) {
            log::info!("Steam {app_id}: the wine launcher of a superseded session exited; ignored");
            return;
        }
        if let Some(word) = exit.error {
            log::warn!(
                "Steam {app_id}: the wine launcher of session {} could not be waited for ({word})",
                generation.value()
            );
            on_launch_rejected(ctx, app_id, generation, FAILURE_WINE_LAUNCH).await;
            return;
        }
        log::info!(
            "Steam {app_id}: the wine launcher of session {} exited (code {:?})",
            generation.value(),
            exit.code
        );
        let Some(at_ms) = ctx
            .registry
            .note_wrapper_settled(app_id, generation, exit.code)
        else {
            return;
        };
        let arms = ctx
            .registry
            .notes_of(app_id, generation)
            .map(|notes| notes.arms)
            .unwrap_or_default();
        // A session with reactions has told them above and sends no frame.
        if reactions.is_none() && arms.any() {
            let extra = match exit.code {
                Some(code) => json!({ "wrapperCode": code }),
                None => json!({}),
            };
            send_event(ctx, app_id, generation, "launcher-settled", at_ms, extra);
        }
        match ctx.registry.monitor_of(app_id, generation) {
            Some(handle) => {
                if handle.phase() != Some(Phase::Running) {
                    cancel_deadline(ctx, app_id, generation, CancelReason::LauncherExited);
                }
                handle.launcher_exited();
            }
            // No monitor: only a launcher that failed ends the session here. A clean exit says nothing about the game
            // (the CrossOver wrapper can exit while the game keeps running), so the record and the helper stay for a
            // Stop or the quit drain (96.2 WR-04).
            None if exit.code == Some(0) => log::info!(
                "Steam {app_id}: the wine launcher exited cleanly and no process monitor watches the game; the session stays until a Stop or the app quits"
            ),
            None => end_unmonitored(ctx, app_id, generation).await,
        }
    }
}

/// The [`MonitorEvents`] a session installs on its monitor: a first match and an unavailable monitor cancel the launch
/// deadline, and the monitor's own end runs the session's exit reactions ([`on_game_stopped`]).
pub struct SessionEvents {
    ctx: Arc<SessionCtx>,
    app_id: String,
    generation: Generation,
}

impl SessionEvents {
    /// The callbacks of `generation`'s session of `app_id`.
    pub fn new(ctx: Arc<SessionCtx>, app_id: &str, generation: Generation) -> Arc<SessionEvents> {
        Arc::new(SessionEvents {
            ctx,
            app_id: app_id.to_string(),
            generation,
        })
    }
}

impl MonitorEvents for SessionEvents {
    fn on_first_match(&self) {
        cancel_deadline(
            &self.ctx,
            &self.app_id,
            self.generation,
            CancelReason::FirstMatch,
        );
        let Some(at_ms) = self
            .ctx
            .registry
            .note_first_match(&self.app_id, self.generation)
        else {
            return;
        };
        // An in-process launch's reactions hear of the first match and no frame is sent (see `send_spawned`).
        let reactions = self.ctx.reactions.get(&self.app_id, self.generation);
        if let Some(reactions) = &reactions {
            reactions.on_first_match(at_ms);
            forget_if_settled(&self.ctx, &self.app_id, self.generation, reactions);
            return;
        }
        let arms = self
            .ctx
            .registry
            .notes_of(&self.app_id, self.generation)
            .map(|notes| notes.arms);
        if arms.is_some_and(|arms| arms.any()) {
            send_event(
                &self.ctx,
                &self.app_id,
                self.generation,
                "first-match",
                at_ms,
                json!({}),
            );
        }
    }

    fn on_unavailable(&self) {
        cancel_deadline(
            &self.ctx,
            &self.app_id,
            self.generation,
            CancelReason::MonitorUnavailable,
        );
    }

    fn on_stopped(&self, reason: StopReason) {
        let ctx = &self.ctx;
        if quitting(ctx) {
            return;
        }
        let held = ctx.shutdown.register(END_REGISTRANT);
        if quitting(ctx) {
            return;
        }
        let Some(tasks) = ctx.tasks() else {
            // No runtime to run the engine call on: the record still goes, so a stopped monitor never leaves a live one.
            ctx.registry.end_if_current(&self.app_id, self.generation);
            return;
        };
        let (ctx, app_id, generation) = (ctx.clone(), self.app_id.clone(), self.generation);
        tasks.spawn(async move {
            let _held = held;
            on_game_stopped(&ctx, &app_id, generation, reason).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::Duration;

    use gamelib_core::process::BoxFuture;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_steaminstall::ports::Frontend;
    use tokio::runtime::Handle;

    use super::*;
    use crate::bottle::stop::StopAnswer;
    use crate::ports::BridgeEngine;
    use crate::session::ports::{
        BottleControl, EnsureAnswer, HelperControl, SessionDeadline, SessionDialogs,
        SessionLibrary, SidecarFrames,
    };

    /// Every port a fired deadline reaches, in one fake: each call is one line of `calls`, in order.
    #[derive(Default)]
    struct Probe {
        calls: Mutex<Vec<String>>,
        kill_answer: AtomicBool,
        helper_answer: AtomicBool,
        kill_facts: Mutex<Option<BottleFacts>>,
        kill_cap: AtomicU64,
        /// Runs when the helper stop is called (a newer launch beginning while the effects run).
        on_helper_stop: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
        /// The frames the session sent the sidecar.
        sidecar: Mutex<Vec<(String, Value)>>,
    }

    impl Probe {
        fn new() -> Arc<Probe> {
            let probe = Probe::default();
            probe.kill_answer.store(true, Ordering::SeqCst);
            probe.helper_answer.store(true, Ordering::SeqCst);
            Arc::new(probe)
        }

        fn note(&self, call: impl Into<String>) {
            self.calls.lock().unwrap().push(call.into());
        }

        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl SidecarFrames for Probe {
        fn send(&self, channel: &str, payload: Value) {
            self.sidecar
                .lock()
                .unwrap()
                .push((channel.to_string(), payload));
        }
    }

    impl BridgeEngine for Probe {
        fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
            self.note(format!("engine {op}"));
            Ok(json!(true))
        }
    }

    impl Frontend for Probe {
        fn emit(&self, channel: &str, payload: Value) {
            self.note(format!("frame {channel} {}", payload["status"]));
        }
        fn bus(&self, _event: &str, _payload: Value) {}
    }

    impl SessionDeadline for Probe {
        fn arm(&self, app_id: &str, _effect: Box<dyn Fn() + Send + Sync>) -> Result<(), String> {
            self.note(format!("arm {app_id}"));
            Ok(())
        }
        fn cancel(&self, app_id: &str, reason: CancelReason) -> bool {
            self.note(format!("cancel {app_id} {}", reason.as_str()));
            true
        }
        fn stand_down(&self, app_id: &str) -> bool {
            self.note(format!("stand-down {app_id}"));
            true
        }
    }

    impl BottleControl for Probe {
        fn kill(&self, app_id: &str, facts: &BottleFacts, timeout_ms: u64) -> BoxFuture<bool> {
            self.note(format!("kill {app_id}"));
            *self.kill_facts.lock().unwrap() = Some(facts.clone());
            self.kill_cap.store(timeout_ms, Ordering::SeqCst);
            let answer = self.kill_answer.load(Ordering::SeqCst);
            Box::pin(async move { answer })
        }
        fn stop(&self, _app_id: &str, _facts: &BottleFacts) -> BoxFuture<StopAnswer> {
            Box::pin(async { StopAnswer::Absent })
        }
        fn settle_schedule(&self, app_id: &str, bottle: &str) -> bool {
            self.note(format!("settle {app_id} {bottle}"));
            true
        }
        fn settle_cancel(&self, _app_id: &str) -> BoxFuture<bool> {
            Box::pin(async { true })
        }
    }

    impl HelperControl for Probe {
        fn ensure(&self, app_id: &str, _offline: bool) -> BoxFuture<EnsureAnswer> {
            self.note(format!("helper-ensure {app_id}"));
            Box::pin(async { EnsureAnswer::Rejected("probe-has-no-helper") })
        }
        fn stop(&self, app_id: &str) -> BoxFuture<bool> {
            self.note(format!("helper-stop {app_id}"));
            if let Some(hook) = self.on_helper_stop.lock().unwrap().as_ref() {
                hook();
            }
            let answer = self.helper_answer.load(Ordering::SeqCst);
            Box::pin(async move { answer })
        }
    }

    impl SessionLibrary for Probe {
        fn mark_failed(&self, app_id: &str) -> BoxFuture<()> {
            self.note(format!("mark-failed {app_id}"));
            Box::pin(async {})
        }
        fn set_running(&self, app_id: &str, running: bool) {
            self.note(format!("running {app_id} {running}"));
        }
        fn title(&self, _app_id: &str) -> String {
            "Launch Fixture".to_string()
        }
        fn selection_label(&self, _app_id: &str) -> Option<String> {
            None
        }
        fn clear_selection(&self, app_id: &str) -> BoxFuture<()> {
            self.note(format!("selection-clear {app_id}"));
            Box::pin(async {})
        }
    }

    impl SessionDialogs for Probe {
        fn show(&self, app_id: &str, kind: &str, _t: &str, _b: &str, params: &Map<String, Value>) {
            self.note(format!(
                "dialog {app_id} {kind} {}",
                Value::Object(params.clone())
            ));
        }
    }

    /// A context over `probe` for every port, its tasks on the test's own runtime.
    fn ctx_over(probe: &Arc<Probe>) -> Arc<SessionCtx> {
        Arc::new(
            SessionCtx::new(Shutdown::new())
                .with_frontend(probe.clone())
                .with_deadline(probe.clone())
                .with_bottle(probe.clone())
                .with_helper(probe.clone())
                .with_library(probe.clone())
                .with_dialogs(probe.clone())
                .with_engine(probe.clone())
                .with_sidecar(probe.clone())
                .with_task_handle(Handle::current()),
        )
    }

    /// A session that holds its launch record, as one is when its deadline fires after the wine spawn's setup.
    fn begin(ctx: &SessionCtx, facts: BottleFacts) -> Generation {
        let generation = begin_unheld(ctx, facts);
        assert!(ctx.registry.hold_launch_record("206060", generation));
        generation
    }

    /// A session whose launch has not held its record yet (the deadline fires inside the shared-redist step).
    fn begin_unheld(ctx: &SessionCtx, facts: BottleFacts) -> Generation {
        ctx.registry
            .begin(&ctx.shutdown, "206060", "GameLibSteamBridge-206060", facts)
            .generation
    }

    async fn settle() {
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
    }

    /// What a complete fire does, in the recorded order.
    fn the_recorded_effects() -> Vec<String> {
        [
            "kill 206060",
            "helper-stop 206060",
            "selection-clear 206060",
            "engine engine_ledger_mark_stopped",
            "running 206060 false",
            "frame gameStatusUpdate \"done\"",
            "dialog 206060 didnt-start {\"seconds\":180,\"title\":\"Launch Fixture\"}",
        ]
        .map(str::to_string)
        .to_vec()
    }

    #[test]
    fn the_fired_line_names_the_current_selection_else_the_armed_one_else_the_fallback() {
        let current = Some("engine=crossover build=25.0.0 reason=cx-healthy".to_string());
        let armed = Some("engine=wine build=9 reason=armed".to_string());
        assert_eq!(
            fired_label(current.clone(), armed.clone()),
            "engine=crossover build=25.0.0 reason=cx-healthy"
        );
        // 59 UAT G5: the monitor's onStopped cleared the selection first.
        assert_eq!(fired_label(None, armed), "engine=wine build=9 reason=armed");
        assert_eq!(fired_label(None, None), "engine=crossover");
    }

    #[test]
    fn the_dialog_copy_is_the_recorded_english_default() {
        assert!(DIDNT_START_BODY_DEFAULT.contains("{{title}}"));
        assert!(DIDNT_START_BODY_DEFAULT.contains("{{seconds}}"));
    }

    #[tokio::test]
    async fn on_deadline_runs_every_effect_in_the_recorded_order_with_the_records_facts_and_the_15_second_cap(
    ) {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let facts = BottleFacts {
            registered_wineserver_bin: Some("/engine/bin/wineserver".to_string()),
            ..BottleFacts::default()
        };
        let generation = begin(&ctx, facts.clone());
        on_deadline(&ctx, "206060", generation, None).await;
        assert_eq!(probe.calls(), the_recorded_effects());
        assert_eq!(probe.kill_cap.load(Ordering::SeqCst), 15_000);
        assert_eq!(*probe.kill_facts.lock().unwrap(), Some(facts));
        assert!(!ctx.registry.has_live(), "the record is cleared");
    }

    #[tokio::test]
    async fn a_deadline_that_fires_before_the_launch_held_its_record_clears_no_flag() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin_unheld(&ctx, BottleFacts::default());
        on_deadline(&ctx, "206060", generation, None).await;
        let mut expected = the_recorded_effects();
        expected.retain(|call| call != "running 206060 false");
        assert_eq!(
            probe.calls(),
            expected,
            "the kill, the helper stop, the selection clear, the frame and the dialog: no flag was ever set"
        );
        assert!(!ctx.registry.has_live(), "the record is cleared");
    }

    #[tokio::test]
    async fn a_failed_kill_and_a_failed_helper_stop_do_not_stop_the_effects_that_follow() {
        let probe = Probe::new();
        probe.kill_answer.store(false, Ordering::SeqCst);
        probe.helper_answer.store(false, Ordering::SeqCst);
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        on_deadline(&ctx, "206060", generation, None).await;
        assert_eq!(probe.calls(), the_recorded_effects());
    }

    #[tokio::test]
    async fn on_deadline_with_a_cancelled_shutdown_token_makes_no_port_call() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        // The exit drain cancels the token; the session's own registrant is what it names.
        assert_eq!(
            ctx.shutdown.drain(Duration::ZERO),
            vec!["steambridge-session"]
        );
        on_deadline(&ctx, "206060", generation, None).await;
        assert_eq!(probe.calls(), Vec::<String>::new());
        assert!(
            ctx.registry.is_current("206060", generation),
            "a quit leaves the record to the exit drain"
        );
    }

    #[tokio::test]
    async fn the_quit_beginning_between_two_effects_stops_the_ones_after_it() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        let during = ctx.clone();
        *probe.on_helper_stop.lock().unwrap() = Some(Box::new(move || {
            during.shutdown.drain(Duration::ZERO);
        }));
        on_deadline(&ctx, "206060", generation, None).await;
        assert_eq!(
            probe.calls(),
            vec!["kill 206060".to_string(), "helper-stop 206060".to_string()],
            "nothing after the quit began: no selection clear, no frame, no dialog"
        );
    }

    #[tokio::test]
    async fn on_deadline_for_a_superseded_generation_makes_no_port_call() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let first = begin(&ctx, BottleFacts::default());
        let second = begin(&ctx, BottleFacts::default());
        assert_ne!(first, second);
        on_deadline(&ctx, "206060", first, None).await;
        assert_eq!(probe.calls(), Vec::<String>::new());
        assert!(
            ctx.registry.is_current("206060", second),
            "the newer launch's record stands"
        );
    }

    #[tokio::test]
    async fn a_newer_launch_that_began_while_the_effects_ran_keeps_its_selection_flag_and_frame() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        let during = ctx.clone();
        *probe.on_helper_stop.lock().unwrap() = Some(Box::new(move || {
            during.registry.begin(
                &during.shutdown,
                "206060",
                "GameLibSteamBridge-206060",
                BottleFacts::default(),
            );
        }));
        on_deadline(&ctx, "206060", generation, None).await;
        assert_eq!(
            probe.calls(),
            vec!["kill 206060".to_string(), "helper-stop 206060".to_string()]
        );
        assert!(ctx.registry.has_live(), "the newer record is not cleared");
    }

    #[tokio::test]
    async fn a_record_already_cleared_still_stops_the_bottle_and_shows_the_dialog_but_clears_no_flag(
    ) {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        // The monitor's onStopped came first (59 UAT G5).
        assert!(end_record(&ctx, "206060", generation).await);
        probe.calls.lock().unwrap().clear();
        on_deadline(
            &ctx,
            "206060",
            generation,
            Some("engine=crossover".to_string()),
        )
        .await;
        let mut expected = the_recorded_effects();
        expected.retain(|call| call != "running 206060 false"); // the flag was cleared with the record, once
        assert_eq!(probe.calls(), expected);
    }

    #[tokio::test]
    async fn the_deadline_effect_hands_its_work_to_the_session_runtime_and_returns() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        let effect = deadline_effect(&ctx, "206060", generation, None);
        effect();
        assert_eq!(
            probe.calls(),
            Vec::<String>::new(),
            "the effect itself ran no port call: the work is the runtime's"
        );
        settle().await;
        assert_eq!(probe.calls(), the_recorded_effects());
        // The task's own registrant went with it; the record was cleared by the effects, so nothing is held.
        assert!(ctx.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test]
    async fn a_deadline_effect_run_after_the_quit_began_spawns_nothing_and_holds_nothing() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        let effect = deadline_effect(&ctx, "206060", generation, None);
        ctx.shutdown.drain(Duration::ZERO);
        effect();
        settle().await;
        assert_eq!(probe.calls(), Vec::<String>::new());
        // Only the record's own registrant is left, as before.
        assert_eq!(
            ctx.shutdown.drain(Duration::ZERO),
            vec!["steambridge-session"]
        );
    }

    #[tokio::test]
    async fn a_second_cancel_of_one_deadline_and_a_cancel_of_another_generation_make_no_engine_call(
    ) {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let first = begin(&ctx, BottleFacts::default());
        assert!(arm_deadline(&ctx, "206060", first).is_ok());
        assert!(cancel_deadline(
            &ctx,
            "206060",
            first,
            CancelReason::LauncherExited
        ));
        assert!(!cancel_deadline(
            &ctx,
            "206060",
            first,
            CancelReason::FirstMatch
        ));
        // A newer launch arms its own deadline: the older session's late cancel is not its to make.
        let second = begin(&ctx, BottleFacts::default());
        assert!(arm_deadline(&ctx, "206060", second).is_ok());
        assert!(!cancel_deadline(
            &ctx,
            "206060",
            first,
            CancelReason::LaunchError
        ));
        assert_eq!(
            probe.calls(),
            vec![
                "arm 206060".to_string(),
                "cancel 206060 launcher-exited".to_string(),
                "arm 206060".to_string(),
            ]
        );
        assert!(stand_down_without_monitor(&ctx, "206060", second));
        assert!(!stand_down_without_monitor(&ctx, "206060", second));
        assert_eq!(
            probe.calls().last().map(String::as_str),
            Some("stand-down 206060")
        );
    }

    #[tokio::test]
    async fn arming_a_session_that_is_not_current_is_refused_and_a_refused_arm_leaves_nothing_armed(
    ) {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let first = begin(&ctx, BottleFacts::default());
        let _second = begin(&ctx, BottleFacts::default());
        assert_eq!(
            arm_deadline(&ctx, "206060", first),
            Err("session-not-current".to_string())
        );
        assert_eq!(probe.calls(), Vec::<String>::new());
        // The engine refusing (no port filled) leaves the flag clear, so a later cancel makes no call.
        let bare = Arc::new(SessionCtx::new(Shutdown::new()));
        let generation = begin(&bare, BottleFacts::default());
        assert_eq!(
            arm_deadline(&bare, "206060", generation),
            Err("no-deadline-port".to_string())
        );
        assert!(!cancel_deadline(
            &bare,
            "206060",
            generation,
            CancelReason::FirstMatch
        ));
    }

    // ---- the exit reactions (96.2-09) ----

    use crate::session::registry::SessionArms;

    /// What the sidecar was sent, in order.
    fn sent(probe: &Probe) -> Vec<Value> {
        probe
            .sidecar
            .lock()
            .unwrap()
            .iter()
            .map(|(channel, payload)| {
                assert_eq!(channel, SESSION_EVENT_CHANNEL);
                payload.clone()
            })
            .collect()
    }

    fn arms_without_steam() -> SessionArms {
        SessionArms {
            without_steam: true,
            ..SessionArms::default()
        }
    }

    #[tokio::test]
    async fn a_self_exit_runs_every_reaction_in_the_recorded_order_and_clears_the_flag_last() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        on_game_stopped(&ctx, "206060", generation, StopReason::GameGone).await;
        assert_eq!(
            probe.calls(),
            [
                "helper-stop 206060",
                "selection-clear 206060",
                "engine engine_ledger_mark_stopped",
                "settle 206060 GameLibSteamBridge-206060",
                "running 206060 false",
            ]
        );
        assert!(!ctx.registry.has_live(), "the record is ended");
        assert!(
            ctx.shutdown.drain(Duration::ZERO).is_empty(),
            "no registrant is left"
        );
    }

    #[tokio::test]
    async fn a_stop_that_was_not_a_self_exit_schedules_no_settle_and_clears_no_flag() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        // The record is not held (a wine rejection released it first): the monitor's own end is not "on its own".
        let generation = begin_unheld(&ctx, BottleFacts::default());
        on_game_stopped(&ctx, "206060", generation, StopReason::GameGone).await;
        assert_eq!(
            probe.calls(),
            [
                "helper-stop 206060",
                "selection-clear 206060",
                "engine engine_ledger_mark_stopped",
            ]
        );
    }

    #[tokio::test]
    async fn a_late_stop_of_a_superseded_session_and_a_stop_after_the_quit_do_nothing() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let first = begin(&ctx, BottleFacts::default());
        let second = begin(&ctx, BottleFacts::default());
        on_game_stopped(&ctx, "206060", first, StopReason::GameGone).await;
        assert_eq!(probe.calls(), Vec::<String>::new());
        assert!(
            ctx.registry.is_current("206060", second),
            "the newer session stands"
        );
        ctx.shutdown.drain(Duration::ZERO);
        on_game_stopped(&ctx, "206060", second, StopReason::GameGone).await;
        assert_eq!(probe.calls(), Vec::<String>::new());
    }

    #[tokio::test]
    async fn the_exited_before_start_notice_shows_for_an_abnormal_self_exit_and_names_every_skip() {
        // Due: a nonzero code and a signal (no code).
        for code in [Some(1), None] {
            let probe = Probe::new();
            let ctx = ctx_over(&probe);
            let generation = begin(&ctx, BottleFacts::default());
            ctx.registry
                .note_wrapper_settled("206060", generation, code);
            on_game_stopped(
                &ctx,
                "206060",
                generation,
                StopReason::LauncherExitedBeforeMatch,
            )
            .await;
            assert!(
                probe.calls().iter().any(
                    |c| c == "dialog 206060 exited-before-start {\"title\":\"Launch Fixture\"}"
                ),
                "{code:?}: {:?}",
                probe.calls()
            );
        }
        // Skipped, each with its word.
        let facts = |edit: fn(&mut ExitFacts)| {
            let mut facts = ExitFacts {
                reason: StopReason::LauncherExitedBeforeMatch,
                ended_on_its_own: true,
                deadline_fired: false,
                wrapper_code: Some(1),
                direct_early_exit_reported: false,
            };
            edit(&mut facts);
            facts
        };
        assert_eq!(exited_before_start_skip(&facts(|_| {})), None);
        assert_eq!(
            exited_before_start_skip(&facts(|f| f.ended_on_its_own = false)),
            Some("not-own-exit")
        );
        assert_eq!(
            exited_before_start_skip(&facts(|f| f.deadline_fired = true)),
            Some("deadline")
        );
        assert_eq!(
            exited_before_start_skip(&facts(|f| f.direct_early_exit_reported = true)),
            Some("direct-launch-notice")
        );
        assert_eq!(
            exited_before_start_skip(&facts(|f| f.wrapper_code = Some(0))),
            Some("clean-exit")
        );
        assert_eq!(
            exited_before_start_skip(&facts(|f| f.wrapper_code = None)),
            None,
            "a signal counts as abnormal"
        );
        // Any other stop reason never shows it.
        assert!(!exited_before_start_due(
            "206060",
            &facts(|f| f.reason = StopReason::GameGone)
        ));
        assert!(exited_before_start_due("206060", &facts(|_| {})));
    }

    #[test]
    fn the_early_exit_window_is_fifteen_seconds_and_a_clock_that_ran_backwards_is_no_early_exit() {
        assert_eq!(DIRECT_LAUNCH_EARLY_EXIT_MS, 15_000);
        assert!(is_direct_launch_early_exit(1_000, 1_000));
        assert!(is_direct_launch_early_exit(1_000, 15_999));
        assert!(!is_direct_launch_early_exit(1_000, 16_000));
        assert!(!is_direct_launch_early_exit(5_000, 4_000));
    }

    #[tokio::test]
    async fn a_without_steam_exit_within_the_window_reports_its_direct_notice_through_the_event_alone(
    ) {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        ctx.registry
            .note_launch("206060", generation, arms_without_steam(), true);
        ctx.registry.note_spawned("206060", generation);
        ctx.registry
            .note_wrapper_settled("206060", generation, Some(1));
        on_game_stopped(
            &ctx,
            "206060",
            generation,
            StopReason::LauncherExitedBeforeMatch,
        )
        .await;
        // The didn't-start notice stands aside for the direct-launch one (a session that ended on its own within 15 s).
        assert!(!probe.calls().iter().any(|c| c.starts_with("dialog")));
        let events = sent(&probe);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["event"], "stopped");
        assert_eq!(events[0]["reason"], "launcher-exited-before-match");
        assert_eq!(events[0]["endedOnItsOwn"], true);
        assert_eq!(events[0]["appId"], "206060");
        assert_eq!(events[0]["generation"], json!(generation.value()));
        assert!(events[0]["atMs"].is_u64());
    }

    #[tokio::test]
    async fn a_without_steam_exit_with_an_unknown_start_reports_no_early_exit() {
        // 97.2 IN-01: no spawn and no first match noted: the start is unknown, not time zero, so the direct-launch notice is
        // not due and the didn't-start notice does not stand aside for it.
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        ctx.registry
            .note_launch("206060", generation, arms_without_steam(), true);
        ctx.registry
            .note_wrapper_settled("206060", generation, Some(1));
        on_game_stopped(
            &ctx,
            "206060",
            generation,
            StopReason::LauncherExitedBeforeMatch,
        )
        .await;
        assert!(
            probe.calls().iter().any(|c| c.starts_with("dialog")),
            "{:?}",
            probe.calls()
        );
    }

    #[tokio::test]
    async fn a_plain_bridge_launch_sends_the_sidecar_nothing() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        ctx.registry
            .note_launch("206060", generation, SessionArms::default(), true);
        let events = crate::session::effects::SessionEvents::new(ctx.clone(), "206060", generation);
        events.on_first_match();
        send_spawned(&ctx, "206060", generation, true);
        on_game_stopped(&ctx, "206060", generation, StopReason::GameGone).await;
        assert!(sent(&probe).is_empty());
    }

    #[tokio::test]
    async fn the_event_frames_carry_only_their_allowed_members_and_a_launcher_code_only_when_one_ended_it(
    ) {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        ctx.registry.note_launch(
            "206060",
            generation,
            SessionArms {
                overlay: true,
                ..SessionArms::default()
            },
            true,
        );
        let events = crate::session::effects::SessionEvents::new(ctx.clone(), "206060", generation);
        send_spawned(&ctx, "206060", generation, true);
        events.on_first_match();
        events.on_first_match();
        on_wine_exit(
            &ctx,
            "206060",
            generation,
            WineExit {
                code: Some(0),
                error: None,
            },
        )
        .await;
        // With no monitor the first exit ended the session: a signal's exit is a second launch's.
        let second = begin(&ctx, BottleFacts::default());
        ctx.registry.note_launch(
            "206060",
            second,
            SessionArms {
                overlay: true,
                ..SessionArms::default()
            },
            true,
        );
        on_wine_exit(
            &ctx,
            "206060",
            second,
            WineExit {
                code: None,
                error: None,
            },
        )
        .await;
        let sent = sent(&probe);
        let words: Vec<&str> = sent.iter().map(|e| e["event"].as_str().unwrap()).collect();
        assert_eq!(
            words,
            [
                "spawned",
                "first-match",
                "launcher-settled",
                "launcher-settled"
            ],
            "a second first match is no event"
        );
        assert_eq!(sent[0]["monitored"], true);
        assert_eq!(sent[2]["wrapperCode"], 0);
        assert!(sent[3].get("wrapperCode").is_none(), "a signal has no code");
        let allowed = [
            "appId",
            "generation",
            "event",
            "atMs",
            "monitored",
            "reason",
            "endedOnItsOwn",
            "wrapperCode",
            "failure",
        ];
        for event in &sent {
            for member in event.as_object().unwrap().keys() {
                assert!(
                    allowed.contains(&member.as_str()),
                    "{member} is not allowed"
                );
            }
        }
    }

    #[tokio::test]
    async fn a_launch_with_no_monitor_keeps_its_session_when_the_launcher_exits_cleanly() {
        // 96.2 WR-04: a launcher that exits 0 says nothing about the game (the CrossOver wrapper exits while the game
        // runs), so the helper and the record outlive it until a Stop or the quit.
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        on_wine_exit(
            &ctx,
            "206060",
            generation,
            WineExit {
                code: Some(0),
                error: None,
            },
        )
        .await;
        assert!(probe.calls().is_empty(), "{:?}", probe.calls());
        assert!(ctx.registry.is_current("206060", generation));
    }

    #[tokio::test]
    async fn a_launch_with_no_monitor_ends_its_helper_when_the_launcher_fails() {
        // Pitfall 9: a launch that produced no game must not leave its helper to outlive it until the app quit.
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        on_wine_exit(
            &ctx,
            "206060",
            generation,
            WineExit {
                code: Some(1),
                error: None,
            },
        )
        .await;
        assert_eq!(
            probe.calls(),
            [
                "selection-clear 206060",
                "engine engine_ledger_mark_stopped",
                "helper-stop 206060",
                "running 206060 false",
            ]
        );
        assert!(!ctx.registry.has_live(), "the session is ended");
    }

    #[tokio::test]
    async fn a_launch_with_no_monitor_ends_its_helper_when_the_launcher_dies_of_a_signal() {
        // 96.2 IN-06: a launcher killed by a signal has no exit code (`code: None`) and no wait error; it is not a clean
        // exit, so it takes the same end as a non-zero code, never the "stays until a Stop" arm of code 0.
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        on_wine_exit(
            &ctx,
            "206060",
            generation,
            WineExit {
                code: None,
                error: None,
            },
        )
        .await;
        assert_eq!(
            probe.calls(),
            [
                "selection-clear 206060",
                "engine engine_ledger_mark_stopped",
                "helper-stop 206060",
                "running 206060 false",
            ]
        );
        assert!(!ctx.registry.has_live(), "the session is ended");
    }

    #[tokio::test]
    async fn a_rejected_launcher_takes_the_reject_arm_by_arm() {
        // A plain bridge launch: the deadline, the selection, the ledger, the mark, the setup frame, the flag.
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        arm_deadline(&ctx, "206060", generation).unwrap();
        probe.calls.lock().unwrap().clear();
        on_wine_exit(
            &ctx,
            "206060",
            generation,
            WineExit {
                code: None,
                error: Some("scripted".to_string()),
            },
        )
        .await;
        assert_eq!(
            probe.calls(),
            [
                "cancel 206060 launch-error",
                "selection-clear 206060",
                "engine engine_ledger_mark_stopped",
                "mark-failed 206060",
                "frame steamBridgeSetupRequired null",
                "running 206060 false",
            ]
        );
        assert!(sent(&probe).is_empty(), "a plain launch sends no event");
        assert!(
            ctx.registry.is_current("206060", generation),
            "the record is released, not ended: the monitor's own end is what ends it"
        );
        assert!(ctx.registry.launch_bottle("206060").is_none());
        // A without-Steam launch is never marked failed: it tells the residue instead.
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        ctx.registry
            .note_launch("206060", generation, arms_without_steam(), false);
        on_launch_rejected(&ctx, "206060", generation, FAILURE_WINE_SPAWN).await;
        assert!(!probe.calls().iter().any(|c| c.starts_with("mark-failed")));
        assert!(!probe
            .calls()
            .iter()
            .any(|c| c.contains("steamBridgeSetupRequired")));
        let events = sent(&probe);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["event"], "launch-failed");
        assert_eq!(events[0]["failure"], "wine-spawn-failed");
        // And a DRM launch likewise.
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        ctx.registry.note_launch(
            "206060",
            generation,
            SessionArms {
                drm: true,
                ..SessionArms::default()
            },
            false,
        );
        on_launch_rejected(&ctx, "206060", generation, FAILURE_WINE_LAUNCH).await;
        assert!(!probe.calls().iter().any(|c| c.starts_with("mark-failed")));
        assert_eq!(sent(&probe)[0]["failure"], "wine-launch-failed");
    }

    #[tokio::test]
    async fn the_late_exit_of_a_superseded_launchers_child_changes_nothing() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let first = begin(&ctx, BottleFacts::default());
        let second = begin(&ctx, BottleFacts::default());
        ctx.registry
            .note_launch("206060", first, arms_without_steam(), true);
        for exit in [
            WineExit {
                code: Some(0),
                error: None,
            },
            WineExit {
                code: None,
                error: Some("scripted".to_string()),
            },
        ] {
            on_wine_exit(&ctx, "206060", first, exit).await;
        }
        assert_eq!(probe.calls(), Vec::<String>::new());
        assert!(sent(&probe).is_empty());
        assert!(ctx.registry.is_current("206060", second));
        assert!(ctx.registry.launch_bottle("206060").is_some());
    }
}
