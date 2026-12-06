//! Op `engine_bottle_reap_survivors` (debug orphan-winedevice-stale-claim): the Wine processes of a
//! bottle that outlived its wineserver are found by what they hold (their working directory, the
//! prefix's wineserver session directory) and ended with SIGTERM, a grace and SIGKILL; a process of
//! another bottle, or a bottle that still runs somebody's work (idle-only), is never touched. `ps` and
//! `lsof` are scripted; the signalling seam is recorded, except in the two tests that end a real
//! process that ignores SIGTERM. POSIX only (the fixtures are macOS-shaped paths and real pids).
#![cfg(unix)]

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::process::SpecOutput;
use gamelib_engine::bottles::reap::{
    reap_bottle_survivors, session_name, BottleProcess, ProcTerminator, ReapReport, Scope,
    Terminator,
};
use gamelib_engine::testing::{RecordingLog, ScriptedSpecRunner};
use gamelib_engine::{dispatch, OPS};
use gamelib_proc::{StampedOutcome, StampedPid};
use serde_json::{json, Value};

use common::Profile;

const OP: &str = "engine_bottle_reap_survivors";
const BOTTLE: &str = "GameLibSteamBridge-1297900";
const OTHER: &str = "GameLibSteamBridge-206040";

/// A bottle directory that exists (the session name reads its device and inode).
fn make_bottle(profile: &Profile, name: &str) -> String {
    let dir = profile.bottles_root().join(name);
    std::fs::create_dir_all(dir.join("drive_c/windows")).unwrap();
    dir.to_string_lossy().into_owned()
}

fn ok(stdout: &str) -> SpecOutput {
    SpecOutput {
        code: Some(0),
        stdout: stdout.to_string(),
        ..SpecOutput::default()
    }
}

/// The `ps` text for `(pid, command)` pairs.
fn ps(rows: &[(u32, &str)]) -> String {
    rows.iter()
        .map(|(pid, command)| format!("{pid:>6} {command}\n"))
        .collect()
}

/// The `lsof -F pfn` text for `(pid, [(fd, name)])`.
fn lsof(rows: &[(u32, &[(&str, &str)])]) -> String {
    let mut out = String::new();
    for (pid, files) in rows {
        out.push_str(&format!("p{pid}\n"));
        for (fd, name) in *files {
            out.push_str(&format!("f{fd}\nn{name}\n"));
        }
    }
    out
}

const PS_COMMANDS: &[&str] = &["-ww", "-axo", "pid=,command="];
const PS_NAMES: &[&str] = &["-ww", "-axo", "pid=,ucomm="];

/// The `ps -o ucomm` text for the same rows, as macOS prints it for a program that has not set its own: the file
/// name of the first word of the command, cut to the 15 characters it keeps.
fn ucomms_of(ps_out: &str) -> String {
    ps_out
        .lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let (pid, command) = line.split_once(char::is_whitespace)?;
            let first = command.split_whitespace().next()?;
            let base = first.rsplit(['/', '\\']).next()?;
            Some(format!(
                "{pid:>6} {}\n",
                base.chars().take(15).collect::<String>()
            ))
        })
        .collect()
}

fn runner(ps_out: &str, lsof_out: &str) -> Arc<ScriptedSpecRunner> {
    runner_with_names(ps_out, &ucomms_of(ps_out), lsof_out)
}

fn runner_with_names(ps_out: &str, ucomm_out: &str, lsof_out: &str) -> Arc<ScriptedSpecRunner> {
    Arc::new(
        ScriptedSpecRunner::new(Vec::new())
            .on("/bin/ps", PS_COMMANDS, ok(ps_out))
            .on("/bin/ps", PS_NAMES, ok(ucomm_out))
            .on_program("/usr/sbin/lsof", ok(lsof_out)),
    )
}

/// Records what it is asked to end and answers a scripted outcome per pid.
struct Recording {
    outcomes: Vec<(u32, StampedOutcome)>,
    asked: Mutex<Vec<Vec<StampedPid>>>,
}

