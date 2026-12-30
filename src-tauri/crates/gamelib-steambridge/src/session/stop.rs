//! The user's Stop of a bridged or bottled session, in Rust (96.2-06, 96.3-06, STM-04, D-05; the TypeScript is
//! `stopBridgeSession` in `bridgeStopProbe.ts`).
//!
//! [`stop_session`] ends what the bridge or bottled Steam started for one appId and answers whether there was anything of
//! theirs to end. There are four arms: the bottled one first (96.3-06), then the three of the bridge, as there were two
//! levels in the TypeScript (the launch record and the monitor):
//!
//! 0. **The session is a bottled one** ([`super::registry::Kind::Bottled`], OD-B, the operator's decision of 2026-12-11).
//!    The monitor ends with its one terminal `done`, the record is taken, and the game's OWN processes are ended: the
//!    stamped [`super::registry::PidKind::Game`] pids the monitor recorded, handed to
//!    [`super::ports::GameKiller::terminate`] and to nothing else. **What is never ended:** the shared `GameLibSteam`
//!    bottle's wineserver (no `wineserver -k`, none of the 96.1 stop family: the bottle hosts the Windows Steam client and
//!    other games), `steam.exe` and the rest of Steam, the wine launcher (its pid is not recorded: PD-12) and the helper.
//!    The bridge-running flag and the engine selection are the bridge's and are not touched. A pid whose stamp no longer
//!    matches (the process ended and another took the pid) is not signalled. The answer is `true`. The TypeScript's Stop
//!    ended the monitor and killed nothing; that is the one recorded difference (`bottled_monitor/deltas.json`).
//! 1. **The session holds the launch record** ([`super::registry::Registry::take_launch_held`]): the record is taken (its facts come
//!    from it and from nowhere else, 96.2 plan-time decision Q6, never a registry read), then
//!    - the record's bottle **is the app's own per-game bottle** (`GameLibSteamBridge-<appId>`): the bottle is stopped
//!      through the 96.1 stop family with the record's facts, a non-`stopped` answer is logged with its status word
//!      only, the bridge-running flag is cleared and the helper is stopped; then, unless the bottle stop was refused,
//!      the engine session ends as every other end of the game does: the engine selection is cleared and the
//!      running-games ledger marked stopped (quick 261211-9uv, ported from the TypeScript fix). A refused stop leaves
//!      the game running on that engine, so both stay true;
//!    - the record's bottle **is not** (a shared bottle holds other games' processes, T-96.2-11): one warn line naming
//!      the app, no bottle stop and no kill, then the helper is stopped and the flag cleared. The two orders are the
//!      recorded ones: the TypeScript's flag clear is an asynchronous hop that lands after the stop's first await, so
//!      the stopped bottle's flag follows the stop and the refused one's follows the helper.
//!
//!    Either way the monitor then ends with its one terminal `done` and never `on_stopped`, and the answer is `true`. A
//!    bottle stop that failed does not stop what follows.
//! 2. **No launch record, a live monitor** (the record already released, or a monitor started with none): the monitor
//!    is ended and its record, if the session still has one, goes with it (only the generation the Stop found: a newer
//!    launch's record is never taken by it). Nothing is killed and no port is called.
//!    The answer is `true`.
//! 3. **A session record with neither**: a launch still on its way (261230-vn4). Its deadline is cancelled, the helper
//!    stop overtakes its ensure (and ends a Steam Cloud download in progress), the record is taken and the ledger is
//!    marked stopped. The answer is `true`.
//! 4. **Nothing**: the answer is `false` and nothing is called.
//!
//! **The launch deadline** is cancelled (`CancelReason::Stopped`) by arms 1 and 2 before anything else: the engine's
//! timer is keyed by appId and the taken record can no longer disarm it, so a Stop that left it armed would fire the
//! "didn't start" dialog and a `wineserver -k` 180 s after the user cancelled the launch (96.2 WR-01).
//!
//! **Nothing here is wider than one appId.** The registry and the monitor map are keyed by the whole id, so stopping
//! `206060` never touches a live `2060600`.
//!
//! **Quit.** The call holds a `steambridge-session-stop` [`Registrant`] for as long as it runs, checks the shutdown
//! token before it takes the record and before every step after it, and stops where a cancelled token finds it: the quit
//! drain owns what is left. A Stop begun once the app is quitting takes nothing and answers `false`.
//!
//! **No engine call runs on this future's thread.** The bottle and helper stops are the ports'
//! ([`super::ports::BottleControl`], [`super::ports::HelperControl`]), which answer futures and own their plain OS threads
//! (never `spawn_blocking`, 96.1 CR-01), and the one engine op, the ledger's stop mark, goes through the launch's
//! `ledger_mark`, which runs it off the runtime the same way, so this future can run on any thread, runtime or none.
//!
//! **The quit** ([`exit_stop`], 96.2-13, D-07): GameLib quitting stops every bridged game with it. The exit drain runs
//! after the global shutdown token is already cancelled, so no `ProcSpec` run may be started (`gamelib-proc` starts no
//! run once the token is cancelled, Pitfall 1) and no engine op or 96.1 stop family call is made. The drain spawns
//! nothing itself and calls **one port**, [`super::ports::QuitWineserver`] (96.4-15, D-964-07): `wineserver -k` in each
//! bridged session's own per-game bottle, with the wineserver and environment the Stop would choose, resolved while the
//! launch ran and kept on the record ([`super::registry::SessionRecord::quit_kill`]). That supersedes Pitfall 8 and
//! 96.2 Q8's "the quit spawns nothing" for per-game bridge bottles only: without it the bottle's Wine system processes
//! outlive the stamped wineserver and Mac Steam keeps counting the app as running (gap 96.4-09-G1). Then the drain signals
//! the stamped pids the sessions recorded (the wine launcher, the wineserver, the matched game processes) in one concurrent
//! pass through `gamelib_proc::kill_tree::terminate_stamped_pids`, which signals one pid and only while its start-time
//! stamp is the recorded one, and ends every record so no `steambridge-session` registrant is left to stall the quit.
//! **A bottled session (96.3-02, OD-D, RESEARCH A1) is ended as a record but never signalled and never `-k`'d**: the drain
//! takes every record ([`super::registry::Registry::take_all`], both kinds) and signals only the stamped pids of
//! [`super::registry::Kind::Bridged`] records. A bottled game and the Windows Steam client beside it live in the shared
//! `GameLibSteam` bottle and are not GameLib's to end at quit; the bottle is never stopped here either.
//!
//! Secret hygiene (T-28-04): a log line names an appId and a status word, never a path.

