//! The `stop` golden family (90.2-03) replayed through `gamelib_steamlaunch::stop` (90.2-11).
//!
//! Every case's step runs through the scripted ports (`tests/common`): each `rust` entry is answered in
//! order, each `spawns` entry is asserted (argv, class, bound) and answered, and each `kills` entry is
//! asserted exactly (pid, signal, stamp) against [`StampedKill::signal`]. A call the recording does not
//! hold fails. `emits` and `bus` are compared, and so are the step's `result` members: `outcome`, `log`,
//! `terminals` (the hand-offs) and `probes`, and its `atMs`.
//!
//! The world around the ports is the oracle's (`steamLaunchStop.oracle.test.ts`, `runStop`), modelled the
//! same way: `seed.bridge.world.procs` are synthetic pids, each with its start stamp and what SIGTERM,
//! SIGKILL and the liveness probe do to it (`alive: false`, `onTerm`, `exitAfterMs`, `termError`,
//! `killError`, `probeEperm`); a win32 `taskkill` that exits 0 delivers the close request. The world's
//! clock starts each step at 0 and a sleep advances it, never waits.
//!
//! How the TS facts map onto the stamped Rust kill:
//!
//! - **Liveness.** The TS probes with signal 0; the Rust reads the stamp ([`StampedKill::stamp_of`]) and
//!   compares it. A stamp read during the grace (after a SIGTERM or a close request, before the next
//!   listing) is one probe: `None` once the pid is dead, the stamp while it lives or answers EPERM
//!   (`probeEperm`, which the TS counts as alive). A read of a pid the latest listing does not show is a
//!   probe too, however it is reached. Its one source is the grace end's check of a termed pid the
//!   rescan missed (quick 261205-dj5).
//! - **Stamping a scan.** A stamp read while a listing is being matched is the scan's only for a pid that
//!   listing shows (`seed.bridge.spawns[k].scan` for the k-th spawn, as the oracle scripted it). It
//!   answers the pid's recorded stamp whether or not it is still alive, so `alive: false` is "gone after
//!   the scan stamped it": the Rust's SIGTERM is made (the recording holds it) and answered
//!   [`Signalled::Gone`], the ESRCH analog.
//! - **EPERM.** `termError` / `killError` answer [`Signalled::NotOurs`], which is what
//!   `gamelib_proc::signal_stamped_pid` answers when the OS refuses the signal.
//! - **Log lines.** A `SIGTERM/SIGKILL pid N failed: <why>` line is compared up to `failed: `: the reason
//!   is the TS error text there and the Rust's own here.
//!
//! The cascade runs as the router runs it (90.2-24): [`StopPhase::BeforeBridge`], then the bridge half,
//! then [`StopPhase::AfterBridge`]. The bridge half is 96's and is not here: the replay plays it from
//! `seed.bridge.cascade` as the oracle recorded it, hand-offs only (`bridgeBottle`, `monitorPhase`), and
//! the after phase runs only when it did not stop the app. A native install in flight (`inFlight`) is the
//! install crate answering `steaminstall_cancel` with the recorded `steamlib_session_native` push.
//!
//! The stop touches no file, so `<HOME>` in a recording is replaced by a fixed posix path before the
//! replay rather than by a temporary profile: the posix rules stay posix on any host.
//!
//! Cases replayed as documented deltas (quick 261205-u22, `stop/deltas.json`, the table [`DELTAS`]). The
//! recordings stay as the TypeScript wrote them; `steamLaunchStop.oracle.test.ts` was deleted in 90.2-25, so a
//! case is never re-recorded and `deltas.json` is the record of how the Rust differs. [`expected_case`] derives
//! the expected step from the recording, never by hand: in `stop--posix-eperm-probe-counts-alive-then-kill-fails`
//! the SIGKILL the recorded `signalErrors` names could not reach its pid, so the outcome is `failed` with
//! `SIGKILL could not reach pids [<those pids>]` instead of `stopped`, and with no launch watch seeded the
//! recorded `done` frame (one emit, one bus event) is not owed. In `stop--posix-grace-rescan-empty-no-kill`
//! and `stop--win32-taskkill-timeout-survivor-not-in-rescan` (quick 261205-dj5) the one termed pid outlives
//! the grace and the final listing does not show it, so the outcome is `failed` with `pids [<termed minus
//! that listing>] still running after the grace, missing from the rescan`, the probes are the recorded ones
//! plus one stamp probe per missed pid, and no `done` frame is owed. Their recorded SIGTERM or close
//! request, grace, listings, log lines and hand-off stay as recorded. In
//! `stop--posix-eperm-term-only-pid-no-process` (quick 261220-kck) the only pid refuses SIGTERM and is
//! still alive with its stamp, so the outcome is `not-permitted` with the pids the recorded `signalErrors`
//! names, the probes are the recorded ones plus one stamp probe per refused pid, and the step takes one
//! notice seq and sends one `stop-not-permitted` notice. Everything else in the step is the recording.

