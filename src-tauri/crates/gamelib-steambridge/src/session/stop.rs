//! The user's Stop of a bridged session, in Rust (96.2-06, STM-04, D-05; the TypeScript is `stopBridgeSession` in
//! `bridgeStopProbe.ts`).
//!
//! [`stop_session`] ends what the bridge started for one appId and answers whether there was anything of the bridge's to
//! end. There are three arms, as there were two levels in the TypeScript (the launch record and the monitor):
//!
//! 1. **The session holds the launch record** ([`Registry::take_launch_held`]): the record is taken (its facts come
//!    from it and from nowhere else, 96.2 plan-time decision Q6, never a registry read), then
//!    - the record's bottle **is the app's own per-game bottle** (`GameLibSteamBridge-<appId>`): the bottle is stopped
//!      through the 96.1 stop family with the record's facts, a non-`stopped` answer is logged with its status word
//!      only, the bridge-running flag is cleared and the helper is stopped;
//!    - the record's bottle **is not** (a shared bottle holds other games' processes, T-96.2-11): one warn line naming
//!      the app, no bottle stop and no kill, then the helper is stopped and the flag cleared. The two orders are the
//!      recorded ones: the TypeScript's flag clear is an asynchronous hop that lands after the stop's first await, so
//!      the stopped bottle's flag follows the stop and the refused one's follows the helper.
//!
//!    Either way the monitor then ends with its one terminal `done` and never `on_stopped`, and the answer is `true`. A
//!    bottle stop that failed does not stop what follows.
//! 2. **No launch record, a live monitor** (the record already released, or a monitor started with none): the monitor
//!    is ended and its record, if the session still has one, goes with it. Nothing is killed and no port is called.
//!    The answer is `true`.
//! 3. **Nothing**: the answer is `false` and nothing is called.
//!
//! **Nothing here is wider than one appId.** The registry and the monitor map are keyed by the whole id, so stopping
//! `206060` never touches a live `2060600`.
//!
//! **Quit.** The call holds a `steambridge-session-stop` [`Registrant`] for as long as it runs, checks the shutdown
//! token before it takes the record and before every step after it, and stops where a cancelled token finds it: the quit
//! drain owns what is left. A Stop begun once the app is quitting takes nothing and answers `false`.
//!
//! **No engine call is made here.** The bottle and helper stops are the ports' ([`super::ports::BottleControl`],
//! [`super::ports::HelperControl`]), which answer futures and own their plain OS threads (never `spawn_blocking`, 96.1
//! CR-01), so this future can run on any thread, runtime or none.
//!
//! **The quit** ([`exit_stop`], 96.2-13, D-07): GameLib quitting stops every bridged game with it. The exit drain runs
//! after the global shutdown token is already cancelled, so nothing may be spawned (`gamelib-proc` starts no run once the
//! token is cancelled, Pitfall 1) and no engine op, no 96.1 stop family call and no port is made. The drain signals the
//! stamped pids the sessions recorded (the wine launcher, the wineserver, the matched game processes) in one concurrent
//! pass through `gamelib_proc::kill_tree::terminate_stamped_pids`, which signals one pid and only while its start-time
//! stamp is the recorded one, and ends every record so no `steambridge-session` registrant is left to stall the quit.
//!
//! Secret hygiene (T-28-04): a log line names an appId and a status word, never a path.

use std::time::{Duration, Instant};

use gamelib_core::shutdown::Registrant;
use gamelib_proc::kill_tree::{terminate_stamped_pids, StampedPid};
use gamelib_steaminstall::bridge_facts::bridge_bottle_name_for;

use super::monitor::{monitor_phase, stop_all_monitors, stop_monitor};
use super::registry::Registry;
use super::SessionCtx;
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

    if let Some(ended) = ctx.registry.take_launch_held(app_id) {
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
            ctx.helper.stop(app_id).await;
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
    // deadline). The game process is not killed: it only ends GameLib's wait and sends the terminal `done`.
    if let Some(phase) = monitor_phase(ctx, app_id) {
        log::info!(
            "Steam {app_id}: stop: ending the {} launch monitor (the game process itself is not killed)",
            phase.as_str()
        );
        stop_monitor(ctx, app_id);
        drop_record(&ctx.registry, app_id);
        return StopOutcome { stopped: true };
    }
    StopOutcome { stopped: false }
}

