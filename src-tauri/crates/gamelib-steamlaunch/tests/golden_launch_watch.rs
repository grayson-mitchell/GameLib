//! The `launch_watch` golden family (90.2-02) replayed through `gamelib_steamlaunch::watch` (90.2-10).
//!
//! Every case's steps run through the scripted ports (`tests/common`): each `rust` entry is answered in
//! order (the poller read `steampoll_running_last_app_id`, the win32 claim and its release, the win32
//! RunningAppID read and the ACF installdir read), each `spawns` entry is asserted (argv, class, bound)
//! and answered, and `emits` and `bus` (`gameStatusUpdate`) are compared, as is each step's `atMs` and
//! its `result` (`{status?, cancelled?, shown?, decided, settled, watching}`).
//!
//! The world is the oracle's (`steamLaunchWatch.oracle.test.ts`): the libraries and the installdir, which
//! pids are alive and, on linux, each pid's `/proc/<pid>/exe`. A step's `input.set` changes it before the
//! step runs, as the oracle did. `running` and `lastAppId` need no model here: the Rust reads them
//! through the recorded `rust` replies.
//!
//! Time. The watch runs on its own thread and naps on the ctx's [`Clock`]. Here that clock is stepped: a
//! sleep parks the watch thread until the replay advances the clock past its deadline (`tick`), and the
//! replay then waits until the watch is quiet again: parked in a later sleep, or finished. A `cancel`
//! wakes the parked sleep without moving the clock (a spurious wake, which the watch's nap tolerates),
//! so the watch sees the cancel at once, as the TS `wake()` did, and the replay waits for it to finish.
//! Each frame therefore lands in the step that produced it, at that step's `atMs`.
//!
//! How the TS facts map onto the Rust:
//!
//! - **Liveness.** The TS probed a tracked pid with signal 0 (`pidAlive`); the Rust compares
//!   [`StampedKill::stamp_of`] with the stamp the scan found the pid with. A stamp read while a listing is
//!   being matched answers the pid's stamp whatever `alive` says (the scan found it); a stamp read after a
//!   wake and before the next listing is a liveness probe and answers only for a pid in `alive`.
//! - **The claim.** The TS hold was an async invoke; the Rust hold is in process and has landed when it
//!   answers ([`PollRunningClaims`]). A case seeded `holdPending` keeps the claim in flight
//!   ([`ClaimTicket::pending`]) until a step sets `landClaim`, which lands it with the oracle's claim id
//!   on the replay's thread, as the TS `held.then` did.
//! - **The unexpected error.** The TS reached its catch through a library entry that is not a string
//!   (`join` outside the `try`); the Rust's library list is typed, so the replay answers such a list as
//!   unreadable, which takes the same no-folder path to the same frames.
//!
//! `<HOME>` in a recording is replaced by a fixed posix path before the replay: the posix rules stay posix
//! on any host. The one file the watch reads is Steam's game log under the home (macOS), and there is none
//! there, so a macOS case here is a watch with no Steam log.

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use common::{
    build_ctx, golden_root, load_family_in, report, FakeHome, GoldenCase, Scripted, BASE_MS,
};
use gamelib_launch::game::followed::{
    followed_games, write_followed, FollowedGame, FOLLOWED_VERSION,
};
use gamelib_launch::game::record::RecordMember;
use gamelib_steamlaunch::launch_miss::LaunchMisses;
use gamelib_steamlaunch::ports::{
    Clock, LaunchCtx, ProcSpawn, Signal, Signalled, SpawnOutput, SpawnRequest, StampedKill,
};
use gamelib_steamlaunch::procscan::ProcFacts;
use gamelib_steamlaunch::steam_log;
use gamelib_steamlaunch::stop::{SteamLibraries, StopHost, TrackedRuns};
use gamelib_steamlaunch::watch::{
    self, ClaimTicket, PollRunningClaims, RunningClaims, WatchHost, WatchOptions, WatchRegistry,
    WatchStart,
};
use serde_json::{json, Map, Value};

/// What `<HOME>` stands for in this replay.
const ORACLE_HOME: &str = "/oracle-home";
/// The claim id the oracle's Rust poller answered a hold with (`CLAIM_ID`).
const CLAIM_ID: u64 = 7;
/// How long the replay waits for the watch thread to go quiet before it calls the step a failure.
const QUIET_LIMIT: Duration = Duration::from_secs(10);

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The stamp a scan finds `pid` with.
fn stamp(pid: u32) -> u64 {
    1_000_000 + u64::from(pid)
}