mod common;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use common::{
    build_ctx, golden_root, load_family_in, report, FakeHome, GoldenCase, Scripted, BASE_MS,
};
use gamelib_steamlaunch::direct::{NoticeSeq, NEXT_NOTICE_SEQ, STEAM_REQUEST_NOTICE};
use gamelib_steamlaunch::ports::{
    Clock, InstallOps, LaunchCtx, LaunchOwner, ProcSpawn, Signal, Signalled, SpawnOutput,
    SpawnRequest, StampedKill,
};
use gamelib_steamlaunch::procscan::ProcFacts;
use gamelib_steamlaunch::stop::{
    self, LogLevel, PhaseResult, SteamLibraries, StopHost, StopPhase, StopRun, TrackedRuns,
};
use gamelib_steamlaunch::watch::{WatchHandle, WatchRegistry};
use serde_json::{json, Value};

/// What `<HOME>` stands for in this replay.
const ORACLE_HOME: &str = "/oracle-home";

/// A case replayed against a documented difference from the recording (`stop/deltas.json`). The recording
/// stays as the TypeScript wrote it; [`expected_case`] derives what the replay expects from it.
struct Delta {
    id: &'static str,
    /// The quick task whose reason in `deltas.json` names the difference.
    quick: &'static str,
}

const DELTAS: &[Delta] = &[
    Delta {
        id: "stop--posix-eperm-probe-counts-alive-then-kill-fails",
        quick: "261205-u22",
    },
    Delta {
        id: "stop--posix-grace-rescan-empty-no-kill",
        quick: "261205-dj5",
    },
    Delta {
        id: "stop--win32-taskkill-timeout-survivor-not-in-rescan",
        quick: "261205-dj5",
    },
    Delta {
        id: "stop--posix-eperm-term-only-pid-no-process",
        quick: "261220-kck",
    },
];

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// One synthetic process (`Proc` in the oracle).
#[derive(Clone, Default)]
struct Proc {
    stamp: u64,
    alive: bool,
    ignores_term: bool,
    exit_after_ms: Option<u64>,
    term_eperm: bool,
    kill_eperm: bool,
    probe_eperm: bool,
}

impl Proc {
    fn from_seed(seed: &Value) -> Proc {
        Proc {
            stamp: seed["stamp"].as_u64().unwrap_or(0),
            alive: seed["alive"] != Value::Bool(false),
            ignores_term: seed["onTerm"] == "ignore",
            exit_after_ms: seed["exitAfterMs"].as_u64(),
            term_eperm: seed["termError"] == "EPERM",
            kill_eperm: seed["killError"] == "EPERM",
            probe_eperm: seed["probeEperm"] == Value::Bool(true),
        }
    }
}

/// The oracle's world for one case: its processes, the clock, the probes and the hand-offs.
struct World {
    scripted: Arc<Scripted>,
    procs: Mutex<HashMap<u32, Proc>>,
    dies_at: Mutex<HashMap<u32, u64>>,
    libs: Result<Vec<String>, String>,
    exes: HashMap<u32, String>,
    cascade: Value,
    terminals: Mutex<Vec<Value>>,
    now_ms: Mutex<u64>,
    probing: Mutex<bool>,
    probes: Mutex<u64>,
    /// `seed.bridge.spawns`: the oracle's script for each spawn call of the step, in order.
    seed_spawns: Vec<Value>,
    /// How many [`ProcSpawn::spawn`] calls the step has made.
    spawned: Mutex<usize>,
    /// The pids the latest listing shows (its `scan`).
    listed: Mutex<HashSet<u32>>,
}