impl Recording {
    fn new(outcomes: &[(u32, StampedOutcome)]) -> Arc<Recording> {
        Arc::new(Recording {
            outcomes: outcomes.to_vec(),
            asked: Mutex::new(Vec::new()),
        })
    }

    fn pids_asked(&self) -> Vec<u32> {
        let asked = self.asked.lock().unwrap();
        asked.iter().flatten().map(|t| t.pid).collect()
    }
}

impl Terminator for Recording {
    fn stamp(&self, pid: u32) -> Option<u64> {
        Some(u64::from(pid) * 10)
    }

    fn terminate(
        &self,
        targets: &[StampedPid],
        _grace: Duration,
        _cancelled: &dyn Fn() -> bool,
    ) -> Vec<(u32, StampedOutcome)> {
        self.asked.lock().unwrap().push(targets.to_vec());
        targets
            .iter()
            .map(|t| {
                let outcome = self
                    .outcomes
                    .iter()
                    .find(|(pid, _)| *pid == t.pid)
                    .map_or(StampedOutcome::Terminated, |(_, o)| *o);
                (t.pid, outcome)
            })
            .collect()
    }
}

async fn reap(
    profile: &Profile,
    ps_out: &str,
    lsof_out: &str,
    scope: Scope,
    terminator: Arc<dyn Terminator>,
) -> (ReapReport, Arc<ScriptedSpecRunner>, Arc<RecordingLog>) {
    reap_within(
        profile,
        ps_out,
        lsof_out,
        scope,
        terminator,
        Duration::from_millis(50),
    )
    .await
}

async fn reap_within(
    profile: &Profile,
    ps_out: &str,
    lsof_out: &str,
    scope: Scope,
    terminator: Arc<dyn Terminator>,
    grace: Duration,
) -> (ReapReport, Arc<ScriptedSpecRunner>, Arc<RecordingLog>) {
    let log = Arc::new(RecordingLog::new());
    let runner = runner(ps_out, lsof_out);
    let ctx = profile.ctx_with(log.clone(), Some(runner.clone()));
    let report = reap_bottle_survivors(&ctx, BOTTLE, scope, grace, terminator).await;
    (report, runner, log)
}

#[test]
fn the_op_is_registered_once() {
    assert_eq!(OPS.iter().filter(|o| **o == OP).count(), 1);
}

#[tokio::test]
async fn the_bottles_own_processes_are_ended_and_another_bottles_are_never_named() {
    let profile = Profile::new();
    let dir = make_bottle(&profile, BOTTLE);
    let other = make_bottle(&profile, OTHER);
    let session = session_name(&dir).unwrap();
    let ps_out = ps(&[
        (1, "/sbin/launchd"),
        // the orphans of the bottle: services in C:\windows, the HID host the same, the game by session
        (40001, "C:\\windows\\system32\\services.exe"),
        (40002, "C:\\windows\\system32\\winedevice.exe"),
        (40003, "Z:\\Steam\\steamapps\\common\\Gothic 1 Remake\\G1R\\Binaries\\Win64\\G1R-Win64-Shipping.exe -x"),
        // another bottle's services, and a shell that only mentions the names
        (40004, "C:\\windows\\system32\\services.exe"),
        (40005, "/bin/zsh -c pgrep winedevice.exe"),
        // a Wine process whose cwd is nowhere near and which holds no session file
        (40006, "C:\\windows\\system32\\winedevice.exe"),
    ]);
    let lsof_out = lsof(&[
        (40001, &[("cwd", &format!("{dir}/drive_c/windows"))]),
        (40002, &[("cwd", &format!("{dir}/drive_c/windows"))]),
        (
            40003,
            &[
                ("cwd", "/Steam/steamapps/common/Gothic 1 Remake"),
                (
                    "txt",
                    &format!("/private/tmp/.wine-501/{session}/tmpmap-698c766f"),
                ),
            ],
        ),
        (40004, &[("cwd", &format!("{other}/drive_c/windows"))]),
        (40006, &[("cwd", "/")]),
    ]);
    let terminator = Recording::new(&[
        (40001, StampedOutcome::Terminated),
        (40002, StampedOutcome::Killed),
    ]);
    let (report, runner, log) =
        reap(&profile, &ps_out, &lsof_out, Scope::All, terminator.clone()).await;

    let pids: Vec<u32> = report.found.iter().map(|p| p.pid).collect();
    assert_eq!(pids, vec![40001, 40002, 40003]);
    assert_eq!(terminator.pids_asked(), vec![40001, 40002, 40003]);
    assert_eq!(report.terminated, 2, "40001 and 40003 left on SIGTERM");
    assert_eq!(report.killed, 1, "40002 needed SIGKILL");
    assert!(report.kept.is_empty());

    // lsof was asked about the Wine processes only: never launchd, the shell, or an unrelated pid
    let spawns = runner.spawns();
    assert_eq!(spawns.len(), 3);
    assert_eq!(spawns[0].label, "engine-bottle-reap-ps");
    assert_eq!(spawns[1].label, "engine-bottle-reap-ps-names");
    assert_eq!(spawns[2].label, "engine-bottle-reap-lsof");
    let asked = spawns[2].argv.last().unwrap();
    assert_eq!(asked, "40001,40002,40003,40004,40006");
    let lines = log.lines();
    assert_eq!(lines.len(), 1);
    assert!(
        lines[0].1.contains("winedevice.exe pid 40002 (SIGKILL)"),
        "{}",
        lines[0].1
    );
    assert!(
        lines[0].1.contains("ended 3 Wine process(es)"),
        "{}",
        lines[0].1
    );
}