/// The stepped clock's state.
struct ClockState {
    now: u64,
    /// The deadline of the sleep the watch thread is parked in, if it is parked.
    parked: Option<u64>,
    /// Bumped by a cancel: a parked sleep wakes without the clock moving.
    nudges: u64,
}

/// The oracle's world for one case, and the ports that read it.
struct World {
    scripted: Arc<Scripted>,
    clock: Mutex<ClockState>,
    ticked: Condvar,
    alive: Mutex<Vec<u32>>,
    probing: Mutex<bool>,
    /// The numbers the last listing printed: a scan stamps only what it listed.
    listed: Mutex<Vec<u32>>,
    libs: Result<Vec<String>, String>,
    exes: HashMap<u32, String>,
    hold_pending: bool,
    claims: Mutex<Vec<ClaimTicket>>,
    /// The appIds the watch reported as launches that ended with no game.
    misses: Mutex<Vec<String>>,
}

fn pids_of(value: &Value) -> Vec<u32> {
    value
        .as_array()
        .map(|pids| {
            pids.iter()
                .filter_map(|p| p.as_u64().map(|p| p as u32))
                .collect()
        })
        .unwrap_or_default()
}

impl World {
    fn new(case: &GoldenCase, scripted: Arc<Scripted>) -> World {
        let world = &case.seed.bridge["world"];
        let libs = match &world["libs"] {
            Value::Array(libs) => libs
                .iter()
                .map(|l| l.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| "oracle: a library entry is not a string".to_string()),
            _ => Err("oracle: libraries unreadable".to_string()),
        };
        let exes = world["exes"]
            .as_object()
            .map(|exes| {
                exes.iter()
                    .filter_map(|(pid, exe)| Some((pid.parse().ok()?, exe.as_str()?.to_string())))
                    .collect()
            })
            .unwrap_or_default();
        World {
            scripted,
            clock: Mutex::new(ClockState {
                now: BASE_MS,
                parked: None,
                nudges: 0,
            }),
            ticked: Condvar::new(),
            alive: Mutex::new(pids_of(&world["alive"])),
            probing: Mutex::new(false),
            listed: Mutex::new(Vec::new()),
            libs,
            exes,
            hold_pending: world["holdPending"] == Value::Bool(true),
            claims: Mutex::new(Vec::new()),
            misses: Mutex::new(Vec::new()),
        }
    }

    fn now(&self) -> u64 {
        locked(&self.clock).now
    }

    /// `tick`: moves the clock and wakes a sleep whose deadline has passed.
    fn advance(&self, ms: u64) {
        locked(&self.clock).now += ms;
        self.ticked.notify_all();
    }

    /// Wakes a parked sleep without moving the clock.
    fn nudge(&self) {
        locked(&self.clock).nudges += 1;
        self.ticked.notify_all();
    }

    /// Whether the watch thread is parked in a sleep that has not come due.
    fn parked(&self) -> bool {
        let st = locked(&self.clock);
        st.parked.is_some_and(|deadline| deadline > st.now)
    }

    /// `input.set`: the world facts a step changes before it runs.
    fn apply(&self, set: &Value) -> Result<(), String> {
        let Some(set) = set.as_object() else {
            return Ok(());
        };
        for (key, value) in set {
            match key.as_str() {
                "alive" => *locked(&self.alive) = pids_of(value),
                // Read through the recorded `rust` replies.
                "running" | "lastAppId" => {}
                "landClaim" => {
                    if value == &Value::Bool(true) {
                        let claims = locked(&self.claims).clone();
                        for claim in claims {
                            claim.land(Some(CLAIM_ID));
                        }
                    }
                }
                other => return Err(format!("the replay has no model for set.{other}")),
            }
        }
        Ok(())
    }
}

/// The world as the ctx's clock, process ports and the watch's own ports.
struct WorldPorts(Arc<World>);

impl Clock for WorldPorts {
    fn now_ms(&self) -> u64 {
        self.0.now()
    }

    fn sleep(&self, duration: Duration) -> bool {
        // A stamp read after a wake and before the next listing is a liveness probe.
        *locked(&self.0.probing) = true;
        let mut st = locked(&self.0.clock);
        let deadline = st.now + duration.as_millis() as u64;
        let nudge = st.nudges;
        st.parked = Some(deadline);
        while st.now < deadline && st.nudges == nudge {
            st = self.0.ticked.wait(st).unwrap_or_else(|e| e.into_inner());
        }
        st.parked = None;
        true
    }
}

