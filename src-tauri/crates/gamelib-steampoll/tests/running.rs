//! Cases from library.runningPoll.test.ts (probe dispatch, createRunningPoll, hold/release,
//! coexistence from the poller's side) under paused time with a scripted probe.

use gamelib_steampoll::constants::{RUNNING_DRAIN_MS, RUNNING_POLL_INTERVAL_MS};
use gamelib_steampoll::host::{PollHost, RunOutput};
use gamelib_steampoll::profile::Platform;
use gamelib_steampoll::registry::{PollKind, Registry};
use gamelib_steampoll::running::{read_running_app_id, Probe, RunningPoll};
use gamelib_steampoll::testing::{FakeClock, RecordingHost, ScriptedRunner, StreamRecord};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;

struct Rig {
    poll: RunningPoll,
    host: Arc<RecordingHost>,
    clock: Arc<FakeClock>,
    registry: Registry,
    current: Arc<AtomicU32>,
}

fn rig() -> Rig {
    let host = Arc::new(RecordingHost::new());
    let clock = Arc::new(FakeClock::new(1_000_000));
    let runner = Arc::new(ScriptedRunner::default());
    let registry = Registry::new(
        tokio::runtime::Handle::current(),
        host.clone() as Arc<dyn PollHost>,
        runner,
        clock.clone(),
    );
    let current = Arc::new(AtomicU32::new(0));
    let c = current.clone();
    let probe: Probe = Arc::new(move || {
        let v = c.load(Ordering::SeqCst);
        Box::pin(async move { v })
    });
    Rig {
        poll: RunningPoll::new(registry.clone(), probe),
        host,
        clock,
        registry,
        current,
    }
}

impl Rig {
    async fn read(&self, id: u32) {
        self.current.store(id, Ordering::SeqCst);
        self.poll.poll_once().await;
    }
    /// The (appName, status) pairs sent, in order.
    fn sent(&self) -> Vec<(String, String)> {
        sent_by(&self.host)
    }
}

/// The (appName, status) pairs `host` recorded, in order.
fn sent_by(host: &RecordingHost) -> Vec<(String, String)> {
    host.records()
        .into_iter()
        .filter_map(|r| match r {
            StreamRecord::Frontend { channel, args } => {
                assert_eq!(channel, "gameStatusUpdate");
                assert_eq!(args[0]["runner"], "steam");
                Some((
                    args[0]["appName"].as_str().unwrap().to_string(),
                    args[0]["status"].as_str().unwrap().to_string(),
                ))
            }
            _ => None,
        })
        .collect()
}

fn s(a: &str, b: &str) -> (String, String) {
    (a.to_string(), b.to_string())
}

async fn settle() {
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
}

// ---- probe dispatch (readRunningAppId) ----

fn reg_vdf(app: &str) -> String {
    format!("\"Registry\"\n{{\n\t\"HKCU\"\n\t{{\n\t\t\"Software\"\n\t\t{{\n\t\t\t\"Valve\"\n\t\t\t{{\n\t\t\t\t\"Steam\"\n\t\t\t\t{{\n\t\t\t\t\t\"RunningAppID\"\t\t\"{app}\"\n\t\t\t\t}}\n\t\t\t}}\n\t\t}}\n\t}}\n}}\n")
}

#[tokio::test]
async fn win32_reads_natively_and_spawns_nothing() {
    let runner = ScriptedRunner::default();
    let v = read_running_app_id(Platform::Win32, Path::new(""), None, &runner, false).await;
    // Off Windows the native reader is the Ok(None) arm, which reads 0; the real registry is
    // covered by the steamfiles cfg(windows) test.
    if !cfg!(windows) {
        assert_eq!(v, Ok(0));
    }
    assert!(runner.calls().is_empty());
}

#[tokio::test]
async fn darwin_parses_registry_vdf_and_makes_no_runner_call() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("Library/Application Support/Steam");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("registry.vdf"), reg_vdf("7000")).unwrap();
    let runner = ScriptedRunner::default();
    let v = read_running_app_id(Platform::Darwin, home.path(), None, &runner, false).await;
    assert_eq!(v, Ok(7000));
    assert!(runner.calls().is_empty());
}