#[tokio::test]
async fn idle_only_ends_a_bottle_that_holds_nothing_but_wine_plumbing() {
    let profile = Profile::new();
    let dir = make_bottle(&profile, BOTTLE);
    let ps_out = ps(&[
        (40001, "C:\\windows\\system32\\services.exe"),
        (40002, "C:\\windows\\system32\\winedevice.exe"),
        (40003, "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/lib/wine/../../bin/wineserver"),
    ]);
    let lsof_out = lsof(&[
        (40001, &[("cwd", &format!("{dir}/drive_c/windows"))]),
        (40002, &[("cwd", &format!("{dir}/drive_c/windows"))]),
        (40003, &[("cwd", &dir)]),
    ]);
    let terminator = Recording::new(&[]);
    let (report, _, _) = reap(
        &profile,
        &ps_out,
        &lsof_out,
        Scope::IdleOnly,
        terminator.clone(),
    )
    .await;
    assert_eq!(terminator.pids_asked(), vec![40001, 40002, 40003]);
    assert!(report.kept.is_empty());
    assert_eq!(report.terminated, 3);
}

#[tokio::test]
async fn idle_only_signals_nothing_while_a_game_or_a_tool_still_runs_in_the_bottle() {
    let profile = Profile::new();
    let dir = make_bottle(&profile, BOTTLE);
    let session = session_name(&dir).unwrap();
    let ps_out = ps(&[
        (40001, "C:\\windows\\system32\\winedevice.exe"),
        // a game the monitor never matched: its cwd is its install folder, only its session file says whose it is
        (40002, "Z:\\Steam\\steamapps\\common\\Game\\Game.exe"),
        (40003, "C:\\windows\\system32\\winecfg.exe"),
    ]);
    let lsof_out = lsof(&[
        (40001, &[("cwd", &format!("{dir}/drive_c/windows"))]),
        (
            40002,
            &[
                ("cwd", "/Steam/steamapps/common/Game"),
                ("txt", &format!("/private/tmp/.wine-501/{session}/tmpmap-1")),
            ],
        ),
        (40003, &[("cwd", &format!("{dir}/drive_c/windows"))]),
    ]);
    let terminator = Recording::new(&[]);
    let (report, _, log) = reap(
        &profile,
        &ps_out,
        &lsof_out,
        Scope::IdleOnly,
        terminator.clone(),
    )
    .await;
    assert!(terminator.pids_asked().is_empty(), "nothing is signalled");
    assert_eq!(
        report.kept,
        vec!["game.exe".to_string(), "winecfg.exe".to_string()]
    );
    assert_eq!(report.found.len(), 3);
    assert_eq!((report.terminated, report.killed), (0, 0));
    assert!(log.lines()[0]
        .1
        .contains("leaving its Wine processes alone"));

    // the same bottle under Scope::All (a caller whose own `wineserver -k` ended the session) is ended
    let terminator = Recording::new(&[]);
    let (report, _, _) = reap(&profile, &ps_out, &lsof_out, Scope::All, terminator.clone()).await;
    assert_eq!(terminator.pids_asked(), vec![40001, 40002, 40003]);
    assert!(report.kept.is_empty());
}