use std::time::{Duration, Instant};

use gamelib_core::shutdown::Registrant;
use gamelib_engine::launch::deadline::CancelReason;
use gamelib_proc::kill_tree::{terminate_stamped_pids, StampedPid};
use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;

use super::effects::{end_helper, forget_ended_session};
use super::launch::{ledger_mark, LEDGER_STOPPED_OP};
use super::monitor::{monitor_phase, stop_all_monitors, stop_monitor};
use super::ports::QuitKill;
use super::registry::{Ended, Kind, PidKind};
use super::SessionCtx;
use crate::bottle::guard::STEAM_BOTTLE_DEFAULT_NAME;
use crate::bottle::stop::StopAnswer;

/// The registrant a Stop holds while it runs.
const STOP_REGISTRANT: &str = "steambridge-session-stop";

/// What a Stop answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StopOutcome {
    /// A bridge session (a launch record or a live monitor) was found and ended.
    pub stopped: bool,
}

/// `true` while the app is quitting: no further step runs.
fn quitting(ctx: &SessionCtx) -> bool {
    ctx.shutdown.token().is_cancelled()
}

/// The status word of a stop answer (never the refusal's text).
fn status_word(answer: &StopAnswer) -> &'static str {
    match answer {
        StopAnswer::Stopped => "stopped",
        StopAnswer::Absent => "absent",
        StopAnswer::Refused(_) => "refused",
    }
}