#[tokio::test]
async fn darwin_is_zero_for_absent_unparsable_or_keyless_registry() {
    let home = tempfile::tempdir().unwrap();
    let runner = ScriptedRunner::default();
    assert_eq!(
        read_running_app_id(Platform::Darwin, home.path(), None, &runner, false).await,
        Ok(0)
    );
    let dir = home.path().join("Library/Application Support/Steam");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("registry.vdf"), "not vdf {{{").unwrap();
    assert_eq!(
        read_running_app_id(Platform::Darwin, home.path(), None, &runner, false).await,
        Ok(0)
    );
    std::fs::write(dir.join("registry.vdf"), "\"Registry\"\n{\n}\n").unwrap();
    assert_eq!(
        read_running_app_id(Platform::Darwin, home.path(), None, &runner, false).await,
        Ok(0)
    );
}

#[tokio::test]
async fn linux_returns_the_vdf_value_without_spawning() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join(".steam")).unwrap();
    std::fs::write(home.path().join(".steam/registry.vdf"), reg_vdf("1245620")).unwrap();
    let runner = ScriptedRunner::default();
    let v = read_running_app_id(Platform::Linux, home.path(), None, &runner, false).await;
    assert_eq!(v, Ok(1245620));
    assert!(runner.calls().is_empty());
}

fn ps_out(code: Option<i32>, stdout: &str) -> RunOutput {
    RunOutput {
        code,
        stdout: stdout.to_string(),
        stderr: String::new(),
    }
}

#[tokio::test]
async fn linux_falls_back_to_the_reaper_scan_only_when_the_vdf_is_zero() {
    let home = tempfile::tempdir().unwrap();
    let runner = ScriptedRunner::default();
    runner.on(
        "ps -eo args",
        vec![ps_out(
            Some(0),
            "/sbin/init\nreaper SteamLaunch --AppId 431960 -- foo\n",
        )],
    );
    let v = read_running_app_id(Platform::Linux, home.path(), None, &runner, false).await;
    assert_eq!(v, Ok(431960));
    assert_eq!(runner.calls(), vec!["ps -eo args".to_string()]);
}

#[tokio::test]
async fn linux_reaper_scan_reads_every_accepted_appid_form() {
    let home = tempfile::tempdir().unwrap();
    for (line, want) in [
        // Real capture from this Steam build (appId only).
        (
            ".../steamrt64/reaper SteamLaunch AppId=57300 -- /mnt/x/_v2-entry-point --verb=waitforexitand",
            57300,
        ),
        (
            "/bin/sh -c .../steam-launch-wrapper -- .../reaper SteamLaunch AppId=203830 -- foo",
            203830,
        ),
        ("reaper SteamLaunch --AppId 431960 -- foo", 431960),
        ("reaper SteamLaunch --AppId=7 -- foo", 7),
    ] {
        let runner = ScriptedRunner::default();
        runner.on("ps -eo args", vec![ps_out(Some(0), &format!("/sbin/init\n{line}\n"))]);
        let v = read_running_app_id(Platform::Linux, home.path(), None, &runner, false).await;
        assert_eq!(v, Ok(want), "{line}");
    }
}

#[tokio::test]
async fn linux_reaper_line_without_steamlaunch_or_digits_reads_zero() {
    let home = tempfile::tempdir().unwrap();
    for out in [
        "reaper AppId=57300 -- foo",
        "/usr/bin/reaper --AppId 57300",
        "reaper SteamLaunch AppId= -- foo",
        "reaper SteamLaunch -- foo",
    ] {
        let runner = ScriptedRunner::default();
        runner.on("ps -eo args", vec![ps_out(Some(0), out)]);
        let v = read_running_app_id(Platform::Linux, home.path(), None, &runner, false).await;
        assert_eq!(v, Ok(0), "{out}");
    }
}

#[tokio::test]
async fn linux_reaper_scan_is_zero_on_no_match_timeout_or_nonzero_exit() {
    let home = tempfile::tempdir().unwrap();
    for out in [
        ps_out(Some(0), "bash\nvim\n"),
        ps_out(None, "reaper SteamLaunch --AppId 5"),
        ps_out(Some(1), "reaper SteamLaunch --AppId 5"),
    ] {
        let runner = ScriptedRunner::default();
        runner.on("ps -eo args", vec![out]);
        let v = read_running_app_id(Platform::Linux, home.path(), None, &runner, false).await;
        assert_eq!(v, Ok(0));
    }
}

