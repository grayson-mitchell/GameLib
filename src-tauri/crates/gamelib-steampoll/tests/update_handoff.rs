//! G-90.2-2-HANDOFF (90.2-36): an update handed to Mac Steam always ends its `updating` status, and the
//! poll claims "finished" only when the ACF shows the target build or a changed build.
//!
//! The pure tests drive `update_step` (what the no-activity end decides); the loop tests run the real
//! poll over a temp steamapps root under paused time and count what reaches the renderer through the
//! sink's run ledger.

use gamelib_steamfiles::acf::{write_app_manifest, AppManifestParams};
use gamelib_steampoll::acf_state::{AcfSource, AcfUpdateFields, PollRoots};
use gamelib_steampoll::constants::{
    MAX_TICKS, STEAM_REQUEST_NO_ACTIVITY_TICKS, STEAM_UPDATE_ABANDONED_TICKS,
};
use gamelib_steampoll::effects::{Continuation, Effect};
use gamelib_steampoll::events::StateEvent;
use gamelib_steampoll::host::{ApplyOutcome, BoxFuture, PollRun, StateSink};
use gamelib_steampoll::install_loop::{
    AwaitingUpdateOpt, InstallPolls, PollOptions, StartInstallArgs,
};
use gamelib_steampoll::monitor::DownloadMonitor;
use gamelib_steampoll::profile::Platform;
use gamelib_steampoll::registry::{PollKind, Registry};
use gamelib_steampoll::testing::{
    FakeClock, RecordingHost, RecordingSink, ScriptedRunner, StreamRecord,
};
use gamelib_steampoll::update::{update_step, AwaitingUpdate, UpdateObservation, UpdateStep};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;

const APP: &str = "264160";

// ---- the pure step ----------------------------------------------------------------------------

fn fields(flags: u32, buildid: &str, target: Option<&str>) -> AcfUpdateFields {
    AcfUpdateFields {
        steamapps_dir: "/s".into(),
        buildid: buildid.into(),
        target_build_id: target.map(str::to_string),
        state_flags: flags,
        bytes_to_download: 0,
        bytes_downloaded: 0,
        bytes_to_stage: 0,
        scheduled_auto_update: 0,
        beta_key: None,
    }
}

fn step(a: &mut AwaitingUpdate, ticks: u32, f: AcfUpdateFields) -> UpdateStep {
    update_step(
        a,
        ticks,
        AcfSource::Native,
        APP,
        &UpdateObservation {
            fields: Some(f),
            monitor: None,
            install_app_outcome: None,
            is_mac: true,
            windows_live: false,
        },
    )
}

fn done_count(effects: &[Effect]) -> usize {
    effects
        .iter()
        .filter(|e| {
            matches!(e, Effect::Frontend { channel, args }
                if channel == "gameStatusUpdate" && args[0]["status"] == "done")
        })
        .count()
}

fn log_lines(effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Log { message, .. } => Some(message.clone()),
            _ => None,
        })
        .collect()
}

fn update_done(effects: &[Effect]) -> Option<(bool, Continuation)> {
    effects.iter().find_map(|e| match e {
        Effect::Transition {
            event: StateEvent::UpdateDone { completed, .. },
            then,
        } => Some((*completed, then.clone())),
        _ => None,
    })
}

#[test]
fn handoff_steam_never_starts_ends_done_with_the_badge_kept() {
    // The hand-off only opened steam://nav/games/details/{appId}: the ACF stays at the starting build
    // with a newer target known from PICS, nothing pending, no activity.
    let mut a = AwaitingUpdate::new("100", Some("200"), 0);
    for t in 1..STEAM_REQUEST_NO_ACTIVITY_TICKS {
        let s = step(&mut a, t, fields(4, "100", None));
        assert!(!s.stop, "tick {t} must not end the poll yet");
    }
    let s = step(
        &mut a,
        STEAM_REQUEST_NO_ACTIVITY_TICKS,
        fields(4, "100", None),
    );
    assert!(s.stop);
    assert_eq!(done_count(&s.effects), 1, "one `done`, no more");
    let (completed, then) =
        update_done(&s.effects).expect("updateDone is sent so the state is re-read");
    assert!(
        !completed,
        "the badge stays: the ACF never reached the target"
    );
    assert_eq!(then, Continuation::None);
    let logs = log_lines(&s.effects);
    assert!(
        logs.iter()
            .any(|l| l.contains("did not start the update of appId 264160")),
        "the log says Steam did not start the update: {logs:?}"
    );
    assert!(!logs.iter().any(|l| l.contains("finished")));
    assert!(!s.effects.iter().any(|e| matches!(e, Effect::Notify(_))));
}

