//! The quit's stop with real stand-in processes (96.2-13, D-07; moved out of `session/stop.rs` at the wave 12
//! post-merge gate, because the crate's source may not spawn a process: only its tests may).
//!
//! `exit_stop` signals the stamped pids the sessions recorded, in one concurrent pass, and ends every record. These two
//! proofs need real processes to signal, so they live here, over the crate's public API only: one that only the recorded,
//! correctly stamped pids of every session are ended (a bystander and a reused pid are left alone, and no port is called),
//! and one that three sessions' SIGTERM-proof targets are all ended inside one grace, not three.
#![cfg(unix)]

use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_proc::kill_tree::StampedPid;
use gamelib_steambridge::bottle::stop::StopAnswer;
use gamelib_steambridge::bottle::BottleFacts;
use gamelib_steambridge::session::monitor::{
    monitor_phase, start_monitor, MonitorEvents, MonitorSpec, StopReason,
};
use gamelib_steambridge::session::ports::{
    BottleControl, EnsureAnswer, HelperControl, SessionLibrary,
};
use gamelib_steambridge::session::registry::{Generation, PidKind, SessionPid};
use gamelib_steambridge::session::stop::exit_stop;
use gamelib_steambridge::session::SessionCtx;
use gamelib_steaminstall::ports::Frontend;
use serde_json::Value;
use tokio::runtime::Handle;

/// Every port a stop reaches, in one fake: each call is one line of `calls`, in order.
#[derive(Default)]
struct Probe {
    calls: Mutex<Vec<String>>,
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
    fn stop(&self, app_id: &str, _facts: &BottleFacts) -> BoxFuture<StopAnswer> {
        self.note(format!("bottle-stop {app_id}"));
        Box::pin(async { StopAnswer::Stopped })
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

/// A real stand-in process with its start stamp.
struct StandIn {
    child: std::process::Child,
    stamped: StampedPid,
}

/// `ignores_term` makes it a stand-in that only a SIGKILL ends.
fn stand_in(ignores_term: bool) -> StandIn {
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
        stamped: StampedPid { pid, stamp },
    }
}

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

fn alive(who: &StandIn) -> bool {
    gamelib_proc::probe::is_alive(who.stamped.pid)
}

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
            pid: StampedPid {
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
            pid: StampedPid { pid: 1, stamp: 1 }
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

/// 96.3-02, OD-D and RESEARCH A1: the quit ends a bottled session's record (and its monitor) but never signals what the
/// session recorded: the bottled game and the Windows Steam client beside it are not GameLib's to end at quit.
#[tokio::test]
async fn the_exit_stop_ends_a_bottled_record_and_monitor_but_signals_only_the_bridged_pids() {
    let probe = Probe::new();
    let ctx = ctx_over(&probe);
    let bridged = begin(&ctx, "206060", "GameLibSteamBridge-206060", true);
    let bottled = ctx
        .registry
        .begin_bottled(&ctx.shutdown, "200510", "GameLibSteam")
        .generation;
    monitor_for(&ctx, "206060", bridged);
    monitor_for(&ctx, "200510", bottled);
    settle().await;
    probe.calls.lock().unwrap().clear();

    let bridged_game = stand_in(false);
    let mut bottled_game = stand_in(false);
    let mut bottled_launcher = stand_in(false);
    record(&ctx, "206060", bridged, PidKind::Game, &bridged_game);
    record(&ctx, "200510", bottled, PidKind::Game, &bottled_game);
    record(
        &ctx,
        "200510",
        bottled,
        PidKind::WineChild,
        &bottled_launcher,
    );

    let bound = Duration::from_secs(3);
    assert!(!exit_stop(&ctx, bound), "no overrun");

    assert!(!alive(&bridged_game), "the bridged game was not ended");
    assert!(alive(&bottled_game), "a bottled game is never signalled");
    assert!(
        alive(&bottled_launcher),
        "a bottled launcher is never signalled"
    );
    assert!(
        probe.calls().is_empty(),
        "no port was called: {:?}",
        probe.calls()
    );
    assert_eq!(
        ctx.registry.phase("200510"),
        None,
        "the bottled record is ended, so it holds no registrant"
    );
    assert_eq!(ctx.registry.phase("206060"), None);
    assert_eq!(
        monitor_phase(&ctx, "200510"),
        None,
        "its monitor is stopped"
    );
    assert_eq!(monitor_phase(&ctx, "206060"), None);
    assert!(
        ctx.shutdown.drain(Duration::ZERO).is_empty(),
        "no session registrant is left to stall the quit"
    );
    let mut bridged_game = bridged_game;
    bridged_game.child.wait().unwrap();
    for p in [&mut bottled_game, &mut bottled_launcher] {
        p.child.kill().unwrap();
        p.child.wait().unwrap();
    }
}
