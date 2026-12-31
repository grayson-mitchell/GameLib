//! The read-only watch of the updates the Steam client runs by itself (quick 261231-gjo): the
//! decision table, and the loop over a temporary Steam folder in paused time. Nothing here reads a
//! real Steam folder or starts a process.

use gamelib_core::shutdown::Shutdown;
use gamelib_steamfiles::acf::{write_app_manifest, AppManifestParams};
use gamelib_steampoll::client_updates::{
    decide, ClientUpdates, Decision, End, Facts, Manifest, Row, Steam, SteamRoot,
    CLIENT_UPDATES_POLL_KEY,
};
use gamelib_steampoll::constants::{
    CLIENT_UPDATES_SETTLE_TICKS, CLIENT_UPDATES_TICK_MS, CLIENT_UPDATES_UNKNOWN_TICKS,
};
use gamelib_steampoll::events::StateEvent;
use gamelib_steampoll::host::{BoxFuture, Clock, ProcessRunner, RunOutput, StreamingChild};
use gamelib_steampoll::monitor::{DownloadMonitor, DownloadReading};
use gamelib_steampoll::profile::Platform;
use gamelib_steampoll::registry::{PollKind, Registry};
use gamelib_steampoll::testing::{
    FakeClock, RecordingHost, RecordingSink, ScriptedRunner, StreamRecord,
};
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

const PGREP: &str = "/usr/bin/pgrep -x steam_osx";
const CHANNEL: &str = "steamClientUpdates";
const REGISTRANT: &str = "steam-client-updates";
const APP: &str = "43160";
const OTHER: &str = "238320";
const SESSION: &str = "[x] Client version: 1792618285\r\n";

fn started(app: &str, done: u64, total: u64) -> String {
    format!("[x] AppID {app} update started : download {done}/{total}, store 0/0 \r\n")
}

fn paused(app: &str) -> String {
    format!(
        "[x] AppID {app} update canceled : Disabled (Suspended)\r\n\
         [x] AppID {app} App update changed : None\r\n"
    )
}

fn finished(app: &str) -> String {
    format!("[x] AppID {app} finished update\r\n")
}

fn pgrep(code: Option<i32>, stdout: &str) -> RunOutput {
    RunOutput {
        code,
        stdout: stdout.into(),
        stderr: String::new(),
    }
}

/// The scripted runner, with a pid probe that can be parked and streaming children that stay alive.
#[derive(Default)]
struct Runner {
    scripted: ScriptedRunner,
    park: AtomicBool,
    spawned: Mutex<Vec<String>>,
    children: Mutex<Vec<(mpsc::Sender<String>, CancellationToken)>>,
}

impl ProcessRunner for Runner {
    fn run(&self, program: &str, argv: Vec<String>, timeout: Duration) -> BoxFuture<RunOutput> {
        let answer = self.scripted.run(program, argv, timeout);
        if self.park.load(Ordering::SeqCst) {
            return Box::pin(std::future::pending());
        }
        answer
    }

    fn spawn_streaming(
        &self,
        program: &str,
        _argv: Vec<String>,
    ) -> std::io::Result<StreamingChild> {
        self.spawned.lock().unwrap().push(program.to_string());
        let (tx, rx) = mpsc::channel(8);
        let kill = CancellationToken::new();
        self.children.lock().unwrap().push((tx, kill.clone()));
        Ok(StreamingChild { lines: rx, kill })
    }
}

impl Runner {
    fn calls(&self) -> usize {
        self.scripted.calls().len()
    }
}

struct Fx {
    _dir: tempfile::TempDir,
    steam: PathBuf,
    host: Arc<RecordingHost>,
    sink: Arc<RecordingSink>,
    runner: Arc<Runner>,
    monitor: Arc<DownloadMonitor>,
    registry: Registry,
    shutdown: Shutdown,
    root: Arc<Mutex<String>>,
    watch: ClientUpdates,
}