impl ProcSpawn for WorldPorts {
    fn spawn(&self, req: SpawnRequest) -> SpawnOutput {
        // A listing: the stamps read while it is matched are the scan's.
        *locked(&self.0.probing) = false;
        let out = self.0.scripted.spawn(req);
        *locked(&self.0.listed) = out
            .stdout
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|word| word.parse().ok())
            .collect();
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
        if !*locked(&self.0.probing) {
            return locked(&self.0.listed).contains(&pid).then(|| stamp(pid));
        }
        locked(&self.0.alive).contains(&pid).then(|| stamp(pid))
    }

    fn signal(&self, pid: u32, stamp: u64, sig: Signal) -> Result<Signalled, String> {
        // The watch signals nothing: any signal is checked against the (empty) recorded kills.
        self.0.scripted.signal(pid, stamp, sig)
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
    fn kill_tracked(&self, _runner: &str, _key: &str) -> Result<usize, String> {
        Err("the watch never ends a tracked run".to_string())
    }
}

impl RunningClaims for WorldPorts {
    fn hold(&self, ctx: &LaunchCtx, app_id: &str) -> ClaimTicket {
        if !self.0.hold_pending {
            return PollRunningClaims.hold(ctx, app_id);
        }
        // The hold is sent (and recorded with no reply); its claim stays in flight until `landClaim`.
        let app = app_id
            .parse::<u64>()
            .map(Value::from)
            .unwrap_or(Value::Null);
        let _ = ctx
            .poll
            .op("steampoll_running_hold", json!({ "appId": app }));
        let ticket = ClaimTicket::pending();
        locked(&self.0.claims).push(ticket.clone());
        ticket
    }
}

impl LaunchMisses for WorldPorts {
    fn missed(&self, _ctx: &LaunchCtx, app_id: &str) {
        locked(&self.0.misses).push(app_id.to_string());
    }
}

/// The recorded cases whose start window ends a shown Launching with no game (quick 261227-hqg).
const MISSED_CASES: [&str; 3] = [
    "watch--posix-never-detected-start-window",
    "watch--posix-scan-failures-before-playing-wait-out-the-window",
    "watch--win32-never-detected-start-window",
];

/// The case with `<HOME>` spelled [`ORACLE_HOME`], read again from its file.
fn at_oracle_home(case: &GoldenCase) -> GoldenCase {
    let path = golden_root()
        .join("launch_watch")
        .join(format!("{}.json", case.case));
    let text = std::fs::read_to_string(&path).expect("read the case again");
    serde_json::from_str(&text.replace(common::HOME_TOKEN, ORACLE_HOME))
        .expect("the case still parses")
}

/// One replay: the world, the ctx and host over it, and the watch the first `start` began.
struct Run {
    world: Arc<World>,
    ctx: LaunchCtx,
    host: WatchHost,
    watch: Option<WatchStart>,
    /// The case's one appId (a tick names none).
    app: String,
}

impl Run {
    /// The oracle's `{decided, settled, watching}` for `app_id`.
    fn flags(&self, app_id: &str) -> Map<String, Value> {
        let mut out = Map::new();
        let (decided, settled) = self
            .watch
            .as_ref()
            .map_or((false, false), |w| (w.decided(), w.settled()));
        out.insert("decided".into(), json!(decided));
        out.insert("settled".into(), json!(settled));
        out.insert(
            "watching".into(),
            json!(self.host.stop.watches.get(app_id).is_some()),
        );
        out
    }

