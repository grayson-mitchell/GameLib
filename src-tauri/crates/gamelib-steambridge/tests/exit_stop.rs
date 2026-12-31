//! The quit's stop with real stand-in processes (96.2-13, D-07; moved out of `session/stop.rs` at the wave 12
//! post-merge gate, because the crate's source may not spawn a process: only its tests may).
//!
//! `exit_stop` signals the stamped pids the sessions recorded, in one concurrent pass, and ends every record. These
//! proofs need real processes to signal, so they live here, over the crate's public API only: one that only the recorded,
//! correctly stamped pids of every session are ended (a bystander and a reused pid are left alone, and no port is called),
//! and one that three sessions' SIGTERM-proof targets are all ended inside one grace, not three.
//!
//! 96.4-15 (D-964-07, gap 96.4-09-G1) adds the quit's one port call: `wineserver -k` in each bridged session's own
//! per-game bottle, before the stamped pass. Four proofs on real processes: the kill runs in each record's prefix while
//! that session's wineserver is still alive, a bottled or foreign-bottle record is never handed to the port, a record
//! without a quit kill is still signalled, and a hung `wineserver -k` cannot take the drain past its bound. The test port
//! builds the commands itself and runs them through `gamelib_proc::spawn::run_exit_helpers`, as the production port does
//! (96.4-16); the fake wineserver is a shell script run as `/bin/sh <script> -k`, so no exec bit is raced by another
//! test's fork (ETXTBSY).
#![cfg(unix)]