/// A Steam folder whose library list names itself, with an empty `steamapps` and `logs`.
fn steam_folder(at: &Path) {
    std::fs::create_dir_all(at.join("steamapps")).unwrap();
    std::fs::create_dir_all(at.join("logs")).unwrap();
    std::fs::write(
        at.join("steamapps").join("libraryfolders.vdf"),
        format!(
            "\"libraryfolders\"\n{{\n\"0\"\n{{\n\"path\" \"{}\"\n}}\n}}\n",
            at.display().to_string().replace('\\', "\\\\")
        ),
    )
    .unwrap();
}

fn fx() -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let steam = dir.path().join("steam");
    steam_folder(&steam);
    let host = Arc::new(RecordingHost::new());
    let sink = Arc::new(RecordingSink::new(&host));
    let runner = Arc::new(Runner::default());
    runner.scripted.on(PGREP, vec![pgrep(Some(0), "500\n")]);
    let clock: Arc<dyn Clock> = Arc::new(FakeClock::new(0));
    let registry = Registry::new(
        tokio::runtime::Handle::current(),
        host.clone(),
        runner.clone(),
        clock.clone(),
    );
    let monitor = Arc::new(DownloadMonitor::with_platform(
        host.clone(),
        runner.clone(),
        clock,
        true,
    ));
    let shutdown = Shutdown::new();
    let root = Arc::new(Mutex::new(steam.to_string_lossy().into_owned()));
    let read_root = root.clone();
    let answer: SteamRoot = Arc::new(move || read_root.lock().unwrap().clone());
    let watch = ClientUpdates::new(
        registry.clone(),
        sink.clone(),
        monitor.clone(),
        Platform::Darwin,
        answer,
        shutdown.clone(),
    );
    Fx {
        _dir: dir,
        steam,
        host,
        sink,
        runner,
        monitor,
        registry,
        shutdown,
        root,
        watch,
    }
}

impl Fx {
    fn log_path(&self) -> PathBuf {
        self.steam.join("logs").join("content_log.txt")
    }

    fn log(&self, text: &str) {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.log_path())
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }

    /// Writes the manifest of `app`: build 7 and 9000 bytes unless said otherwise.
    fn manifest_of(&self, app: &str, flags: &str, buildid: &str, size: &str, downloaded: u64) {
        let path = write_app_manifest(
            &self.steam.join("steamapps"),
            &AppManifestParams {
                app_id: app.into(),
                installdir: "Game".into(),
                name: "Game".into(),
                size_on_disk: size.into(),
                buildid: Some(buildid.into()),
                last_owner: None,
                state_flags: Some(flags.into()),
                bytes: None,
                beta_key: None,
                installed_depots: vec![],
            },
            1,
        )
        .unwrap();
        let text = std::fs::read_to_string(&path).unwrap().replace(
            "\"BytesDownloaded\"\t\t\"0\"",
            &format!("\"BytesDownloaded\"\t\t\"{downloaded}\""),
        );
        std::fs::write(path, text).unwrap();
    }

    fn manifest(&self, app: &str, flags: &str) {
        self.manifest_of(app, flags, "7", "9000", 0);
    }

    /// An installed native game whose update Steam is running.
    fn updating(&self, app: &str) {
        self.sink.set_native_installed(app, true);
        self.manifest(app, "1030");
        self.log(&started(app, 0, 1000));
    }

    async fn start(&self) {
        self.watch.start();
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    /// Exactly one check of the loop.
    async fn check(&self) {
        tokio::time::sleep(Duration::from_millis(CLIENT_UPDATES_TICK_MS)).await;
    }

    async fn checks(&self, n: u32) {
        for _ in 0..n {
            self.check().await;
        }
    }

    fn snapshots(&self) -> Vec<Value> {
        self.host
            .records()
            .into_iter()
            .filter_map(|r| match r {
                StreamRecord::Frontend { channel, args } if channel == CHANNEL => {
                    assert_eq!(args.len(), 1);
                    Some(args[0].clone())
                }
                _ => None,
            })
            .collect()
    }

    /// The app ids of the last snapshot.
    fn listed(&self) -> Vec<String> {
        self.snapshots().last().map(ids).unwrap_or_default()
    }

    fn row(&self, app: &str) -> Value {
        let last = self.snapshots().pop().expect("a snapshot");
        let rows = last["updates"].as_array().unwrap().clone();
        rows.into_iter()
            .find(|r| r["appName"] == app)
            .expect("a row for the app")
    }

    fn state_events(&self) -> Vec<StateEvent> {
        self.host
            .records()
            .into_iter()
            .filter_map(|r| match r {
                StreamRecord::State(event) => Some(event),
                _ => None,
            })
            .collect()
    }

    /// Every finished app id any snapshot carried.
    fn finished(&self) -> Vec<Value> {
        self.snapshots()
            .iter()
            .flat_map(|s| s["finished"].as_array().unwrap().clone())
            .collect()
    }
}