/// Stops `app_id`'s bridged session (see the module docs for the three arms and their order).
pub async fn stop_session(ctx: &SessionCtx, app_id: &str) -> StopOutcome {
    let _held: Registrant = ctx.shutdown.register(STOP_REGISTRANT);
    if quitting(ctx) {
        return StopOutcome { stopped: false };
    }

    if ctx.registry.kind_of(app_id) == Some(Kind::Bottled) {
        return stop_bottled(ctx, app_id).await;
    }

    if let Some(ended) = ctx.registry.take_launch_held(app_id) {
        forget_ended_session(ctx, app_id, ended.generation);
        // The record is gone, so the record-keyed `cancel_deadline` can no longer reach the armed deadline: cancel it at
        // the engine directly (WR-01). A Stop must not leave the 180 s timer to fire a "didn't start" dialog and a
        // `wineserver -k` for a launch the user cancelled.
        ctx.deadline.cancel(app_id, CancelReason::Stopped);
        // Today this is always true: the only way to a record is `launch::prepare`, which begins it with the app's own
        // per-game bottle. The check stays on purpose (T-96.2-11): the arm below is a bottle-wide `wineserver -k`, and a
        // future caller that records another bottle must reach the refusal, not that kill.
        let own = bridge_bottle_name_for(app_id).as_deref() == Some(ended.bottle_name.as_str());
        if own {
            log::info!(
                "Steam {app_id}: stop: stopping the bridge-launched game, wineserver -k in its per-game bottle"
            );
            let answer = ctx.bottle.stop(app_id, &ended.facts).await;
            if !matches!(answer, StopAnswer::Stopped) {
                log::warn!(
                    "Steam {app_id}: stop: the per-game bridge bottle stop returned {}",
                    status_word(&answer)
                );
            }
            if quitting(ctx) {
                return StopOutcome { stopped: true };
            }
            ctx.library.set_running(app_id, false);
            if quitting(ctx) {
                return StopOutcome { stopped: true };
            }
            // A refused stop leaves the game running, so its saves are not final.
            if matches!(answer, StopAnswer::Refused(_)) {
                ctx.helper.stop(app_id).await;
            } else if !end_helper(ctx, app_id, ended.generation).await {
                return StopOutcome { stopped: true };
            }
            // The engine session ends where the game ends (quick 261211-9uv, ported): a Stop cancels the monitor, whose
            // stop reaction never runs on a cancel, so the selection clear and the ledger stop are this arm's. A refused
            // bottle stop leaves the game running on that engine, so its selection and ledger entry stay true (marking it
            // stopped would let a bottle switch run under it).
            if !matches!(answer, StopAnswer::Refused(_)) {
                if quitting(ctx) {
                    return StopOutcome { stopped: true };
                }
                ctx.library.clear_selection(app_id).await;
                if quitting(ctx) {
                    return StopOutcome { stopped: true };
                }
                ledger_mark(ctx, LEDGER_STOPPED_OP, &ended.bottle_name, app_id).await;
                if quitting(ctx) {
                    return StopOutcome { stopped: true };
                }
                // A refused stop leaves the game running, so its after script is not due.
                ctx.scripts.after(app_id);
            }
        } else {
            log::warn!(
                "Steam {app_id}: stop: the session runs in a bottle that is not its own per-game bridge bottle; refusing the bottle-wide wineserver -k (it could kill other games), the game process is not killed"
            );
            ctx.helper.stop(app_id).await;
            if quitting(ctx) {
                return StopOutcome { stopped: true };
            }
            ctx.library.set_running(app_id, false);
        }
        if quitting(ctx) {
            return StopOutcome { stopped: true };
        }
        stop_monitor(ctx, app_id);
        return StopOutcome { stopped: true };
    }

    // No launch record: a live monitor is the user's escape hatch (a pending monitor holds `launching` with no
    // deadline). The game process is not killed: it only ends GameLib's wait and sends the terminal `done`. The session's
    // generation is read before anything else, so the record dropped at the end is the one this Stop found: a newer
    // launch that began meanwhile keeps its own (96.2 WR-05).
    let found_generation = ctx.registry.generation_of(app_id);
    if let Some(phase) = monitor_phase(ctx, app_id) {
        log::info!(
            "Steam {app_id}: stop: ending the {} launch monitor (the game process itself is not killed)",
            phase.as_str()
        );
        ctx.deadline.cancel(app_id, CancelReason::Stopped);
        stop_monitor(ctx, app_id);
        if let Some(generation) = found_generation {
            ctx.registry.end_if_current(app_id, generation);
            forget_ended_session(ctx, app_id, generation);
        }
        // The session is over. A helper with cloud on must not stay up for a later launch to reuse (261230-vn4).
        ctx.helper.stop_cloud(app_id).await;
        return StopOutcome { stopped: true };
    }

    // A record that holds no launch and has no monitor yet is a launch on its way: waiting on the helper, or on the
    // Steam Cloud download before it. The Stop ends it (261230-vn4): the helper stop overtakes the ensure, with or
    // without a helper to end, and the launch finds its record gone and starts nothing.
    let Some(generation) = found_generation else {
        return StopOutcome { stopped: false };
    };
    log::info!("Steam {app_id}: stop: ending the launch before the game is started");
    ctx.deadline.cancel(app_id, CancelReason::Stopped);
    ctx.helper.stop(app_id).await;
    let Some(ended) = ctx.registry.end_if_current(app_id, generation) else {
        return StopOutcome { stopped: true };
    };
    forget_ended_session(ctx, app_id, generation);
    if !quitting(ctx) {
        ledger_mark(ctx, LEDGER_STOPPED_OP, &ended.bottle_name, app_id).await;
    }
    StopOutcome { stopped: true }
}

/// The bottled arm of [`stop_session`] (OD-B): the monitor's one `done`, the record, and the game's own stamped pids.
async fn stop_bottled(ctx: &SessionCtx, app_id: &str) -> StopOutcome {
    log::info!(
        "Steam {app_id}: stop: ending the bottled game's own processes (the shared Steam bottle and Steam itself are left running)"
    );
    stop_monitor(ctx, app_id);
    let Some(ended) = ctx.registry.take(app_id) else {
        return StopOutcome { stopped: true };
    };
    forget_ended_session(ctx, app_id, ended.generation);
    // Only the game's own recorded pids, and only of a bottled record: the wine launcher, the wineserver and the
    // helper are never in this list, whatever the record holds.
    let mut targets: Vec<StampedPid> = Vec::new();
    if ended.kind == Kind::Bottled {
        for session_pid in &ended.pids {
            if session_pid.kind == PidKind::Game && !targets.contains(&session_pid.pid) {
                targets.push(session_pid.pid);
            }
        }
    }
    if targets.is_empty() || quitting(ctx) {
        return StopOutcome { stopped: true };
    }
    let signalled = ctx.killer.terminate(targets.clone()).await;
    log::info!(
        "Steam {app_id}: stop: ended {signalled} of {} recorded game process(es)",
        targets.len()
    );
    StopOutcome { stopped: true }
}