use std::path::{Path, PathBuf};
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
    BottleControl, EnsureAnswer, HelperControl, QuitKill, QuitWineserver, SessionLibrary,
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
    // No helper here serves Steam Cloud, so there is none to stop.
    fn stop_cloud(&self, _app_id: &str) -> BoxFuture<bool> {
        Box::pin(async { false })
    }

    fn ensure(&self, app_id: &str, _offline: bool, _running: bool) -> BoxFuture<EnsureAnswer> {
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

// ---------------------------------------------------------------------------------------------------------------------
// 96.4-15: the quit's per-bottle `wineserver -k` (D-964-07)
// ---------------------------------------------------------------------------------------------------------------------

/// A test port that records the prefix of every kill it is handed and runs nothing.
#[derive(Default)]
struct RecordingQuit {
    seen: Mutex<Vec<PathBuf>>,
    calls: Mutex<usize>,
}

impl QuitWineserver for RecordingQuit {
    fn kill_all(&self, kills: Vec<QuitKill>, _bound: Duration) -> usize {
        *self.calls.lock().unwrap() += 1;
        let mut seen = self.seen.lock().unwrap();
        seen.extend(kills.iter().map(|k| k.prefix.clone()));
        kills.len()
    }
}

/// A test port that runs every kill for real, as the production port does: one `Command` per kill, through
/// `run_exit_helpers`. The fake wineserver is the kill's `wineserver` path run by `/bin/sh` with the argv `-k`.
struct RealQuit;

impl QuitWineserver for RealQuit {
    fn kill_all(&self, kills: Vec<QuitKill>, bound: Duration) -> usize {
        let commands: Vec<Command> = kills
            .iter()
            .map(|kill| {
                let mut command = Command::new("/bin/sh");
                command
                    .arg(&kill.wineserver)
                    .arg("-k")
                    .env("WINEPREFIX", &kill.prefix);
                for (key, value) in &kill.env {
                    command.env(key, value);
                }
                command
            })
            .collect();
        gamelib_proc::spawn::run_exit_helpers(commands, "steambridge-quit-wineserver-test", bound)
            .iter()
            .filter(|run| matches!(run.end, gamelib_proc::spawn::ExitHelperEnd::Exited(_)))
            .count()
    }
}

fn ctx_with_quit(probe: &Arc<Probe>, quit: Arc<dyn QuitWineserver>) -> Arc<SessionCtx> {
    let ctx = ctx_over(probe);
    Arc::new((*ctx).clone().with_quit_wineserver(quit))
}

/// The per-game prefix of `app_id` under `home`, as the Stop's chooser derives it.
fn prefix_of(home: &Path, app_id: &str) -> PathBuf {
    home.join("Library/Application Support/CrossOver/Bottles")
        .join(format!("GameLibSteamBridge-{app_id}"))
}

/// A fake wineserver: appends `<argv> WINEPREFIX=<prefix> alive=<yes|no>` to `$OUT_FILE`, where `alive` says whether
/// `$STAND_IN_PID` (the session's stand-in wineserver) is still there, then sleeps `$SLEEP` seconds when set.
fn fake_wineserver(dir: &Path) -> PathBuf {
    let script = dir.join("wineserver");
    std::fs::write(
        &script,
        "#!/bin/sh\n\
         if kill -0 \"$STAND_IN_PID\" 2>/dev/null; then a=yes; else a=no; fi\n\
         echo \"$* WINEPREFIX=$WINEPREFIX alive=$a\" >> \"$OUT_FILE\"\n\
         if [ -n \"$SLEEP\" ]; then exec sleep \"$SLEEP\"; fi\n",
    )
    .unwrap();
    script
}

fn kill_for(
    script: &Path,
    out: &Path,
    prefix: PathBuf,
    stand_in: Option<&StandIn>,
    sleep: Option<&str>,
) -> QuitKill {
    let mut env = vec![("OUT_FILE".to_string(), out.to_string_lossy().into_owned())];
    if let Some(who) = stand_in {
        env.push(("STAND_IN_PID".to_string(), who.stamped.pid.to_string()));
    }
    if let Some(seconds) = sleep {
        env.push(("SLEEP".to_string(), seconds.to_string()));
    }
    QuitKill {
        wineserver: script.to_string_lossy().into_owned(),
        env,
        prefix,
    }
}

fn note(ctx: &SessionCtx, app_id: &str, generation: Generation, kill: QuitKill) {
    assert!(
        ctx.registry.note_quit_kill(app_id, generation, kill),
        "the quit kill of {app_id} was refused"
    );
}

#[tokio::test]
async fn the_quit_runs_wineserver_k_in_each_bridged_per_game_bottle_before_the_stamped_pass() {
    let probe = Probe::new();
    let ctx = ctx_with_quit(&probe, Arc::new(RealQuit));
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let out = dir.path().join("out.txt");
    let script = fake_wineserver(dir.path());

    let first = begin(&ctx, "206060", "GameLibSteamBridge-206060", true);
    let second = begin(&ctx, "1284190", "GameLibSteamBridge-1284190", true);
    let server_a = stand_in(false);
    let server_b = stand_in(false);
    record(&ctx, "206060", first, PidKind::WineServer, &server_a);
    record(&ctx, "1284190", second, PidKind::WineServer, &server_b);
    note(
        &ctx,
        "206060",
        first,
        kill_for(
            &script,
            &out,
            prefix_of(&home, "206060"),
            Some(&server_a),
            None,
        ),
    );
    note(
        &ctx,
        "1284190",
        second,
        kill_for(
            &script,
            &out,
            prefix_of(&home, "1284190"),
            Some(&server_b),
            None,
        ),
    );

    let bound = Duration::from_secs(3);
    assert!(!exit_stop(&ctx, bound), "no overrun");

    let mut lines: Vec<String> = std::fs::read_to_string(&out)
        .expect("the fake wineserver ran")
        .lines()
        .map(str::to_string)
        .collect();
    lines.sort();
    let mut expected = vec![
        format!(
            "-k WINEPREFIX={} alive=yes",
            prefix_of(&home, "1284190").display()
        ),
        format!(
            "-k WINEPREFIX={} alive=yes",
            prefix_of(&home, "206060").display()
        ),
    ];
    expected.sort();
    assert_eq!(
        lines, expected,
        "-k ran exactly once per bottle, in that bottle's prefix, while that session's wineserver was still alive"
    );
    let until = Instant::now() + Duration::from_secs(2);
    while [&server_a, &server_b].into_iter().any(alive) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        !alive(&server_a),
        "the stamped pass then ended the wineserver stand-in"
    );
    assert!(!alive(&server_b));
    assert!(!ctx.registry.has_live(), "every record is ended");
    for mut who in [server_a, server_b] {
        who.child.wait().unwrap();
    }
}