#[tokio::test]
async fn strict_propagates_an_unattemptable_read_and_matches_non_strict_otherwise() {
    let runner = ScriptedRunner::default();
    for p in [Platform::Darwin, Platform::Linux] {
        assert!(read_running_app_id(p, Path::new(""), None, &runner, true)
            .await
            .is_err());
        assert_eq!(
            read_running_app_id(p, Path::new(""), None, &runner, false).await,
            Ok(0)
        );
    }
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("Library/Application Support/Steam");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("registry.vdf"), reg_vdf("9")).unwrap();
    assert_eq!(
        read_running_app_id(Platform::Darwin, home.path(), None, &runner, true).await,
        Ok(9)
    );
}

// ---- createRunningPoll ----

#[tokio::test]
async fn playing_when_zero_to_x_and_no_done_without_a_prior_game() {
    let r = rig();
    r.read(7000).await;
    assert_eq!(r.sent(), vec![s("7000", "playing")]);
    assert_eq!(r.poll.last_app_id(), 7000);
}

#[tokio::test]
async fn done_when_x_to_zero() {
    let r = rig();
    r.read(7000).await;
    r.read(0).await;
    assert_eq!(r.sent(), vec![s("7000", "playing"), s("7000", "done")]);
}

#[tokio::test]
async fn announce_sends_playing_again_only_for_a_running_app_no_watch_claims() {
    let r = rig();
    assert!(!r.poll.announce());
    r.read(7000).await;
    assert!(r.poll.announce());
    assert_eq!(r.sent(), vec![s("7000", "playing"), s("7000", "playing")]);
    // A claimed app is its watch's to announce, also while the claim drains after the watch's `done`.
    let claim = r.poll.hold(7000);
    assert!(!r.poll.announce());
    r.poll.release(claim, true);
    assert!(!r.poll.announce());
    r.read(0).await;
    assert!(!r.poll.announce());
    assert_eq!(r.sent().len(), 2);
}

#[tokio::test]
async fn nothing_when_unchanged() {
    let r = rig();
    r.read(0).await;
    r.read(7000).await;
    r.read(7000).await;
    assert_eq!(r.sent(), vec![s("7000", "playing")]);
}

#[tokio::test]
async fn done_for_the_old_id_then_playing_for_the_new_on_x_to_y() {
    let r = rig();
    r.read(1).await;
    r.read(2).await;
    assert_eq!(
        r.sent(),
        vec![s("1", "playing"), s("1", "done"), s("2", "playing")]
    );
}

#[tokio::test(start_paused = true)]
async fn start_is_idempotent_one_task_and_stop_resets_last_id() {
    let r = rig();
    r.current.store(7000, Ordering::SeqCst);
    r.poll.start();
    r.poll.start();
    settle().await;
    assert!(r.registry.is_active(PollKind::Running, "running"));
    tokio::time::advance(Duration::from_millis(RUNNING_POLL_INTERVAL_MS)).await;
    settle().await;
    assert_eq!(r.sent(), vec![s("7000", "playing")]);
    assert_eq!(r.poll.last_app_id(), 7000);
    r.poll.stop();
    assert_eq!(r.poll.last_app_id(), 0);
    settle().await;
    assert!(!r.registry.is_active(PollKind::Running, "running"));
    // Stopped: later ticks send nothing.
    tokio::time::advance(Duration::from_millis(RUNNING_POLL_INTERVAL_MS * 3)).await;
    settle().await;
    assert_eq!(r.sent().len(), 1);
    // And it can start again.
    r.poll.start();
    settle().await;
    tokio::time::advance(Duration::from_millis(RUNNING_POLL_INTERVAL_MS)).await;
    settle().await;
    assert_eq!(r.sent().len(), 2);
}

/// 80-REVIEW A/WR-07: a stop then start before the old task sees its cancellation must not let
/// that dying task clear `started`, or the next start spawns a second, unreachable poller.
#[tokio::test(start_paused = true)]
async fn a_dying_task_after_stop_then_start_cannot_enable_a_duplicate_poller() {
    let host = Arc::new(RecordingHost::new());
    let registry = Registry::new(
        tokio::runtime::Handle::current(),
        host.clone() as Arc<dyn PollHost>,
        Arc::new(ScriptedRunner::default()),
        Arc::new(FakeClock::new(0)),
    );
    let calls = Arc::new(AtomicU32::new(0));
    let c = calls.clone();
    let probe: Probe = Arc::new(move || {
        c.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move { 0 })
    });
    let poll = RunningPoll::new(registry, probe);
    poll.start();
    settle().await;
    // No await between: the first task has not observed its cancellation yet.
    poll.stop();
    poll.start();
    settle().await;
    // Already running: this must be a no-op.
    poll.start();
    settle().await;
    tokio::time::advance(Duration::from_millis(RUNNING_POLL_INTERVAL_MS)).await;
    settle().await;
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "one tick must probe once; more means duplicate pollers"
    );
    poll.stop();
}