#[test]
fn handoff_steam_completes_ends_done_and_clears() {
    let mut a = AwaitingUpdate::new("100", Some("200"), 0);
    // Steam runs the update, then settles at the target build, fully installed.
    let s = step(&mut a, 2, fields(0x106, "100", Some("200")));
    assert!(!s.stop);
    let s = step(&mut a, 9, fields(4, "200", Some("200")));
    assert!(s.stop);
    let (completed, then) = update_done(&s.effects).expect("updateDone");
    assert!(
        completed,
        "the ACF is at the target build: the badge clears"
    );
    assert_eq!(
        then,
        Continuation::UpdateDone {
            app_id: APP.into(),
            completed: true
        }
    );
    assert!(log_lines(&s.effects)
        .iter()
        .any(|l| l.contains("update of appId 264160 finished (build 200)")));
}

#[test]
fn handoff_no_target_and_no_change_does_not_claim_finished() {
    // PICS had no target and the ACF never changed: nothing shows the update ran.
    let mut a = AwaitingUpdate::new("777", None, 0);
    let s = step(
        &mut a,
        STEAM_REQUEST_NO_ACTIVITY_TICKS,
        fields(4, "777", None),
    );
    assert!(s.stop);
    let (completed, then) = update_done(&s.effects).expect("updateDone");
    assert!(!completed, "an unchanged build is not a finished update");
    assert_eq!(then, Continuation::None);
    assert_eq!(done_count(&s.effects), 1);
    let logs = log_lines(&s.effects);
    assert!(
        !logs.iter().any(|l| l.contains("finished (build")),
        "no `finished (build` line: {logs:?}"
    );
    assert!(logs.iter().any(|l| l.contains("did not start the update")));
}

// ---- the loop ---------------------------------------------------------------------------------

/// A sink that can be told to die in `apply`, to prove a poll that panics still ends its status.
struct ProbeSink {
    inner: Arc<RecordingSink>,
    panic_on_update_done: AtomicBool,
}

impl StateSink for ProbeSink {
    fn apply(&self, ev: StateEvent) -> BoxFuture<ApplyOutcome> {
        if self.panic_on_update_done.load(Ordering::SeqCst) && ev.kind() == "updateDone" {
            panic!("the owner died applying updateDone");
        }
        self.inner.apply(ev)
    }
    fn emit_status(&self, run: PollRun, args: Vec<Value>) {
        self.inner.emit_status(run, args)
    }
    fn native_in_flight(&self, app_id: &str) -> bool {
        self.inner.native_in_flight(app_id)
    }
}

struct Rig {
    polls: InstallPolls,
    reg: Registry,
    host: Arc<RecordingHost>,
    sink: Arc<RecordingSink>,
    probe: Arc<ProbeSink>,
    roots: PollRoots,
    steamapps: std::path::PathBuf,
    _tmp: TempDir,
}

async fn rig() -> Rig {
    let tmp = TempDir::new().unwrap();
    let steam = tmp.path().join("steam");
    let steamapps = steam.join("steamapps");
    std::fs::create_dir_all(&steamapps).unwrap();
    std::fs::write(
        steamapps.join("libraryfolders.vdf"),
        format!(
            "\"libraryfolders\"\n{{\n\"0\"\n{{\n\"path\" \"{}\"\n}}\n}}\n",
            steam.display()
        ),
    )
    .unwrap();
    let host = Arc::new(RecordingHost::new());
    let sink = Arc::new(RecordingSink::with_outcome(
        &host,
        ApplyOutcome {
            title: "WazHack".into(),
            ..ApplyOutcome::default()
        },
    ));
    let probe = Arc::new(ProbeSink {
        inner: sink.clone(),
        panic_on_update_done: AtomicBool::new(false),
    });
    let runner = Arc::new(ScriptedRunner::default());
    let clock = Arc::new(FakeClock::new(1_000_000));
    let reg = Registry::new(
        tokio::runtime::Handle::current(),
        host.clone(),
        runner.clone(),
        clock.clone(),
    );
    let monitor = Arc::new(DownloadMonitor::with_platform(
        host.clone(),
        runner,
        clock,
        false,
    ));
    let polls = InstallPolls::new(reg.clone(), probe.clone(), monitor, Platform::Linux);
    let roots = PollRoots {
        steam_root: steam.to_string_lossy().into_owned(),
        bottle_steamapps_root: None,
        bridge_steamapps_root: None,
    };
    Rig {
        polls,
        reg,
        host,
        sink,
        probe,
        roots,
        steamapps,
        _tmp: tmp,
    }
}