#[tokio::test]
async fn the_quit_never_runs_wineserver_k_for_a_bottled_record_or_a_foreign_bottle() {
    let probe = Probe::new();
    let recording = Arc::new(RecordingQuit::default());
    let ctx = ctx_with_quit(&probe, recording.clone());
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let out = dir.path().join("out.txt");
    let script = fake_wineserver(dir.path());

    // The one legitimate record.
    let own = begin(&ctx, "1284190", "GameLibSteamBridge-1284190", true);
    note(
        &ctx,
        "1284190",
        own,
        kill_for(&script, &out, prefix_of(&home, "1284190"), None, None),
    );
    // A bottled record: no kill can be noted on it at all.
    let bottled = ctx
        .registry
        .begin_bottled(&ctx.shutdown, "200510", "GameLibSteam")
        .generation;
    assert!(
        !ctx.registry.note_quit_kill(
            "200510",
            bottled,
            kill_for(&script, &out, home.join("shared"), None, None)
        ),
        "a bottled record keeps no quit kill"
    );
    // A bridged record in another app's bottle, and one in the shared Steam bottle: each carries a kill the drain
    // must refuse (T-96.4-42).
    let foreign = begin(&ctx, "206060", "GameLibSteamBridge-999", true);
    note(
        &ctx,
        "206060",
        foreign,
        kill_for(&script, &out, prefix_of(&home, "999"), None, None),
    );
    let shared = begin(&ctx, "2060600", "GameLibSteam", true);
    note(
        &ctx,
        "2060600",
        shared,
        kill_for(
            &script,
            &out,
            home.join("Library/Application Support/CrossOver/Bottles/GameLibSteam"),
            None,
            None,
        ),
    );
    // A record of its own bottle whose binary is no absolute path: it would be looked up on `PATH`.
    let relative = begin(&ctx, "4000", "GameLibSteamBridge-4000", true);
    note(
        &ctx,
        "4000",
        relative,
        kill_for(
            Path::new("wineserver"),
            &out,
            prefix_of(&home, "4000"),
            None,
            None,
        ),
    );
    // A record whose bottle name is right but whose kill names another prefix.
    let wrong_prefix = begin(&ctx, "3000", "GameLibSteamBridge-3000", true);
    note(
        &ctx,
        "3000",
        wrong_prefix,
        kill_for(&script, &out, prefix_of(&home, "999"), None, None),
    );

    let bound = Duration::from_secs(3);
    assert!(!exit_stop(&ctx, bound), "no overrun");

    assert_eq!(
        *recording.seen.lock().unwrap(),
        vec![prefix_of(&home, "1284190")],
        "only the app's own per-game bottle reaches the port"
    );
    assert_eq!(*recording.calls.lock().unwrap(), 1);
    assert!(!out.exists(), "the recording port ran nothing");
}

#[tokio::test]
async fn a_bridged_record_without_a_quit_kill_is_still_signalled() {
    let probe = Probe::new();
    let recording = Arc::new(RecordingQuit::default());
    let ctx = ctx_with_quit(&probe, recording.clone());
    let generation = begin(&ctx, "206060", "GameLibSteamBridge-206060", true);
    let game = stand_in(false);
    record(&ctx, "206060", generation, PidKind::Game, &game);

    let bound = Duration::from_secs(3);
    assert!(!exit_stop(&ctx, bound), "no overrun");

    assert_eq!(
        *recording.calls.lock().unwrap(),
        0,
        "no kill to run, so the port is not called"
    );
    let until = Instant::now() + Duration::from_secs(2);
    while alive(&game) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!alive(&game), "its stamped pid was still signalled");
    let mut game = game;
    game.child.wait().unwrap();
}

#[tokio::test]
async fn the_quit_stays_inside_its_bound_when_wineserver_k_hangs() {
    let probe = Probe::new();
    let ctx = ctx_with_quit(&probe, Arc::new(RealQuit));
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let out = dir.path().join("out.txt");
    let script = fake_wineserver(dir.path());
    let generation = begin(&ctx, "206060", "GameLibSteamBridge-206060", true);
    let game = stand_in(false);
    record(&ctx, "206060", generation, PidKind::Game, &game);
    note(
        &ctx,
        "206060",
        generation,
        kill_for(&script, &out, prefix_of(&home, "206060"), None, Some("30")),
    );

    let bound = Duration::from_millis(1200);
    let began = Instant::now();
    let overran = exit_stop(&ctx, bound);
    let elapsed = began.elapsed();
    assert!(
        elapsed < bound + Duration::from_millis(250),
        "a hung wineserver -k took the drain {elapsed:?}"
    );
    assert!(!overran, "{elapsed:?}");
    let until = Instant::now() + Duration::from_secs(2);
    while alive(&game) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        !alive(&game),
        "the stamped pass still ran after the hung -k"
    );
    let mut game = game;
    game.child.wait().unwrap();
}