/// 80-REVIEW iteration 2, A/WR-02: a `stop()` from another thread landing between `start()`
/// setting `started` and registering its task must still cancel that task. Each round releases a
/// thread looping `start` and one looping `stop` behind a barrier; any task the race orphaned
/// keeps probing, so after a final stop/start one tick must still probe exactly once.
#[tokio::test(start_paused = true)]
async fn start_racing_stop_on_other_threads_never_orphans_a_poller() {
    let host = Arc::new(RecordingHost::new());
    let registry = Registry::new(
        tokio::runtime::Handle::current(),
        host.clone() as Arc<dyn PollHost>,
        Arc::new(ScriptedRunner::default()),
        Arc::new(FakeClock::new(0)),
    );
    let calls = Arc::new(AtomicU32::new(0));
    let c = calls.clone();
    let probe: Probe = Arc::new(move || {
        c.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move { 0 })
    });
    let poll = RunningPoll::new(registry, probe);
    for _ in 0..20 {
        let barrier = Arc::new(std::sync::Barrier::new(2));
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (p1, b1, d1) = (poll.clone(), barrier.clone(), done.clone());
        let starter = std::thread::spawn(move || {
            b1.wait();
            for _ in 0..2000 {
                p1.start();
            }
            d1.store(true, Ordering::SeqCst);
        });
        let (p2, b2) = (poll.clone(), barrier);
        let stopper = std::thread::spawn(move || {
            b2.wait();
            while !done.load(Ordering::SeqCst) {
                p2.stop();
            }
        });
        starter.join().unwrap();
        stopper.join().unwrap();
    }
    poll.stop();
    settle().await;
    poll.start();
    settle().await;
    tokio::time::advance(Duration::from_millis(RUNNING_POLL_INTERVAL_MS)).await;
    settle().await;
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "one tick must probe once; more means a start/stop race orphaned a poller"
    );
    poll.stop();
}

#[tokio::test(start_paused = true)]
async fn the_interval_is_five_seconds_and_does_not_fire_at_start() {
    let r = rig();
    r.current.store(5, Ordering::SeqCst);
    r.poll.start();
    settle().await;
    assert!(r.sent().is_empty());
    tokio::time::advance(Duration::from_millis(RUNNING_POLL_INTERVAL_MS - 1)).await;
    settle().await;
    assert!(r.sent().is_empty());
    tokio::time::advance(Duration::from_millis(1)).await;
    settle().await;
    assert_eq!(r.sent(), vec![s("5", "playing")]);
}