/// The quit's stop of every bridged session (96.2-13, D-07, SC3): `true` when it overran `bound`, so the drain holds
/// itself open and the deadline line names it.
///
/// Called from the exit drain, on its own thread, after the app-wide token was cancelled. **It spawns nothing itself and
/// calls one port** (D-964-07, gap 96.4-09-G1): [`super::ports::QuitWineserver::kill_all`], the quit's per-bottle
/// `wineserver -k` of the bridged sessions' own per-game bottles. It makes no engine op (the engine's own drains are
/// ending: the wineserver to run was resolved at launch and sits on the record), calls no `ctx.bottle` or `ctx.helper`
/// and none of the 96.1 stop family (each would spawn a process the cancelled token refuses, Pitfall 1), and it sends no
/// frame, shows no dialog, schedules no settle and marks no failure (Pitfall 3). What it does:
///
/// 1. every monitor is ended silently (no `done`, no `on_stopped`), bottled monitors too;
/// 2. every session record, bridged and bottled, is taken, which drops its registrant: a late exit reaction of the wine
///    launcher finds no current session and does nothing, and no `steambridge-session` registrant is left to stall the
///    quit. With no record it returns `false` and touches nothing;
/// 3. **`wineserver -k` runs in each bridged record's own per-game bottle**, through the port, in at most half the
///    bound and before anything is signalled: the stamped pass ends the wineserver, and a bottle whose wineserver is gone
///    never ends its seven Wine system processes, which Mac Steam keeps counting as the running app. A kill is taken only
///    from a [`Kind::Bridged`] record whose bottle is exactly `GameLibSteamBridge-<its appId>` (never `GameLibSteam`) and
///    whose kill's prefix ends in that bottle name; a bottled record and a record without a kill contribute none (OD-D,
///    PD-02, T-96.4-42). This supersedes Pitfall 8 and 96.2 Q8's "the quit spawns nothing" for per-game bridge bottles
///    only;
/// 4. the stamped pids the **bridged** records held, deduplicated and across all bridged sessions, are ended in **one** concurrent pass
///    (SIGTERM, a grace of at most half of what is left of the bound, then SIGKILL of what is still ours). A pid that is gone answers `Gone`,
///    one that was reused answers `NotOurs` and pid 0 or 1 is `Refused`: nothing is signalled for any of them. No process
///    group and no tree is touched, so another game's pids are never in reach.
///
/// The two lines it logs name counts only.
pub fn exit_stop(ctx: &SessionCtx, bound: Duration) -> bool {
    let began = Instant::now();
    // The drain ends every record, so "nothing to do" is "no record of either kind".
    let records = ctx.registry.take_all();
    if records.is_empty() {
        return false;
    }
    stop_all_monitors(ctx);
    let mut targets: Vec<StampedPid> = Vec::new();
    let mut kills: Vec<QuitKill> = Vec::new();
    let (mut bridged, mut bottled) = (0usize, 0usize);
    for record in records {
        match record.kind {
            Kind::Bridged => {
                bridged += 1;
                if let Some(kill) = own_bottle_kill(&record) {
                    kills.push(kill);
                }
                for session_pid in record.pids {
                    if !targets.contains(&session_pid.pid) {
                        targets.push(session_pid.pid);
                    }
                }
            }
            // OD-D: its record ends (its registrant went with it); its game and the Windows Steam client are left alone.
            Kind::Bottled => bottled += 1,
        }
    }
    // The bottle goes first: its wineserver ends with the stamped pass below, and `-k` needs it alive to reach the
    // bottle's other processes. At most half the bound, so the stamped pass keeps the rest.
    if !kills.is_empty() {
        let asked = kills.len();
        let ran = ctx.quit_wineserver.kill_all(kills, bound / 2);
        log::info!(
            "Steam bridge: quit: wineserver -k ran to an exit in {ran} of {asked} per-game bridge bottle(s)"
        );
    }
    // The drain's token is already cancelled, so the grace must not end on it (`|| false`): half of what is left of the
    // bound at most, which leaves the other half for the force-kill and the rest of the quit.
    let outcomes =
        terminate_stamped_pids(&targets, bound.saturating_sub(began.elapsed()) / 2, &|| {
            false
        });
    log::info!(
        "Steam bridge: quit: ended {bridged} bridged session(s) and {bottled} bottled session(s), signalled {} recorded process(es)",
        outcomes.len()
    );
    began.elapsed() >= bound
}