fn ids(snapshot: &Value) -> Vec<String> {
    snapshot["updates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["appName"].as_str().unwrap().to_string())
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The decision
// ---------------------------------------------------------------------------------------------

fn all_true() -> Facts {
    Facts {
        busy: false,
        installed: true,
        log_running: true,
        manifest: Manifest::Running,
        steam: Steam::Running,
    }
}

#[test]
fn a_row_starts_only_when_every_fact_says_so() {
    assert_eq!(decide(None, &all_true()), Decision::Start);
    for facts in [
        Facts {
            busy: true,
            ..all_true()
        },
        Facts {
            installed: false,
            ..all_true()
        },
        Facts {
            log_running: false,
            ..all_true()
        },
        Facts {
            manifest: Manifest::Settled,
            ..all_true()
        },
        Facts {
            manifest: Manifest::Other,
            ..all_true()
        },
        Facts {
            steam: Steam::NotRunning,
            ..all_true()
        },
        Facts {
            steam: Steam::Unknown,
            ..all_true()
        },
    ] {
        assert_eq!(decide(None, &facts), Decision::Nothing, "{facts:?}");
    }
}

#[test]
fn a_row_ends_or_finishes_by_the_first_rule_that_fits() {
    let row = Some(Row::default());
    // Every later rule would also fit: the order is what is tested.
    let worst = Facts {
        busy: true,
        installed: false,
        log_running: false,
        manifest: Manifest::Settled,
        steam: Steam::NotRunning,
    };
    assert_eq!(decide(row, &worst), Decision::End(End::TakenOver));
    let facts = Facts {
        busy: false,
        ..worst
    };
    assert_eq!(decide(row, &facts), Decision::End(End::NotInstalled));
    let facts = Facts {
        installed: true,
        ..facts
    };
    assert_eq!(decide(row, &facts), Decision::Finish);
    let facts = Facts {
        manifest: Manifest::Running,
        log_running: true,
        ..facts
    };
    assert_eq!(decide(row, &facts), Decision::End(End::SteamGone));
    assert_eq!(decide(row, &all_true()), Decision::Keep(Row::default()));
}

#[test]
fn an_unknown_steam_ends_a_row_at_the_twelfth_check_in_a_row() {
    assert_eq!(CLIENT_UPDATES_UNKNOWN_TICKS, 12);
    let unknown = Facts {
        steam: Steam::Unknown,
        ..all_true()
    };
    let mut row = Row::default();
    for check in 1..CLIENT_UPDATES_UNKNOWN_TICKS {
        match decide(Some(row), &unknown) {
            Decision::Keep(next) => row = next,
            other => panic!("check {check}: {other:?}"),
        }
    }
    assert_eq!(
        decide(Some(row), &unknown),
        Decision::End(End::SteamUnknown)
    );
    // One answer in between starts the count again.
    assert_eq!(
        decide(Some(row), &all_true()),
        Decision::Keep(Row::default())
    );
}

#[test]
fn a_row_that_stopped_running_is_kept_for_two_more_checks() {
    assert_eq!(CLIENT_UPDATES_SETTLE_TICKS, 2);
    for stopped in [
        Facts {
            log_running: false,
            ..all_true()
        },
        Facts {
            manifest: Manifest::Other,
            ..all_true()
        },
    ] {
        let mut row = Row::default();
        for check in 1..=CLIENT_UPDATES_SETTLE_TICKS {
            match decide(Some(row), &stopped) {
                Decision::Keep(next) => row = next,
                other => panic!("check {check}: {other:?}"),
            }
        }
        assert_eq!(decide(Some(row), &stopped), Decision::End(End::Stopped));
        assert_eq!(
            decide(Some(row), &all_true()),
            Decision::Keep(Row::default())
        );
    }
}

// ---------------------------------------------------------------------------------------------
// The loop
// ---------------------------------------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_running_update_is_a_row_at_the_next_check_with_the_monitors_figures() {
    let f = fx();
    f.log(SESSION);
    f.start().await;
    f.updating(APP);
    f.check().await;
    assert_eq!(f.listed(), [APP]);
    assert_eq!(
        f.row(APP),
        json!({"appName": APP, "percent": 0, "bytes": "0 B"})
    );
    f.monitor.inject_reading(
        APP,
        Some(DownloadReading {
            bytes_done: 512.0,
            bytes_total: 1024.0,
            speed_bytes_per_sec: None,
            percent: None,
        }),
    );
    f.check().await;
    // The log's start line gave 1000, the reading 1024: the reading wins.
    assert_eq!(
        f.row(APP),
        json!({"appName": APP, "percent": 50, "bytes": "512 B"})
    );
    assert_eq!(f.snapshots().len(), 2);
    assert_eq!(f.snapshots()[1]["finished"], json!([]));
    assert_eq!(f.runner.spawned.lock().unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_manifest_at_1030_without_a_start_since_steam_started_is_no_row() {
    let f = fx();
    f.log(&(started(APP, 0, 1000) + SESSION));
    f.sink.set_native_installed(APP, true);
    f.manifest(APP, "1030");
    f.start().await;
    f.checks(3).await;
    assert!(f.snapshots().is_empty());
    assert_eq!(f.runner.calls(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_pending_manifest_starts_no_row() {
    let f = fx();
    f.sink.set_native_installed(APP, true);
    f.sink.set_native_installed(OTHER, true);
    f.manifest(APP, "6");
    f.manifest(OTHER, "6");
    // One has an old log, one none at all.
    f.log(&(SESSION.to_string() + &started(APP, 0, 1000)));
    f.start().await;
    f.checks(3).await;
    assert!(f.snapshots().is_empty());
    assert_eq!(f.runner.calls(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_pause_removes_the_row_and_a_resume_brings_it_back() {
    let f = fx();
    f.updating(APP);
    f.start().await;
    f.check().await;
    f.log(&paused(APP));
    f.checks(CLIENT_UPDATES_SETTLE_TICKS).await;
    assert_eq!(f.listed(), [APP]);
    f.check().await;
    assert_eq!(f.snapshots().last().unwrap()["updates"], json!([]));
    assert!(f.finished().is_empty());
    assert!(f.state_events().is_empty());
    assert!(!f.monitor.is_live(APP));
    f.log(&started(APP, 500, 1000));
    f.check().await;
    assert_eq!(f.listed(), [APP]);
    assert_eq!(f.row(APP)["percent"], 50);
}

#[tokio::test(start_paused = true)]
async fn a_finished_update_is_applied_and_then_named_as_finished() {
    let f = fx();
    f.updating(APP);
    f.start().await;
    f.check().await;
    // The log first, the manifest one check later, as Steam writes them.
    f.log(&finished(APP));
    f.check().await;
    assert!(f.state_events().is_empty());
    assert_eq!(f.listed(), [APP]);
    f.manifest_of(APP, "4", "8", "12000", 0);
    f.check().await;

    let records = f.host.records();
    let tail = &records[records.len() - 3..];
    assert_eq!(
        tail[0],
        StreamRecord::State(StateEvent::Installed {
            app_id: APP.into(),
            source: "native".into(),
            install_path: f
                .steam
                .join("steamapps")
                .join("common")
                .join("Game")
                .to_string_lossy()
                .into_owned(),
            size_on_disk: "12000".into(),
            buildid: Some("8".into()),
        })
    );
    assert_eq!(
        tail[1],
        StreamRecord::State(StateEvent::UpdateDone {
            app_id: APP.into(),
            completed: true,
        })
    );
    assert_eq!(
        tail[2],
        StreamRecord::Frontend {
            channel: CHANNEL.into(),
            args: vec![json!({"updates": [], "finished": [APP]})],
        }
    );
    let sent = f.snapshots().len();
    f.checks(3).await;
    assert_eq!(f.snapshots().len(), sent);
}

#[tokio::test(start_paused = true)]
async fn steam_quitting_takes_the_rows_at_once_and_stops_the_probes() {
    let f = fx();
    f.updating(APP);
    f.start().await;
    f.check().await;
    f.runner.scripted.on(PGREP, vec![pgrep(Some(1), "")]);
    f.check().await;
    assert_eq!(
        f.snapshots().last().unwrap(),
        &json!({"updates": [], "finished": []})
    );
    assert!(!f.monitor.is_live(APP));
    let (sent, calls) = (f.snapshots().len(), f.runner.calls());
    f.checks(5).await;
    assert_eq!(f.snapshots().len(), sent);
    assert_eq!(f.runner.calls(), calls);
    // Unrelated lines do not start the probes again; a start line does.
    f.log("[x] AppID 43160 scheduler update : nothing\r\n");
    f.check().await;
    assert_eq!(f.runner.calls(), calls);
    f.log(&started(APP, 0, 1000));
    f.check().await;
    assert_eq!(f.runner.calls(), calls + 1);
    assert_eq!(f.snapshots().len(), sent);
}

#[tokio::test(start_paused = true)]
async fn a_failing_probe_keeps_a_row_for_a_while_and_starts_none() {
    let f = fx();
    f.updating(APP);
    f.start().await;
    f.check().await;
    f.runner.scripted.on(PGREP, vec![pgrep(None, "")]);
    f.updating(OTHER);
    f.checks(CLIENT_UPDATES_UNKNOWN_TICKS - 1).await;
    assert_eq!(f.listed(), [APP]);
    f.check().await;
    assert_eq!(f.snapshots().last().unwrap()["updates"], json!([]));
    assert!(f.finished().is_empty());
}

#[tokio::test(start_paused = true)]
async fn an_app_gamelib_is_busy_with_is_never_watched() {
    for kind in [
        "install poll",
        "uninstall poll",
        "native install",
        "foreign",
    ] {
        let f = fx();
        f.updating(APP);
        f.updating(OTHER);
        f.start().await;
        f.check().await;
        assert_eq!(f.listed().len(), 2, "{kind}");
        let guard = match kind {
            "install poll" => Some(f.registry.register(PollKind::Install, APP)),
            "uninstall poll" => Some(f.registry.register(PollKind::Uninstall, APP)),
            "native install" => {
                f.sink.set_native_in_flight(APP, true);
                None
            }
            _ => {
                f.sink.set_native_installed(APP, false);
                None
            }
        };
        f.check().await;
        assert_eq!(f.listed(), [OTHER], "{kind}");
        assert!(!f.monitor.is_live(APP), "{kind}");
        f.checks(3).await;
        assert_eq!(f.listed(), [OTHER], "{kind}");
        assert!(f.finished().is_empty(), "{kind}");
        assert!(f.state_events().is_empty(), "{kind}");
        drop(guard);
        assert_eq!(
            f.registry.cancel_all_and_wait(Duration::from_secs(1)).await,
            0
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_first_install_is_no_row_and_no_process() {
    let f = fx();
    f.manifest(APP, "1026");
    f.log(&started(APP, 0, 1000));
    f.start().await;
    f.checks(3).await;
    assert!(f.snapshots().is_empty());
    assert_eq!(f.runner.calls(), 0);
}

#[tokio::test(start_paused = true)]
async fn two_updates_are_two_rows_with_the_manifests_and_the_logs_figures() {
    let f = fx();
    f.updating(APP);
    f.sink.set_native_installed(OTHER, true);
    // The manifest is further than the log's start line.
    f.manifest_of(OTHER, "1030", "7", "9000", 1536);
    f.log(&started(OTHER, 1024, 2048));
    f.start().await;
    f.check().await;
    assert_eq!(f.listed(), [OTHER, APP]);
    assert_eq!(
        f.row(OTHER),
        json!({"appName": OTHER, "percent": 75, "bytes": "1.5 KiB"})
    );
    assert_eq!(
        f.row(APP),
        json!({"appName": APP, "percent": 0, "bytes": "0 B"})
    );
}

#[tokio::test(start_paused = true)]
async fn the_percent_does_not_go_back_and_stays_below_100() {
    let f = fx();
    f.updating(APP);
    f.start().await;
    let reading = |done: f64, total: f64| {
        Some(DownloadReading {
            bytes_done: done,
            bytes_total: total,
            speed_bytes_per_sec: None,
            percent: None,
        })
    };
    f.monitor.inject_reading(APP, reading(600.0, 1000.0));
    f.check().await;
    assert_eq!(f.row(APP)["percent"], 60);
    f.monitor.inject_reading(APP, reading(100.0, 1000.0));
    f.check().await;
    assert_eq!(f.row(APP)["percent"], 60);
    f.monitor.inject_reading(APP, reading(5000.0, 1000.0));
    f.check().await;
    assert_eq!(f.row(APP)["percent"], 99);
    // Another total is another download.
    f.monitor.inject_reading(APP, reading(100.0, 2000.0));
    f.check().await;
    assert_eq!(f.row(APP)["percent"], 5);
}

#[tokio::test(start_paused = true)]
async fn the_percent_counts_reused_content_with_and_without_a_reading() {
    let f = fx();
    f.updating(APP);
    f.log(&format!(
        "[2026-12-31 12:57:10] AppID {APP} update started : download 0/1000, store 0/0, reuse 0/700, delta 0/0, stage 0/1000 \r\n"
    ));
    f.start().await;
    f.check().await;
    assert_eq!(f.row(APP)["percent"], 70);
    f.monitor.inject_reading(
        APP,
        Some(DownloadReading {
            bytes_done: 500.0,
            bytes_total: 1000.0,
            speed_bytes_per_sec: None,
            percent: Some(85.0),
        }),
    );
    f.check().await;
    assert_eq!(f.row(APP)["percent"], 85);
    assert_eq!(f.row(APP)["bytes"], "500 B");
}

#[tokio::test(start_paused = true)]
async fn an_unknown_total_leaves_the_bytes_out() {
    let f = fx();
    f.sink.set_native_installed(APP, true);
    f.manifest(APP, "1030");
    f.log(&started(APP, 0, 0));
    f.start().await;
    f.check().await;
    assert_eq!(f.row(APP), json!({"appName": APP, "percent": 0}));
}

#[tokio::test(start_paused = true)]
async fn a_cut_line_is_read_whole_and_a_shorter_log_from_its_start() {
    let f = fx();
    f.sink.set_native_installed(APP, true);
    f.sink.set_native_installed(OTHER, true);
    f.manifest(APP, "1030");
    f.manifest(OTHER, "1030");
    f.start().await;
    // No log: no row.
    f.checks(2).await;
    assert!(f.snapshots().is_empty());

    let line = started(APP, 0, 1000);
    let (head, rest) = line.split_at(20);
    f.log(&("[x] a long enough line that the next log is shorter than this one\r\n".repeat(4)));
    f.log(head);
    f.check().await;
    assert!(f.snapshots().is_empty());
    f.log(rest);
    f.check().await;
    assert_eq!(f.listed(), [APP]);

    // A cut tail of the old log must not be glued to the new one.
    // Glued to the new start line it would read as a Steam start and clear every update.
    f.log("[x] Client version: 1");
    f.check().await;
    std::fs::write(f.log_path(), started(OTHER, 0, 1000)).unwrap();
    f.check().await;
    assert_eq!(f.listed(), [OTHER, APP]);
}

#[tokio::test(start_paused = true)]
async fn a_quiet_log_starts_no_process() {
    let f = fx();
    f.sink.set_native_installed(APP, true);
    f.manifest(APP, "1030");
    f.log(SESSION);
    f.start().await;
    f.checks(100).await;
    assert_eq!(f.runner.calls(), 0);
    assert!(f.runner.spawned.lock().unwrap().is_empty());
    assert!(f.host.records().is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_watch_only_reads() {
    let f = fx();
    f.updating(APP);
    f.start().await;
    f.check().await;
    f.log(&finished(APP));
    f.manifest_of(APP, "4", "8", "9000", 0);
    f.check().await;
    f.updating(OTHER);
    f.check().await;
    f.runner.scripted.on(PGREP, vec![pgrep(Some(1), "")]);
    f.check().await;
    for record in f.host.records() {
        match record {
            StreamRecord::Frontend { channel, .. } => assert_eq!(channel, CHANNEL),
            StreamRecord::Notify { title, .. } => panic!("a notification: {title}"),
            StreamRecord::State(event) => {
                assert!(matches!(event.kind(), "installed" | "updateDone"))
            }
        }
    }
    assert!(f.sink.statuses().is_empty());
    assert!(f.runner.calls() > 0);
    assert!(f.runner.scripted.calls().iter().all(|call| call == PGREP));
    let spawned = f.runner.spawned.lock().unwrap().clone();
    assert!(!spawned.is_empty());
    assert!(spawned.iter().all(|program| program == "/bin/sh"));
}

#[tokio::test(start_paused = true)]
async fn an_app_id_of_more_than_ten_digits_is_ignored() {
    let long = "12345678901";
    let f = fx();
    f.updating(long);
    f.start().await;
    f.checks(3).await;
    assert!(f.snapshots().is_empty());
    assert_eq!(f.runner.calls(), 0);
}

#[tokio::test(start_paused = true)]
async fn another_steam_root_drops_the_rows_and_starts_the_log_afresh() {
    let f = fx();
    f.updating(APP);
    f.start().await;
    f.check().await;
    let other = f.steam.parent().unwrap().join("other");
    steam_folder(&other);
    *f.root.lock().unwrap() = other.to_string_lossy().into_owned();
    f.check().await;
    assert_eq!(
        f.snapshots().last().unwrap(),
        &json!({"updates": [], "finished": []})
    );
    assert!(!f.monitor.is_live(APP));
    assert!(f.state_events().is_empty());
}

#[tokio::test(start_paused = true)]
async fn start_twice_is_one_task() {
    let f = fx();
    f.updating(APP);
    f.watch.start();
    f.start().await;
    f.watch.start();
    f.check().await;
    assert_eq!(f.snapshots().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn shutdown_ends_a_check_parked_in_the_pid_probe() {
    let f = fx();
    f.updating(APP);
    f.start().await;
    f.check().await;
    assert!(f.monitor.is_live(APP));
    assert!(f.shutdown.held().is_empty(), "no registrant between checks");
    f.runner.park.store(true, Ordering::SeqCst);
    f.check().await;
    assert_eq!(f.shutdown.held(), [REGISTRANT]);
    assert_eq!(
        f.registry.cancel_all_and_wait(Duration::from_secs(1)).await,
        0
    );
    assert!(f.shutdown.held().is_empty());
    assert!(!f.monitor.is_live(APP));
    assert!(f.runner.children.lock().unwrap()[0].1.is_cancelled());
}

#[tokio::test(start_paused = true)]
async fn a_cancelled_shutdown_token_ends_the_loop() {
    let f = fx();
    f.updating(APP);
    f.start().await;
    f.check().await;
    assert!(f
        .registry
        .is_active(PollKind::ClientUpdates, CLIENT_UPDATES_POLL_KEY));
    // Nothing is held between checks, so this returns at once.
    assert!(f.shutdown.drain(Duration::ZERO).is_empty());
    let (sent, calls) = (f.snapshots().len(), f.runner.calls());
    f.checks(3).await;
    assert!(!f
        .registry
        .is_active(PollKind::ClientUpdates, CLIENT_UPDATES_POLL_KEY));
    assert!(!f.monitor.is_live(APP));
    f.watch.check_once().await;
    assert_eq!(f.snapshots().len(), sent);
    assert_eq!(f.runner.calls(), calls);
}