/// The quit's stop of every bridged session (96.2-13, D-07, SC3): `true` when it overran `bound`, so the drain holds
/// itself open and the deadline line names it.
///
/// Called from the exit drain, on its own thread, after the app-wide token was cancelled. **It spawns nothing and calls no
/// port**: no engine op (the engine's own drains are ending), no `ctx.bottle` or `ctx.helper` call, none of the 96.1 stop
/// family (each would spawn a process the cancelled token refuses, Pitfall 1), and it sends no frame, shows no dialog,
/// schedules no settle and marks no failure (Pitfall 3). What it does:
///
/// 1. with no live session it returns `false` at once and touches nothing;
/// 2. every monitor is ended silently (no `done`, no `on_stopped`);
/// 3. every session record is taken, which drops its registrant: a late exit reaction of the wine launcher finds no
///    current session and does nothing, and no `steambridge-session` registrant is left to stall the quit;
/// 4. the stamped pids the records held, deduplicated and across all sessions, are ended in **one** concurrent pass
///    (SIGTERM, a grace of at most half the bound, then SIGKILL of what is still ours). A pid that is gone answers `Gone`,
///    one that was reused answers `NotOurs` and pid 0 or 1 is `Refused`: nothing is signalled for any of them. No process
///    group and no tree is touched, so another game's pids are never in reach.
///
/// The one line it logs names counts only.
pub fn exit_stop(ctx: &SessionCtx, bound: Duration) -> bool {
    let began = Instant::now();
    let live = ctx.registry.live_app_ids();
    if live.is_empty() {
        return false;
    }
    stop_all_monitors(ctx);
    let mut targets: Vec<StampedPid> = Vec::new();
    let mut ended = 0usize;
    for app_id in &live {
        if let Some(record) = ctx.registry.take(app_id) {
            ended += 1;
            for session_pid in record.pids {
                if !targets.contains(&session_pid.pid) {
                    targets.push(session_pid.pid);
                }
            }
        }
    }
    // The drain's token is already cancelled, so the grace must not end on it (`|| false`): half the bound at most, which
    // leaves the other half for the force-kill and the rest of the quit.
    let outcomes = terminate_stamped_pids(&targets, bound / 2, &|| false);
    log::info!(
        "Steam bridge: quit: ended {ended} bridged session(s), signalled {} recorded process(es)",
        outcomes.len()
    );
    began.elapsed() >= bound
}