/// The quit kill of a taken [`Kind::Bridged`] record, only when it is for the app's own per-game bottle (T-96.4-42): the
/// record's bottle is exactly `GameLibSteamBridge-<appId>`, is not the shared Steam bottle, and the kill's prefix ends in
/// that bottle name. The binary is an absolute path, so nothing is looked up on `PATH` at quit time (96.4 review IN-05).
/// Anything else has no kill here, whatever the record carries.
fn own_bottle_kill(record: &Ended) -> Option<QuitKill> {
    let kill = record.quit_kill.as_ref()?;
    let own = bridge_bottle_name_for(&record.app_id)?;
    if record.bottle_name != own
        || record.bottle_name == STEAM_BOTTLE_DEFAULT_NAME
        || !kill.prefix.ends_with(&own)
        || !std::path::Path::new(&kill.wineserver).is_absolute()
    {
        return None;
    }
    Some(kill.clone())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use gamelib_core::process::BoxFuture;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_steaminstall::ports::Frontend;
    use serde_json::{json, Value};
    use tokio::runtime::Handle;

    use crate::ports::BridgeEngine;

    use super::*;
    use crate::bottle::BottleFacts;
    use crate::session::monitor::{start_monitor, MonitorEvents, MonitorSpec, StopReason};
    use crate::session::ports::{
        BottleControl, EnsureAnswer, GameKiller, HelperControl, SessionDeadline, SessionLibrary,
    };
    use crate::session::registry::{Generation, Phase, SessionPid};

    /// Every port a Stop reaches, in one fake: each call is one line of `calls`, in order.
    #[derive(Default)]
    struct Probe {
        calls: Mutex<Vec<String>>,
        stop_refuses: AtomicBool,
        stop_facts: Mutex<Option<BottleFacts>>,
        /// Every `GameKiller::terminate` call: the pids it was handed.
        killed: Mutex<Vec<Vec<u32>>>,
    }

    impl Probe {
        fn new() -> Arc<Probe> {
            Arc::new(Probe::default())
        }
        fn note(&self, call: impl Into<String>) {
            self.calls.lock().unwrap().push(call.into());
        }
        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl BridgeEngine for Probe {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            self.note(format!(
                "engine {op} {}",
                args["bottleName"].as_str().unwrap_or("")
            ));
            Ok(json!(true))
        }
    }

    impl Frontend for Probe {
        fn emit(&self, channel: &str, payload: Value) {
            // The monitor sends its frame as the argument list the renderer receives.
            let status = payload.get(0).unwrap_or(&payload)["status"].clone();
            self.note(format!("frame {channel} {status}"));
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
        fn kill(&self, app_id: &str, _facts: &BottleFacts, _timeout_ms: u64) -> BoxFuture<bool> {
            self.note(format!("kill {app_id}"));
            Box::pin(async { true })
        }
        fn stop(&self, app_id: &str, facts: &BottleFacts) -> BoxFuture<StopAnswer> {
            self.note(format!("bottle-stop {app_id}"));
            *self.stop_facts.lock().unwrap() = Some(facts.clone());
            let answer = if self.stop_refuses.load(Ordering::SeqCst) {
                StopAnswer::Refused("scripted failure".to_string())
            } else {
                StopAnswer::Stopped
            };
            Box::pin(async move { answer })
        }
        fn settle_schedule(&self, _app_id: &str, _bottle: &str) -> bool {
            false
        }
        fn settle_cancel(&self, _app_id: &str) -> BoxFuture<bool> {
            Box::pin(async { true })
        }
    }

    impl HelperControl for Probe {
        fn ensure(&self, app_id: &str, _offline: bool, _running: bool) -> BoxFuture<EnsureAnswer> {
            self.note(format!("helper-ensure {app_id}"));
            Box::pin(async { EnsureAnswer::Rejected("probe-has-no-helper") })
        }
        fn stop_cloud(&self, app_id: &str) -> BoxFuture<bool> {
            self.note(format!("helper-stop-cloud {app_id}"));
            Box::pin(async { true })
        }
        fn stop(&self, app_id: &str) -> BoxFuture<bool> {
            self.note(format!("helper-stop {app_id}"));
            Box::pin(async { true })
        }
    }

    impl GameKiller for Probe {
        fn terminate(&self, pids: Vec<StampedPid>) -> BoxFuture<usize> {
            self.note("terminate");
            let count = pids.len();
            self.killed
                .lock()
                .unwrap()
                .push(pids.iter().map(|p| p.pid).collect());
            Box::pin(async move { count })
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
        fn title(&self, app_id: &str) -> String {
            app_id.to_string()
        }
        fn selection_label(&self, _app_id: &str) -> Option<String> {
            None
        }
        fn clear_selection(&self, app_id: &str) -> BoxFuture<()> {
            self.note(format!("selection-clear {app_id}"));
            Box::pin(async {})
        }
    }

    struct Quiet;

    impl MonitorEvents for Quiet {
        fn on_first_match(&self) {}
        fn on_unavailable(&self) {}
        fn on_stopped(&self, _reason: StopReason) {}
    }

    fn ctx_over(probe: &Arc<Probe>) -> Arc<SessionCtx> {
        Arc::new(
            SessionCtx::new(Shutdown::new())
                .with_platform("darwin")
                .with_frontend(probe.clone())
                .with_engine(probe.clone())
                .with_deadline(probe.clone())
                .with_bottle(probe.clone())
                .with_helper(probe.clone())
                .with_library(probe.clone())
                .with_killer(probe.clone())
                .with_task_handle(Handle::current()),
        )
    }

    fn begin(ctx: &SessionCtx, app_id: &str, bottle: &str, held: bool) -> Generation {
        let facts = BottleFacts {
            registered_wineserver_bin: Some(format!("/engines/{app_id}/wineserver")),
            ..BottleFacts::default()
        };
        let generation = ctx
            .registry
            .begin(&ctx.shutdown, app_id, bottle, facts)
            .generation;
        if held {
            assert!(ctx.registry.hold_launch_record(app_id, generation));
        }
        generation
    }

    fn monitor_for(ctx: &Arc<SessionCtx>, app_id: &str, generation: Generation) {
        let root = format!("/bottles/GameLibSteamBridge-{app_id}");
        let handle = start_monitor(
            ctx,
            MonitorSpec {
                app_id: app_id.to_string(),
                generation,
                install_path: format!("{root}/drive_c/Games/Fixture").into(),
                bottle_dir: root.into(),
                server_watch: None,
                poll_interval_ms: None,
                waiting: None,
            },
            Arc::new(Quiet),
        )
        .expect("the monitor starts");
        assert!(ctx.registry.attach_monitor(app_id, generation, handle));
    }

    async fn settle() {
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test]
    async fn the_own_bottle_is_stopped_with_the_records_facts_then_the_flag_the_helper_the_engine_session_and_the_monitor(
    ) {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let g = begin(&ctx, "206060", "GameLibSteamBridge-206060", true);
        monitor_for(&ctx, "206060", g);
        settle().await;
        probe.calls.lock().unwrap().clear();

        let outcome = stop_session(&ctx, "206060").await;
        assert!(outcome.stopped);
        // quick 261211-9uv (ported): a Stop that ended the game ends its engine session too, once.
        assert_eq!(
            probe.calls(),
            vec![
                "cancel 206060 stopped",
                "bottle-stop 206060",
                "running 206060 false",
                "helper-stop 206060",
                "selection-clear 206060",
                "engine engine_ledger_mark_stopped GameLibSteamBridge-206060",
                "frame gameStatusUpdate \"done\"",
            ]
        );
        let facts = probe.stop_facts.lock().unwrap().clone().expect("a stop");
        assert_eq!(
            facts.registered_wineserver_bin.as_deref(),
            Some("/engines/206060/wineserver"),
            "the facts are the record's"
        );
        assert!(!ctx.registry.has_live(), "the record is gone");
        assert_eq!(monitor_phase(&ctx, "206060"), None);
        assert!(
            ctx.shutdown.drain(Duration::ZERO).is_empty(),
            "a finished stop holds nothing"
        );
    }

    #[tokio::test]
    async fn a_stop_that_ended_the_game_runs_its_after_script() {
        let scripts = Arc::new(crate::session::ports::RecordingScripts::default());
        let ctx = Arc::new(
            (*ctx_over(&Probe::new()))
                .clone()
                .with_scripts(scripts.clone()),
        );
        begin(&ctx, "206060", "GameLibSteamBridge-206060", true);
        assert!(stop_session(&ctx, "206060").await.stopped);
        assert_eq!(scripts.calls(), ["after 206060"]);
    }

    #[tokio::test]
    async fn a_failed_bottle_stop_still_stops_the_helper_and_the_monitor() {
        let probe = Probe::new();
        probe.stop_refuses.store(true, Ordering::SeqCst);
        let ctx = ctx_over(&probe);
        let g = begin(&ctx, "206060", "GameLibSteamBridge-206060", true);
        monitor_for(&ctx, "206060", g);
        settle().await;
        probe.calls.lock().unwrap().clear();

        assert!(stop_session(&ctx, "206060").await.stopped);
        assert_eq!(
            probe.calls(),
            vec![
                "cancel 206060 stopped",
                "bottle-stop 206060",
                "running 206060 false",
                "helper-stop 206060",
                "frame gameStatusUpdate \"done\"",
            ]
        );
    }

    #[tokio::test]
    async fn a_recorded_bottle_that_is_not_the_apps_own_is_never_stopped() {
        for foreign in [
            "SharedBridgeBottle",
            "GameLibSteamBridge-2060600",
            "GameLibSteamBridge-20606",
            "",
        ] {
            let probe = Probe::new();
            let ctx = ctx_over(&probe);
            let g = begin(&ctx, "206060", foreign, true);
            monitor_for(&ctx, "206060", g);
            settle().await;
            probe.calls.lock().unwrap().clear();

            assert!(stop_session(&ctx, "206060").await.stopped, "{foreign:?}");
            assert_eq!(
                probe.calls(),
                vec![
                    "cancel 206060 stopped",
                    "helper-stop 206060",
                    "running 206060 false",
                    "frame gameStatusUpdate \"done\"",
                ],
                "{foreign:?}: no bottle stop, no kill"
            );
            assert!(!ctx.registry.has_live());
        }
    }

    #[tokio::test]
    async fn a_monitor_with_no_launch_record_is_ended_and_only_a_cloud_helper_stopped() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let g = begin(&ctx, "206060", "GameLibSteamBridge-206060", true);
        monitor_for(&ctx, "206060", g);
        assert!(ctx.registry.release_launch_record("206060", g));
        settle().await;
        probe.calls.lock().unwrap().clear();

        assert!(stop_session(&ctx, "206060").await.stopped);
        assert_eq!(
            probe.calls(),
            vec![
                "cancel 206060 stopped",
                "frame gameStatusUpdate \"done\"",
                "helper-stop-cloud 206060"
            ],
            "a monitor-only Stop cancels the armed launch deadline too (WR-01), and leaves no cloud helper behind"
        );
        assert_eq!(monitor_phase(&ctx, "206060"), None);
        assert!(!ctx.registry.has_live(), "the record goes with its monitor");
    }

    #[tokio::test]
    async fn a_launch_still_on_its_way_is_ended_and_its_ensure_overtaken() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let g = begin(&ctx, "206060", "GameLibSteamBridge-206060", false);
        probe.calls.lock().unwrap().clear();

        assert!(stop_session(&ctx, "206060").await.stopped);
        let calls = probe.calls();
        assert_eq!(
            calls[..2],
            ["cancel 206060 stopped", "helper-stop 206060"],
            "{calls:?}"
        );
        assert!(!ctx.registry.is_current("206060", g));
        assert!(!ctx.registry.has_live());
    }

    #[tokio::test]
    async fn with_nothing_running_the_answer_is_false_and_nothing_is_called() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        assert!(!stop_session(&ctx, "206060").await.stopped);
        assert!(probe.calls().is_empty());
    }

    #[tokio::test]
    async fn a_stop_of_206060_leaves_a_live_2060600_session_its_record_monitor_and_helper_alone() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let short = begin(&ctx, "206060", "GameLibSteamBridge-206060", true);
        let long = begin(&ctx, "2060600", "GameLibSteamBridge-2060600", true);
        monitor_for(&ctx, "206060", short);
        monitor_for(&ctx, "2060600", long);
        settle().await;
        probe.calls.lock().unwrap().clear();

        assert!(stop_session(&ctx, "206060").await.stopped);
        assert!(
            probe.calls().iter().all(|c| !c.contains("2060600")),
            "{:?}",
            probe.calls()
        );
        assert_eq!(ctx.registry.live_app_ids(), vec!["2060600"]);
        assert!(ctx.registry.is_current("2060600", long));
        assert_eq!(
            ctx.registry.launch_bottle("2060600").as_deref(),
            Some("GameLibSteamBridge-2060600")
        );
        assert!(monitor_phase(&ctx, "2060600").is_some(), "its monitor runs");
        assert_eq!(monitor_phase(&ctx, "206060"), None);
        crate::session::monitor::stop_all_monitors(&ctx);
    }

    #[tokio::test]
    async fn a_stop_once_the_app_is_quitting_takes_nothing_and_calls_nothing() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        begin(&ctx, "206060", "GameLibSteamBridge-206060", true);
        // The exit drain cancels the token; the session's own registrant is what it names.
        assert_eq!(
            ctx.shutdown.drain(Duration::ZERO),
            vec!["steambridge-session"]
        );
        assert!(!stop_session(&ctx, "206060").await.stopped);
        assert!(probe.calls().is_empty());
        assert!(
            ctx.registry.launch_bottle("206060").is_some(),
            "the record is the quit drain's"
        );
    }

    #[tokio::test]
    async fn the_exit_stop_with_no_session_returns_at_once_and_touches_nothing() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let began = Instant::now();
        assert!(!exit_stop(&ctx, Duration::from_secs(3)));
        assert!(began.elapsed() < Duration::from_millis(200));
        assert!(probe.calls().is_empty());
        assert!(ctx.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test]
    async fn a_stop_holds_a_registrant_only_while_it_runs() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        assert!(!stop_session(&ctx, "206060").await.stopped);
        assert!(ctx.shutdown.drain(Duration::ZERO).is_empty());
    }

    // ---- the bottled Stop (96.3-06, OD-B) ----

    /// A bottled session of `app_id` in the shared bottle with a live monitor, as the bottled Play begins it.
    fn bottled_session(ctx: &Arc<SessionCtx>, app_id: &str) -> Generation {
        let generation = ctx
            .registry
            .begin_bottled(&ctx.shutdown, app_id, "GameLibSteam")
            .generation;
        let root = "/bottles/GameLibSteam";
        let handle = start_monitor(
            ctx,
            MonitorSpec {
                app_id: app_id.to_string(),
                generation,
                install_path: format!("{root}/drive_c/Games/Fixture").into(),
                bottle_dir: root.into(),
                server_watch: None,
                poll_interval_ms: None,
                waiting: None,
            },
            Arc::new(Quiet),
        )
        .expect("the monitor starts");
        assert!(ctx.registry.attach_monitor(app_id, generation, handle));
        generation
    }

    fn record_pid(ctx: &SessionCtx, app_id: &str, generation: Generation, kind: PidKind, pid: u32) {
        assert!(ctx.registry.record_pid(
            app_id,
            generation,
            SessionPid {
                kind,
                pid: StampedPid {
                    pid,
                    stamp: u64::from(pid) + 1,
                },
            },
        ));
    }

    #[tokio::test]
    async fn a_running_bottled_session_ends_its_monitor_and_terminates_the_games_own_pids_and_nothing_else(
    ) {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let g = bottled_session(&ctx, "200510");
        // Two game pids, and every other kind a record can hold: none of those is ever handed to the killer.
        record_pid(&ctx, "200510", g, PidKind::Game, 4242);
        record_pid(&ctx, "200510", g, PidKind::WineChild, 4000);
        record_pid(&ctx, "200510", g, PidKind::WineServer, 4001);
        record_pid(&ctx, "200510", g, PidKind::Game, 4243);
        settle().await;
        probe.calls.lock().unwrap().clear();

        let outcome = stop_session(&ctx, "200510").await;
        assert!(outcome.stopped);
        // The one `done`, then the killer. Never the bottle (stop or kill), the helper, the flag, the engine selection,
        // the ledger or the launch deadline.
        assert_eq!(
            probe.calls(),
            vec!["frame gameStatusUpdate \"done\"", "terminate"]
        );
        assert_eq!(*probe.killed.lock().unwrap(), vec![vec![4242, 4243]]);
        assert!(!ctx.registry.has_live(), "the record is gone");
        assert_eq!(monitor_phase(&ctx, "200510"), None);
        assert!(ctx.shutdown.drain(Duration::ZERO).is_empty());
        // A second Stop finds nothing.
        probe.calls.lock().unwrap().clear();
        assert!(!stop_session(&ctx, "200510").await.stopped);
        assert!(probe.calls().is_empty());
    }

    #[tokio::test]
    async fn a_bottled_session_that_has_not_matched_yet_ends_with_one_done_and_terminates_nothing()
    {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let _g = bottled_session(&ctx, "200510");
        settle().await;
        probe.calls.lock().unwrap().clear();

        assert!(stop_session(&ctx, "200510").await.stopped);
        assert_eq!(probe.calls(), vec!["frame gameStatusUpdate \"done\""]);
        assert!(probe.killed.lock().unwrap().is_empty());
        assert!(!ctx.registry.has_live());
    }

    #[tokio::test]
    async fn a_bottled_stop_never_touches_another_apps_session_or_a_bridged_one() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let bridged = begin(&ctx, "206060", "GameLibSteamBridge-206060", true);
        monitor_for(&ctx, "206060", bridged);
        record_pid(&ctx, "206060", bridged, PidKind::Game, 5000);
        let g = bottled_session(&ctx, "200510");
        record_pid(&ctx, "200510", g, PidKind::Game, 4242);
        settle().await;
        probe.calls.lock().unwrap().clear();

        assert!(stop_session(&ctx, "200510").await.stopped);
        assert_eq!(*probe.killed.lock().unwrap(), vec![vec![4242]]);
        assert!(
            ctx.registry.launch_bottle("206060").is_some(),
            "the bridged session is untouched"
        );
        assert_eq!(monitor_phase(&ctx, "206060"), Some(Phase::Starting));
    }

    #[tokio::test]
    async fn a_bottled_stop_once_the_app_is_quitting_takes_nothing_and_terminates_nothing() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let g = bottled_session(&ctx, "200510");
        record_pid(&ctx, "200510", g, PidKind::Game, 4242);
        settle().await;
        probe.calls.lock().unwrap().clear();
        ctx.shutdown.token().cancel();

        assert!(!stop_session(&ctx, "200510").await.stopped);
        assert!(probe.calls().is_empty());
        assert!(probe.killed.lock().unwrap().is_empty());
    }
}