#[tokio::test]
async fn observe_reports_the_members_and_signals_and_logs_nothing_even_for_plumbing_only() {
    let profile = Profile::new();
    let dir = make_bottle(&profile, BOTTLE);
    let session = session_name(&dir).unwrap();
    // A live session: the server holds its own session directory, the services start in C:\windows, the game
    // maps a session file. Under idle-only the plumbing-only variant below WOULD be ended.
    let ps_out = ps(&[
        (
            40000,
            "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/lib/wine/../../bin/wineserver",
        ),
        (40001, "C:\\windows\\system32\\services.exe"),
        (40002, "C:\\windows\\system32\\winedevice.exe"),
        (
            40003,
            "Z:\\Steam\\steamapps\\common\\Game\\Game.exe",
        ),
    ]);
    let lsof_out = lsof(&[
        (
            40000,
            &[
                ("cwd", &dir),
                ("txt", &format!("/private/tmp/.wine-501/{session}/lock")),
            ],
        ),
        (40001, &[("cwd", &format!("{dir}/drive_c/windows"))]),
        (40002, &[("cwd", &format!("{dir}/drive_c/windows"))]),
        (
            40003,
            &[
                ("cwd", "/Steam/steamapps/common/Game"),
                ("txt", &format!("/private/tmp/.wine-501/{session}/tmpmap-1")),
            ],
        ),
    ]);
    let terminator = Recording::new(&[]);
    let (report, _, log) = reap(
        &profile,
        &ps_out,
        &lsof_out,
        Scope::Observe,
        terminator.clone(),
    )
    .await;
    assert_eq!(
        report.found,
        vec![
            BottleProcess {
                pid: 40000,
                name: "wineserver".into()
            },
            BottleProcess {
                pid: 40001,
                name: "services.exe".into()
            },
            BottleProcess {
                pid: 40002,
                name: "winedevice.exe".into()
            },
            BottleProcess {
                pid: 40003,
                name: "game.exe".into()
            },
        ]
    );
    assert!(terminator.pids_asked().is_empty(), "nothing is signalled");
    assert_eq!((report.terminated, report.killed), (0, 0));
    assert!(report.kept.is_empty());
    assert!(
        log.lines().is_empty(),
        "a watch that asks every few seconds must not write the log"
    );

    // The plumbing-only bottle idle-only ends is only reported by observe.
    let plumbing_ps = ps(&[
        (40001, "C:\\windows\\system32\\services.exe"),
        (40002, "C:\\windows\\system32\\winedevice.exe"),
    ]);
    let plumbing_lsof = lsof(&[
        (40001, &[("cwd", &format!("{dir}/drive_c/windows"))]),
        (40002, &[("cwd", &format!("{dir}/drive_c/windows"))]),
    ]);
    let terminator = Recording::new(&[]);
    let (report, _, log) = reap(
        &profile,
        &plumbing_ps,
        &plumbing_lsof,
        Scope::Observe,
        terminator.clone(),
    )
    .await;
    assert_eq!(report.found.len(), 2);
    assert!(
        !report.found.iter().any(|p| p.name == "wineserver"),
        "no server among the members: the shape a dead server leaves"
    );
    assert!(
        terminator.pids_asked().is_empty(),
        "observe never ends plumbing"
    );
    assert!(log.lines().is_empty());
}