/// Lets go of the session record a stopped monitor leaves behind: the stop sends no `on_stopped`, which is what clears
/// a record when a monitor ends by itself.
fn drop_record(registry: &Registry, app_id: &str) {
    registry.take(app_id);
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use gamelib_core::process::BoxFuture;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_steaminstall::ports::Frontend;
    use serde_json::Value;
    use tokio::runtime::Handle;

    use super::*;
    use crate::bottle::BottleFacts;
    use crate::session::monitor::{start_monitor, MonitorEvents, MonitorSpec, StopReason};
    use crate::session::ports::{BottleControl, EnsureAnswer, HelperControl, SessionLibrary};
    use crate::session::registry::Generation;

    /// Every port a Stop reaches, in one fake: each call is one line of `calls`, in order.
    #[derive(Default)]
    struct Probe {
        calls: Mutex<Vec<String>>,
        stop_refuses: AtomicBool,
        stop_facts: Mutex<Option<BottleFacts>>,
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

    impl Frontend for Probe {
        fn emit(&self, channel: &str, payload: Value) {
            // The monitor sends its frame as the argument list the renderer receives.
            let status = payload.get(0).unwrap_or(&payload)["status"].clone();
            self.note(format!("frame {channel} {status}"));
        }
        fn bus(&self, _event: &str, _payload: Value) {}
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
        fn ensure(&self, app_id: &str, _offline: bool) -> BoxFuture<EnsureAnswer> {
            self.note(format!("helper-ensure {app_id}"));
            Box::pin(async { EnsureAnswer::Rejected("probe-has-no-helper") })
        }
        fn stop(&self, app_id: &str) -> BoxFuture<bool> {
            self.note(format!("helper-stop {app_id}"));
            Box::pin(async { true })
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
                .with_bottle(probe.clone())
                .with_helper(probe.clone())
                .with_library(probe.clone())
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
    async fn the_own_bottle_is_stopped_with_the_records_facts_then_the_flag_the_helper_and_the_monitor(
    ) {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let g = begin(&ctx, "206060", "GameLibSteamBridge-206060", true);
        monitor_for(&ctx, "206060", g);
        settle().await;
        probe.calls.lock().unwrap().clear();

        let outcome = stop_session(&ctx, "206060").await;
        assert!(outcome.stopped);
        assert_eq!(
            probe.calls(),
            vec![
                "bottle-stop 206060",
                "running 206060 false",
                "helper-stop 206060",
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
    async fn a_monitor_with_no_launch_record_is_ended_alone_and_nothing_is_called() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let g = begin(&ctx, "206060", "GameLibSteamBridge-206060", true);
        monitor_for(&ctx, "206060", g);
        assert!(ctx.registry.release_launch_record("206060", g));
        settle().await;
        probe.calls.lock().unwrap().clear();

        assert!(stop_session(&ctx, "206060").await.stopped);
        assert_eq!(probe.calls(), vec!["frame gameStatusUpdate \"done\""]);
        assert_eq!(monitor_phase(&ctx, "206060"), None);
        assert!(!ctx.registry.has_live(), "the record goes with its monitor");
    }

    #[tokio::test]
    async fn with_nothing_running_the_answer_is_false_and_nothing_is_called() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        assert!(!stop_session(&ctx, "206060").await.stopped);
        // A session that launched nothing yet (no record held, no monitor) is not the bridge's to stop either.
        begin(&ctx, "206060", "GameLibSteamBridge-206060", false);
        assert!(!stop_session(&ctx, "206060").await.stopped);
        assert!(ctx.registry.has_live(), "and is left as it was");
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

    // ---- the quit's stop (96.2-13) ----

    /// A real stand-in process with its start stamp.
    #[cfg(unix)]
    struct StandIn {
        child: std::process::Child,
        stamped: gamelib_proc::kill_tree::StampedPid,
    }

    /// `ignores_term` makes it a stand-in that only a SIGKILL ends.
    #[cfg(unix)]
    fn stand_in(ignores_term: bool) -> StandIn {
        use std::process::{Command, Stdio};
        let mut command = if ignores_term {
            let mut c = Command::new("/bin/sh");
            c.args(["-c", "trap '' TERM; while :; do sleep 1; done"]);
            c
        } else {
            let mut c = Command::new("/bin/sleep");
            c.arg("60");
            c
        };
        let child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("a stand-in");
        let pid = child.id();
        let until = Instant::now() + Duration::from_secs(5);
        while gamelib_proc::probe::start_time(pid).is_none() {
            assert!(Instant::now() < until, "no start stamp");
            std::thread::sleep(Duration::from_millis(5));
        }
        // A trap is installed a moment after the shell starts.
        std::thread::sleep(Duration::from_millis(150));
        let stamp = gamelib_proc::probe::start_time(pid).expect("a stamp");
        StandIn {
            child,
            stamped: gamelib_proc::kill_tree::StampedPid { pid, stamp },
        }
    }

    #[cfg(unix)]
    fn record(ctx: &SessionCtx, app_id: &str, g: Generation, kind: PidKind, who: &StandIn) {
        assert!(ctx.registry.record_pid(
            app_id,
            g,
            SessionPid {
                kind,
                pid: who.stamped
            }
        ));
    }

    #[cfg(unix)]
    fn alive(who: &StandIn) -> bool {
        gamelib_proc::probe::is_alive(who.stamped.pid)
    }

    #[cfg(unix)]
    use crate::session::registry::{PidKind, SessionPid};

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

    #[cfg(unix)]
    #[tokio::test]
    async fn the_exit_stop_ends_only_recorded_stamped_pids_of_every_session_and_calls_no_port() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let short = begin(&ctx, "206060", "GameLibSteamBridge-206060", true);
        let long = begin(&ctx, "2060600", "GameLibSteamBridge-2060600", true);
        monitor_for(&ctx, "206060", short);
        monitor_for(&ctx, "2060600", long);
        settle().await;
        probe.calls.lock().unwrap().clear();

        let launcher_a = stand_in(false);
        let server_a = stand_in(false);
        let game_b = stand_in(false);
        // A bystander nobody recorded, and one recorded under a stamp that is not its own (a reused pid).
        let mut bystander = stand_in(false);
        let mut reused = stand_in(false);
        record(&ctx, "206060", short, PidKind::WineChild, &launcher_a);
        record(&ctx, "206060", short, PidKind::WineServer, &server_a);
        record(&ctx, "2060600", long, PidKind::Game, &game_b);
        assert!(ctx.registry.record_pid(
            "2060600",
            long,
            SessionPid {
                kind: PidKind::Game,
                pid: gamelib_proc::kill_tree::StampedPid {
                    pid: reused.stamped.pid,
                    stamp: reused.stamped.stamp + 1
                }
            }
        ));
        // Refused, never signalled: pid 1.
        assert!(ctx.registry.record_pid(
            "2060600",
            long,
            SessionPid {
                kind: PidKind::Game,
                pid: gamelib_proc::kill_tree::StampedPid { pid: 1, stamp: 1 }
            }
        ));

        let bound = Duration::from_secs(3);
        let began = Instant::now();
        assert!(!exit_stop(&ctx, bound), "no overrun");
        assert!(began.elapsed() < bound);

        for gone in [&launcher_a, &server_a, &game_b] {
            assert!(!alive(gone), "{} was not ended", gone.stamped.pid);
        }
        assert!(alive(&bystander), "an unrecorded process is never touched");
        assert!(alive(&reused), "a reused pid is never signalled");
        assert!(
            probe.calls().is_empty(),
            "no port was called: {:?}",
            probe.calls()
        );
        assert!(!ctx.registry.has_live(), "every record is ended");
        assert_eq!(monitor_phase(&ctx, "206060"), None);
        assert_eq!(monitor_phase(&ctx, "2060600"), None);
        assert!(
            ctx.shutdown.drain(Duration::ZERO).is_empty(),
            "no session registrant is left to stall the quit"
        );
        for mut p in [launcher_a, server_a, game_b] {
            p.child.wait().unwrap();
        }
        for p in [&mut bystander, &mut reused] {
            p.child.kill().unwrap();
            p.child.wait().unwrap();
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_exit_stop_signals_every_sessions_targets_in_one_concurrent_pass() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let mut stubborn = Vec::new();
        for app in ["206060", "2060600", "1284190"] {
            let g = begin(&ctx, app, &format!("GameLibSteamBridge-{app}"), true);
            let who = stand_in(true);
            record(&ctx, app, g, PidKind::Game, &who);
            stubborn.push(who);
        }
        // Each ignores SIGTERM, so each costs the whole grace: serial passes would cost three of them.
        let bound = Duration::from_millis(1800);
        let began = Instant::now();
        let overran = exit_stop(&ctx, bound);
        let elapsed = began.elapsed();
        assert!(!overran, "{elapsed:?}");
        assert!(
            elapsed < bound,
            "three sessions took {elapsed:?}: the pass was not concurrent"
        );
        // A SIGKILL is delivered, not yet observed, when the pass returns: give the kernel a moment to reap it.
        let until = Instant::now() + Duration::from_secs(2);
        while stubborn.iter().any(alive) && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        for who in &stubborn {
            assert!(!alive(who), "{} survived the SIGKILL", who.stamped.pid);
        }
        for mut who in stubborn {
            who.child.wait().unwrap();
        }
    }

    #[tokio::test]
    async fn a_stop_holds_a_registrant_only_while_it_runs() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        assert!(!stop_session(&ctx, "206060").await.stopped);
        assert!(ctx.shutdown.drain(Duration::ZERO).is_empty());
    }
}