fn write(r: &Rig, flags: &str, buildid: &str) {
    write_app_manifest(
        &r.steamapps,
        &AppManifestParams {
            app_id: APP.into(),
            installdir: "WazHack".into(),
            name: "WazHack".into(),
            size_on_disk: "9000".into(),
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
}

fn start_update(r: &Rig, target: Option<&str>, delegated: bool) {
    r.polls
        .start_install(StartInstallArgs {
            app_id: APP.into(),
            title: "WazHack".into(),
            roots: r.roots.clone(),
            options: PollOptions {
                delegated_to_steam_client: delegated.then_some(true),
                awaiting_update: Some(AwaitingUpdateOpt {
                    from_build: "7".into(),
                    target_build: target.map(str::to_string),
                    install_app_retry: None,
                }),
                ..PollOptions::default()
            },
        })
        .unwrap();
}

async fn ticks(n: u32) {
    tokio::time::sleep(Duration::from_millis(3000 * n as u64 + 100)).await;
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
}

fn active(r: &Rig) -> bool {
    r.reg.is_active(PollKind::Install, APP)
}

fn statuses(r: &Rig) -> Vec<String> {
    r.sink
        .statuses()
        .iter()
        .filter_map(|(_, a)| a["status"].as_str().map(str::to_string))
        .collect()
}

fn notifies(r: &Rig) -> usize {
    r.host
        .records()
        .iter()
        .filter(|rec| matches!(rec, StreamRecord::Notify { .. }))
        .count()
}

#[derive(Clone, Copy, Debug)]
enum End {
    Completes,
    SettlesBack,
    NoActivity,
    MaxTicks,
    Cancelled,
}

/// Run an update poll to `end` and return the rig once the poll is over.
async fn run_end(end: End) -> Rig {
    let r = rig().await;
    match end {
        End::Completes => {
            write(&r, "4", "7");
            start_update(&r, Some("8"), true);
            write(&r, "4", "8");
            ticks(1).await;
        }
        End::SettlesBack => {
            write(&r, "256", "7");
            start_update(&r, Some("8"), true);
            ticks(1).await;
            assert!(active(&r), "activity was seen; the poll keeps watching");
            write(&r, "4", "7");
            ticks(STEAM_UPDATE_ABANDONED_TICKS + 2).await;
        }
        End::NoActivity => {
            write(&r, "4", "7");
            start_update(&r, Some("8"), true);
            ticks(STEAM_REQUEST_NO_ACTIVITY_TICKS).await;
        }
        End::MaxTicks => {
            // Running (0x100) keeps activity seen, so the update never ends on its own.
            write(&r, "256", "7");
            start_update(&r, Some("8"), true);
            ticks(MAX_TICKS).await;
        }
        End::Cancelled => {
            write(&r, "4", "7");
            start_update(&r, Some("8"), true);
            ticks(1).await;
            assert!(r.polls.cancel_delegated(APP));
            ticks(1).await;
        }
    }
    r
}

const ENDS: [End; 5] = [
    End::Completes,
    End::SettlesBack,
    End::NoActivity,
    End::MaxTicks,
    End::Cancelled,
];

#[tokio::test(start_paused = true)]
async fn handoff_poll_ends_send_one_done_on_every_end() {
    for end in ENDS {
        let r = run_end(end).await;
        assert!(!active(&r), "{end:?}: the poll is over");
        let s = statuses(&r);
        assert_eq!(
            s.iter().filter(|x| *x == "done").count(),
            1,
            "{end:?}: exactly one `done`, got {s:?}"
        );
        assert_eq!(s.last().map(String::as_str), Some("done"), "{end:?}: {s:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn handoff_never_notifies_finished() {
    for end in ENDS {
        let r = run_end(end).await;
        assert_eq!(
            notifies(&r),
            0,
            "{end:?}: an update poll never notifies; the queue's hand-off notice is the only one"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn handoff_a_poll_that_dies_still_sends_done() {
    let r = rig().await;
    r.probe.panic_on_update_done.store(true, Ordering::SeqCst);
    write(&r, "4", "7");
    start_update(&r, Some("8"), true);
    // The ACF reaches the target build; applying `updateDone` kills the poll's task.
    write(&r, "4", "8");
    ticks(1).await;
    assert!(!active(&r), "a dead poll is not left registered");
    assert!(
        r.polls.snapshot_poll(APP).is_none(),
        "a dead poll's slot is released"
    );
    let s = statuses(&r);
    assert_eq!(
        s.iter().filter(|x| *x == "done").count(),
        1,
        "the dead poll's status still ends: {s:?}"
    );
    assert_eq!(s.last().map(String::as_str), Some("done"));
}