#[tokio::test(start_paused = true)]
async fn a_tick_while_the_probe_is_pending_is_skipped() {
    let host = Arc::new(RecordingHost::new());
    let registry = Registry::new(
        tokio::runtime::Handle::current(),
        host.clone() as Arc<dyn PollHost>,
        Arc::new(ScriptedRunner::default()),
        Arc::new(FakeClock::new(0)),
    );
    let gate = Arc::new(Notify::new());
    let calls = Arc::new(AtomicU32::new(0));
    let (g, c) = (gate.clone(), calls.clone());
    let probe: Probe = Arc::new(move || {
        let (g, c) = (g.clone(), c.clone());
        Box::pin(async move {
            c.fetch_add(1, Ordering::SeqCst);
            g.notified().await;
            9
        })
    });
    let poll = RunningPoll::new(registry, probe);
    let first = {
        let p = poll.clone();
        tokio::spawn(async move { p.poll_once().await })
    };
    settle().await;
    poll.poll_once().await; // skipped, returns at once
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    gate.notify_one();
    first.await.unwrap();
    assert_eq!(poll.last_app_id(), 9);
    // The guard resets: a later poll probes again.
    gate.notify_one();
    poll.poll_once().await;
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

// ---- a stopped run is final (quick 261203-a4n) ----

/// A poll whose n-th probe counts itself, waits on `gate` and then answers `n * 1111`, so each
/// frame names the probe it came from.
struct Gated {
    poll: RunningPoll,
    host: Arc<RecordingHost>,
    registry: Registry,
    gate: Arc<Notify>,
    calls: Arc<AtomicU32>,
}

fn gated_rig() -> Gated {
    let host = Arc::new(RecordingHost::new());
    let clock = Arc::new(FakeClock::new(0));
    let registry = Registry::new(
        tokio::runtime::Handle::current(),
        host.clone() as Arc<dyn PollHost>,
        Arc::new(ScriptedRunner::default()),
        clock.clone(),
    );
    let gate = Arc::new(Notify::new());
    let calls = Arc::new(AtomicU32::new(0));
    let (g, c) = (gate.clone(), calls.clone());
    let probe: Probe = Arc::new(move || {
        let (g, c) = (g.clone(), c.clone());
        Box::pin(async move {
            let n = c.fetch_add(1, Ordering::SeqCst) + 1;
            g.notified().await;
            n * 1111
        })
    });
    Gated {
        poll: RunningPoll::new(registry.clone(), probe),
        host,
        registry,
        gate,
        calls,
    }
}

impl Gated {
    /// Start the poll and run it to its next probe, which parks on the gate. `probes` is how many
    /// probes have begun by then.
    async fn start_and_park(&self, probes: u32) {
        self.poll.start();
        self.park_next(probes).await;
    }

    async fn park_next(&self, probes: u32) {
        settle().await;
        tokio::time::advance(Duration::from_millis(RUNNING_POLL_INTERVAL_MS)).await;
        settle().await;
        assert_eq!(
            self.calls.load(Ordering::SeqCst),
            probes,
            "one probe is waiting on the gate"
        );
    }

    async fn open_gate(&self) {
        self.gate.notify_waiters();
        settle().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_stop_during_the_probe_ends_the_task_and_sends_nothing() {
    let g = gated_rig();
    g.start_and_park(1).await;
    g.poll.stop();
    settle().await;
    assert!(
        !g.registry.is_active(PollKind::Running, "running"),
        "the cancelled task must end at the cancel, not when its probe answers"
    );
    g.open_gate().await;
    assert!(sent_by(&g.host).is_empty());
    assert_eq!(g.poll.last_app_id(), 0);
}

#[tokio::test(start_paused = true)]
async fn exit_does_not_wait_for_a_parked_probe() {
    let g = gated_rig();
    g.start_and_park(1).await;
    let left = g.registry.cancel_all_and_wait(Duration::from_secs(1)).await;
    assert_eq!(left, 0, "no poll may still be running at the deadline");
    g.open_gate().await;
    assert!(sent_by(&g.host).is_empty());
    assert_eq!(g.poll.last_app_id(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_stopped_runs_late_read_never_reaches_the_restarted_run() {
    let g = gated_rig();
    g.start_and_park(1).await;
    // No await between: the old task has seen neither the cancel nor the new run.
    g.poll.stop();
    g.poll.start();
    g.open_gate().await;
    assert!(
        sent_by(&g.host).is_empty(),
        "the stopped run's answer must send nothing"
    );
    assert_eq!(g.poll.last_app_id(), 0);
    // The new run starts from nothing and probes on its own first tick.
    g.park_next(2).await;
    g.open_gate().await;
    assert_eq!(sent_by(&g.host), vec![s("2222", "playing")]);
    assert_eq!(g.poll.last_app_id(), 2222);
    g.poll.stop();
}

/// The machines read the clock between the probe and the state lock; the hook lands the stop (and
/// a start) exactly there. A cancel or generation check made before the lock misses it.
#[tokio::test]
async fn a_stop_between_the_read_and_the_state_write_leaves_the_reset_state() {
    for restart in [false, true] {
        let r = rig();
        r.current.store(7000, Ordering::SeqCst);
        let poll = r.poll.clone();
        r.clock.on_next_read(move || {
            poll.stop();
            if restart {
                poll.start();
            }
        });
        r.poll.poll_once().await;
        assert!(r.sent().is_empty(), "restart={restart}: {:?}", r.sent());
        assert_eq!(r.poll.last_app_id(), 0, "restart={restart}");
        r.poll.stop();
    }
}

/// A host that, while it sends the first frame after `arm`, has another thread call `stop()`, and
/// logs the frames and the stop in the order they happened.
struct StopDuringSend {
    log: Arc<std::sync::Mutex<Vec<String>>>,
    poll: std::sync::Mutex<Option<RunningPoll>>,
    armed: std::sync::atomic::AtomicBool,
    stoppers: std::sync::Mutex<Vec<std::thread::JoinHandle<()>>>,
}

impl StopDuringSend {
    fn new() -> Arc<Self> {
        Arc::new(StopDuringSend {
            log: Arc::default(),
            poll: std::sync::Mutex::new(None),
            armed: std::sync::atomic::AtomicBool::new(false),
            stoppers: std::sync::Mutex::new(vec![]),
        })
    }
    fn arm(&self, poll: &RunningPoll) {
        *self.poll.lock().unwrap() = Some(poll.clone());
        self.armed.store(true, Ordering::SeqCst);
    }
    fn log(&self) -> Vec<String> {
        for t in self.stoppers.lock().unwrap().drain(..) {
            t.join().unwrap();
        }
        self.log.lock().unwrap().clone()
    }
}

impl PollHost for StopDuringSend {
    fn emit_frontend(&self, _channel: &str, args: Vec<serde_json::Value>) {
        if self.armed.swap(false, Ordering::SeqCst) {
            let poll = self.poll.lock().unwrap().clone().unwrap();
            let (log, (tx, rx)) = (self.log.clone(), std::sync::mpsc::channel());
            self.stoppers
                .lock()
                .unwrap()
                .push(std::thread::spawn(move || {
                    poll.stop();
                    log.lock().unwrap().push("stopped".to_string());
                    let _ = tx.send(());
                }));
            // What the wait is for: with the right order the stop is blocked on the state lock
            // until this frame's tick is over, so the wait always runs out and the result does
            // not depend on it. It only gives a wrong order the time to show.
            let _ = rx.recv_timeout(Duration::from_millis(250));
        }
        let (a, st) = (&args[0]["appName"], &args[0]["status"]);
        self.log
            .lock()
            .unwrap()
            .push(format!("{} {}", a.as_str().unwrap(), st.as_str().unwrap()));
    }
    fn notify(&self, _: gamelib_steampoll::host::Notification) {}
    fn bridge_helper_path(&self) -> Option<std::path::PathBuf> {
        None
    }
    fn shell_pid(&self) -> u32 {
        1
    }
}

fn stop_during_send_rig(current: Arc<AtomicU32>) -> (RunningPoll, Arc<StopDuringSend>) {
    let host = StopDuringSend::new();
    let registry = Registry::new(
        tokio::runtime::Handle::current(),
        host.clone() as Arc<dyn PollHost>,
        Arc::new(ScriptedRunner::default()),
        Arc::new(FakeClock::new(0)),
    );
    let probe: Probe = Arc::new(move || {
        let v = current.load(Ordering::SeqCst);
        Box::pin(async move { v })
    });
    (RunningPoll::new(registry, probe), host)
}

#[tokio::test]
async fn no_frame_goes_out_after_stop_has_returned() {
    // A tick that goes from game 1 to game 2 sends done and playing; a stop that lands during the
    // first frame must wait for the second.
    let current = Arc::new(AtomicU32::new(1));
    let (poll, host) = stop_during_send_rig(current.clone());
    poll.poll_once().await;
    current.store(2, Ordering::SeqCst);
    host.arm(&poll);
    poll.poll_once().await;
    assert_eq!(host.log(), ["1 playing", "1 done", "2 playing", "stopped"]);

    // The same for a release that republishes.
    let current = Arc::new(AtomicU32::new(2));
    let (poll, host) = stop_during_send_rig(current);
    let claim = poll.hold(2);
    poll.poll_once().await; // claimed: silent, but the poller reads 2
    host.arm(&poll);
    poll.release(claim, false);
    assert_eq!(host.log(), ["2 playing", "stopped"]);
}

// ---- hold / release (quick 261111-a9g) ----

#[tokio::test]
async fn h1_hold_sends_nothing_while_held_and_last_id_still_tracks() {
    let r = rig();
    let _claim = r.poll.hold(7);
    r.read(7).await;
    assert_eq!(r.poll.last_app_id(), 7);
    r.read(0).await;
    assert!(r.sent().is_empty());
}

#[tokio::test]
async fn h2_release_true_after_the_poller_saw_x_is_silent_then_playing_again() {
    let r = rig();
    let claim = r.poll.hold(7);
    r.read(7).await;
    r.poll.release(claim, true);
    r.read(0).await;
    assert!(r.sent().is_empty());
    r.read(7).await;
    assert_eq!(r.sent(), vec![s("7", "playing")]);
}

#[tokio::test]
async fn h3_release_true_before_the_poller_saw_x_lagging_reads_are_silent() {
    let r = rig();
    let claim = r.poll.hold(7);
    r.poll.release(claim, true);
    r.read(7).await;
    r.read(0).await;
    assert!(r.sent().is_empty());
}

#[tokio::test]
async fn h4_drain_deadline_sends_one_playing_then_done_at_x_to_zero() {
    let r = rig();
    let claim = r.poll.hold(7);
    r.read(7).await;
    r.poll.release(claim, true);
    r.clock.advance(RUNNING_DRAIN_MS - 1);
    r.read(7).await;
    assert!(r.sent().is_empty());
    r.clock.advance(1);
    r.read(7).await;
    assert_eq!(r.sent(), vec![s("7", "playing")]);
    r.read(7).await;
    assert_eq!(r.sent().len(), 1);
    r.read(0).await;
    assert_eq!(r.sent(), vec![s("7", "playing"), s("7", "done")]);
}

#[tokio::test]
async fn h5_release_false_sends_playing_now_when_the_poller_already_reads_x() {
    let r = rig();
    let claim = r.poll.hold(7);
    r.read(7).await;
    r.poll.release(claim, false);
    assert_eq!(r.sent(), vec![s("7", "playing")]);
    // A second release is a no-op.
    r.poll.release(claim, false);
    assert_eq!(r.sent().len(), 1);

    let r = rig();
    let claim = r.poll.hold(7);
    r.poll.release(claim, false);
    assert!(r.sent().is_empty());
    r.read(7).await;
    assert_eq!(r.sent(), vec![s("7", "playing")]);
}

#[tokio::test]
async fn h6_a_second_hold_replaces_the_claim_and_a_stale_release_is_a_noop() {
    let r = rig();
    let stale = r.poll.hold(7);
    let fresh = r.poll.hold(7);
    r.read(7).await;
    r.poll.release(stale, false);
    assert!(
        r.sent().is_empty(),
        "the stale release must not drop the new claim"
    );
    r.read(0).await;
    assert!(r.sent().is_empty());
    r.poll.release(fresh, false);
    // stop() clears claims
    let r = rig();
    let _c = r.poll.hold(7);
    r.poll.stop();
    r.read(7).await;
    assert_eq!(r.sent(), vec![s("7", "playing")]);
}

#[tokio::test]
async fn release_true_twice_does_not_extend_the_drain() {
    let r = rig();
    let claim = r.poll.hold(7);
    r.read(7).await;
    r.poll.release(claim, true);
    r.clock.advance(RUNNING_DRAIN_MS - 1000);
    r.poll.release(claim, true);
    r.clock.advance(1000);
    r.read(7).await;
    assert_eq!(r.sent(), vec![s("7", "playing")]);
}

// ---- coexistence, the poller's side (C1, C2, C7) ----

#[tokio::test]
async fn c1_poller_first_one_playing_and_one_done_for_a_launch() {
    let r = rig();
    r.read(0).await;
    r.read(7).await;
    r.read(7).await;
    r.read(0).await;
    r.read(0).await;
    assert_eq!(r.sent(), vec![s("7", "playing"), s("7", "done")]);
}

#[tokio::test]
async fn c2_watch_first_the_watch_owns_the_frames_and_the_poller_adds_none() {
    // The watch (TS) sends its own playing/done; the claim keeps the poller out of the way.
    let r = rig();
    let claim = r.poll.hold(7);
    r.read(7).await;
    r.read(0).await;
    r.poll.release(claim, true);
    r.read(0).await;
    assert!(r.sent().is_empty());
}

#[tokio::test]
async fn c7_self_heal_a_premature_watch_done_is_repaired_after_the_drain() {
    let r = rig();
    let claim = r.poll.hold(7);
    r.read(7).await;
    r.poll.release(claim, true); // the watch sent a (premature) done
    r.clock.advance(RUNNING_DRAIN_MS);
    r.read(7).await;
    assert_eq!(r.sent(), vec![s("7", "playing")]);
}