#[tokio::test]
async fn observe_with_a_failed_probe_knows_nothing_and_signals_nothing() {
    let profile = Profile::new();
    make_bottle(&profile, BOTTLE);
    let log = Arc::new(RecordingLog::new());
    let failing = Arc::new(ScriptedSpecRunner::new(Vec::new()).on_program(
        "/bin/ps",
        SpecOutput {
            code: Some(1),
            ..SpecOutput::default()
        },
    ));
    let ctx = profile.ctx_with(log, Some(failing));
    let terminator = Recording::new(&[]);
    let report = reap_bottle_survivors(
        &ctx,
        BOTTLE,
        Scope::Observe,
        Duration::from_millis(50),
        terminator.clone(),
    )
    .await;
    assert!(
        report.found.is_empty(),
        "nothing known is not a server that is gone"
    );
    assert!(terminator.pids_asked().is_empty());
}

#[tokio::test]
async fn a_bottle_with_no_wine_process_costs_two_probes_and_signals_nothing() {
    let profile = Profile::new();
    make_bottle(&profile, BOTTLE);
    let terminator = Recording::new(&[]);
    let (report, runner, log) = reap(
        &profile,
        &ps(&[(1, "/sbin/launchd"), (99, "/bin/zsh -l")]),
        "",
        Scope::All,
        terminator.clone(),
    )
    .await;
    assert!(report.found.is_empty());
    assert!(terminator.pids_asked().is_empty());
    // no candidate, so not even lsof ran
    assert_eq!(runner.spawns().len(), 2);
    assert!(log.lines().is_empty(), "a clean bottle logs nothing");
}

#[tokio::test]
async fn a_failed_probe_means_nothing_is_known_and_nothing_is_signalled() {
    let profile = Profile::new();
    make_bottle(&profile, BOTTLE);
    let log = Arc::new(RecordingLog::new());
    let runner = Arc::new(ScriptedSpecRunner::new(Vec::new()).on_program(
        "/bin/ps",
        SpecOutput {
            code: Some(1),
            ..SpecOutput::default()
        },
    ));
    let ctx = profile.ctx_with(log.clone(), Some(runner));
    let terminator = Recording::new(&[]);
    let report = reap_bottle_survivors(
        &ctx,
        BOTTLE,
        Scope::All,
        Duration::from_millis(50),
        terminator.clone(),
    )
    .await;
    assert_eq!(report, ReapReport::default());
    assert!(terminator.pids_asked().is_empty());
    assert!(log.lines()[0]
        .1
        .contains("could not list the Wine processes"));
}

#[tokio::test]
async fn an_unsafe_bottle_name_spawns_and_signals_nothing() {
    let profile = Profile::new();
    make_bottle(&profile, BOTTLE);
    for name in ["a/b", "..", ".", "", "../x"] {
        let runner = runner("", "");
        let ctx = profile.ctx_with(Arc::new(RecordingLog::new()), Some(runner.clone()));
        let terminator = Recording::new(&[]);
        let report = reap_bottle_survivors(
            &ctx,
            name,
            Scope::All,
            Duration::from_millis(50),
            terminator.clone(),
        )
        .await;
        assert_eq!(report, ReapReport::default(), "{name:?}");
        assert!(runner.spawns().is_empty(), "{name:?}");
        assert!(terminator.pids_asked().is_empty(), "{name:?}");
    }
}