    /// Waits until the watch thread is parked in a sleep that has not come due, or has finished (or,
    /// with `finished_only`, until it has finished).
    fn quiet(&self, finished_only: bool) -> Result<(), String> {
        let Some(watch) = &self.watch else {
            return Ok(());
        };
        let start = Instant::now();
        loop {
            if watch.settled() || (!finished_only && self.world.parked()) {
                return Ok(());
            }
            if start.elapsed() > QUIET_LIMIT {
                return Err("the watch thread never went quiet".to_string());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    fn step(&mut self, op: &str, input: &Value) -> Result<Value, String> {
        let app_id = input["appId"].as_str().unwrap_or_default().to_string();
        match op {
            "start" => {
                let opts = WatchOptions::from_json(&input["opts"]);
                let log = steam_log::begin(
                    self.ctx.files.as_ref(),
                    &self.ctx.paths.home,
                    self.ctx.platform,
                    &app_id,
                );
                let started = watch::start_watch(&self.ctx, &self.host, &app_id, opts, log);
                let status = started.status.as_str();
                if self.watch.is_none() {
                    self.watch = Some(started);
                }
                self.quiet(false)?;
                let mut out = Map::new();
                out.insert("status".into(), json!(status));
                out.extend(self.flags(&app_id));
                Ok(Value::Object(out))
            }
            "tick" => {
                if let Some(set) = input.get("set") {
                    self.world.apply(set)?;
                }
                self.world
                    .advance(input["ms"].as_u64().ok_or("a tick without ms")?);
                self.quiet(false)?;
                Ok(Value::Object(self.flags(&self.app)))
            }
            "cancel" => {
                let got = watch::cancel_watch(&self.host.stop.watches, &app_id);
                self.world.nudge();
                self.quiet(true)?;
                let mut out = Map::new();
                out.insert("cancelled".into(), json!(got.cancelled));
                out.insert("shown".into(), json!(got.shown));
                out.extend(self.flags(&app_id));
                Ok(Value::Object(out))
            }
            other => Err(format!("the replay has no op {other}")),
        }
    }

    fn new(case: &GoldenCase) -> (Run, Arc<Scripted>, FakeHome) {
        let home = FakeHome::new();
        let scripted = Scripted::new(case, &home);
        let world = Arc::new(World::new(case, scripted.clone()));
        let ports = Arc::new(WorldPorts(world.clone()));
        let mut ctx = build_ctx(case, &scripted, &home);
        ctx.spawner = ports.clone();
        ctx.kill = ports.clone();
        ctx.clock = ports.clone();
        let host = WatchHost {
            stop: StopHost {
                libraries: ports.clone(),
                procs: ports.clone(),
                tracked: ports.clone(),
                watches: Arc::new(WatchRegistry::new()),
            },
            claims: ports.clone(),
            misses: ports,
        };
        let app = case
            .steps
            .iter()
            .find_map(|s| s.input["appId"].as_str())
            .unwrap_or_default()
            .to_string();
        (
            Run {
                world,
                ctx,
                host,
                watch: None,
                app,
            },
            scripted,
            home,
        )
    }
}

fn replay(original: &GoldenCase) -> Vec<String> {
    replay_at_oracle_home(&at_oracle_home(original))
}

/// One replay of a case whose `<HOME>` is already [`ORACLE_HOME`].
fn replay_at_oracle_home(case: &GoldenCase) -> Vec<String> {
    let (mut run, scripted, _home) = Run::new(case);
    let mut problems = Vec::new();
    for (i, step) in case.steps.iter().enumerate() {
        let at = format!("{} step {i} ({})", case.case, step.op);
        scripted.begin(step);
        match run.step(&step.op, &step.input) {
            Ok(result) => {
                if result != step.result {
                    problems.push(format!(
                        "{at}: result recorded {}, the Rust answered {result}",
                        step.result
                    ));
                }
            }
            Err(e) => problems.push(format!("{at}: {e}")),
        }
        let at_ms = run.world.now() - BASE_MS;
        if at_ms != step.at_ms {
            problems.push(format!(
                "{at}: ran at {} ms in the recording, at {at_ms} ms in the Rust",
                step.at_ms
            ));
        }
        if let Err(lines) = scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
    }
    // Leave no watch thread behind: a case that ended with a watch running cancels it (no recorded
    // step follows, so its calls are not compared), and pending claims are dropped.
    if run.host.stop.watches.get(&run.app).is_some() {
        problems.push(format!(
            "{}: a watch was still running after the last step",
            case.case
        ));
        watch::cancel_watch(&run.host.stop.watches, &run.app);
        run.world.nudge();
        let _ = run.quiet(true);
    }
    let expected = if MISSED_CASES.contains(&case.case.as_str()) {
        vec![run.app.clone()]
    } else {
        Vec::new()
    };
    let misses = locked(&run.world.misses).clone();
    if misses != expected {
        problems.push(format!(
            "{}: reported misses {misses:?}, expected {expected:?}",
            case.case
        ));
    }
    locked(&run.world.claims).clear();
    problems
}

fn one(case_id: &str) {
    let (cases, _) = load_family_in(&golden_root(), "launch_watch");
    let case = cases
        .iter()
        .find(|c| c.case == case_id)
        .unwrap_or_else(|| panic!("no launch_watch case {case_id}"));
    let problems = replay(case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The tracer: `[launching, playing, done]` on macOS, each frame at its recorded tick.
#[test]
#[allow(non_snake_case)]
fn watch__posix_normal_launching_playing_done() {
    one("watch--posix-normal-launching-playing-done");
}

/// Every recorded case.
#[test]
fn every_launch_watch_case_does_what_the_typescript_did() {
    let (cases, manifest) = load_family_in(&golden_root(), "launch_watch");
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
    report("launch_watch", compared, manifest.floor);
}

/// 90.3-09: a game already running at Play with no process under the install folder. The watch follows
/// it through the folder, finds nothing, and ends at the start window without a frame of its own (no
/// `launching`, no lone `done`). Built in memory from the amended already-running case: the scan finds
/// no pid and the start window is 6 s.
#[test]
fn an_already_running_game_outside_the_install_folder_ends_silently() {
    let path = golden_root()
        .join("launch_watch")
        .join("watch--posix-already-running-at-play.json");
    let text = std::fs::read_to_string(&path).expect("read the amended case");
    let mut value: Value = serde_json::from_str(&text.replace(common::HOME_TOKEN, ORACLE_HOME))
        .expect("the case parses");
    let none = json!({ "code": 0, "stdout": "  311 -zsh\n" });
    value["seed"]["bridge"]["spawns"] = json!([none, none, none]);
    let steps = value["steps"].as_array().expect("steps").clone();
    let mut start = steps[0].clone();
    start["input"]["opts"] = json!({ "startWindowMs": 6000 });
    let tick = |at: u64, reads_poller: bool, settled: bool| {
        let mut t = steps[2].clone();
        t["rust"] = if reads_poller {
            steps[1]["rust"].clone()
        } else {
            json!([])
        };
        t["emits"] = json!([]);
        t["bus"] = json!([]);
        t["spawns"][0]["reply"] = none.clone();
        t["result"] = json!({ "decided": true, "settled": settled, "watching": !settled });
        t["atMs"] = json!(at);
        t
    };
    value["steps"] = json!([
        start,
        tick(2000, true, false),
        tick(4000, false, false),
        tick(6000, false, true),
    ]);
    let case: GoldenCase = serde_json::from_value(value).expect("the variant parses");
    let problems = replay_at_oracle_home(&case);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Quick 261231-fqv: `case_id` replayed over a registry that keeps records, its frames and results as recorded. Answers
/// the pids the record named after each step, each change once (empty: no record). `planted` is a record left by an
/// earlier run.
fn replay_keeping(case_id: &str, planted: &[u32]) -> Vec<Vec<u32>> {
    let (cases, _) = load_family_in(&golden_root(), "launch_watch");
    let case = cases
        .iter()
        .find(|c| c.case == case_id)
        .unwrap_or_else(|| panic!("no launch_watch case {case_id}"));
    let case = at_oracle_home(case);
    let (mut run, scripted, _home) = Run::new(&case);
    let folder = tempfile::tempdir().expect("a temp app folder");
    run.host.stop.watches = Arc::new(WatchRegistry::keeping(folder.path().to_path_buf()));
    if !planted.is_empty() {
        write_followed(
            folder.path(),
            &FollowedGame {
                version: FOLLOWED_VERSION,
                app_id: run.app.clone(),
                pids: planted
                    .iter()
                    .map(|&pid| RecordMember { pid, stamp: 1 })
                    .collect(),
            },
        )
        .expect("a record");
    }
    let named = || -> Vec<u32> {
        followed_games(folder.path())
            .iter()
            .flat_map(|game| game.pids.iter().map(|p| p.pid))
            .collect()
    };
    let mut seen = vec![named()];
    for step in &case.steps {
        scripted.begin(step);
        let result = run.step(&step.op, &step.input).expect("the step runs");
        assert_eq!(result, step.result, "{case_id} {}", step.op);
        assert_eq!(run.world.now() - BASE_MS, step.at_ms, "{case_id}");
        scripted
            .finish()
            .unwrap_or_else(|lines| panic!("{case_id}: {}", lines.join("\n")));
        let now = named();
        if seen.last() != Some(&now) {
            seen.push(now);
        }
    }
    locked(&run.world.claims).clear();
    seen
}

#[test]
fn a_win32_watch_records_the_tracked_pids_until_done() {
    let seen = replay_keeping("watch--win32-normal-launching-playing-done", &[]);
    assert_eq!(seen, [vec![], vec![42], vec![]]);
}

#[test]
fn a_win32_record_follows_the_successor() {
    let seen = replay_keeping("watch--win32-successor-found-by-confirm-scan", &[]);
    assert_eq!(seen, [vec![], vec![42], vec![77], vec![]]);
}

#[test]
fn a_game_handed_to_the_poller_leaves_no_record() {
    let seen = replay_keeping("watch--posix-poller-hand-back", &[9]);
    assert_eq!(seen, [vec![9], vec![]]);
}