impl World {
    fn new(case: &GoldenCase, scripted: Arc<Scripted>) -> World {
        let world = &case.seed.bridge["world"];
        let procs = world["procs"]
            .as_object()
            .map(|procs| {
                procs
                    .iter()
                    .filter_map(|(pid, p)| Some((pid.parse().ok()?, Proc::from_seed(p))))
                    .collect()
            })
            .unwrap_or_default();
        let libs = match &world["libs"] {
            Value::Array(libs) => Ok(libs
                .iter()
                .filter_map(|l| l.as_str().map(str::to_string))
                .collect::<Vec<_>>()),
            _ => Err("oracle: libraries unreadable".to_string()),
        };
        // `<FOLDER>` is the first library's install folder, joined as the TS joined it.
        let folder = match (&libs, world["installdir"].as_str()) {
            (Ok(libs), Some(dir)) if !libs.is_empty() => {
                format!("{}/steamapps/common/{dir}", libs[0])
            }
            _ => String::new(),
        };
        let exes = world["exes"]
            .as_object()
            .map(|exes| {
                exes.iter()
                    .filter_map(|(pid, exe)| {
                        Some((
                            pid.parse().ok()?,
                            exe.as_str()?.replace("<FOLDER>", &folder),
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        World {
            scripted,
            procs: Mutex::new(procs),
            dies_at: Mutex::new(HashMap::new()),
            libs,
            exes,
            cascade: case.seed.bridge["cascade"].clone(),
            terminals: Mutex::new(Vec::new()),
            now_ms: Mutex::new(BASE_MS),
            probing: Mutex::new(false),
            probes: Mutex::new(0),
            seed_spawns: case.seed.bridge["spawns"]
                .as_array()
                .cloned()
                .unwrap_or_default(),
            spawned: Mutex::new(0),
            listed: Mutex::new(HashSet::new()),
        }
    }

    fn now(&self) -> u64 {
        *locked(&self.now_ms)
    }

    /// `dead(pid)`: no such process, not alive, or past the time its late exit was due.
    fn dead(&self, pid: u32) -> bool {
        let alive = locked(&self.procs).get(&pid).is_some_and(|p| p.alive);
        let due = locked(&self.dies_at)
            .get(&pid)
            .is_some_and(|at| self.now() >= *at);
        !alive || due
    }

    /// `obey`: a delivered SIGTERM or close request.
    fn obey(&self, pid: u32) {
        let now = self.now();
        let mut procs = locked(&self.procs);
        let Some(proc) = procs.get_mut(&pid) else {
            return;
        };
        if proc.ignores_term {
            return;
        }
        match proc.exit_after_ms {
            None => proc.alive = false,
            Some(after) => {
                locked(&self.dies_at).insert(pid, now + after);
            }
        }
    }

    fn terminal(&self, name: &str, args: Value) {
        locked(&self.terminals).push(json!({ "name": name, "args": args }));
    }
}

/// The world as the ctx's process ports, the install crate's cancel, its clock and the stop's own ports.
struct WorldPorts(Arc<World>);

impl ProcSpawn for WorldPorts {
    fn spawn(&self, req: SpawnRequest) -> SpawnOutput {
        let program = req.argv.first().cloned().unwrap_or_default();
        let pid = req.argv.get(2).and_then(|p| p.parse::<u32>().ok());
        let k = {
            let mut spawned = locked(&self.0.spawned);
            let k = *spawned;
            *spawned += 1;
            k
        };
        let out = self.0.scripted.spawn(req);
        if program.ends_with("taskkill.exe") {
            if let Some(pid) = pid {
                if out.code == Some(0) && !out.timed_out && !self.0.dead(pid) {
                    self.0.obey(pid);
                }
            }
            *locked(&self.0.probing) = true;
        } else {
            // A listing (`ps`, `lsof`, the CIM scan): stamps read now of a pid it shows are a scan's, not
            // probes. An lsof spawn or a failing ps has no `scan`, and leaves the latest listing as it was.
            *locked(&self.0.probing) = false;
            if let Some(scan) = self
                .0
                .seed_spawns
                .get(k)
                .and_then(|spawn| spawn["scan"].as_array())
            {
                *locked(&self.0.listed) = scan
                    .iter()
                    .filter_map(|pid| pid.as_u64().and_then(|pid| u32::try_from(pid).ok()))
                    .collect();
            }
        }
        out
    }

    fn spawn_game(
        &self,
        game: gamelib_steamlaunch::ports::GameSpawn,
        on_exit: gamelib_steamlaunch::ports::OnGameExit,
    ) -> Result<gamelib_steamlaunch::ports::GameStarted, String> {
        self.0.scripted.spawn_game(game, on_exit)
    }
}

impl StampedKill for WorldPorts {
    fn stamp_of(&self, pid: u32) -> Option<u64> {
        let proc = locked(&self.0.procs).get(&pid).cloned()?;
        if !*locked(&self.0.probing) && locked(&self.0.listed).contains(&pid) {
            return Some(proc.stamp);
        }
        *locked(&self.0.probes) += 1;
        (proc.probe_eperm || !self.0.dead(pid)).then_some(proc.stamp)
    }

    fn signal(&self, pid: u32, stamp: u64, sig: Signal) -> Result<Signalled, String> {
        // The recording asserts the pid, the signal and the stamp; the world then decides.
        self.0.scripted.signal(pid, stamp, sig)?;
        if sig == Signal::Term {
            *locked(&self.0.probing) = true;
        }
        let Some(proc) = locked(&self.0.procs).get(&pid).cloned() else {
            return Ok(Signalled::Gone);
        };
        if (sig == Signal::Term && proc.term_eperm) || (sig == Signal::Kill && proc.kill_eperm) {
            return Ok(Signalled::NotOurs);
        }
        if self.0.dead(pid) {
            return Ok(Signalled::Gone);
        }
        match sig {
            Signal::Kill => {
                if let Some(p) = locked(&self.0.procs).get_mut(&pid) {
                    p.alive = false;
                }
            }
            Signal::Term => self.0.obey(pid),
        }
        Ok(Signalled::Sent)
    }
}

impl InstallOps for WorldPorts {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        if op != "steaminstall_cancel" {
            return InstallOps::op(self.0.scripted.as_ref(), op, args);
        }
        // The install crate's cancel of a run in flight (`cascade.inFlight`): it marks the run aborted
        // with the owner (the recorded `steamlib_session_native`, token 1) and aborts it.
        if self.0.cascade["inFlight"] != Value::Bool(true) {
            return Ok(Value::Bool(false));
        }
        let app_id = args["appId"].clone();
        LaunchOwner::op(
            self.0.scripted.as_ref(),
            "steamlib_session_native",
            json!({ "appId": app_id, "token": 1, "op": "aborted" }),
        )?;
        self.0.terminal("install-abort", json!({ "appId": app_id }));
        Ok(Value::Bool(true))
    }
}

impl Clock for WorldPorts {
    fn now_ms(&self) -> u64 {
        self.0.now()
    }

    fn sleep(&self, duration: Duration) -> bool {
        *locked(&self.0.now_ms) += duration.as_millis() as u64;
        true
    }
}

impl SteamLibraries for WorldPorts {
    fn steam_libraries(&self) -> Result<Vec<String>, String> {
        self.0.libs.clone()
    }
}

impl ProcFacts for WorldPorts {
    fn read_exe(&self, pid: u32) -> Option<String> {
        self.0.exes.get(&pid).cloned()
    }

    fn realpath(&self, path: &str) -> String {
        path.to_string()
    }

    fn system_root(&self) -> Option<String> {
        None
    }
}

impl TrackedRuns for WorldPorts {
    fn kill_tracked(&self, runner: &str, key: &str) -> Result<usize, String> {
        self.0
            .terminal("kill-tracked", json!({ "runner": runner, "key": key }));
        Ok(self.0.cascade["tracked"].as_u64().unwrap_or(0) as usize)
    }
}

/// The case with `<HOME>` spelled [`ORACLE_HOME`], read again from its file.
fn at_oracle_home(case: &GoldenCase) -> GoldenCase {
    let path = golden_root()
        .join("stop")
        .join(format!("{}.json", case.case));
    let text = std::fs::read_to_string(&path).expect("read the case again");
    serde_json::from_str(&text.replace(common::HOME_TOKEN, ORACLE_HOME))
        .expect("the case still parses")
}

/// Asserts the step recorded exactly one `done` frame (one `gameStatusUpdate` emit whose one arg says
/// `done`, one bus event saying `done`) and clears both: a stop that is not `stopped` owes none when no
/// launch watch had shown Playing.
fn clear_done_frame(case_id: &str, step: &mut common::GoldenStep) {
    assert_eq!(
        step.emits.len(),
        1,
        "{case_id}: the recorded emits are one done frame"
    );
    assert_eq!(step.emits[0].channel, stop::GAME_STATUS_UPDATE, "{case_id}");
    let args = step.emits[0].args.as_array().expect("the emit's args");
    assert_eq!(args.len(), 1, "{case_id}: the done frame has one arg");
    assert_eq!(args[0]["status"], "done", "{case_id}: the emit says done");
    assert_eq!(
        step.bus.len(),
        1,
        "{case_id}: the recorded bus is one done event"
    );
    assert_eq!(step.bus[0].event, stop::GAME_STATUS_UPDATE, "{case_id}");
    assert_eq!(
        step.bus[0].payload["status"], "done",
        "{case_id}: the bus says done"
    );
    step.emits.clear();
    step.bus.clear();
}

/// The case the replay expects: the case itself, except for a [`DELTAS`] case, derived from its recording
/// (see the module doc).
fn expected_case(mut case: GoldenCase) -> GoldenCase {
    if !DELTAS.iter().any(|d| d.id == case.case) {
        return case;
    }
    match case.case.as_str() {
        "stop--posix-eperm-probe-counts-alive-then-kill-fails" => {
            let id = case.case.clone();
            assert_eq!(case.steps.len(), 1, "{id}: the steps this delta derives");
            let step = &mut case.steps[0];
            let outcome = &step.result["outcome"];
            assert_eq!(outcome["kind"], "stopped", "{id}: the recorded outcome");
            assert_eq!(outcome["killed"], json!([]), "{id}: the recorded killed");
            let unreached: Vec<String> = step.result["signalErrors"]
                .as_array()
                .map(|errors| {
                    errors
                        .iter()
                        .filter(|e| e["signal"] == "SIGKILL")
                        .filter_map(|e| e["pid"].as_u64().map(|pid| pid.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            assert!(
                !unreached.is_empty(),
                "{id}: the recording names a SIGKILL that failed"
            );
            step.result["outcome"] = json!({
                "kind": "failed",
                "error": format!("SIGKILL could not reach pids [{}]", unreached.join(", ")),
            });
            clear_done_frame(&id, step);
        }
        "stop--posix-grace-rescan-empty-no-kill"
        | "stop--win32-taskkill-timeout-survivor-not-in-rescan" => {
            let id = case.case.clone();
            assert_eq!(case.steps.len(), 1, "{id}: the steps this delta derives");
            let grace_ms = case.seed.config["graceMs"].as_u64();
            let last = case.steps[0].spawns.len().checked_sub(1);
            let final_listing = last
                .and_then(|k| case.seed.bridge["spawns"].get(k))
                .cloned()
                .unwrap_or(Value::Null);
            derive_missed_after_grace(&id, &mut case.steps[0], grace_ms, &final_listing);
        }
        "stop--posix-eperm-term-only-pid-no-process" => {
            let id = case.case.clone();
            assert_eq!(case.steps.len(), 1, "{id}: the steps this delta derives");
            let step = &mut case.steps[0];
            let outcome = step.result["outcome"].clone();
            assert_eq!(outcome["kind"], "no-process", "{id}: the recorded outcome");
            let refused: Vec<u64> = step.result["signalErrors"]
                .as_array()
                .map(|errors| {
                    errors
                        .iter()
                        .filter(|e| e["signal"] == "SIGTERM")
                        .filter_map(|e| e["pid"].as_u64())
                        .collect()
                })
                .unwrap_or_default();
            assert!(
                !refused.is_empty(),
                "{id}: the recording names a SIGTERM that failed"
            );
            assert!(step.emits.is_empty(), "{id}: no done frame is owed");
            assert!(step.bus.is_empty(), "{id}: no done event is owed");
            let probes = step.result["probes"]
                .as_u64()
                .unwrap_or_else(|| panic!("{id}: the recorded probes"));
            step.result["probes"] = json!(probes + refused.len() as u64);
            step.result["outcome"] = json!({
                "kind": "not-permitted",
                "folder": outcome["folder"],
                "pids": refused,
            });
            assert!(case.seed.library.is_null(), "{id}: no library is seeded");
            let app_id = step.input["appId"].clone();
            step.rust.push(
                serde_json::from_value(
                    json!({ "channel": NEXT_NOTICE_SEQ, "args": [], "reply": 1 }),
                )
                .expect("the seq call"),
            );
            step.emits.push(
                serde_json::from_value(json!({
                    "channel": STEAM_REQUEST_NOTICE,
                    "args": [{
                        "appId": app_id,
                        "title": "",
                        "kind": stop::NOTICE_NOT_PERMITTED,
                        "seq": 1,
                    }],
                }))
                .expect("the notice emit"),
            );
        }
        other => panic!("{other} is in DELTAS but expected_case has no derivation for it"),
    }
    case
}

/// The quick 261205-dj5 derivation: a grace that ran out with one termed pid alive at every probe, whose
/// final listing does not show it. The stop probes that pid's stamp once after the rescan and answers
/// `failed`; with no launch watch seeded no `done` is owed. Everything is read from the recording.
fn derive_missed_after_grace(
    id: &str,
    step: &mut common::GoldenStep,
    grace_ms: Option<u64>,
    final_listing: &Value,
) {
    let outcome = &step.result["outcome"];
    assert_eq!(outcome["kind"], "stopped", "{id}: the recorded outcome");
    assert_eq!(outcome["killed"], json!([]), "{id}: the recorded killed");
    let termed: Vec<u64> = outcome["termed"]
        .as_array()
        .map(|pids| pids.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default();
    // A grace that ran to its end with one termed pid saw that pid alive at every probe, which is why it
    // is the one probed after the rescan.
    assert_eq!(termed.len(), 1, "{id}: the recording termed one pid");
    assert_eq!(Some(step.at_ms), grace_ms, "{id}: the grace ran out");
    let scan: Vec<u64> = final_listing["scan"]
        .as_array()
        .unwrap_or_else(|| panic!("{id}: the step's last seed spawn is the final listing"))
        .iter()
        .filter_map(Value::as_u64)
        .collect();
    let missed: Vec<String> = termed
        .iter()
        .filter(|pid| !scan.contains(pid))
        .map(u64::to_string)
        .collect();
    assert!(
        !missed.is_empty(),
        "{id}: the final listing misses a termed pid"
    );
    let probes = step.result["probes"]
        .as_u64()
        .unwrap_or_else(|| panic!("{id}: the recorded probes"));
    step.result["outcome"] = json!({
        "kind": "failed",
        "error": format!(
            "pids [{}] still running after the grace, missing from the rescan",
            missed.join(", ")
        ),
    });
    step.result["probes"] = json!(probes + missed.len() as u64);
    clear_done_frame(id, step);
}

/// A recorded log line and the Rust's, compared up to a signal failure's reason.
fn log_key(level: &str, line: &str) -> (String, String) {
    let line = match line.find(" failed: ") {
        Some(i) if line.starts_with("SIGTERM pid ") || line.starts_with("SIGKILL pid ") => {
            &line[..i + " failed: ".len()]
        }
        _ => line,
    };
    (level.to_string(), line.to_string())
}

/// What the stop did, as the recording's `result` members.
struct Observed {
    outcome: Value,
    log: Vec<(String, String)>,
}

fn observed_log(run: &StopRun) -> Vec<(String, String)> {
    run.log
        .iter()
        .map(|(level, line)| {
            let level = match level {
                LogLevel::Info => "info",
                LogLevel::Warn => "warn",
            };
            log_key(level, line)
        })
        .collect()
}

/// The bridge half the TS runs between the two phases (96), from `seed.bridge.cascade`: the per-game
/// bottle (`own` also stops the bottle, `shared` refuses to), the bridge helper and the bottle monitor;
/// or a pending monitor phase alone. Recorded as hand-offs only. `true` when it stopped the app.
fn bridge_half(world: &World, app_id: &str) -> bool {
    let args = json!({ "appId": app_id });
    match world.cascade["bridgeBottle"].as_str() {
        Some(bottle) => {
            if bottle == "own" {
                world.terminal("bridge-bottle-stop", args.clone());
            }
            world.terminal("bridge-helper-stop", args.clone());
            world.terminal("bottle-monitor-stop", args);
            true
        }
        None if world.cascade["monitorPhase"].is_string() => {
            world.terminal("bottle-monitor-stop", args);
            true
        }
        None => false,
    }
}

/// `SteamGame.stop()` as the router runs it: the before phase, the bridge half, the after phase.
fn drive(
    ctx: &LaunchCtx,
    host: &StopHost,
    notices: &NoticeSeq,
    world: &World,
    app_id: &str,
    quit: bool,
) -> Observed {
    if quit {
        // A quit runs the after-bridge part alone (98.5-32): no install cancel, no tracked kill, no bridge half.
        let handle = host.watches.get(app_id);
        let run = stop::stop_for_quit(ctx, host, app_id);
        if handle.is_some_and(|h| h.is_cancelled()) {
            world.terminal("watch-cancel", json!({ "appId": app_id }));
        }
        return Observed {
            outcome: run.outcome.to_json(),
            log: observed_log(&run),
        };
    }
    let stopped = Observed {
        outcome: Value::Null,
        log: Vec::new(),
    };
    match stop::stop_native(ctx, host, notices, app_id, StopPhase::BeforeBridge) {
        PhaseResult::Continue => {}
        PhaseResult::Stopped(_) => return stopped,
        PhaseResult::Finished { .. } => panic!("the before phase finished a stop"),
    }
    if bridge_half(world, app_id) {
        return stopped;
    }
    let handle = host.watches.get(app_id);
    let PhaseResult::Finished { run, .. } =
        stop::stop_native(ctx, host, notices, app_id, StopPhase::AfterBridge)
    else {
        panic!("the after phase did not finish");
    };
    // The watch is cancelled first in the after phase, and nothing else there is a hand-off.
    if handle.is_some_and(|h| h.is_cancelled()) {
        world.terminal("watch-cancel", json!({ "appId": app_id }));
    }
    Observed {
        outcome: run.outcome.to_json(),
        log: observed_log(&run),
    }
}

/// Replays a recorded case as the replay expects it ([`expected_case`]).
fn replay(original: &GoldenCase) -> Vec<String> {
    replay_case(expected_case(at_oracle_home(original)))
}

/// Replays `case` exactly as given (a recording already at [`ORACLE_HOME`], or a case derived from one).
fn replay_case(case: GoldenCase) -> Vec<String> {
    replay_case_via(case, false)
}

/// [`replay_case`], the stop run as a quit runs it (`quit`: [`stop::stop_for_quit`]) or as the router does.
fn replay_case_via(case: GoldenCase, quit: bool) -> Vec<String> {
    let home = FakeHome::new();
    let scripted = Scripted::new(&case, &home);
    let world = Arc::new(World::new(&case, scripted.clone()));
    let ports = Arc::new(WorldPorts(world.clone()));
    let mut ctx = build_ctx(&case, &scripted, &home);
    ctx.spawner = ports.clone();
    ctx.kill = ports.clone();
    ctx.install = ports.clone();
    ctx.clock = ports.clone();
    let host = StopHost {
        libraries: ports.clone(),
        procs: ports.clone(),
        tracked: ports.clone(),
        watches: Arc::new(WatchRegistry::new()),
    };
    if let Some(watch) = case.seed.bridge["cascade"]["watch"].as_object() {
        let handle = WatchHandle::new();
        if watch.get("shown") == Some(&Value::Bool(true)) {
            handle.mark_shown();
        }
        for step in &case.steps {
            host.watches.insert(
                step.input["appId"].as_str().unwrap_or_default(),
                handle.clone(),
            );
        }
    }

    let notices = NoticeSeq::new();
    let mut problems = Vec::new();
    for (i, step) in case.steps.iter().enumerate() {
        let at = format!("{} step {i} ({})", case.case, step.op);
        scripted.begin(step);
        *locked(&world.now_ms) = BASE_MS;
        let app_id = step.input["appId"].as_str().unwrap_or_default();
        let got = drive(&ctx, &host, &notices, &world, app_id, quit);

        let want_outcome = &step.result["outcome"];
        if &got.outcome != want_outcome {
            problems.push(format!(
                "{at}: outcome recorded {want_outcome}, the Rust answered {}",
                got.outcome
            ));
        }
        let want_log: Vec<(String, String)> = step.result["log"]
            .as_array()
            .map(|lines| {
                lines
                    .iter()
                    .map(|l| log_key(l[0].as_str().unwrap_or(""), l[1].as_str().unwrap_or("")))
                    .collect()
            })
            .unwrap_or_default();
        if got.log != want_log {
            problems.push(format!(
                "{at}: log recorded {want_log:?}, the Rust logged {:?}",
                got.log
            ));
        }
        let terminals = Value::Array(locked(&world.terminals).drain(..).collect());
        if terminals != step.result["terminals"] {
            problems.push(format!(
                "{at}: terminals recorded {}, the Rust made {terminals}",
                step.result["terminals"]
            ));
        }
        let probes = *locked(&world.probes);
        if Some(probes) != step.result["probes"].as_u64() {
            problems.push(format!(
                "{at}: probes recorded {}, the Rust probed {probes}",
                step.result["probes"]
            ));
        }
        let at_ms = world.now() - BASE_MS;
        if at_ms != step.at_ms {
            problems.push(format!(
                "{at}: settled at {} ms in the recording, at {at_ms} ms in the Rust",
                step.at_ms
            ));
        }
        if let Err(lines) = scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
    }
    problems
}

/// The recorded stop case `case_id`, as loaded.
fn stop_case(case_id: &str) -> GoldenCase {
    let (cases, _) = load_family_in(&golden_root(), "stop");
    cases
        .into_iter()
        .find(|c| c.case == case_id)
        .unwrap_or_else(|| panic!("no stop case {case_id}"))
}

fn one(case_id: &str) {
    let problems = replay(&stop_case(case_id));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The tracer: two pids under the install folder obey SIGTERM 500 ms later; Steam is listed and never
/// touched.
#[test]
#[allow(non_snake_case)]
fn stop__posix_term_then_exit() {
    one("stop--posix-term-then-exit");
}

/// Quick 261205-dj5: pid 23175 ignores SIGTERM and the rescan misses it, so the stop answers failed.
#[test]
#[allow(non_snake_case)]
fn stop__posix_grace_rescan_empty_answers_failed() {
    one("stop--posix-grace-rescan-empty-no-kill");
}

/// Quick 261205-dj5: pid 42 ignores the close request and the CIM rescan misses it, so the stop answers failed.
#[test]
#[allow(non_snake_case)]
fn stop__win32_survivor_not_in_rescan_answers_failed() {
    one("stop--win32-taskkill-timeout-survivor-not-in-rescan");
}

/// Quick 261220-kck: the only pid refuses SIGTERM and is still alive, so the stop answers not-permitted.
#[test]
#[allow(non_snake_case)]
fn stop__posix_eperm_term_only_pid_answers_not_permitted() {
    one("stop--posix-eperm-term-only-pid-no-process");
}

/// Quick 261220-kck: a refused pid that is gone by the stamp re-read is not reported as running. Derived
/// from `stop--posix-eperm-term-only-pid-no-process`, whose recorded outcome then stands.
#[test]
fn a_refused_pid_gone_by_the_stamp_reread_answers_no_process() {
    let donor = "stop--posix-eperm-term-only-pid-no-process";
    let mut case = at_oracle_home(&stop_case(donor));
    assert_eq!(case.steps.len(), 1, "{donor}: one step");
    let proc = case.seed.bridge["world"]["procs"]
        .get_mut("23175")
        .unwrap_or_else(|| panic!("{donor}: no pid 23175 in the world"));
    assert!(
        proc.get("alive").is_none(),
        "{donor}: pid 23175 already set"
    );
    proc["alive"] = json!(false);
    case.steps[0].result["probes"] = json!(1);
    let problems = replay_case(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Quick 261220-kck: a not-permitted stop under a launch watch that had shown Playing ends that state with
/// the `done` frame, then sends the notice. The `done` frame and event are the cascade recording's.
#[test]
fn a_not_permitted_stop_under_a_shown_watch_sends_done_then_the_notice() {
    let delta = "stop--posix-eperm-term-only-pid-no-process";
    let mut case = at_oracle_home(&stop_case(delta));
    case.seed.bridge["cascade"] = json!({ "watch": { "shown": true } });
    let mut case = expected_case(case);

    let donor = "stop--cascade-watch-shown-no-process-sends-done";
    let done = stop_case(donor).steps.remove(0);
    assert_eq!(done.input["appId"], "900400", "{donor}: the appId");
    assert_eq!(done.emits.len(), 1, "{donor}: one emit");
    assert_eq!(done.emits[0].args[0]["status"], "done", "{donor}: the emit");
    assert_eq!(done.bus.len(), 1, "{donor}: one bus event");
    assert_eq!(done.bus[0].payload["status"], "done", "{donor}: the event");

    let step = &mut case.steps[0];
    step.result["terminals"]
        .as_array_mut()
        .expect("the recorded terminals")
        .push(json!({ "name": "watch-cancel", "args": { "appId": "900400" } }));
    step.emits.insert(0, done.emits[0].clone());
    step.bus = done.bus;
    let problems = replay_case(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Every recorded case, the cascade included.
#[test]
fn every_stop_case_does_what_the_typescript_did() {
    let (cases, manifest) = load_family_in(&golden_root(), "stop");
    let only = std::env::var("GOLDEN_CASE").ok();
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        if only.as_deref().is_some_and(|c| c != case.case) {
            continue;
        }
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    if only.is_none() {
        assert_eq!(compared, manifest.count, "every manifest case ran");
    }
    report("stop", compared, manifest.floor);
}

/// `stop/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with a reason that names
/// its quick task, and every one is a recorded case.
#[test]
fn the_documented_stop_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = golden_root().join("stop").join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("stop/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut keys: Vec<&str> = deltas.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let mut wanted: Vec<&str> = DELTAS.iter().map(|delta| delta.id).collect();
    wanted.sort_unstable();
    assert_eq!(keys, wanted, "deltas.json names the replay's delta cases");
    let (cases, _) = load_family_in(&golden_root(), "stop");
    for delta in DELTAS {
        let why = deltas[delta.id].as_str().unwrap_or_default();
        assert!(!why.trim().is_empty(), "{}: the reason is empty", delta.id);
        assert!(
            why.contains(delta.quick),
            "{}: the reason names no quick {}",
            delta.id,
            delta.quick
        );
        assert!(
            cases.iter().any(|c| c.case == delta.id),
            "{}: no recorded stop case has this id",
            delta.id
        );
    }
}

/// A donor recording with one pid's SIGKILL refused (`killError: EPERM`), at [`ORACLE_HOME`]. Asserts the
/// donor still has the shape the derived case relies on: one step, the pid in the world, the recorded
/// outcome `stopped` with `killed` as given.
fn refused_kill_case(donor: &str, pid: u32, recorded_killed: Value) -> GoldenCase {
    let mut case = at_oracle_home(&stop_case(donor));
    assert_eq!(case.steps.len(), 1, "{donor}: one step");
    let procs = &mut case.seed.bridge["world"]["procs"];
    let proc = procs
        .get_mut(pid.to_string())
        .unwrap_or_else(|| panic!("{donor}: no pid {pid} in the world"));
    assert!(
        proc.get("killError").is_none(),
        "{donor}: pid {pid} already refuses"
    );
    proc["killError"] = json!("EPERM");
    let outcome = &case.steps[0].result["outcome"];
    assert_eq!(outcome["kind"], "stopped", "{donor}: the recorded outcome");
    assert_eq!(
        outcome["killed"], recorded_killed,
        "{donor}: the recorded killed"
    );
    case
}

/// The recorded log as `[level, line]` pairs.
fn recorded_log(case: &GoldenCase) -> Vec<Value> {
    case.steps[0].result["log"]
        .as_array()
        .expect("the recorded log")
        .clone()
}

/// Two survivors, one SIGKILL refused (quick 261205-u22): the stop is `failed` naming only the refused pid,
/// and the killed one is still logged as SIGKILLed. Derived from `stop--posix-survivors-killed-after-grace`.
#[test]
fn a_partial_force_step_fails_the_stop_with_the_unreached_pid() {
    let donor = "stop--posix-survivors-killed-after-grace";
    let mut case = refused_kill_case(donor, 23176, json!([23175, 23176]));
    let log = recorded_log(&case);
    assert_eq!(log.len(), 2, "{donor}: the recorded log");
    let ignored = log[1][1].as_str().expect("the recorded force-step line");
    assert!(
        ignored.ends_with("ignored SIGTERM: SIGKILL pids [23175, 23176]"),
        "{donor}: the recorded force-step line is {ignored}"
    );
    let ignored = ignored.replace("[23175, 23176]", "[23175]");
    let step = &mut case.steps[0];
    step.result["outcome"] =
        json!({ "kind": "failed", "error": "SIGKILL could not reach pids [23176]" });
    step.result["log"] = json!([
        log[0].clone(),
        ["warn", "SIGKILL pid 23176 failed: "],
        [log[1][0].clone(), ignored],
    ]);
    clear_done_frame(donor, step);
    let problems = replay_case(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// A win32 survivor whose `TerminateProcess` is refused (quick 261205-u22): the stop is `failed` with the
/// win32 wording and no force-ended line. Derived from `stop--win32-unconfirmed-survivor-terminated`.
#[test]
fn a_refused_terminate_process_fails_the_win32_stop() {
    let donor = "stop--win32-unconfirmed-survivor-terminated";
    let mut case = refused_kill_case(donor, 42, json!([42]));
    assert_eq!(case.platform, "win32", "{donor}: the platform");
    let log = recorded_log(&case);
    assert_eq!(log.len(), 3, "{donor}: the recorded log");
    let forced = log[2][1].as_str().expect("the recorded force-step line");
    assert!(
        forced.ends_with("ignored the close request: force-ended pids [42]"),
        "{donor}: the recorded force-step line is {forced}"
    );
    let step = &mut case.steps[0];
    step.result["outcome"] = json!({ "kind": "failed", "error": "could not force-end pids [42]" });
    step.result["log"] = json!([
        log[0].clone(),
        log[1].clone(),
        ["warn", "SIGKILL pid 42 failed: "],
    ]);
    clear_done_frame(donor, step);
    let problems = replay_case(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The donor `stop--posix-survivors-killed-after-grace` as a quit runs it (98.5-32): two pids ignore SIGTERM, so the force
/// step runs after the grace. A quit asks no install cancel and kills no tracked run, so the recorded delegated-install
/// cancel and the `kill-tracked` hand-off are not owed, and it sends no `done` frame; the grace is [`stop::QUIT_GRACE`]
/// (2 s, one stamp probe per 250 ms look and one at the start) where the recording's is 5 s.
fn quit_survivors_case() -> GoldenCase {
    let donor = "stop--posix-survivors-killed-after-grace";
    let mut case = at_oracle_home(&stop_case(donor));
    assert_eq!(case.steps.len(), 1, "{donor}: one step");
    let step = &mut case.steps[0];
    assert_eq!(step.at_ms, 5_000, "{donor}: the recorded grace");
    assert_eq!(step.result["probes"], 21, "{donor}: one probe per look");
    assert_eq!(step.rust.len(), 2, "{donor}: the cancel, then the folder");
    assert_eq!(step.rust[0].channel, "steampoll_install_cancel_delegated");
    step.rust.remove(0);
    clear_done_frame(donor, step);
    step.result["terminals"] = json!([]);
    let looks = stop::QUIT_GRACE.as_millis() as u64 / stop::POLL.as_millis() as u64;
    step.result["probes"] = json!(1 + looks);
    step.at_ms = stop::QUIT_GRACE.as_millis() as u64;
    case
}

/// A game that ignores the close request is force-ended once the quit's 2 s grace has passed, not the router's 5 s:
/// the stop settles at 2000 ms on the scripted clock and signals the same pids, by stamp, and Steam (pid 311) never.
#[test]
fn a_quit_stop_force_ends_a_survivor_after_its_own_shorter_grace() {
    let problems = replay_case_via(quit_survivors_case(), true);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The quit's grace is shorter than the router's and inside the quit's 4 s bound, with the scan and the force step
/// still to run after it.
#[test]
fn the_quit_grace_fits_the_quit_bound() {
    assert!(stop::QUIT_GRACE < stop::GRACE);
    assert!(stop::QUIT_GRACE <= Duration::from_millis(2_000));
}

/// A quit cancels the game's launch watch (so it sends nothing while the window goes away) and sends no `done`.
#[test]
fn a_quit_stop_cancels_the_launch_watch_and_sends_no_done() {
    let mut case = quit_survivors_case();
    case.seed.bridge["cascade"] = json!({ "watch": { "shown": true } });
    // The seeded watch is registered for the step; its cancel is the one hand-off the replay records.
    case.steps[0].result["terminals"] =
        json!([{ "name": "watch-cancel", "args": { "appId": "900400" } }]);
    let problems = replay_case_via(case, true);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