#[tokio::test]
async fn programs_wine_shows_by_a_bare_name_or_a_unix_path_are_members_too() {
    // Wine rewrites the visible command line: `cmd /c ping` and `ping -n 100` carry no path (ucomm says `cmd.exe`
    // and `ping.exe`), and the CrossOver wrapper is a unix path to a PE file whose ucomm is `wineloader`. Found
    // by a real run on 2026-12-06: processes of that shape survived the first version of the reap.
    let profile = Profile::new();
    let dir = make_bottle(&profile, BOTTLE);
    let ps_out = ps(&[
        (50001, "/Applications/CrossOver.app/Contents/SharedSupport/CrossOver/lib/wine/x86_64-windows/winewrapper.exe --run -- cmd /c ping -n 100 127.0.0.1"),
        (50002, "cmd /c ping -n 100 127.0.0.1"),
        (50003, "ping -n 100 127.0.0.1"),
        (50004, "C:\\windows\\system32\\winedevice.exe"),
        (50005, "/sbin/ping -c 1 host"),
    ]);
    let ucomm_out =
        "50001 wineloader\n50002 cmd.exe\n50003 ping.exe\n50004 winedevice.exe\n50005 ping\n";
    let lsof_out = lsof(&[
        (
            50001,
            &[
                ("cwd", "/"),
                (
                    "txt",
                    &format!(
                        "/private/tmp/.wine-501/{}/tmpmap-1",
                        session_name(&dir).unwrap()
                    ),
                ),
            ],
        ),
        (50002, &[("cwd", &format!("{dir}/drive_c/windows"))]),
        (50003, &[("cwd", &format!("{dir}/drive_c/windows"))]),
        (50004, &[("cwd", &format!("{dir}/drive_c/windows"))]),
    ]);
    let log = Arc::new(RecordingLog::new());
    let runner = runner_with_names(&ps_out, ucomm_out, &lsof_out);
    let ctx = profile.ctx_with(log.clone(), Some(runner.clone()));

    // idle-only: the three user programs are somebody's work, so nothing is signalled
    let terminator = Recording::new(&[]);
    let report = reap_bottle_survivors(
        &ctx,
        BOTTLE,
        Scope::IdleOnly,
        Duration::from_millis(50),
        terminator.clone(),
    )
    .await;
    let names: Vec<&str> = report.found.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["winewrapper.exe", "cmd.exe", "ping.exe", "winedevice.exe"]
    );
    assert_eq!(report.kept, vec!["winewrapper.exe", "cmd.exe", "ping.exe"]);
    assert!(terminator.pids_asked().is_empty());
    // the native /sbin/ping was never a candidate
    let lsof_call = runner
        .spawns()
        .into_iter()
        .find(|s| s.label == "engine-bottle-reap-lsof")
        .unwrap();
    assert_eq!(lsof_call.argv.last().unwrap(), "50001,50002,50003,50004");

    // all: the same four are ended, the native ping never
    let terminator = Recording::new(&[]);
    let report = reap_bottle_survivors(
        &ctx,
        BOTTLE,
        Scope::All,
        Duration::from_millis(50),
        terminator.clone(),
    )
    .await;
    assert_eq!(terminator.pids_asked(), vec![50001, 50002, 50003, 50004]);
    assert!(report.kept.is_empty());
}

#[tokio::test]
async fn a_failed_name_probe_means_nothing_is_known_and_nothing_is_signalled() {
    let profile = Profile::new();
    make_bottle(&profile, BOTTLE);
    let log = Arc::new(RecordingLog::new());
    let runner = Arc::new(
        ScriptedSpecRunner::new(Vec::new())
            .on(
                "/bin/ps",
                PS_COMMANDS,
                ok(&ps(&[(40001, "C:\\windows\\system32\\winedevice.exe")])),
            )
            .on(
                "/bin/ps",
                PS_NAMES,
                SpecOutput {
                    code: Some(1),
                    ..SpecOutput::default()
                },
            ),
    );
    let ctx = profile.ctx_with(log.clone(), Some(runner));
    let terminator = Recording::new(&[]);
    let report = reap_bottle_survivors(
        &ctx,
        BOTTLE,
        Scope::All,
        Duration::from_millis(50),
        terminator.clone(),
    )
    .await;
    assert_eq!(report, ReapReport::default());
    assert!(terminator.pids_asked().is_empty());
    assert!(log.lines()[0]
        .1
        .contains("could not list the Wine processes"));
}

/// A shell that ignores SIGTERM, the way the orphaned winedevice does, and one that leaves on it.
fn spawn_sh(script: &str) -> std::process::Child {
    std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(script)
        .spawn()
        .unwrap()
}

fn gone(child: &mut std::process::Child) -> bool {
    for _ in 0..50 {
        if child.try_wait().unwrap().is_some() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

#[tokio::test]
async fn a_process_that_ignores_sigterm_is_killed_after_the_grace_and_one_that_leaves_is_not() {
    let profile = Profile::new();
    let dir = make_bottle(&profile, BOTTLE);
    // The shell is given its trap before the test goes on: it signals readiness by creating a file.
    let ready = profile.root().join("ready");
    let mut stubborn = spawn_sh(&format!(
        "trap '' TERM; touch '{}'; while :; do sleep 1; done",
        ready.display()
    ));
    let mut polite = spawn_sh("while :; do sleep 1; done");
    for _ in 0..50 {
        if ready.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(ready.exists(), "the stubborn process installed its trap");
    let (stubborn_pid, polite_pid) = (stubborn.id(), polite.id());
    let ps_out = ps(&[
        (stubborn_pid, "C:\\windows\\system32\\winedevice.exe"),
        (polite_pid, "C:\\windows\\system32\\services.exe"),
    ]);
    let lsof_out = lsof(&[
        (stubborn_pid, &[("cwd", &format!("{dir}/drive_c/windows"))]),
        (polite_pid, &[("cwd", &format!("{dir}/drive_c/windows"))]),
    ]);
    let (report, _, _) = reap_within(
        &profile,
        &ps_out,
        &lsof_out,
        Scope::All,
        Arc::new(ProcTerminator),
        Duration::from_millis(1_500),
    )
    .await;
    let survived = !gone(&mut stubborn) || !gone(&mut polite);
    if survived {
        let _ = stubborn.kill();
        let _ = polite.kill();
    }
    assert!(!survived, "both processes are gone");
    assert_eq!(report.killed, 1, "SIGTERM was ignored, so SIGKILL ended it");
    assert_eq!(report.terminated, 1, "the other left on SIGTERM");
}

#[tokio::test]
async fn a_pid_whose_stamp_moved_is_left_alone() {
    // The real terminator proves the stamp again before signalling: a stamp that is not the process's
    // own (pid reuse) is `NotOurs` and nothing is sent.
    let mut bystander = spawn_sh("while :; do sleep 1; done");
    let targets = [StampedPid {
        pid: bystander.id(),
        stamp: 1,
    }];
    let outcomes = ProcTerminator.terminate(&targets, Duration::from_millis(50), &|| false);
    assert_eq!(outcomes, vec![(bystander.id(), StampedOutcome::NotOurs)]);
    std::thread::sleep(Duration::from_millis(100));
    assert!(bystander.try_wait().unwrap().is_none(), "still running");
    let _ = bystander.kill();
    let _ = bystander.wait();
}

fn bad_args(op_args: Value) -> Result<Value, String> {
    let profile = Profile::new();
    make_bottle(&profile, BOTTLE);
    let ctx = profile.ctx_with(Arc::new(RecordingLog::new()), Some(runner("", "")));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(dispatch(OP, &[op_args], &ctx))
}

#[test]
fn the_op_takes_a_strict_argument_and_answers_the_report_shape() {
    for bad in [
        json!({}),
        json!({"bottleName": BOTTLE}),
        json!({"bottleName": BOTTLE, "scope": "everything"}),
        json!({"bottleName": BOTTLE, "scope": "all", "extra": 1}),
        json!({"bottleName": 3, "scope": "all"}),
        json!({"bottleName": BOTTLE, "scope": "all", "graceMs": "5"}),
    ] {
        assert_eq!(
            bad_args(bad.clone()),
            Err(format!("{OP}:bad-args")),
            "{bad}"
        );
    }
    for scope in ["idle-only", "observe"] {
        let reply = bad_args(json!({"bottleName": BOTTLE, "scope": scope, "graceMs": 50})).unwrap();
        assert_eq!(
            reply,
            json!({"found": [], "terminated": 0, "killed": 0, "kept": []}),
            "{scope}"
        );
    }
}
