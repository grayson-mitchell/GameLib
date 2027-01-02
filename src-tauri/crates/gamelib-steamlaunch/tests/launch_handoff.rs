//! A direct launch that hands off to another process (90.2-34, gap G-90.2-4-WATCH): the follow after the
//! leader's exit, Stop reaching a followed game, and the launch and watch lines (Task 2).
//!
//! One scripted world ([`World`]) answers every port over a virtual clock: a `sleep` advances the clock by
//! its duration and waits a real millisecond, so a follow that runs on its own thread walks its start
//! window quickly and deterministically. The world's facts are scripts indexed by how many times the Rust
//! has asked: what `ps` lists under the install folder at the Nth scan, whether the RunningAppID poller
//! reports the appId at the Nth read (the last entry repeats). A test then ends the leader's run through
//! the callback the direct launch handed the (fake) funnel, waits until the follow has left the registry,
//! and compares the `gameStatusUpdate` frames it saw.
//!
//! A second, time-scripted table ([`Timed`]) lists processes by the world's own clock: a process is in
//! every `ps` listing from its `from_ms` to its `until_ms`, counted from [`START_MS`]. The launcher
//! hand-off tests (quick 261206-shw) use it, with a readable `launcher-settings.json` in the install
//! folder, because a launcher's processes come and go on the clock rather than by scan number.
//!
//! POSIX only. `launch_mac_native_without_steam` is the Mac native path: its install folder, binary and the fake
//! file table are POSIX paths, and `is_inside`/`stat` over a Windows host spell them with `\` (90.2-38, CI).
#![cfg(unix)]

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Once};
use std::time::{Duration, Instant};

use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::Catalog;
use gamelib_launch::game::followed::{
    followed_games, followed_path, write_followed, FollowedGame, FOLLOWED_VERSION,
};
use gamelib_launch::game::record::RecordMember;
use gamelib_steamlaunch::adoption::PlayGate;
use gamelib_steamlaunch::direct::{
    self, DirectExit, DirectGames, DirectHost, DirectLaunchKind, DirectLaunchOutcome,
    DirectLaunchVerdict, DirectRun, FollowHost, KnownFixDrm, LaunchPics, LaunchPlan, NoticeSeq,
    OnDirectExit, SteamBottle, Verdict, Warning,
};
use gamelib_steamlaunch::enrich::{Enricher, KnownFixMacArch, MetadataWrite};
use gamelib_steamlaunch::launch_miss::LaunchMisses;
use gamelib_steamlaunch::play::{self, BridgeOutcome, PlayHost, PlayTerminals};
use gamelib_steamlaunch::ports::{
    AuthTrigger, Clock, EngineOps, FileStat, Files, FlightBegin, Flights, Frontend, GameSpawn,
    GameStarted, InstallOps, LaunchCtx, LaunchOwner, LaunchPaths, LaunchStore, LaunchStoreName,
    NetworkState, Notifier, OnGameExit, Opener, PollOps, ProcSpawn, Recent, Signal, Signalled,
    SpawnOutput, SpawnRequest, StampedKill, SteamWindow, StoreEnrich,
};
use gamelib_steamlaunch::procscan::ProcFacts;
use gamelib_steamlaunch::resume::{self, ResumeReport};
use gamelib_steamlaunch::route::{
    AuthLease, BottleMonitors, LeaseRelease, RouteHost, SteamBottleFacts,
};
use gamelib_steamlaunch::steam_log::{self, SteamLaunchLog};
use gamelib_steamlaunch::stop::{
    self, PhaseResult, SteamLibraries, StopHost, StopPhase, TrackedRuns,
};
use gamelib_steamlaunch::watch::{
    self, PollRunningClaims, WatchHost, WatchOptions, WatchRegistry, WatchStart, WatchStatus,
};
use serde_json::{json, Value};

const STEAM_ROOT: &str = "/lib/Steam";
/// The world's clock at the launch (and at the world's start).
const START_MS: u64 = 1_800_000_000_000;
/// The ctx's home, and the Paradox root, bootstrapper and launcher under it.
const PARADOX_ROOT: &str = "/nonexistent-home/Library/Application Support/Paradox Interactive";
const PARADOX_LAUNCHER: &str = "/nonexistent-home/Library/Application Support/Paradox Interactive/launcher-v2.2026.15/Paradox Launcher.app/Contents/MacOS/Paradox Launcher";
/// Steam's game log under the rig's home (the macOS claim signal, 90.5-15).
const STEAM_GAME_LOG: &str =
    "/nonexistent-home/Library/Application Support/Steam/logs/gameprocess_log.txt";
/// A launch option the scripted Steam log line carries, which no captured log line may repeat (T-90.5-35).
const SECRET_OPTION: &str = "-secret-launch-option";
/// The pid the world's `start` answers for the leader; a scripted attach line names the same pid when
/// Steam attached to the process GameLib launched (90.5-20, G-90.5-5).
const SPAWN_PID: u32 = 4_000;
const PARADOX_BOOTSTRAPPER: &str =
    "/nonexistent-home/Library/Application Support/Paradox Interactive/bootstrapper-v2";
/// A Stellaris-shaped `launcher-settings.json`.
const STELLARIS_SETTINGS: &str = r#"{"gameId":"stellaris","version":"v4.0.0","distPlatform":"steam","exePath":"./stellaris.app/Contents/MacOS/stellaris","exeArgs":[]}"#;
/// A process that runs from `from_ms` to `until_ms` after [`START_MS`].
struct Timed {
    pid: u32,
    argv: String,
    from_ms: u64,
    until_ms: u64,
}
/// How long a test waits in real time before it calls a watch stuck. A watch naps 100 ms of the virtual clock at a
/// time, and each nap is a real sleep of 1 ms that took about 8 ms on the macOS runner, so 150 virtual seconds need
/// about 12 real ones there.
const LIMIT: Duration = Duration::from_secs(60);

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The folder `app_id` installs into (what the scripted ACF installdir resolves to).
fn folder_of(_app_id: &str) -> String {
    format!("{STEAM_ROOT}/steamapps/common/Game")
}

fn stamp(pid: u32) -> u64 {
    1_000_000 + u64::from(pid)
}

// ---------------------------------------------------------------------------------------------
// The log capture (Task 2): every record, every thread, installed once for this binary
// ---------------------------------------------------------------------------------------------

static RECORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _metadata: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        let line = format!("{} {}", record.level(), record.args());
        locked(&RECORDS).push(line);
    }
    fn flush(&self) {}
}

fn install_logger() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        static CAPTURE: Capture = Capture;
        log::set_logger(&CAPTURE).expect("install the capture logger");
        log::set_max_level(log::LevelFilter::Trace);
    });
}

/// The captured lines that name `app_id` (each test has its own appId, so tests share the logger).
fn lines_for(app_id: &str) -> Vec<String> {
    locked(&RECORDS)
        .iter()
        .filter(|l| l.contains(app_id))
        .cloned()
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The scripted world
// ---------------------------------------------------------------------------------------------

struct World {
    /// The appId the RunningAppID poller reports while a claim is scripted.
    app_id: String,
    /// What `ps` lists inside the install folder at the Nth scan (the last entry repeats).
    scans: Vec<Vec<u32>>,
    /// Whether the RunningAppID poller reports the appId at the Nth read (the last entry repeats).
    claims: Vec<bool>,
    now: AtomicU64,
    scan_count: AtomicU64,
    claim_reads: AtomicU64,
    /// Pids that are alive (a pid not here has no stamp).
    alive: Mutex<Vec<u32>>,
    signals: Mutex<Vec<(u32, &'static str)>>,
    /// Every frame sent on `gameStatusUpdate`, in order, then every other channel.
    statuses: Mutex<Vec<String>>,
    channels: Mutex<Vec<String>>,
    /// Every `steamRequestNotice` pushed: its `kind` and the clock when it went out (ms after [`START_MS`]).
    notice_log: Mutex<Vec<(String, u64)>>,
    exits: Mutex<Vec<OnDirectExit>>,
    /// The time-scripted processes every `ps` lists while their span covers the clock.
    timed: Mutex<Vec<Timed>>,
    /// The lines Steam's game log gains: when (ms after [`START_MS`]) each is appended, and its text.
    steam_log: Mutex<Vec<(u64, Vec<u8>)>>,
    /// Whether reading Steam's game log fails (the log exists and has a length, but cannot be read).
    steam_log_unreadable: AtomicBool,
    /// Whether Steam itself runs (`pgrep` finds it). A crashed Steam never logs its removal of a run.
    steam_alive: AtomicBool,
    /// The body `{install folder}/launcher-settings.json` reads as, when the game declares a launcher.
    settings: Mutex<Option<String>>,
    /// Every frame and channel emitted, in order (`status:<status>`, `channel:<name>`).
    order: Mutex<Vec<String>>,
    /// The appIds whose per-game "Launch without Steam" setting is on.
    setting_on: Mutex<HashSet<String>>,
    /// Every `bridge_launch` the Play terminal was asked for: the appId and the without-Steam arguments (97.3-08).
    bridge_calls: Mutex<Vec<(String, Option<Vec<String>>)>>,
    /// What the next `bridge_launch` calls answer (empty: `Started`), and whether they block until released.
    bridge_answers: Mutex<std::collections::VecDeque<Result<BridgeOutcome, String>>>,
    bridge_hold: Mutex<bool>,
    bridge_changed: std::sync::Condvar,
    /// How many OS notices the world's notifier showed (a joiner's "already starting").
    notices: AtomicU64,
    /// The appId of every launch the watch reported as ended with no game.
    misses: Mutex<Vec<String>>,
    /// Whether `/usr/bin/open` appends Steam's launch line to the game log at once.
    open_launches: AtomicBool,
    /// Whether every `ps` fails.
    ps_fails: AtomicBool,
    /// How many times `pgrep` ran.
    pgrep_runs: AtomicU64,
    shutdown: Shutdown,
}

impl World {
    fn new(app_id: &str, scans: Vec<Vec<u32>>, claims: Vec<bool>) -> Arc<World> {
        let mut alive: Vec<u32> = scans.iter().flatten().copied().collect();
        // Steam itself runs, outside the folder: it must never be followed or signalled.
        alive.push(STEAM_PID);
        alive.sort_unstable();
        alive.dedup();
        Arc::new(World {
            app_id: app_id.to_string(),
            scans,
            claims,
            now: AtomicU64::new(START_MS),
            scan_count: AtomicU64::new(0),
            claim_reads: AtomicU64::new(0),
            alive: Mutex::new(alive),
            signals: Mutex::new(Vec::new()),
            statuses: Mutex::new(Vec::new()),
            channels: Mutex::new(Vec::new()),
            notice_log: Mutex::new(Vec::new()),
            exits: Mutex::new(Vec::new()),
            timed: Mutex::new(Vec::new()),
            steam_log: Mutex::new(Vec::new()),
            steam_log_unreadable: AtomicBool::new(false),
            steam_alive: AtomicBool::new(true),
            settings: Mutex::new(None),
            order: Mutex::new(Vec::new()),
            setting_on: Mutex::new(HashSet::new()),
            bridge_calls: Mutex::new(Vec::new()),
            bridge_answers: Mutex::new(std::collections::VecDeque::new()),
            bridge_hold: Mutex::new(false),
            bridge_changed: std::sync::Condvar::new(),
            notices: AtomicU64::new(0),
            misses: Mutex::new(Vec::new()),
            open_launches: AtomicBool::new(false),
            ps_fails: AtomicBool::new(false),
            pgrep_runs: AtomicU64::new(0),
            shutdown: Shutdown::new(),
        })
    }

    fn advance(&self, ms: u64) {
        self.now.fetch_add(ms, Ordering::SeqCst);
    }

    fn statuses(&self) -> Vec<String> {
        locked(&self.statuses).clone()
    }

    fn elapsed(&self) -> u64 {
        self.now.load(Ordering::SeqCst) - START_MS
    }

    /// Scripts a process on the clock; its stamp is readable while one of its spans covers the clock.
    fn script(&self, pid: u32, argv: &str, from_ms: u64, until_ms: u64) {
        locked(&self.timed).push(Timed {
            pid,
            argv: argv.to_string(),
            from_ms,
            until_ms,
        });
        let mut alive = locked(&self.alive);
        if !alive.contains(&pid) {
            alive.push(pid);
        }
    }

    /// Scripts one line Steam's game log gains `at_ms` after [`START_MS`].
    fn script_steam_log(&self, at_ms: u64, line: &str) {
        self.script_steam_log_raw(at_ms, format!("{line}\n").as_bytes());
    }

    /// Scripts raw bytes Steam's game log gains `at_ms` after [`START_MS`] (no newline added, so a line
    /// can arrive in two pieces).
    fn script_steam_log_raw(&self, at_ms: u64, bytes: &[u8]) {
        locked(&self.steam_log).push((at_ms, bytes.to_vec()));
    }

    /// Steam's game log as the world's clock sees it: every scripted line due by now, in time order.
    fn steam_log_now(&self) -> Vec<u8> {
        let elapsed = self.elapsed();
        let mut due: Vec<(u64, Vec<u8>)> = locked(&self.steam_log)
            .iter()
            .filter(|(at, _)| *at <= elapsed)
            .cloned()
            .collect();
        due.sort_by_key(|(at, _)| *at);
        due.into_iter().flat_map(|(_, bytes)| bytes).collect()
    }

    fn order(&self) -> Vec<String> {
        locked(&self.order).clone()
    }

    /// How many times GameLib's window was asked to come to the front (90.5-17).
    fn raises(&self) -> usize {
        locked(&self.order).iter().filter(|e| *e == "raise").count()
    }

    fn scans_made(&self) -> u64 {
        self.scan_count.load(Ordering::SeqCst)
    }

    fn pick<T: Clone>(script: &[T], n: u64, empty: T) -> T {
        script
            .get(usize::try_from(n).unwrap_or(usize::MAX))
            .or(script.last())
            .cloned()
            .unwrap_or(empty)
    }
}

const STEAM_PID: u32 = 50;

/// Steam's tracked-process line for `app_id` with a launch command (Steam created the game's process).
fn launch_line(app_id: &str) -> String {
    let folder = folder_of(app_id);
    format!(
        "[2026-12-07 21:23:17] AppID {app_id} adding PID 38360 as a tracked process \"'{folder}/Game.app' {SECRET_OPTION}\""
    )
}

impl LaunchOwner for World {
    fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
        Err("world:owner".to_string())
    }
    fn entry(&self, _app_id: &str) -> Option<Value> {
        Some(json!({ "title": "Hand-off Game" }))
    }
    fn metadata(&self, _app_id: &str) -> Option<Value> {
        None
    }
    fn bridge_failed(&self, _app_id: &str) -> bool {
        false
    }
    fn running_bridged_app_id(&self) -> Result<u32, String> {
        Ok(0)
    }
}

impl PollOps for World {
    fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
        match op {
            "steampoll_running_last_app_id" => {
                let n = self.claim_reads.fetch_add(1, Ordering::SeqCst);
                let reported = World::pick(&self.claims, n, false);
                Ok(json!(if reported { self.app_id.as_str() } else { "0" }))
            }
            "steampoll_next_notice_seq" => Ok(json!(1)),
            _ => Ok(Value::Null),
        }
    }
}

impl InstallOps for World {
    fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
        match op {
            "steaminstall_read_acf_installdir" => Ok(json!("Game")),
            _ => Err("world:install".to_string()),
        }
    }
}

impl StoreEnrich for World {
    fn enrich(&self, _args: Value, _bound: Duration) -> Result<Value, String> {
        Err("world:enrich".to_string())
    }
}

impl EngineOps for World {
    fn op(&self, _op: &str, _args: Value) -> Result<Value, String> {
        Err("world:engine".to_string())
    }
}

impl AuthTrigger for World {
    fn note(&self, _trigger: &str) -> Result<(), String> {
        Ok(())
    }
}

impl Flights for World {
    fn begin(&self, _runner: &str, _app_name: &str) -> Result<FlightBegin, String> {
        Ok(FlightBegin::Lead("flight-1".to_string()))
    }
    fn wait(&self, _join_id: &str) -> Result<Value, String> {
        Err("world:flights".to_string())
    }
    fn end(&self, _flight_id: &str, _result: Value) -> bool {
        true
    }
}

impl Recent for World {
    fn add(&self, _args: Value) -> Result<(), String> {
        Ok(())
    }
}

impl Notifier for World {
    fn show(&self, _title: &str, _body: &str) -> Result<Value, String> {
        self.notices.fetch_add(1, Ordering::SeqCst);
        Ok(Value::Null)
    }
}

impl SteamWindow for World {
    fn raise(&self) -> Result<Value, String> {
        Ok(Value::Null)
    }
}

impl Frontend for World {
    fn emit(&self, channel: &str, payload: Value) {
        if channel == "gameStatusUpdate" {
            let status = payload[0]["status"].as_str().unwrap_or("?").to_string();
            locked(&self.order).push(format!("status:{status}"));
            locked(&self.statuses).push(status);
        } else {
            locked(&self.order).push(format!("channel:{channel}"));
            locked(&self.channels).push(channel.to_string());
            if channel == "steamRequestNotice" {
                let kind = payload[0]["kind"].as_str().unwrap_or("?").to_string();
                locked(&self.notice_log).push((kind, self.elapsed()));
            }
        }
    }
    fn bus(&self, _event: &str, _payload: Value) {}
    fn raise_main_window(&self) {
        locked(&self.order).push("raise".to_string());
    }
}

impl Opener for World {
    fn open(&self, _url: &str) -> Result<(), String> {
        Ok(())
    }
}

impl NetworkState for World {
    fn offline(&self) -> bool {
        false
    }
}

impl ProcSpawn for World {
    fn spawn(&self, req: SpawnRequest) -> SpawnOutput {
        if req.argv.first().is_some_and(|a| a == "/usr/bin/pgrep") {
            self.pgrep_runs.fetch_add(1, Ordering::SeqCst);
            return if self.steam_alive.load(Ordering::SeqCst) {
                SpawnOutput {
                    code: Some(0),
                    stdout: format!("{STEAM_PID}\n"),
                    ..SpawnOutput::default()
                }
            } else {
                SpawnOutput {
                    code: Some(1),
                    ..SpawnOutput::default()
                }
            };
        }
        // `ps` lists the scripted pids (the Steam route also opens its `steam://` URL through `open`).
        if req.argv.first().is_none_or(|a| a != "/bin/ps") {
            assert!(
                req.argv.first().is_some_and(|a| a == "/usr/bin/open"),
                "unexpected spawn {:?}",
                req.argv
            );
            if self.open_launches.load(Ordering::SeqCst) {
                self.script_steam_log(self.elapsed(), &launch_line(&self.app_id));
            }
            return SpawnOutput {
                code: Some(0),
                ..SpawnOutput::default()
            };
        }
        let n = self.scan_count.fetch_add(1, Ordering::SeqCst);
        if self.ps_fails.load(Ordering::SeqCst) {
            return SpawnOutput {
                code: Some(1),
                ..SpawnOutput::default()
            };
        }
        let folder = folder_of("");
        let mut out = format!(
            "{STEAM_PID} /Applications/Steam.app/Contents/MacOS/steam_osx\n60 /Applications/Launcher.app/Contents/MacOS/launcher\n"
        );
        for pid in World::pick(&self.scans, n, Vec::new()) {
            out.push_str(&format!("{pid} {folder}/Game.app/Contents/MacOS/Game\n"));
        }
        let elapsed = self.elapsed();
        for t in locked(&self.timed).iter() {
            if t.from_ms <= elapsed && elapsed < t.until_ms {
                out.push_str(&format!("{} {}\n", t.pid, t.argv));
            }
        }
        SpawnOutput {
            code: Some(0),
            stdout: out,
            ..SpawnOutput::default()
        }
    }
    fn spawn_game(&self, _game: GameSpawn, _on_exit: OnGameExit) -> Result<GameStarted, String> {
        Err("world:spawn".to_string())
    }
}

impl StampedKill for World {
    fn stamp_of(&self, pid: u32) -> Option<u64> {
        // A process scripted on the clock is alive only inside one of its spans.
        let elapsed = self.elapsed();
        {
            let timed = locked(&self.timed);
            let mut spans = timed.iter().filter(|t| t.pid == pid).peekable();
            if spans.peek().is_some()
                && !spans.any(|t| t.from_ms <= elapsed && elapsed < t.until_ms)
            {
                return None;
            }
        }
        locked(&self.alive).contains(&pid).then(|| stamp(pid))
    }
    fn signal(&self, pid: u32, _stamp: u64, sig: Signal) -> Result<Signalled, String> {
        let name = match sig {
            Signal::Term => "term",
            Signal::Kill => "kill",
        };
        locked(&self.signals).push((pid, name));
        locked(&self.alive).retain(|p| *p != pid);
        Ok(Signalled::Sent)
    }
}

impl LaunchStore for World {
    fn get(&self, _store: LaunchStoreName, _key: &str) -> Option<Value> {
        None
    }
    fn set(&self, _store: LaunchStoreName, _key: &str, _value: Value) -> Result<(), String> {
        Ok(())
    }
    fn remove(&self, _store: LaunchStoreName, _key: &str) -> Result<bool, String> {
        Ok(false)
    }
    fn keys(&self, _store: LaunchStoreName) -> Vec<String> {
        Vec::new()
    }
    fn global_settings(&self) -> Option<Value> {
        None
    }
    fn game_settings(&self, app_id: &str) -> Option<Value> {
        locked(&self.setting_on)
            .contains(app_id)
            .then(|| json!({ "launchWithoutSteam": true }))
    }
    fn bridge_record(&self, _app_id: &str) -> Option<Value> {
        None
    }
    fn replace_bridge_record(&self, _app_id: &str, _record: Option<Value>) -> Result<bool, String> {
        Ok(false)
    }
    fn set_metadata_subkey(&self, _: &str, _: &str, _: Value) -> Result<bool, String> {
        Ok(false)
    }
}

impl Clock for World {
    fn now_ms(&self) -> u64 {
        self.now.load(Ordering::SeqCst)
    }
    fn sleep(&self, duration: Duration) -> bool {
        if self.shutdown.token().is_cancelled() {
            return false;
        }
        self.advance(duration.as_millis() as u64);
        std::thread::sleep(Duration::from_millis(1));
        true
    }
}

impl Files for World {
    fn stat(&self, path: &Path) -> Option<FileStat> {
        let len = if path == Path::new(STEAM_GAME_LOG) {
            self.steam_log_now().len() as u64
        } else {
            1
        };
        Some(FileStat {
            is_file: true,
            is_dir: false,
            len,
            mtime_ms: Some(1),
        })
    }
    fn read(&self, path: &Path, _max_len: u64) -> Result<Vec<u8>, String> {
        let marker = PathBuf::from(folder_of("")).join("launcher-settings.json");
        match locked(&self.settings).as_ref() {
            Some(body) if path == marker => Ok(body.clone().into_bytes()),
            _ => Err("world:files".to_string()),
        }
    }
    fn read_range(&self, path: &Path, offset: u64, len: u64) -> Result<Vec<u8>, String> {
        if path != Path::new(STEAM_GAME_LOG) || self.steam_log_unreadable.load(Ordering::SeqCst) {
            return Err("world:files".to_string());
        }
        let log = self.steam_log_now();
        let from = usize::try_from(offset).unwrap_or(usize::MAX).min(log.len());
        let to = from
            .saturating_add(usize::try_from(len).unwrap_or(usize::MAX))
            .min(log.len());
        Ok(log[from..to].to_vec())
    }
    fn list_dir(&self, _path: &Path, _max_entries: usize) -> Result<Vec<String>, String> {
        Err("world:files".to_string())
    }
}

impl SteamLibraries for World {
    fn steam_libraries(&self) -> Result<Vec<String>, String> {
        Ok(vec![STEAM_ROOT.to_string()])
    }
}

impl ProcFacts for World {
    fn read_exe(&self, _pid: u32) -> Option<String> {
        None
    }
    fn realpath(&self, path: &str) -> String {
        path.to_string()
    }
    fn system_root(&self) -> Option<String> {
        None
    }
}

impl TrackedRuns for World {
    fn kill_tracked(&self, _runner: &str, _key: &str) -> Result<usize, String> {
        // The leader is gone: nothing tracked to end.
        Ok(0)
    }
}

impl DirectGames for World {
    fn start(
        &self,
        _ctx: &LaunchCtx,
        _run: DirectRun,
        on_exit: OnDirectExit,
    ) -> Result<GameStarted, String> {
        locked(&self.exits).push(on_exit);
        Ok(GameStarted {
            pid: SPAWN_PID,
            stamp: Some(stamp(SPAWN_PID)),
        })
    }
}

impl LaunchPics for World {
    fn launch_product_info(&self, _app_id: u32) -> Result<Option<Value>, String> {
        Ok(None)
    }
}

impl KnownFixDrm for World {
    fn drm(&self, _app_id: &str) -> Result<Option<Value>, String> {
        Ok(None)
    }
}

impl SteamBottle for World {
    fn stored_name(&self) -> Option<String> {
        None
    }
}

impl MetadataWrite for World {
    fn set_if_unchanged(
        &self,
        _app_id: &str,
        _expected: Option<&Value>,
        _entry: Value,
        _now_ms: u64,
    ) -> Result<bool, String> {
        Ok(false)
    }
}

impl KnownFixMacArch for World {
    fn mac_arch(&self, _app_id: &str) -> Result<Option<Value>, String> {
        Ok(None)
    }
}

impl SteamBottleFacts for World {
    fn is_ready(&self, _ctx: &LaunchCtx) -> bool {
        false
    }
    fn crossover_installed(&self, _ctx: &LaunchCtx) -> bool {
        false
    }
    fn wine_bin_hints(&self) -> Vec<String> {
        Vec::new()
    }
    fn wine_version(&self) -> Option<Value> {
        None
    }
}

impl BottleMonitors for World {
    fn phase(&self, _app_id: &str) -> Option<String> {
        None
    }
}

impl AuthLease for World {
    fn acquire(&self, _reason: &str, _app_id: &str) -> Result<LeaseRelease, String> {
        Err("signed-out".to_string())
    }
}

fn ctx(world: &Arc<World>) -> LaunchCtx {
    LaunchCtx {
        owner: world.clone(),
        poll: world.clone(),
        install: world.clone(),
        enrich: world.clone(),
        auth: world.clone(),
        engine: world.clone(),
        flights: world.clone(),
        recent: world.clone(),
        notifier: world.clone(),
        steam_window: world.clone(),
        frontend: world.clone(),
        opener: world.clone(),
        network: world.clone(),
        spawner: world.clone(),
        kill: world.clone(),
        store: world.clone(),
        clock: world.clone(),
        files: world.clone(),
        paths: LaunchPaths {
            home: PathBuf::from("/nonexistent-home"),
            app_folder: PathBuf::from("/nonexistent-app"),
            user_data: PathBuf::from("/nonexistent-app"),
            fixes: PathBuf::from("/nonexistent-app/fixes"),
            bundled_fixes: PathBuf::from("/nonexistent-public/fixes"),
            local_fixes: PathBuf::from("/nonexistent-app/fixes/local"),
            built_bridge_shim64: PathBuf::from("/nonexistent-public/steam_api64.dll"),
        },
        catalog: Arc::new(Catalog::default()),
        platform: "darwin",
        arch: "arm64",
        self_pids: Vec::new(),
        shutdown: world.shutdown.clone(),
    }
}

impl LaunchMisses for World {
    fn missed(&self, _ctx: &LaunchCtx, app_id: &str) {
        locked(&self.misses).push(app_id.to_string());
    }
}

fn watch_host(world: &Arc<World>) -> WatchHost {
    WatchHost {
        stop: StopHost {
            libraries: world.clone(),
            procs: world.clone(),
            tracked: world.clone(),
            watches: Arc::new(WatchRegistry::new()),
        },
        claims: Arc::new(PollRunningClaims),
        misses: world.clone(),
    }
}

/// The follow's options in these tests: a look every 200 ms, a 3 s start window.
fn quick() -> WatchOptions {
    WatchOptions {
        poll: Duration::from_millis(200),
        start_window: Duration::from_millis(3_000),
        ..WatchOptions::default()
    }
}

/// The after scripts asked for, each with the status frames sent by then.
struct AfterScripts {
    world: Arc<World>,
    seen: Mutex<Vec<Vec<String>>>,
}

impl gamelib_steambridge::session::ports::GameScripts for AfterScripts {
    fn before(
        &self,
        _app_id: &str,
        _prefix: Option<PathBuf>,
    ) -> gamelib_core::process::BoxFuture<bool> {
        Box::pin(async { true })
    }
    fn owe(&self, _app_id: &str, _prefix: Option<PathBuf>) {}
    fn after(&self, _app_id: &str) {
        let statuses = self
            .world
            .statuses()
            .iter()
            .map(|s| s.to_string())
            .collect();
        locked(&self.seen).push(statuses);
    }
}

struct Rig {
    scripts: Arc<AfterScripts>,
    world: Arc<World>,
    ctx: LaunchCtx,
    host: Arc<DirectHost>,
    watch: WatchHost,
}

fn rig(app_id: &str, scans: Vec<Vec<u32>>, claims: Vec<bool>) -> Rig {
    rig_with(app_id, scans, claims, quick())
}

fn rig_with(app_id: &str, scans: Vec<Vec<u32>>, claims: Vec<bool>, options: WatchOptions) -> Rig {
    rig_on(watch_host, app_id, scans, claims, options)
}

/// A rig whose registry keeps the records of followed games under `app_folder`: a second one over the same folder is
/// the next start of GameLib (quick 261231-fqv).
fn rig_keeping(app_id: &str, app_folder: &Path) -> Rig {
    let keeping = |world: &Arc<World>| {
        let mut host = watch_host(world);
        host.stop.watches = Arc::new(WatchRegistry::keeping(app_folder.to_path_buf()));
        host
    };
    rig_on(keeping, app_id, vec![vec![]], vec![false], quick())
}

fn rig_on(
    host_over: impl FnOnce(&Arc<World>) -> WatchHost,
    app_id: &str,
    scans: Vec<Vec<u32>>,
    claims: Vec<bool>,
    options: WatchOptions,
) -> Rig {
    install_logger();
    let world = World::new(app_id, scans, claims);
    let ctx = ctx(&world);
    let watch = host_over(&world);
    let scripts = Arc::new(AfterScripts {
        world: world.clone(),
        seen: Mutex::new(Vec::new()),
    });
    let host = Arc::new(DirectHost {
        pics: world.clone(),
        known_fix: world.clone(),
        steam_bottle: world.clone(),
        games: world.clone(),
        notice_seq: Arc::new(NoticeSeq::new()),
        follow: Some(FollowHost {
            watch: watch.clone(),
            options,
        }),
        bridge: None,
        scripts: scripts.clone(),
        pe_scans: Arc::new(gamelib_steambridge::prod::InProcessScans),
        libraries: world.clone(),
    });
    Rig {
        world,
        ctx,
        host,
        watch,
        scripts,
    }
}

impl Rig {
    /// Launches `app_id` without Steam (the world's `games` keeps the exit callback).
    fn launch(&self, app_id: &str) {
        self.launch_with_args(app_id, Vec::new());
    }

    fn launch_with_args(&self, app_id: &str, args: Vec<String>) {
        let folder = folder_of(app_id);
        let launch = LaunchPlan {
            binary_path: Some(format!("{folder}/Game.app/Contents/MacOS/Game")),
            args,
            working_dir: None,
        };
        assert!(direct::launch_mac_native_without_steam(
            &self.ctx, &self.host, app_id, &folder, &launch
        ));
        assert_eq!(self.world.statuses(), vec!["playing"]);
    }

    /// The leader exits `after_ms` after it started, by itself unless `killed_by_us`.
    fn leader_exits(&self, after_ms: u64, killed_by_us: bool) -> u64 {
        self.world.advance(after_ms);
        // Read before the exit is told: the follow it starts advances the clock on a thread of its own.
        let exited = self.world.elapsed();
        let on_exit = locked(&self.world.exits).remove(0);
        on_exit(DirectExit {
            code: Some(0),
            killed_by_us,
        });
        exited
    }

    /// Watches a launch through Steam as Play does: the mark on Steam's game log, then the watch, returned
    /// once it has decided on `launching`.
    fn watch_steam(&self, app_id: &str, options: WatchOptions) -> WatchStart {
        let log = steam_log::begin(
            self.ctx.files.as_ref(),
            &self.ctx.paths.home,
            self.ctx.platform,
            app_id,
        );
        let started = watch::start_watch(&self.ctx, &self.watch, app_id, options, log);
        assert_eq!(started.status, WatchStatus::Started);
        started.wait_decided();
        started
    }

    /// A watch of a launch through Steam with the follow's short options, as it starts.
    fn watch_steam_quick(&self, app_id: &str) -> WatchStart {
        watch::start_watch(&self.ctx, &self.watch, app_id, quick(), None)
    }

    /// The game of `app_id` runs from its install folder between the two times.
    fn game_runs(&self, app_id: &str, from_ms: u64, until_ms: u64) {
        let binary = format!("{}/Game.app/Contents/MacOS/Game", folder_of(app_id));
        self.world.script(77, &binary, from_ms, until_ms);
    }

    /// Watches a launch through Steam with the default options to its end, which is Launching, one Playing,
    /// one done and no miss, and answers the clock it ended at.
    fn played_once(&self, app_id: &str) -> u64 {
        let watch = self.watch_steam(app_id, WatchOptions::default());
        wait_settled(&watch);
        assert_eq!(self.world.statuses(), vec!["launching", "playing", "done"]);
        assert_eq!(self.misses(), Vec::<String>::new());
        self.world.elapsed()
    }

    /// The appId of every miss reported so far.
    fn misses(&self) -> Vec<String> {
        locked(&self.world.misses).clone()
    }

    /// Waits until no watch or follow is registered for `app_id`.
    fn wait_follow_over(&self, app_id: &str) {
        let start = Instant::now();
        while self.watch.stop.watches.get(app_id).is_some() {
            assert!(
                start.elapsed() < LIMIT,
                "the follow never ended: statuses {:?}, {} scans",
                self.world.statuses(),
                self.world.scans_made()
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Waits for an after script, then long enough for one too many to show.
    fn wait_after_scripts(&self) {
        let start = Instant::now();
        while locked(&self.scripts.seen).is_empty() {
            assert!(start.elapsed() < LIMIT, "no after script ran");
            std::thread::sleep(Duration::from_millis(2));
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    fn wait_scans(&self, at_least: u64) {
        let start = Instant::now();
        while self.world.scans_made() < at_least {
            assert!(start.elapsed() < LIMIT, "the follow never scanned that far");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// The game declares the Paradox Launcher (a `launcher-settings.json` at its install root).
    fn declare_launcher(&self) {
        *locked(&self.world.settings) = Some(STELLARIS_SETTINGS.to_string());
    }

    /// Steam appends a tracked-process line for `app_id` with a launch command `at_ms` after the launch
    /// (Steam created the game's process). The command carries a marker no log line may repeat.
    fn steam_launches(&self, at_ms: u64, app_id: &str) {
        self.world.script_steam_log(at_ms, &launch_line(app_id));
    }

    /// The game attaches itself through the Steam API: a tracked-process line with no launch command,
    /// naming `pid`. With [`SPAWN_PID`] it is Steam attaching to the process GameLib launched; with any
    /// other pid it is another process.
    fn steam_attaches(&self, at_ms: u64, app_id: &str, pid: u32) {
        self.world.script_steam_log(
            at_ms,
            &format!("[2026-12-21 14:15:39] AppID {app_id} adding PID {pid} as a tracked process"),
        );
    }

    /// Steam drops the app from its running list.
    fn steam_removes(&self, at_ms: u64, app_id: &str) {
        self.world.script_steam_log(
            at_ms,
            &format!("[2026-12-07 21:23:56] Remove {app_id} from running list"),
        );
    }

    /// The `kind` of every `steamRequestNotice` pushed so far, in order.
    fn notice_kinds(&self) -> Vec<String> {
        locked(&self.world.notice_log)
            .iter()
            .map(|(kind, _)| kind.clone())
            .collect()
    }

    /// The clock (ms after [`START_MS`]) each `steamRequestNotice` went out at, in order.
    fn notice_times(&self) -> Vec<u64> {
        locked(&self.world.notice_log)
            .iter()
            .map(|(_, at)| *at)
            .collect()
    }
}

// ---------------------------------------------------------------------------------------------
// The hand-off tests
// ---------------------------------------------------------------------------------------------

/// The after script waits for the game that took the launch over, not for the launch process (quick 261229-txd).
#[test]
fn the_after_script_runs_once_when_the_followed_game_is_gone() {
    let rig = rig(
        "910060",
        vec![vec![], vec![77], vec![77], vec![]],
        vec![false],
    );
    rig.launch("910060");
    rig.leader_exits(3_000, false);
    rig.wait_after_scripts();
    assert_eq!(*locked(&rig.scripts.seen), [["playing", "done"]]);
}

/// A game that Stop ended is followed by nothing, and gets its after script at once.
#[test]
fn the_after_script_runs_once_when_stop_ends_the_game() {
    let rig = rig("910061", vec![vec![]], vec![false]);
    rig.launch("910061");
    rig.leader_exits(60_000, true);
    assert_eq!(*locked(&rig.scripts.seen), [["playing", "done"]]);
}

/// A Stop during the follow still gives the game its one after script.
#[test]
fn the_after_script_runs_once_when_stop_ends_the_follow() {
    let rig = rig_with(
        "910062",
        vec![vec![]],
        vec![false],
        with_grace(60_000, 30_000),
    );
    rig.launch("910062");
    rig.leader_exits(1_000, false);
    rig.wait_scans(2);
    stop::stop_native(
        &rig.ctx,
        &rig.watch.stop,
        &NoticeSeq::new(),
        "910062",
        StopPhase::AfterBridge,
    );
    rig.wait_after_scripts();
    assert_eq!(locked(&rig.scripts.seen).len(), 1);
}

/// WazHack: the leader re-executes through Steam and exits at 3 s. A stamped game pid shows under the
/// folder, then is gone for two scans: playing until then and one done after, with no offer to play (the
/// successor showed before the grace).
#[test]
fn direct_launch_followed_by_a_steam_relaunch_stays_playing_and_ends_done() {
    let rig = rig(
        "910001",
        vec![vec![], vec![77], vec![77], vec![]],
        vec![false],
    );
    rig.launch("910001");
    rig.leader_exits(3_000, false);
    rig.wait_follow_over("910001");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(
        rig.notice_kinds(),
        Vec::<String>::new(),
        "a successor showed before the offer was due: nothing is pushed"
    );
    assert!(
        rig.world.scans_made() >= 5,
        "done only after two empty scans past the pid: {}",
        rig.world.scans_made()
    );
    assert!(
        locked(&rig.world.signals).is_empty(),
        "the follow signals nothing"
    );
}

/// Stellaris: the leader hands off to a launcher outside the folder; the game's pid only appears under
/// the folder some scans later, inside the window.
#[test]
fn direct_launch_handed_to_a_launcher_follows_the_game_from_the_install_folder() {
    let mut scans = vec![vec![]; 6];
    scans.extend(vec![vec![88]; 4]);
    scans.push(vec![]);
    let rig = rig("910002", scans, vec![false]);
    rig.launch("910002");
    rig.leader_exits(2_000, false);
    rig.wait_follow_over("910002");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert!(
        rig.world.scans_made() >= 12,
        "the follow kept looking until the game started: {}",
        rig.world.scans_made()
    );
}

/// Stellaris, live-shaped (quick 261206-shw): `dowser` exits at 3.3 s, the Paradox bootstrapper and the
/// Paradox Launcher run from outside the install folder, and the game starts from the install folder after
/// the 3 s start window. The game declares the launcher, so playing holds through all of it, the launcher's
/// processes are followed, and no offer to play is pushed.
#[test]
fn direct_launch_handed_to_its_declared_launcher_follows_it_and_pushes_no_notice() {
    let rig = rig("910020", vec![vec![]], vec![false]);
    rig.declare_launcher();
    rig.world.script(5001, PARADOX_BOOTSTRAPPER, 3_300, 4_000);
    rig.world.script(5000, PARADOX_LAUNCHER, 3_500, 9_000);
    let game = format!("{}/stellaris.app/Contents/MacOS/stellaris", folder_of(""));
    rig.world.script(5088, &game, 7_000, 8_500);
    rig.launch("910020");
    rig.leader_exits(3_300, false);
    rig.wait_follow_over("910020");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(
        rig.notice_kinds(),
        Vec::<String>::new(),
        "a successor was seen: no offer"
    );
    assert!(locked(&rig.world.signals).is_empty());
    assert!(
        rig.world.elapsed() >= 9_000,
        "the follow outlived the 3 s window (ends at 6300) and the launcher: {} ms",
        rig.world.elapsed()
    );
    let lines = lines_for("910020");
    assert!(
        lines
            .iter()
            .any(|l| l.contains("Paradox Launcher") && l.contains("following")),
        "{lines:?}"
    );
    assert!(
        has(&lines, "no offer to play"),
        "the dropped offer is logged: {lines:?}"
    );
    for line in &lines {
        assert!(!line.contains(PARADOX_ROOT), "the root in a line: {line}");
    }
}

/// A launcher that was already open for another game started before the launch process: not a successor.
/// Neither is a process that only names the root in its args, or one in a sibling folder. With nothing
/// else, the window ends and the one offer to play goes out before the `done`.
#[test]
fn an_already_running_launcher_is_not_a_successor_and_the_notice_waits_for_the_window() {
    let rig = rig("910021", vec![vec![]], vec![false]);
    rig.declare_launcher();
    rig.world.script(3000, PARADOX_LAUNCHER, 0, 1_000_000_000);
    rig.world.script(
        5100,
        &format!("/usr/bin/tail -f {PARADOX_ROOT}/launcher-v2/logs/launcher.log"),
        3_400,
        1_000_000_000,
    );
    rig.world.script(
        5200,
        "/nonexistent-home/Library/Application Support/Paradox Interactive Old/launcher-v2/Paradox Launcher.app/Contents/MacOS/Paradox Launcher",
        3_400,
        1_000_000_000,
    );
    rig.launch("910021");
    rig.leader_exits(3_300, false);
    rig.wait_follow_over("910021");
    assert!(
        rig.world.elapsed() >= 3_300 + 3_000,
        "the follow looked for the whole window: {} ms",
        rig.world.elapsed()
    );
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(
        rig.notice_kinds(),
        vec!["direct-launch-exit-offer-play"],
        "exactly one offer to play"
    );
    let order = rig.world.order();
    let notice = order
        .iter()
        .position(|e| e == "channel:steamRequestNotice")
        .expect("the notice was pushed");
    let done = order
        .iter()
        .position(|e| e == "status:done")
        .expect("done was sent");
    assert!(notice < done, "the notice comes before the done: {order:?}");
    let lines = lines_for("910021");
    assert!(!has(&lines, "took the launch over"), "{lines:?}");
}

/// A game that declares no launcher: the launcher folder is never looked at, and with nothing else the offer
/// to play goes out (the WazHack path; the 10 s grace is longer than this rig's 3 s window, so it is the
/// window's end).
#[test]
fn an_app_that_declares_no_launcher_ignores_the_launcher_folder() {
    let rig = rig("910022", vec![vec![]], vec![false]);
    rig.world
        .script(5000, PARADOX_LAUNCHER, 3_400, 1_000_000_000);
    rig.launch("910022");
    rig.leader_exits(3_300, false);
    rig.wait_follow_over("910022");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.notice_kinds(), vec!["direct-launch-exit-offer-play"]);
    assert!(
        rig.world.elapsed() >= 3_300 + 3_000 && rig.world.elapsed() < 3_300 + 3_000 + 1_000,
        "the follow ended at the window: {} ms",
        rig.world.elapsed()
    );
    let lines = lines_for("910022");
    assert!(!has(&lines, "Paradox Launcher"), "{lines:?}");
}

/// The follow's options with a no-successor grace of its own, below the window where it matters.
fn with_grace(window_ms: u64, grace_ms: u64) -> WatchOptions {
    WatchOptions {
        start_window: Duration::from_millis(window_ms),
        no_successor_grace: Duration::from_millis(grace_ms),
        ..quick()
    }
}

/// D-07: nothing takes the game over and it declares no launcher: the offer to play goes out at the grace
/// with the one `done` (quick 261231-jk8), and the follow keeps looking until the window end with no second push.
#[test]
fn no_successor_offers_play_and_ends_playing_at_the_grace() {
    let rig = rig_with(
        "910030",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    rig.launch("910030");
    let origin = rig.leader_exits(1_000, false);
    rig.wait_follow_over("910030");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(
        rig.notice_kinds(),
        vec!["direct-launch-exit-offer-play"],
        "one offer, never a second at the window end"
    );
    let at = rig.notice_times()[0];
    assert!(
        at >= origin + 1_000 && at < origin + 3_000,
        "the offer went out at the grace ({} ms after the exit), not at the window end",
        at - origin
    );
    assert!(
        rig.world.elapsed() >= origin + 3_000,
        "the follow kept looking until the window ended: {} ms",
        rig.world.elapsed() - origin
    );
    let order = rig.world.order();
    let notice = order
        .iter()
        .position(|e| e == "channel:steamRequestNotice")
        .expect("the offer was pushed");
    let done = order
        .iter()
        .position(|e| e == "status:done")
        .expect("done was sent");
    assert!(notice < done, "the offer comes before the done: {order:?}");
    assert_eq!(
        rig.world.raises(),
        1,
        "one raise for the one offer: {order:?}"
    );
    let raise = order.iter().position(|e| e == "raise").unwrap();
    assert!(
        notice < raise,
        "the raise comes after the offer's frame: {order:?}"
    );
}

/// Avadon 2, seen live 2026-12-31: the page said Playing for the rest of the window after the message. Playing ends with
/// the offer, while the follow still looks.
#[test]
fn playing_ends_with_the_offer_and_not_at_the_window_end() {
    let rig = rig_with(
        "910034",
        vec![vec![]],
        vec![false],
        with_grace(u64::MAX / 4, 1_000),
    );
    rig.launch("910034");
    rig.leader_exits(1_000, false);
    rig.wait_statuses(2);
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.notice_kinds(), vec!["direct-launch-exit-offer-play"]);
    let watch = rig.watch.stop.watches.get("910034").expect("still looking");
    assert!(
        !watch.is_playing(),
        "a page that loads now is not told Playing"
    );
    close_gamelib(&rig);
}

/// "Play with Steam" from the offer joins the follow that still looks: Launching at once, then Playing when Steam starts it.
#[test]
fn a_play_after_the_offer_is_launching_then_playing() {
    let rig = rig_with(
        "910035",
        vec![vec![]],
        vec![false],
        with_grace(u64::MAX / 4, 1_000),
    );
    rig.launch("910035");
    rig.leader_exits(1_000, false);
    rig.wait_statuses(2);
    assert_eq!(
        rig.watch_steam_quick("910035").status,
        WatchStatus::AlreadyWatching
    );
    assert_eq!(rig.world.statuses(), vec!["playing", "done", "launching"]);
    rig.game_runs("910035", 0, rig.world.elapsed() + 20_000);
    rig.wait_statuses(5);
    wait_watches_gone(&rig);
    assert_eq!(
        rig.world.statuses(),
        vec!["playing", "done", "launching", "playing", "done"]
    );
}

/// D-07: a successor that shows up after the grace is still followed; the offer already went out and is
/// retracted.
#[test]
fn a_successor_after_the_grace_is_still_followed() {
    let rig = rig_with(
        "910031",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    rig.world
        .script(5088, &format!("{}/Game", folder_of("910031")), 3_000, 4_000);
    rig.launch("910031");
    let origin = rig.leader_exits(1_000, false);
    rig.wait_follow_over("910031");
    assert_eq!(
        rig.world.statuses(),
        vec!["playing", "done", "playing", "done"],
        "done with the offer, Playing again when the game came after all"
    );
    assert_eq!(
        rig.world.raises(),
        1,
        "the one raise came with the offer, the claim adds none"
    );
    assert_eq!(
        rig.notice_kinds(),
        vec![
            "direct-launch-exit-offer-play",
            "direct-launch-exit-retract"
        ],
        "the offer already went out, so the successor retracts it (90.5-12)"
    );
    assert!(
        rig.world.elapsed() >= origin + 3_000,
        "done only after the late successor was gone: {} ms",
        rig.world.elapsed() - origin
    );
}

/// D-10: a game that declares a launcher holds the offer for the whole window, even with a grace far below
/// it; the offer goes out only at the window end with nothing seen.
#[test]
fn a_declared_launcher_offers_play_only_at_the_window_end() {
    let rig = rig_with("910032", vec![vec![]], vec![false], with_grace(3_000, 500));
    rig.declare_launcher();
    rig.launch("910032");
    let origin = rig.leader_exits(1_000, false);
    rig.wait_follow_over("910032");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.notice_kinds(), vec!["direct-launch-exit-offer-play"]);
    let at = rig.notice_times()[0];
    assert!(
        at >= origin + 3_000,
        "the offer waited for the window, not the grace: {} ms after the exit",
        at - origin
    );
}

/// A Stop during the follow pushes nothing more: no offer before the grace, none after.
#[test]
fn stop_during_the_follow_offers_nothing_more() {
    let rig = rig_with(
        "910033",
        vec![vec![]],
        vec![false],
        with_grace(60_000, 30_000),
    );
    rig.launch("910033");
    rig.leader_exits(1_000, false);
    rig.wait_scans(2);
    let phase = stop::stop_native(
        &rig.ctx,
        &rig.watch.stop,
        &NoticeSeq::new(),
        "910033",
        StopPhase::AfterBridge,
    );
    let PhaseResult::Finished { done_sent, .. } = phase else {
        panic!("the stop did not finish");
    };
    assert!(done_sent);
    let gone = Instant::now();
    while rig.watch.stop.watches.get("910033").is_some() {
        assert!(gone.elapsed() < LIMIT);
        std::thread::sleep(Duration::from_millis(2));
    }
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.notice_kinds(), Vec::<String>::new());
    assert_eq!(rig.world.raises(), 0, "a Stop raises nothing");
}

/// D-12 case (a), through Steam's game log (the macOS signal, the poller silent): Steam claims the game on
/// the first pass after the early exit while Launch without Steam is still on: the took-over notice goes
/// out once, however long the claim lasts, with no dialog and no raise of GameLib.
#[test]
fn claim_with_the_setting_on_turns_it_off_with_no_dialog() {
    let rig = rig_with(
        "910040",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    locked(&rig.world.setting_on).insert("910040".to_string());
    rig.steam_launches(1_200, "910040");
    rig.steam_removes(1_800, "910040");
    rig.launch("910040");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910040");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.world.raises(), 0, "a claim never raises GameLib");
    assert_eq!(
        rig.notice_kinds(),
        vec!["direct-launch-exit-steam-took-over"],
        "one took-over notice, no offer to play"
    );
}

/// 90.5 WR-04: Steam logged a launch and never its removal (it crashed or was force quit), and is gone.
/// The log's open run is not a claim while Steam is not running, so the follow ends instead of reporting
/// the game as playing until Stop or quit.
#[test]
fn a_log_run_left_open_by_a_dead_steam_does_not_hold_the_follow() {
    let rig = rig_with(
        "910041",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    rig.world.steam_alive.store(false, Ordering::SeqCst);
    rig.steam_launches(1_200, "910041");
    rig.launch("910041");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910041");
    assert_eq!(
        rig.world.statuses().last().map(String::as_str),
        Some("done")
    );
}

/// D-12: Windows and Linux still see Steam's claim through the RunningAppID poller, with Steam's game log
/// silent: the took-over notice is pushed the same way, once, with no raise.
#[test]
fn a_poller_reported_claim_still_counts() {
    let rig = rig_with(
        "910047",
        vec![vec![]],
        vec![true, true, true, false],
        with_grace(3_000, 1_000),
    );
    locked(&rig.world.setting_on).insert("910047".to_string());
    rig.launch("910047");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910047");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.world.raises(), 0, "a claim never raises GameLib");
    assert_eq!(
        rig.notice_kinds(),
        vec!["direct-launch-exit-steam-took-over"],
        "one took-over notice, no offer to play"
    );
}

/// D-11, D-07 (90.5-15): on macOS Steam writes no RunningAppID, so the poller stays silent for the whole
/// run; Steam's own game log shows it launched the game (a tracked-process line with a launch command,
/// appended after the launch) and logs its removal, and the claim still pushes the took-over notice (D-12).
#[test]
fn a_steam_launch_in_steams_game_log_turns_it_off_with_the_poller_silent() {
    let rig = rig_with(
        "910050",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    locked(&rig.world.setting_on).insert("910050".to_string());
    rig.steam_launches(1_400, "910050");
    rig.steam_removes(2_400, "910050");
    rig.launch("910050");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910050");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.world.raises(), 0, "a claim never raises GameLib");
    assert_eq!(
        rig.notice_kinds(),
        vec!["direct-launch-exit-steam-took-over"],
        "one took-over notice, no offer to play"
    );
    let lines = lines_for("910050");
    assert!(has(&lines, "Steam's game log shows"), "{lines:?}");
    for l in locked(&RECORDS).iter() {
        assert!(
            !l.contains(SECRET_OPTION),
            "a launch option was logged: {l}"
        );
        assert!(
            !l.contains("gameprocess_log"),
            "the log's path was logged: {l}"
        );
    }
}

/// D-12: the game's processes showed before the claim; the claim still pushes the took-over notice.
#[test]
fn pids_then_claim_still_turns_it_off() {
    let rig = rig_with(
        "910041",
        vec![vec![77], vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    locked(&rig.world.setting_on).insert("910041".to_string());
    rig.steam_launches(1_400, "910041");
    rig.steam_removes(2_000, "910041");
    rig.launch("910041");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910041");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.world.raises(), 0, "a claim never raises GameLib");
    assert_eq!(
        rig.notice_kinds(),
        vec!["direct-launch-exit-steam-took-over"]
    );
}

/// D-12: the offer to play went out at the grace; then Steam claims the game with the setting still on, so
/// the took-over notice follows (the frontend closes the shown offer itself). The one raise came with the
/// offer; the claim adds none.
#[test]
fn claim_after_the_offer_closes_it_and_turns_the_setting_off() {
    let rig = rig_with(
        "910042",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    locked(&rig.world.setting_on).insert("910042".to_string());
    rig.steam_launches(3_500, "910042");
    rig.steam_removes(4_100, "910042");
    rig.launch("910042");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910042");
    assert_eq!(
        rig.world.statuses(),
        vec!["playing", "done", "playing", "done"],
        "done with the offer, Playing again when the game came after all"
    );
    assert_eq!(
        rig.world.raises(),
        1,
        "the one raise came with the offer, the claim adds none"
    );
    assert_eq!(
        rig.notice_kinds(),
        vec![
            "direct-launch-exit-offer-play",
            "direct-launch-exit-steam-took-over"
        ]
    );
}

/// D-12: the offer to play is shown, the user's turn-off is already made (the setting reads off when the
/// claim fires), and Steam then claims the game: the shown offer is retracted. With nothing shown, a claim
/// with the setting off pushes nothing.
#[test]
fn claim_after_the_offer_with_the_setting_off_retracts() {
    let rig = rig_with(
        "910043",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    rig.steam_launches(3_500, "910043");
    rig.steam_removes(4_100, "910043");
    rig.launch("910043");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910043");
    assert_eq!(
        rig.world.statuses(),
        vec!["playing", "done", "playing", "done"],
        "done with the offer, Playing again when the game came after all"
    );
    assert_eq!(
        rig.world.raises(),
        1,
        "the one raise came with the offer, the claim adds none"
    );
    assert_eq!(
        rig.notice_kinds(),
        vec![
            "direct-launch-exit-offer-play",
            "direct-launch-exit-retract"
        ]
    );

    let quiet = rig_with(
        "910044",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    quiet.steam_launches(1_200, "910044");
    quiet.steam_removes(1_800, "910044");
    quiet.launch("910044");
    quiet.leader_exits(1_000, false);
    quiet.wait_follow_over("910044");
    assert_eq!(
        quiet.notice_kinds(),
        Vec::<String>::new(),
        "nothing was shown, so nothing is retracted"
    );
    assert_eq!(quiet.world.raises(), 0, "nothing offered, nothing raised");
}

/// D-11: a tracked-process line with no launch command is the game attaching through the Steam API, never
/// Steam launching it: no claim, so no took-over notice follows. This one names another process (not the
/// pid GameLib launched), so it is no proof the launch worked and the offer to play still goes out at the
/// grace (90.5-20: only an attach of the launched pid drops it).
#[test]
fn a_tracked_line_without_a_launch_command_is_no_claim() {
    let rig = rig_with(
        "910051",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    locked(&rig.world.setting_on).insert("910051".to_string());
    rig.steam_attaches(1_400, "910051", 72_743);
    rig.launch("910051");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910051");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.notice_kinds(), vec!["direct-launch-exit-offer-play"]);
    let lines = lines_for("910051");
    assert!(
        !has(&lines, "Steam attached to the launched process"),
        "an attach of another pid drops nothing: {lines:?}"
    );
}

/// D-12 case (b), G-90.5-5: Steam attached to the process GameLib launched (a tracked-process line with no
/// launch command naming the spawn pid), then the leader ended and GameLib did not end it (a quit the user
/// made): the launch worked, so there is no offer to play, no took-over notice (an attach is never a claim,
/// D-11) and no raise. The follow still runs to the window end for its one `done` and logs the drop.
#[test]
fn steam_attaching_to_the_launched_process_drops_the_offer() {
    let rig = rig_with(
        "910061",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    locked(&rig.world.setting_on).insert("910061".to_string());
    rig.steam_attaches(300, "910061", SPAWN_PID);
    rig.launch("910061");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910061");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(
        rig.notice_kinds(),
        Vec::<String>::new(),
        "no offer to play and no took-over notice: an attach is never a claim"
    );
    assert_eq!(rig.world.raises(), 0, "nothing offered, nothing raised");
    let lines = lines_for("910061");
    assert!(
        has(&lines, "Steam attached to the launched process; no offer"),
        "{lines:?}"
    );
    assert!(
        !has(&lines, "offering to play"),
        "the offer was never made: {lines:?}"
    );
    assert!(
        lines.iter().all(|l| !l.contains("14:15:39")
            && !l.contains(SECRET_OPTION)
            && !l.contains("gameprocess_log")),
        "no text from Steam's game log is logged: {lines:?}"
    );
}

/// D-12 case (b), D-10: Steam attached after the leader had already ended, but before the grace was due:
/// the owed offer is dropped on the pass that reads the line, so nothing goes out.
#[test]
fn an_attach_seen_after_the_exit_but_before_the_grace_drops_the_offer() {
    let rig = rig_with(
        "910062",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    locked(&rig.world.setting_on).insert("910062".to_string());
    rig.steam_attaches(1_500, "910062", SPAWN_PID);
    rig.launch("910062");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910062");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(
        rig.notice_kinds(),
        Vec::<String>::new(),
        "the attach came before the offer was due at 2000 ms"
    );
    assert_eq!(rig.world.raises(), 0, "nothing offered, nothing raised");
}

/// D-11: an attach is never a claim. Steam attached to the launched process, then logged a command-bearing
/// launch with the setting on: exactly the took-over notice follows (no offer, no raise).
#[test]
fn an_attach_then_a_steam_launch_still_turns_the_setting_off() {
    let rig = rig_with(
        "910063",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    locked(&rig.world.setting_on).insert("910063".to_string());
    rig.steam_attaches(300, "910063", SPAWN_PID);
    rig.steam_launches(2_500, "910063");
    rig.steam_removes(3_000, "910063");
    rig.launch("910063");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910063");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(
        rig.notice_kinds(),
        vec!["direct-launch-exit-steam-took-over"],
        "the attach dropped the offer; the later Steam launch is still a claim"
    );
    assert_eq!(rig.world.raises(), 0, "a claim never raises GameLib");
}

/// D-10, D-12 case (b): a game that declares a launcher holds the offer to the window's end; one Steam
/// attached to is offered nothing there.
#[test]
fn a_declared_launcher_game_that_attached_is_offered_nothing_at_the_window_end() {
    let rig = rig_with("910064", vec![vec![]], vec![false], with_grace(3_000, 500));
    rig.declare_launcher();
    rig.steam_attaches(300, "910064", SPAWN_PID);
    rig.launch("910064");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910064");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(
        rig.notice_kinds(),
        Vec::<String>::new(),
        "the window end is when the offer would have gone out"
    );
    assert_eq!(rig.world.raises(), 0, "nothing offered, nothing raised");
}

/// D-11: a launch line already in the log when the game was spawned is Steam's earlier run, not a claim: the
/// byte mark taken at the spawn excludes it.
#[test]
fn a_launch_line_from_before_the_spawn_is_no_claim() {
    let rig = rig_with(
        "910052",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    locked(&rig.world.setting_on).insert("910052".to_string());
    rig.steam_launches(0, "910052");
    rig.launch("910052");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910052");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.notice_kinds(), vec!["direct-launch-exit-offer-play"]);
}

/// D-11: Steam launching a different app is not this app's claim.
#[test]
fn another_apps_launch_line_is_no_claim() {
    let rig = rig_with(
        "910053",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    locked(&rig.world.setting_on).insert("910053".to_string());
    rig.steam_launches(1_400, "910054");
    rig.steam_removes(2_400, "910054");
    rig.launch("910053");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910053");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.notice_kinds(), vec!["direct-launch-exit-offer-play"]);
}

/// D-12: Steam launched the game and removed it again between two looks (a game that exits at once): the
/// claim still fires, once, and the follow ends with its one `done`.
#[test]
fn a_launch_and_removal_between_two_looks_still_turns_it_off_once() {
    let rig = rig_with(
        "910055",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    locked(&rig.world.setting_on).insert("910055".to_string());
    rig.steam_launches(1_250, "910055");
    rig.steam_removes(1_350, "910055");
    rig.launch("910055");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910055");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.world.raises(), 0, "a claim never raises GameLib");
    assert_eq!(
        rig.notice_kinds(),
        vec!["direct-launch-exit-steam-took-over"],
        "one took-over notice, no offer to play"
    );
}

/// D-11: a launch line that arrives in two pieces is no claim while it is cut (the offer to play goes out at
/// the grace) and one claim once the second piece completes it.
#[test]
fn a_launch_line_split_across_two_reads_counts_once_it_is_whole() {
    let rig = rig_with(
        "910056",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    locked(&rig.world.setting_on).insert("910056".to_string());
    let folder = folder_of("910056");
    let whole = format!(
        "[2026-12-07 21:23:17] AppID 910056 adding PID 38360 as a tracked process \"'{folder}/Game.app'\"\n"
    );
    let (first, second) = whole.split_at(whole.len() / 2);
    rig.world.script_steam_log_raw(1_250, first.as_bytes());
    rig.world.script_steam_log_raw(2_600, second.as_bytes());
    rig.steam_removes(3_000, "910056");
    rig.launch("910056");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910056");
    assert_eq!(
        rig.world.statuses(),
        vec!["playing", "done", "playing", "done"],
        "done with the offer, Playing again when the game came after all"
    );
    assert_eq!(
        rig.world.raises(),
        1,
        "the one raise came with the offer, the claim adds none"
    );
    assert_eq!(
        rig.notice_kinds(),
        vec![
            "direct-launch-exit-offer-play",
            "direct-launch-exit-steam-took-over"
        ],
        "the cut line was no claim; the whole line was one"
    );
}

/// D-11: a log that cannot be read is no claim and no failure: the offer to play goes out at the grace.
#[test]
fn an_unreadable_steam_log_reads_as_no_claim() {
    let rig = rig_with(
        "910057",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    locked(&rig.world.setting_on).insert("910057".to_string());
    rig.steam_launches(1_400, "910057");
    rig.world.steam_log_unreadable.store(true, Ordering::SeqCst);
    rig.launch("910057");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910057");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.notice_kinds(), vec!["direct-launch-exit-offer-play"]);
}

/// D-07: a claim lasts as long as Steam's run: when Steam logs the removal the follow ends with its one
/// `done` (before the window would have), and no offer to play follows the took-over notice.
#[test]
fn a_steam_removal_ends_the_follow_with_one_done() {
    let rig = rig_with(
        "910058",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    locked(&rig.world.setting_on).insert("910058".to_string());
    rig.steam_launches(1_200, "910058");
    rig.steam_removes(2_600, "910058");
    rig.launch("910058");
    let origin = rig.world.elapsed();
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910058");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.world.raises(), 0, "a claim never raises GameLib");
    assert_eq!(
        rig.notice_kinds(),
        vec!["direct-launch-exit-steam-took-over"],
        "the removal brings no offer to play"
    );
    let at = rig.world.elapsed();
    assert!(
        at >= origin + 2_600 && at < origin + 4_000,
        "the follow ended after the removal and before the window end: {at} ms"
    );
}

/// D-07: a late exit (past the early-exit window) pushes no notice, even when Steam launched the game; the
/// follow still ends with its one `done` once Steam logs the removal.
#[test]
fn a_late_exit_with_a_steam_launch_pushes_no_notice() {
    let rig = rig("910059", vec![vec![]], vec![false]);
    locked(&rig.world.setting_on).insert("910059".to_string());
    rig.steam_launches(5_000, "910059");
    rig.steam_removes(20_600, "910059");
    rig.launch("910059");
    rig.leader_exits(20_000, false);
    rig.wait_follow_over("910059");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.world.raises(), 0, "a late exit raises nothing");
    assert_eq!(rig.notice_kinds(), Vec::<String>::new());
}

/// D-07: a process takes the launch over before the grace: nothing was shown, so nothing is pushed (the
/// setting being on changes nothing).
#[test]
fn another_process_before_the_grace_offers_nothing() {
    let rig = rig_with(
        "910045",
        vec![vec![], vec![77], vec![77], vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    locked(&rig.world.setting_on).insert("910045".to_string());
    rig.launch("910045");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910045");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.notice_kinds(), Vec::<String>::new());
    assert_eq!(rig.world.raises(), 0, "nothing offered, nothing raised");
}

/// D-07: the offer to play went out at the grace, then another process takes the launch over: the shown
/// offer is retracted, and the game is Playing again until it ends.
#[test]
fn another_process_after_the_offer_retracts() {
    let rig = rig_with(
        "910046",
        vec![vec![]],
        vec![false],
        with_grace(3_000, 1_000),
    );
    rig.world
        .script(5089, &format!("{}/Game", folder_of("910046")), 3_000, 4_000);
    rig.launch("910046");
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910046");
    assert_eq!(
        rig.world.statuses(),
        vec!["playing", "done", "playing", "done"],
        "done with the offer, Playing again when the game came after all"
    );
    assert_eq!(
        rig.world.raises(),
        1,
        "the one raise came with the offer, the claim adds none"
    );
    assert_eq!(
        rig.notice_kinds(),
        vec![
            "direct-launch-exit-offer-play",
            "direct-launch-exit-retract"
        ]
    );
}

/// A follow that cannot start (a watch for the appId already runs): the exit sends `done`, then the offer
/// to play at once, as a game with no follow host would.
#[test]
fn a_follow_that_cannot_start_offers_play_at_once() {
    let rig = rig("910034", vec![vec![]], vec![false]);
    rig.launch("910034");
    let running = rig_watch_handle();
    assert!(rig
        .watch
        .stop
        .watches
        .insert_new("910034", running)
        .is_none());
    rig.leader_exits(1_000, false);
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(
        rig.notice_kinds(),
        vec!["direct-launch-exit-offer-play"],
        "pushed at once, not left waiting for a follow that never ran"
    );
    let order = rig.world.order();
    let done = order.iter().position(|e| e == "status:done");
    let notice = order.iter().position(|e| e == "channel:steamRequestNotice");
    assert!(done < notice, "done, then the offer: {order:?}");
    assert_eq!(rig.world.raises(), 1, "one raise with the offer: {order:?}");
    let raise = order.iter().position(|e| e == "raise");
    assert!(notice < raise, "the raise follows the offer: {order:?}");
    assert_eq!(rig.world.scans_made(), 0, "no follow ran");
}

/// A watch already running for an appId, as the registry holds one.
fn rig_watch_handle() -> Arc<gamelib_steamlaunch::watch::WatchHandle> {
    gamelib_steamlaunch::watch::WatchHandle::new()
}

/// Stop during a launcher follow ends it with one `done`; it signals the stamped pid under the install
/// folder and the declared launcher, which started after the launch.
#[test]
fn stop_during_a_launcher_follow_closes_the_game_and_its_launcher() {
    let rig = rig("910023", vec![vec![]], vec![false]);
    rig.declare_launcher();
    rig.world
        .script(5000, PARADOX_LAUNCHER, 3_400, 1_000_000_000);
    let game = format!("{}/stellaris.app/Contents/MacOS/stellaris", folder_of(""));
    rig.world.script(5088, &game, 4_000, 1_000_000_000);
    rig.launch("910023");
    rig.leader_exits(3_300, false);
    let start = Instant::now();
    while !has(&lines_for("910023"), "process(es) running under") {
        assert!(
            start.elapsed() < LIMIT,
            "the follow never picked the game up"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    let phase = stop::stop_native(
        &rig.ctx,
        &rig.watch.stop,
        &NoticeSeq::new(),
        "910023",
        StopPhase::AfterBridge,
    );
    let PhaseResult::Finished { done_sent, .. } = phase else {
        panic!("the stop did not finish");
    };
    assert!(done_sent);
    let gone = Instant::now();
    while rig.watch.stop.watches.get("910023").is_some() {
        assert!(gone.elapsed() < LIMIT);
        std::thread::sleep(Duration::from_millis(2));
    }
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(
        *locked(&rig.world.signals),
        vec![(5088, "term"), (5000, "term")],
        "the game and the launcher that started after the launch"
    );
    assert_eq!(rig.notice_kinds(), Vec::<String>::new());
}

/// A leader that exits late (20 s) with its launcher still open: the confirm look picks the launcher up and
/// the follow holds `playing` until it is gone. No offer for a late exit.
#[test]
fn a_late_exit_with_its_launcher_still_open_keeps_following_it() {
    let rig = rig("910024", vec![vec![]], vec![false]);
    rig.declare_launcher();
    rig.world.script(5000, PARADOX_LAUNCHER, 1_000, 26_000);
    rig.launch("910024");
    rig.leader_exits(20_000, false);
    rig.wait_follow_over("910024");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert!(
        rig.world.elapsed() >= 26_000,
        "done only after the launcher was gone: {} ms",
        rig.world.elapsed()
    );
    assert_eq!(rig.notice_kinds(), Vec::<String>::new());
}

/// Steam relaunch seen through the RunningAppID poller rather than the folder.
#[test]
fn direct_launch_followed_by_a_running_app_claim_stays_playing() {
    let rig = rig(
        "910003",
        vec![vec![]],
        vec![false, false, true, true, true, false],
    );
    rig.launch("910003");
    rig.leader_exits(4_000, false);
    rig.wait_follow_over("910003");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert!(
        rig.world.claim_reads.load(Ordering::SeqCst) >= 7,
        "done only once the claim stopped and two scans were empty"
    );
}

/// Nothing takes the game over: one done when the start window ends.
#[test]
fn direct_launch_that_exits_early_with_no_successor_ends_done_after_the_window() {
    let rig = rig("910004", vec![vec![]], vec![false]);
    rig.launch("910004");
    let before = rig.world.now_ms();
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("910004");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    let looked_for = rig.world.now_ms() - before;
    assert!(
        looked_for >= 3_000,
        "the follow looked for the whole window, not {looked_for} ms"
    );
}

/// A leader that exits after the early window gets one confirm scan, and done at once when it is empty.
#[test]
fn direct_launch_exit_after_the_early_window_gets_one_confirm_scan() {
    let rig = rig("910005", vec![vec![]], vec![false]);
    rig.launch("910005");
    rig.leader_exits(20_000, false);
    rig.wait_follow_over("910005");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.world.scans_made(), 1, "one confirm scan");
    assert_eq!(
        rig.world.claim_reads.load(Ordering::SeqCst),
        1,
        "one poller read"
    );
    assert_eq!(
        rig.notice_kinds(),
        Vec::<String>::new(),
        "a late exit pushes no offer to play"
    );
}

/// A successor the confirm scan finds is followed.
#[test]
fn direct_launch_late_exit_with_a_successor_follows_it() {
    let rig = rig("910006", vec![vec![91], vec![91], vec![]], vec![false]);
    rig.launch("910006");
    rig.leader_exits(20_000, false);
    rig.wait_follow_over("910006");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert!(rig.world.scans_made() >= 4);
}

/// A leader GameLib killed (Stop) is never followed: done at once, no scan.
#[test]
fn direct_launch_killed_by_us_is_not_followed() {
    let rig = rig("910007", vec![vec![92]], vec![false]);
    rig.launch("910007");
    rig.leader_exits(1_000, true);
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(rig.world.scans_made(), 0);
    assert!(rig.watch.stop.watches.get("910007").is_none());
}

/// Stop reaches a followed game: the follow is in the registry, Stop's cascade cancels it, ends only the
/// stamped pid under the folder (never Steam or the launcher), and one done reaches the frontend.
#[test]
fn stop_during_a_follow_kills_the_successor_and_sends_one_done() {
    let rig = rig("910008", vec![vec![], vec![], vec![77]], vec![false]);
    rig.launch("910008");
    rig.leader_exits(2_000, false);
    rig.wait_scans(4);
    assert!(
        rig.watch.stop.watches.get("910008").is_some(),
        "the follow is in the per-appId registry"
    );
    let phase = stop::stop_native(
        &rig.ctx,
        &rig.watch.stop,
        &NoticeSeq::new(),
        "910008",
        StopPhase::AfterBridge,
    );
    let PhaseResult::Finished { done_sent, .. } = phase else {
        panic!("the stop did not finish");
    };
    assert!(done_sent);
    let handle_gone = Instant::now();
    while rig.watch.stop.watches.get("910008").is_some() {
        assert!(handle_gone.elapsed() < LIMIT);
        std::thread::sleep(Duration::from_millis(2));
    }
    // Let the cancelled follow leave before reading the frames.
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(
        *locked(&rig.world.signals),
        vec![(77, "term")],
        "only the stamped pid under the install folder is signalled"
    );
}

/// The Steam route's half of the hand-off: `steam://rungameid` starts a launcher outside the folder; the
/// folder is empty for a while, then the game's stamped pid shows inside the start window.
#[test]
fn steam_route_launch_through_a_launcher_shows_playing_when_the_game_starts_from_the_folder() {
    let mut scans = vec![vec![]; 8];
    scans.extend(vec![vec![99]; 3]);
    scans.push(vec![]);
    let rig = rig("910009", scans, vec![false]);
    let started = watch::start_watch(&rig.ctx, &rig.watch, "910009", quick(), None);
    assert_eq!(started.status, WatchStatus::Started);
    started.wait_decided();
    rig.wait_follow_over("910009");
    assert_eq!(rig.world.statuses(), vec!["launching", "playing", "done"]);
}

// ---------------------------------------------------------------------------------------------
// The launch and watch lines (Task 2)
// ---------------------------------------------------------------------------------------------

/// What the test's [`PlayTerminals`] answers a Launch-without-Steam for an appId.
#[derive(Clone, Copy)]
enum Answer {
    Started,
    ViaSteam,
    Bridge,
}

/// Play's hand-offs over the world: the adoption gate proceeds, the launch watch is the real one, and
/// the direct launch answers per appId (`Started` runs the real `launch_mac_native_without_steam`).
struct Terminals {
    rig: Arc<Rig>,
    answers: Mutex<HashMap<String, Answer>>,
    /// The appIds the bottled-Steam terminal was called for (96.3-03).
    bottled: Mutex<Vec<String>>,
}

impl Terminals {
    fn answer(&self, app_id: &str) -> Answer {
        locked(&self.answers)
            .get(app_id)
            .copied()
            .unwrap_or(Answer::Started)
    }
}

/// The launch arguments the bridge verdict of the test world carries.
fn bridge_args() -> Vec<String> {
    vec!["-windowed".to_string()]
}

impl PlayTerminals for Terminals {
    fn adoption_gate(&self, _ctx: &LaunchCtx, _app_id: &str) -> Result<PlayGate, String> {
        Ok(PlayGate::Proceed)
    }
    fn launch_watch(&self, ctx: &LaunchCtx, app_id: &str, log: Option<SteamLaunchLog>) {
        watch::start_watch(ctx, &self.rig.watch, app_id, quick(), log).wait_decided();
    }
    fn direct_verdict(&self, _ctx: &LaunchCtx, app_id: &str) -> DirectLaunchVerdict {
        match self.answer(app_id) {
            Answer::Bridge => DirectLaunchVerdict::Answered(Verdict::Applies {
                kind: DirectLaunchKind::Bridge,
                warning: Warning::None,
                launch: LaunchPlan {
                    binary_path: None,
                    args: bridge_args(),
                    working_dir: None,
                },
            }),
            _ => DirectLaunchVerdict::Answered(Verdict::Applies {
                kind: DirectLaunchKind::MacNative,
                warning: Warning::None,
                launch: LaunchPlan::default(),
            }),
        }
    }
    fn launch_without_steam(&self, ctx: &LaunchCtx, app_id: &str) -> DirectLaunchOutcome {
        match self.answer(app_id) {
            Answer::Started => {
                let folder = folder_of(app_id);
                let launch = LaunchPlan {
                    binary_path: Some(format!("{folder}/Game.app/Contents/MacOS/Game")),
                    args: Vec::new(),
                    working_dir: None,
                };
                if direct::launch_mac_native_without_steam(
                    ctx,
                    &self.rig.host,
                    app_id,
                    &folder,
                    &launch,
                ) {
                    DirectLaunchOutcome::Started
                } else {
                    DirectLaunchOutcome::NotStarted
                }
            }
            Answer::ViaSteam => DirectLaunchOutcome::ViaSteam {
                reason: "no launch binary".to_string(),
            },
            Answer::Bridge => DirectLaunchOutcome::Bridge {
                args: bridge_args(),
            },
        }
    }
    fn bridge_launch(
        &self,
        _ctx: &LaunchCtx,
        app_id: &str,
        without_steam: Option<Vec<String>>,
    ) -> Result<BridgeOutcome, String> {
        let world = &self.rig.world;
        locked(&world.bridge_calls).push((app_id.to_string(), without_steam));
        // A held head run blocks here, as `bridge_play` does until the head settles.
        let deadline = Instant::now() + LIMIT;
        let mut held = locked(&world.bridge_hold);
        while *held {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "the held bridge launch was never released");
            held = world
                .bridge_changed
                .wait_timeout(held, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        drop(held);
        locked(&world.bridge_answers)
            .pop_front()
            .unwrap_or(Ok(BridgeOutcome::Started))
    }
    fn bottled_steam(&self, _ctx: &LaunchCtx, app_id: &str) -> Result<bool, String> {
        locked(&self.bottled).push(app_id.to_string());
        Err("not-scripted".to_string())
    }
    fn crossover_required(&self, _ctx: &LaunchCtx, app_id: &str, _preflight: &Value) {
        locked(&self.bottled).push(format!("crossover-required {app_id}"));
    }
}

/// A Play host over the world with `answers` for the direct launch.
fn play_host(rig: &Arc<Rig>, answers: &[(&str, Answer)]) -> PlayHost {
    let world = &rig.world;
    let route = Arc::new(RouteHost {
        known_fix_drm: world.clone(),
        steam_bottle: world.clone(),
        bottle: world.clone(),
        monitors: world.clone(),
        lease: world.clone(),
        shim64_path: PathBuf::from("/nonexistent-public/steam_api64.dll"),
    });
    let terminals = Terminals {
        rig: rig.clone(),
        answers: Mutex::new(answers.iter().map(|(id, a)| (id.to_string(), *a)).collect()),
        bottled: Mutex::new(Vec::new()),
    };
    PlayHost {
        enricher: Arc::new(Enricher::new(world.clone(), world.clone())),
        route,
        terminals: Arc::new(terminals),
    }
}

fn has(lines: &[String], needle: &str) -> bool {
    lines.iter().any(|l| l.contains(needle))
}

/// Each launch route writes one launch line naming the route and the appId: the Steam route, the
/// Launch-without-Steam setting (started, falling back to Steam, handed to the bridge) and the one-shot.
#[test]
fn every_launch_route_logs_its_launch() {
    let rig = Arc::new(rig("920001", vec![vec![]], vec![false]));
    let host = play_host(
        &rig,
        &[
            ("920003", Answer::ViaSteam),
            ("920004", Answer::Bridge),
            ("920006", Answer::Bridge),
        ],
    );
    for id in ["920002", "920003", "920004"] {
        locked(&rig.world.setting_on).insert(id.to_string());
    }
    for id in ["920001", "920002", "920003", "920004"] {
        play::play(&rig.ctx, &host, id).expect("play answers");
    }
    for id in ["920005", "920006"] {
        play::launch_without_steam_once(&rig.ctx, &host, id).expect("one-shot answers");
    }

    // The Steam route (the setting is off).
    let steam = lines_for("920001");
    assert!(
        has(
            &steam,
            "launching appId 920001 via steam://rungameid/920001"
        ),
        "{steam:?}"
    );
    // The setting, started.
    let started = lines_for("920002");
    assert!(has(
        &started,
        "launching appId 920002 without Steam (per-game setting)"
    ));
    assert!(has(
        &started,
        "launch without Steam started for appId 920002"
    ));
    // The setting, falling back to Steam: the fallback and its reason, then the Steam route's line.
    let fell = lines_for("920003");
    assert!(
        has(&fell, "fell back to the Steam launch (no launch binary)"),
        "{fell:?}"
    );
    assert!(has(
        &fell,
        "launching appId 920003 via steam://rungameid/920003"
    ));
    // The setting, bridge install: the head runs in process with the verdict's arguments (97.3-08).
    let bridged = lines_for("920004");
    assert!(
        has(
            &bridged,
            "launching appId 920004 without Steam (per-game setting)"
        ),
        "{bridged:?}"
    );
    assert!(
        locked(&rig.world.bridge_calls).contains(&("920004".to_string(), Some(bridge_args()))),
        "the head ran without Steam"
    );
    // The one-shot, started and handed to the bridge.
    let once = lines_for("920005");
    assert!(
        has(&once, "launching appId 920005 without Steam (one-shot)"),
        "{once:?}"
    );
    assert!(has(&once, "launch without Steam started for appId 920005"));
    let once_bridge = lines_for("920006");
    assert!(
        has(
            &once_bridge,
            "launching appId 920006 without Steam (one-shot): bridge install"
        ),
        "{once_bridge:?}"
    );
    for id in ["920001", "920003"] {
        rig.wait_follow_over(id);
    }
}

/// The watch logs its start (what it follows) and its end; the follow logs its start, each successor it
/// picks up (a count) and why it ended; none of them logs per scan.
#[test]
fn the_watch_and_the_follow_log_their_decisions() {
    let mut scans = vec![vec![]; 10];
    scans.extend(vec![vec![71, 72]; 12]);
    scans.push(vec![]);
    let rig = rig("920010", scans, vec![false]);
    rig.launch("920010");
    rig.leader_exits(2_000, false);
    rig.wait_follow_over("920010");
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    let scans_made = rig.world.scans_made();
    assert!(scans_made >= 20, "many scans ran: {scans_made}");
    let lines = lines_for("920010");
    assert!(
        has(
            &lines,
            "the launch process exited 2000 ms after start (not ended by GameLib), pid 4000, exit code 0"
        ),
        "{lines:?}"
    );
    assert!(
        has(
            &lines,
            "following appId 920010 after its launch process ended (early look)"
        ),
        "{lines:?}"
    );
    assert!(
        has(&lines, "appId 920010: 2 process(es) running under"),
        "{lines:?}"
    );
    assert!(
        has(&lines, "appId 920010 follow ended: the game is gone"),
        "{lines:?}"
    );
    assert!(
        lines.len() < 12,
        "a line per scan would be {scans_made}, not {}: {lines:?}",
        lines.len()
    );

    // A Steam-route watch: start, what it follows, why it ended.
    let watch_rig = self::rig("920011", vec![vec![], vec![73], vec![]], vec![false]);
    let started = watch::start_watch(&watch_rig.ctx, &watch_rig.watch, "920011", quick(), None);
    started.wait_decided();
    watch_rig.wait_follow_over("920011");
    let lines = lines_for("920011");
    assert!(
        has(&lines, "watching Steam-launched appId 920011"),
        "{lines:?}"
    );
    assert!(
        has(&lines, "appId 920011: looking for its game under"),
        "{lines:?}"
    );
    assert!(has(&lines, "appId 920011 running: pids [73]"), "{lines:?}");
    assert!(has(&lines, "appId 920011 no longer running"), "{lines:?}");
}

/// No launch, watch or follow line carries the launch argv, an environment value or a token.
#[test]
fn launch_lines_carry_no_args_or_secrets() {
    let rig = rig("920020", vec![vec![], vec![74], vec![]], vec![false]);
    rig.launch_with_args(
        "920020",
        vec![
            "--token=SECRETARG-7f3a9c".to_string(),
            "-steamid".to_string(),
            "SECRETARG-account-name".to_string(),
        ],
    );
    rig.leader_exits(1_000, false);
    rig.wait_follow_over("920020");
    let lines = lines_for("920020");
    assert!(!lines.is_empty());
    for line in &lines {
        assert!(!line.contains("SECRETARG"), "a secret in a line: {line}");
        assert!(!line.contains("--token"), "the argv in a line: {line}");
        assert!(!line.contains("-steamid"), "the argv in a line: {line}");
    }
}

// ---------------------------------------------------------------------------------------------
// The in-process bridge arm's flight rules (97.3-08)
// ---------------------------------------------------------------------------------------------

/// The production flight table, counting the flights begun and ended.
struct CountingFlights {
    inner: gamelib_steamlaunch::prod::FunnelFlights,
    begins: AtomicU64,
    ends: Mutex<Vec<Value>>,
}

impl CountingFlights {
    fn new() -> Arc<CountingFlights> {
        Arc::new(CountingFlights {
            inner: gamelib_steamlaunch::prod::FunnelFlights::new(
                gamelib_launch::funnel::flights::LaunchFlights::new(),
                Shutdown::new(),
            ),
            begins: AtomicU64::new(0),
            ends: Mutex::new(Vec::new()),
        })
    }
}

impl Flights for CountingFlights {
    fn begin(&self, runner: &str, app_name: &str) -> Result<FlightBegin, String> {
        self.begins.fetch_add(1, Ordering::SeqCst);
        self.inner.begin(runner, app_name)
    }
    fn wait(&self, join_id: &str) -> Result<Value, String> {
        self.inner.wait(join_id)
    }
    fn end(&self, flight_id: &str, result: Value) -> bool {
        locked(&self.ends).push(result.clone());
        self.inner.end(flight_id, result)
    }
}

/// A rig whose Play flights run on the production table, with the per-game setting on for `app_id` and the
/// direct launch answering a bridge install.
fn bridge_rig(app_id: &str) -> (Arc<Rig>, LaunchCtx, PlayHost, Arc<CountingFlights>) {
    let rig = Arc::new(rig(app_id, vec![vec![]], vec![false]));
    let flights = CountingFlights::new();
    let mut ctx = rig.ctx.clone();
    ctx.flights = flights.clone();
    let host = play_host(&rig, &[(app_id, Answer::Bridge)]);
    locked(&rig.world.setting_on).insert(app_id.to_string());
    (rig, ctx, host, flights)
}

fn wait_until(what: &str, ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < LIMIT, "never happened: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// A second press while the head runs joins the first Play's flight, is told once, runs no second head and answers the
/// leader's boolean.
#[test]
fn a_second_play_during_the_in_process_bridge_launch_joins_the_leader() {
    let (rig, ctx, host, flights) = bridge_rig("930001");
    *locked(&rig.world.bridge_hold) = true;
    let (answers, calls) = std::thread::scope(|scope| {
        let leader = scope.spawn(|| play::play(&ctx, &host, "930001"));
        wait_until("the head was asked", || {
            !locked(&rig.world.bridge_calls).is_empty()
        });
        let joiner = scope.spawn(|| play::play(&ctx, &host, "930001"));
        wait_until("the joiner was told", || {
            rig.world.notices.load(Ordering::SeqCst) == 1
        });
        *locked(&rig.world.bridge_hold) = false;
        rig.world.bridge_changed.notify_all();
        (
            vec![
                leader.join().expect("leader"),
                joiner.join().expect("joiner"),
            ],
            locked(&rig.world.bridge_calls).clone(),
        )
    });
    assert!(answers.iter().all(|a| matches!(a, Ok(true))));
    assert_eq!(calls, vec![("930001".to_string(), Some(bridge_args()))]);
    assert_eq!(flights.begins.load(Ordering::SeqCst), 2);
    assert_eq!(*locked(&flights.ends), vec![json!(true)]);
}

/// A head run that did not start answers false, and one the quit cancelled fails the Play; each ends its flight
/// (settled false, or rejected), so the next press leads a new one.
#[test]
fn a_quit_or_a_failed_head_ends_the_flight_and_the_next_play_leads() {
    let (rig, ctx, host, flights) = bridge_rig("930002");
    {
        let mut answers = locked(&rig.world.bridge_answers);
        answers.push_back(Ok(BridgeOutcome::NotStarted));
        answers.push_back(Err("steambridge:shutting-down".to_string()));
    }
    let not_started = play::play(&ctx, &host, "930002");
    assert!(matches!(not_started, Ok(false)), "{not_started:?}");
    let quit = play::play(&ctx, &host, "930002");
    assert_eq!(quit, Err("steambridge:shutting-down".to_string()));
    let next = play::play(&ctx, &host, "930002");
    assert!(matches!(next, Ok(true)), "{next:?}");
    assert_eq!(flights.begins.load(Ordering::SeqCst), 3);
    assert_eq!(
        *locked(&flights.ends),
        // The rejected flight carries the head's own failure text (90.5-06 todo 23).
        vec![
            json!(false),
            json!({ "rejected": true, "error": "steambridge:shutting-down" }),
            json!(true)
        ]
    );
}

/// A Steam DRM the head finds late: the setting runs the normal Play inside the same flight with a warn line, and the
/// one-shot launches nothing (no Steam fallback, T-81-24).
#[test]
fn a_late_steam_drm_falls_back_inside_the_same_flight_and_the_one_shot_launches_nothing() {
    let (rig, ctx, host, flights) = bridge_rig("930003");
    locked(&rig.world.bridge_answers).push_back(Ok(BridgeOutcome::NeedsSteam));
    let answer = play::play(&ctx, &host, "930003");
    assert!(matches!(answer, Ok(true)), "{answer:?}");
    assert_eq!(flights.begins.load(Ordering::SeqCst), 1, "one flight id");
    assert_eq!(*locked(&flights.ends), vec![json!(true)], "one end");
    let lines = lines_for("930003");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("WARN") && l.contains("late Steam DRM")),
        "{lines:?}"
    );
    assert!(has(
        &lines,
        "launching appId 930003 via steam://rungameid/930003"
    ));
    rig.wait_follow_over("930003");

    let (rig, ctx, host, flights) = bridge_rig("930004");
    locked(&rig.world.bridge_answers).push_back(Ok(BridgeOutcome::NeedsSteam));
    let once = play::launch_without_steam_once(&ctx, &host, "930004");
    assert!(matches!(once, Ok(false)), "{once:?}");
    assert_eq!(*locked(&flights.ends), vec![json!(false)]);
    let lines = lines_for("930004");
    assert!(
        !has(&lines, "steam://"),
        "the one-shot opened Steam: {lines:?}"
    );
    assert_eq!(locked(&rig.world.bridge_calls).len(), 1);
}

// ---------------------------------------------------------------------------------------------
// The Steam route reads Steam's game log (quick 261230-v58)
// ---------------------------------------------------------------------------------------------

/// Waits until a watch is wholly over: a miss is reported after the watch has left the registry.
fn wait_settled(watch: &WatchStart) {
    let start = Instant::now();
    while !watch.settled() {
        assert!(start.elapsed() < LIMIT, "the watch never ended");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Stellaris, 2026-12-30, second play: Steam starts `dowser` from the install folder, which hands over to the
/// Paradox Launcher outside it, and `dowser` is gone between two looks. Steam lists the game until it logs
/// the removal, and that is Playing.
#[test]
fn a_game_whose_launcher_runs_outside_the_folder_is_playing_until_steam_removes_it() {
    let app = "940101";
    let rig = rig(app, vec![vec![]], vec![false]);
    let dowser = format!("{}/dowser", folder_of(app));
    rig.world.script(81, &dowser, 2_100, 3_900);
    rig.world.script(82, PARADOX_LAUNCHER, 3_000, 200_000);
    // The removal of the play before, logged after this Play.
    rig.steam_removes(200, app);
    rig.steam_launches(2_300, app);
    rig.steam_attaches(3_300, app, 82);
    rig.steam_removes(145_300, app);
    let watch = rig.watch_steam(app, WatchOptions::default());
    wait_settled(&watch);
    assert_eq!(rig.world.statuses(), vec!["launching", "playing", "done"]);
    assert_eq!(rig.misses(), Vec::<String>::new());
    assert!(
        rig.world.elapsed() > 145_300,
        "ended {}",
        rig.world.elapsed()
    );
    let lines = lines_for(app);
    assert!(
        has(&lines, "Steam's game log lists it as running"),
        "{lines:?}"
    );
    for line in &lines {
        assert!(
            !line.contains(SECRET_OPTION),
            "a launch option in a line: {line}"
        );
        assert!(
            !line.contains("gameprocess_log"),
            "the log's path in a line: {line}"
        );
    }
}

/// Steam can log the launch while the open of the `steam://` URL still blocks, so Play marks the log first.
#[test]
fn play_marks_steams_log_before_it_opens_the_url() {
    let app = "940102";
    let rig = Arc::new(rig(app, vec![vec![]], vec![false]));
    rig.world.open_launches.store(true, Ordering::SeqCst);
    rig.steam_removes(2_000, app);
    let host = play_host(&rig, &[]);
    play::play(&rig.ctx, &host, app).expect("play answers");
    rig.wait_follow_over(app);
    assert_eq!(rig.world.statuses(), vec!["launching", "playing", "done"]);
}

/// A log that cannot be read leaves the watch with the folder only.
#[test]
fn an_unreadable_log_leaves_the_watch_as_it_was() {
    let app = "940103";
    let rig = rig(app, vec![vec![]], vec![false]);
    rig.world.steam_log_unreadable.store(true, Ordering::SeqCst);
    rig.world.script(82, PARADOX_LAUNCHER, 3_000, 200_000);
    rig.steam_launches(2_300, app);
    let watch = rig.watch_steam(app, WatchOptions::default());
    wait_settled(&watch);
    assert_eq!(rig.world.statuses(), vec!["launching", "done"]);
    assert_eq!(rig.misses(), vec![app.to_string()]);
}

/// The handover of 2026-11-27 at its widest: the first process ends, Steam logs the removal, and the
/// launcher attaches more than two looks later. The looks at 12 s and 14 s see nothing.
#[test]
fn a_handover_after_the_removal_keeps_one_playing() {
    let app = "940201";
    let rig = rig(app, vec![vec![]], vec![false]);
    rig.steam_launches(2_100, app);
    rig.game_runs(app, 2_100, 11_000);
    rig.steam_removes(11_100, app);
    rig.steam_attaches(14_050, app, 82);
    rig.steam_removes(85_050, app);
    let ended = rig.played_once(app);
    // No second wait: the run that ended had an attach.
    assert!(ended > 85_050 && ended <= 90_000, "ended {ended}");
}

/// The play of 2026-12-30 that Steam updated first.
#[test]
fn a_launch_after_an_update_is_playing_until_the_removal() {
    let app = "940202";
    let rig = rig(app, vec![vec![]], vec![false]);
    rig.steam_launches(16_000, app);
    rig.game_runs(app, 16_000, 22_500);
    rig.steam_attaches(19_000, app, 82);
    rig.steam_removes(76_000, app);
    let ended = rig.played_once(app);
    assert!(ended > 76_000 && ended <= 80_100, "ended {ended}");
}

/// A game quit after the start window ends at the same look as with no log to read, and Steam is never
/// probed while the folder shows the game.
#[test]
fn a_game_quit_after_the_window_ends_as_it_did_without_the_log() {
    let run = |app: &str, unreadable: bool| {
        let rig = rig(app, vec![vec![]], vec![false]);
        rig.world
            .steam_log_unreadable
            .store(unreadable, Ordering::SeqCst);
        rig.steam_launches(2_100, app);
        rig.game_runs(app, 2_100, 120_500);
        rig.steam_removes(120_600, app);
        let ended = rig.played_once(app);
        (ended, rig.world.pgrep_runs.load(Ordering::SeqCst))
    };
    let (with_log, probes) = run("940203", false);
    let (without_log, _) = run("940204", true);
    assert_eq!(with_log, without_log);
    assert_eq!(probes, 0);
}

/// The cost of waiting for a handover: an ordinary short game looks the same in the log, so one quit inside
/// the start window is done 10 s after the first look that saw nothing (at 32 s).
#[test]
fn a_game_quit_inside_the_window_is_done_after_the_grace() {
    let app = "940205";
    let rig = rig(app, vec![vec![]], vec![false]);
    rig.steam_launches(2_100, app);
    rig.game_runs(app, 2_100, 30_500);
    rig.steam_removes(30_600, app);
    let ended = rig.played_once(app);
    assert!((40_000..=44_000).contains(&ended), "ended {ended}");
}

/// A Steam that crashed logs no removal: with Steam gone, the run it left open holds nothing.
#[test]
fn a_crashed_steam_does_not_hold_playing() {
    let app = "940206";
    let rig = rig(app, vec![vec![]], vec![false]);
    rig.world.steam_alive.store(false, Ordering::SeqCst);
    rig.steam_launches(2_100, app);
    rig.game_runs(app, 2_100, 20_500);
    let ended = rig.played_once(app);
    assert!(ended > 20_500 && ended <= 24_100, "ended {ended}");
}

/// Scans that keep failing do not end a game Steam's log lists; after the removal they do.
#[test]
fn failing_scans_do_not_end_a_game_steam_lists() {
    let app = "940207";
    let rig = rig(app, vec![vec![]], vec![false]);
    rig.world.ps_fails.store(true, Ordering::SeqCst);
    rig.steam_launches(2_100, app);
    rig.steam_attaches(3_000, app, 82);
    rig.steam_removes(60_000, app);
    let ended = rig.played_once(app);
    assert!(ended > 60_000 && ended <= 80_100, "ended {ended}");
}

/// A known limit: with only a launcher open that the game does not declare, Stop finds no process it may signal. It still sends `done`, since the watch had shown
/// Playing, so the button goes back to Play while the launcher stays open.
#[test]
fn stop_with_only_an_undeclared_launcher_open_signals_nothing_and_ends_playing() {
    let app = "940301";
    let rig = rig(app, vec![vec![]], vec![false]);
    rig.world.script(82, PARADOX_LAUNCHER, 3_000, u64::MAX);
    rig.steam_launches(2_300, app);
    rig.steam_attaches(3_300, app, 82);
    let watch = rig.watch_steam(app, WatchOptions::default());
    let start = Instant::now();
    while !rig.world.statuses().iter().any(|s| s == "playing") {
        assert!(start.elapsed() < LIMIT, "the watch never showed Playing");
        std::thread::sleep(Duration::from_millis(2));
    }
    let phase = stop::stop_native(
        &rig.ctx,
        &rig.watch.stop,
        &NoticeSeq::new(),
        app,
        StopPhase::AfterBridge,
    );
    let PhaseResult::Finished { run, done_sent } = phase else {
        panic!("the stop did not finish");
    };
    assert_eq!(run.outcome.kind(), "no-process");
    assert!(done_sent);
    wait_settled(&watch);
    assert_eq!(rig.world.statuses(), vec!["launching", "playing", "done"]);
    assert!(locked(&rig.world.signals).is_empty());
    assert_eq!(rig.misses(), Vec::<String>::new());
    assert!(
        locked(&rig.world.alive).contains(&82),
        "the launcher still runs"
    );
}

/// Steam's log names the launcher, so Stop knows it belongs to this launch and closes it (quick 261231-j1q).
#[test]
fn stop_closes_the_declared_launcher_of_a_steam_launch() {
    let app = "940302";
    let rig = rig(app, vec![vec![]], vec![false]);
    rig.declare_launcher();
    rig.world.script(82, PARADOX_LAUNCHER, 3_000, u64::MAX);
    rig.steam_launches(2_300, app);
    rig.steam_attaches(3_300, app, 82);
    let watch = rig.watch_steam(app, WatchOptions::default());
    let start = Instant::now();
    while !rig.world.statuses().iter().any(|s| s == "playing") {
        assert!(start.elapsed() < LIMIT, "the watch never showed Playing");
        std::thread::sleep(Duration::from_millis(2));
    }
    let phase = stop::stop_native(
        &rig.ctx,
        &rig.watch.stop,
        &NoticeSeq::new(),
        app,
        StopPhase::AfterBridge,
    );
    let PhaseResult::Finished { run, done_sent } = phase else {
        panic!("the stop did not finish");
    };
    assert_eq!(run.outcome.kind(), "stopped");
    assert!(done_sent);
    wait_settled(&watch);
    assert_eq!(rig.world.statuses(), vec!["launching", "playing", "done"]);
    assert_eq!(*locked(&rig.world.signals), vec![(82, "term")]);
    assert_eq!(rig.misses(), Vec::<String>::new());
}

// ---------------------------------------------------------------------------------------------
// A restart of GameLib (quick 261231-fqv)
// ---------------------------------------------------------------------------------------------

/// The pids the record of `app_id` names, sorted; `None` when there is no record.
fn record_pids(app_folder: &Path, app_id: &str) -> Option<Vec<u32>> {
    let mut pids: Vec<u32> = followed_games(app_folder)
        .into_iter()
        .find(|game| game.app_id == app_id)?
        .pids
        .iter()
        .map(|p| p.pid)
        .collect();
    pids.sort_unstable();
    Some(pids)
}

/// Waits until the record of `app_id` names exactly `pids` (`None`: until there is none).
fn wait_record(app_folder: &Path, app_id: &str, pids: Option<&[u32]>) {
    let start = Instant::now();
    while record_pids(app_folder, app_id).as_deref() != pids {
        assert!(
            start.elapsed() < LIMIT,
            "the record of {app_id} is {:?}, not {pids:?}",
            record_pids(app_folder, app_id)
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// A record as an earlier run of GameLib left it: each pid with its start stamp.
fn keep_record(app_folder: &Path, app_id: &str, pids: &[(u32, u64)]) {
    write_followed(
        app_folder,
        &FollowedGame {
            version: FOLLOWED_VERSION,
            app_id: app_id.to_string(),
            pids: pids
                .iter()
                .map(|&(pid, stamp)| RecordMember { pid, stamp })
                .collect(),
        },
    )
    .expect("a record");
}

/// The Stellaris game binary under the install folder.
fn stellaris() -> String {
    format!("{}/stellaris.app/Contents/MacOS/stellaris", folder_of(""))
}

/// GameLib ends: the shutdown token fires and every watch thread lets go.
fn close_gamelib(rig: &Rig) {
    assert_eq!(rig.world.shutdown.drain(LIMIT), Vec::<&str>::new());
}

impl Rig {
    /// What the boot step of a start does.
    fn resume(&self) -> ResumeReport {
        resume::resume_games(&self.ctx, &self.watch, quick())
    }

    /// Waits until `count` status frames have gone out.
    fn wait_statuses(&self, count: usize) {
        let start = Instant::now();
        while self.world.statuses().len() < count {
            assert!(
                start.elapsed() < LIMIT,
                "frames {:?}, waiting for {count}",
                self.world.statuses()
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

fn counts(resumed: usize, removed: usize, left: usize) -> ResumeReport {
    ResumeReport {
        resumed,
        removed,
        left,
    }
}

/// Stellaris, 2026-12-30, the restart: the launcher is followed, GameLib is closed, and the next start shows Playing
/// until the launcher is closed, the game it started in between included.
#[test]
fn a_followed_launcher_is_playing_again_after_a_restart() {
    let app = "950001";
    let folder = tempfile::tempdir().expect("a temp app folder");
    let first = rig_keeping(app, folder.path());
    first.declare_launcher();
    first.world.script(5000, PARADOX_LAUNCHER, 400, u64::MAX);
    first.launch(app);
    first.leader_exits(500, false);
    wait_record(folder.path(), app, Some(&[5000]));
    close_gamelib(&first);
    assert_eq!(first.world.statuses(), vec!["playing"]);
    assert_eq!(record_pids(folder.path(), app), Some(vec![5000]));

    let next = rig_keeping(app, folder.path());
    next.declare_launcher();
    next.world.script(5000, PARADOX_LAUNCHER, 0, 60_000);
    next.world.script(5088, &stellaris(), 20_000, 50_000);
    assert_eq!(next.resume(), counts(1, 0, 0));
    next.wait_follow_over(app);
    assert_eq!(next.world.statuses(), vec!["playing", "done"]);
    assert!(
        next.world.elapsed() > 60_000,
        "done only after the launcher was gone: {} ms",
        next.world.elapsed()
    );
    assert_eq!(next.notice_kinds(), Vec::<String>::new());
    assert_eq!(next.misses(), Vec::<String>::new());
    assert!(locked(&next.world.signals).is_empty());
    assert!(locked(&next.scripts.seen).is_empty());
    assert_eq!(record_pids(folder.path(), app), None);
}

/// A page that loads after the resume learns of it too.
#[test]
fn a_resumed_game_is_announced_to_a_page_that_loads_later() {
    let app = "950002";
    let folder = tempfile::tempdir().expect("a temp app folder");
    keep_record(folder.path(), app, &[(5000, stamp(5000))]);
    let next = rig_keeping(app, folder.path());
    next.world.script(5000, PARADOX_LAUNCHER, 0, u64::MAX);
    assert_eq!(next.resume(), counts(1, 0, 0));
    assert_eq!(
        watch::announce_playing(&next.ctx, &next.watch.stop.watches),
        1
    );
    next.wait_statuses(2);
    assert_eq!(next.world.statuses(), vec!["playing", "playing"]);
    close_gamelib(&next);
}

/// What a start does with a record it cannot prove: it goes, and nothing else happens.
fn not_proven(app: &str, script_the_pid: bool, recorded_stamp: u64) {
    let folder = tempfile::tempdir().expect("a temp app folder");
    keep_record(folder.path(), app, &[(5000, recorded_stamp)]);
    let next = rig_keeping(app, folder.path());
    if script_the_pid {
        next.world.script(5000, PARADOX_LAUNCHER, 0, u64::MAX);
    }
    assert_eq!(next.resume(), counts(0, 1, 0));
    assert!(next.watch.stop.watches.get(app).is_none());
    assert_eq!(next.world.statuses(), Vec::<String>::new());
    assert_eq!(next.world.scans_made(), 0);
    assert_eq!(record_pids(folder.path(), app), None);
}

#[test]
fn a_record_with_no_recorded_process_alive_only_disappears() {
    not_proven("950003", false, stamp(5000));
}

#[test]
fn a_record_whose_pid_is_another_process_now_only_disappears() {
    not_proven("950004", true, stamp(5000) + 1);
}

/// The game binary the launches of this file start.
fn game_binary(app_id: &str) -> String {
    format!("{}/Game.app/Contents/MacOS/Game", folder_of(app_id))
}

/// Waits until no watch thread holds its registrant.
fn wait_watches_gone(rig: &Rig) {
    let start = Instant::now();
    while rig.world.shutdown.held().contains(&watch::WATCH_REGISTRANT) {
        assert!(start.elapsed() < LIMIT, "a watch thread never ended");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Stops `app_id` as the Stop button does.
fn stop_button(rig: &Rig, app_id: &str) -> stop::StopRun {
    let phase = stop::stop_native(
        &rig.ctx,
        &rig.watch.stop,
        &NoticeSeq::new(),
        app_id,
        StopPhase::AfterBridge,
    );
    let PhaseResult::Finished { run, .. } = phase else {
        panic!("the stop did not finish");
    };
    run
}

// --- a launch through Steam ---------------------------------------------------------------------

#[test]
fn a_steam_game_under_the_folder_is_playing_again_after_a_restart() {
    let app = "950101";
    let folder = tempfile::tempdir().expect("a temp app folder");
    let first = rig_keeping(app, folder.path());
    first.game_runs(app, 2_100, u64::MAX);
    let _watch = first.watch_steam(app, WatchOptions::default());
    wait_record(folder.path(), app, Some(&[77]));
    close_gamelib(&first);
    assert_eq!(first.world.statuses(), vec!["launching", "playing"]);
    assert_eq!(record_pids(folder.path(), app), Some(vec![77]));

    let next = rig_keeping(app, folder.path());
    next.game_runs(app, 0, 30_000);
    assert_eq!(next.resume(), counts(1, 0, 0));
    next.wait_follow_over(app);
    assert_eq!(next.world.statuses(), vec!["playing", "done"]);
    assert_eq!(next.misses(), Vec::<String>::new());
    assert!(next.world.elapsed() > 30_000);
    assert_eq!(record_pids(folder.path(), app), None);
}

/// Stellaris through Steam with only its launcher open: no process under the folder, Steam's log names the pid. After
/// the restart the pid holds Playing, then a new attach opens a run that holds it until Steam removes the game.
#[test]
fn a_game_only_steams_log_shows_is_followed_by_the_pid_the_log_names() {
    let app = "950102";
    let folder = tempfile::tempdir().expect("a temp app folder");
    let first = rig_keeping(app, folder.path());
    first.world.script(82, PARADOX_LAUNCHER, 3_000, u64::MAX);
    first.steam_launches(2_300, app);
    first.steam_attaches(3_300, app, 82);
    let _watch = first.watch_steam(app, WatchOptions::default());
    wait_record(folder.path(), app, Some(&[82]));
    close_gamelib(&first);

    let next = rig_keeping(app, folder.path());
    next.world.script(82, PARADOX_LAUNCHER, 0, 20_000);
    next.world.script(83, PARADOX_LAUNCHER, 10_000, 30_000);
    next.steam_attaches(15_000, app, 83);
    next.steam_removes(50_000, app);
    assert_eq!(next.resume(), counts(1, 0, 0));
    next.wait_follow_over(app);
    assert_eq!(next.world.statuses(), vec!["playing", "done"]);
    assert!(
        next.world.elapsed() > 50_000,
        "done only after the removal: {} ms",
        next.world.elapsed()
    );
    assert_eq!(record_pids(folder.path(), app), None);
}

#[test]
fn a_second_restart_works_from_what_the_resumed_follow_kept() {
    let app = "950103";
    let folder = tempfile::tempdir().expect("a temp app folder");
    keep_record(folder.path(), app, &[(82, stamp(82))]);
    let second = rig_keeping(app, folder.path());
    second.world.script(82, PARADOX_LAUNCHER, 0, u64::MAX);
    second.world.script(83, PARADOX_LAUNCHER, 0, u64::MAX);
    second.steam_attaches(1_000, app, 83);
    assert_eq!(second.resume(), counts(1, 0, 0));
    wait_record(folder.path(), app, Some(&[82, 83]));
    close_gamelib(&second);

    // Only the pid the second run added is still alive.
    let third = rig_keeping(app, folder.path());
    third.world.script(83, PARADOX_LAUNCHER, 0, 20_000);
    assert_eq!(third.resume(), counts(1, 0, 0));
    third.wait_follow_over(app);
    assert_eq!(third.world.statuses(), vec!["playing", "done"]);
    assert!(third.world.elapsed() > 20_000);
}

/// Steam's log keeps the pids of processes that have ended, and the number may be another process later.
#[test]
fn an_attached_pid_that_is_dead_when_read_is_never_recorded() {
    let app = "950104";
    let folder = tempfile::tempdir().expect("a temp app folder");
    let first = rig_keeping(app, folder.path());
    first.game_runs(app, 2_100, u64::MAX);
    first.world.script(90, PARADOX_LAUNCHER, 10_000, u64::MAX);
    first.world.script(91, PARADOX_LAUNCHER, 2_000, u64::MAX);
    first.steam_attaches(2_500, app, 90);
    first.steam_attaches(20_000, app, 91);
    let _watch = first.watch_steam(app, WatchOptions::default());
    wait_record(folder.path(), app, Some(&[77, 91]));
    close_gamelib(&first);
}

// --- a launch without Steam ----------------------------------------------------------------------

#[test]
fn a_record_keeps_the_open_launcher_while_the_game_runs() {
    let app = "950201";
    let folder = tempfile::tempdir().expect("a temp app folder");
    let first = rig_keeping(app, folder.path());
    first.declare_launcher();
    first.world.script(5000, PARADOX_LAUNCHER, 400, u64::MAX);
    first.world.script(5088, &stellaris(), 2_000, u64::MAX);
    first.launch(app);
    first.leader_exits(500, false);
    wait_record(folder.path(), app, Some(&[5000, 5088]));
    close_gamelib(&first);

    let next = rig_keeping(app, folder.path());
    next.declare_launcher();
    next.world.script(5000, PARADOX_LAUNCHER, 0, 60_000);
    next.world.script(5088, &stellaris(), 0, 20_000);
    assert_eq!(next.resume(), counts(1, 0, 0));
    next.wait_follow_over(app);
    assert_eq!(next.world.statuses(), vec!["playing", "done"]);
    assert!(
        next.world.elapsed() > 60_000,
        "done only after the launcher too: {} ms",
        next.world.elapsed()
    );
}

/// D-07: a game that was never handed over is found by the process GameLib started.
#[test]
fn a_launch_without_steam_whose_own_process_runs_is_playing_again() {
    let app = "950202";
    let folder = tempfile::tempdir().expect("a temp app folder");
    let first = rig_keeping(app, folder.path());
    first.launch(app);
    assert_eq!(record_pids(folder.path(), app), Some(vec![SPAWN_PID]));
    close_gamelib(&first);

    let next = rig_keeping(app, folder.path());
    next.world.script(SPAWN_PID, &game_binary(app), 0, 10_000);
    assert_eq!(next.resume(), counts(1, 0, 0));
    next.wait_follow_over(app);
    assert_eq!(next.world.statuses(), vec!["playing", "done"]);
    assert_eq!(record_pids(folder.path(), app), None);
}

#[test]
fn a_game_gamelib_killed_leaves_no_record() {
    let app = "950203";
    let folder = tempfile::tempdir().expect("a temp app folder");
    let rig = rig_keeping(app, folder.path());
    rig.launch(app);
    assert_eq!(record_pids(folder.path(), app), Some(vec![SPAWN_PID]));
    rig.leader_exits(60_000, true);
    assert_eq!(record_pids(folder.path(), app), None);
}

#[test]
fn a_follow_that_finds_no_successor_leaves_no_record() {
    let app = "950204";
    let folder = tempfile::tempdir().expect("a temp app folder");
    let rig = rig_keeping(app, folder.path());
    rig.launch(app);
    assert_eq!(record_pids(folder.path(), app), Some(vec![SPAWN_PID]));
    rig.leader_exits(500, false);
    rig.wait_follow_over(app);
    assert_eq!(record_pids(folder.path(), app), None);
}

/// No follow starts beside a watch that runs already: the record is that watch's, and goes when it ends.
#[test]
fn a_record_beside_a_running_watch_goes_when_that_watch_ends() {
    let app = "950205";
    let folder = tempfile::tempdir().expect("a temp app folder");
    let rig = rig_keeping(app, folder.path());
    rig.launch(app);
    let watch = rig.watch_steam_quick(app);
    rig.leader_exits(500, false);
    wait_settled(&watch);
    assert_eq!(record_pids(folder.path(), app), None);
}

// --- Stop, quit, Play ----------------------------------------------------------------------------

#[test]
fn stop_on_a_resumed_game_closes_the_game_and_its_launcher_and_removes_the_record() {
    let app = "950301";
    let folder = tempfile::tempdir().expect("a temp app folder");
    keep_record(
        folder.path(),
        app,
        &[(5000, stamp(5000)), (5088, stamp(5088))],
    );
    let next = rig_keeping(app, folder.path());
    next.declare_launcher();
    next.world.script(5000, PARADOX_LAUNCHER, 0, u64::MAX);
    next.world.script(5088, &stellaris(), 0, u64::MAX);
    assert_eq!(next.resume(), counts(1, 0, 0));
    next.wait_statuses(1);
    stop_button(&next, app);
    wait_watches_gone(&next);
    assert_eq!(next.world.statuses(), vec!["playing", "done"]);
    assert_eq!(
        *locked(&next.world.signals),
        vec![(5088, "term"), (5000, "term")]
    );
    assert_eq!(record_pids(folder.path(), app), None);
}

#[test]
fn stop_on_a_resumed_game_with_only_its_launcher_open_closes_it() {
    let app = "950306";
    let folder = tempfile::tempdir().expect("a temp app folder");
    keep_record(folder.path(), app, &[(5000, stamp(5000))]);
    let next = rig_keeping(app, folder.path());
    next.declare_launcher();
    next.world.script(5000, PARADOX_LAUNCHER, 0, u64::MAX);
    assert_eq!(next.resume(), counts(1, 0, 0));
    next.wait_statuses(1);
    let run = stop_button(&next, app);
    assert_eq!(run.outcome.kind(), "stopped");
    wait_watches_gone(&next);
    assert_eq!(next.world.statuses(), vec!["playing", "done"]);
    assert_eq!(*locked(&next.world.signals), vec![(5000, "term")]);
    assert_eq!(record_pids(folder.path(), app), None);
}

/// A launcher the user had open before the launch is not the game's: Stop leaves it.
#[test]
fn stop_leaves_a_launcher_that_was_open_before_the_launch() {
    let app = "950307";
    let folder = tempfile::tempdir().expect("a temp app folder");
    keep_record(folder.path(), app, &[(5088, stamp(5088))]);
    let next = rig_keeping(app, folder.path());
    next.declare_launcher();
    next.world.script(5000, PARADOX_LAUNCHER, 0, u64::MAX);
    next.world.script(5088, &stellaris(), 0, u64::MAX);
    assert_eq!(next.resume(), counts(1, 0, 0));
    next.wait_statuses(1);
    stop_button(&next, app);
    wait_watches_gone(&next);
    assert_eq!(*locked(&next.world.signals), vec![(5088, "term")]);
}

#[test]
fn a_quit_that_stops_the_game_closes_its_launcher() {
    let app = "950308";
    let folder = tempfile::tempdir().expect("a temp app folder");
    keep_record(folder.path(), app, &[(5000, stamp(5000))]);
    let rig = rig_keeping(app, folder.path());
    rig.declare_launcher();
    rig.world.script(5000, PARADOX_LAUNCHER, 0, u64::MAX);
    assert_eq!(rig.resume(), counts(1, 0, 0));
    rig.wait_statuses(1);
    let run = stop::stop_for_quit(&rig.ctx, &rig.watch.stop, app);
    assert_eq!(run.outcome.kind(), "stopped");
    wait_watches_gone(&rig);
    assert_eq!(*locked(&rig.world.signals), vec![(5000, "term")]);
}

#[test]
fn stop_on_a_resumed_game_with_an_undeclared_launcher_open_signals_nothing() {
    let app = "950302";
    let folder = tempfile::tempdir().expect("a temp app folder");
    keep_record(folder.path(), app, &[(5000, stamp(5000))]);
    let next = rig_keeping(app, folder.path());
    next.world.script(5000, PARADOX_LAUNCHER, 0, u64::MAX);
    assert_eq!(next.resume(), counts(1, 0, 0));
    next.wait_statuses(1);
    let run = stop_button(&next, app);
    assert_eq!(run.outcome.kind(), "no-process");
    wait_watches_gone(&next);
    assert_eq!(next.world.statuses(), vec!["playing", "done"]);
    assert!(locked(&next.world.signals).is_empty());
    assert_eq!(record_pids(folder.path(), app), None);
}

/// A quit leaves a launcher the game does not declare open, so it keeps the record.
#[test]
fn a_quit_keeps_the_record_and_the_next_start_is_playing() {
    let app = "950303";
    let folder = tempfile::tempdir().expect("a temp app folder");
    keep_record(folder.path(), app, &[(5000, stamp(5000))]);
    let second = rig_keeping(app, folder.path());
    second.world.script(5000, PARADOX_LAUNCHER, 0, u64::MAX);
    assert_eq!(second.resume(), counts(1, 0, 0));
    second.wait_statuses(1);
    let run = stop::stop_for_quit(&second.ctx, &second.watch.stop, app);
    assert_eq!(run.outcome.kind(), "no-process");
    wait_watches_gone(&second);
    assert_eq!(second.world.statuses(), vec!["playing"]);
    assert_eq!(record_pids(folder.path(), app), Some(vec![5000]));

    let third = rig_keeping(app, folder.path());
    third.world.script(5000, PARADOX_LAUNCHER, 0, 10_000);
    assert_eq!(third.resume(), counts(1, 0, 0));
    third.wait_follow_over(app);
    assert_eq!(third.world.statuses(), vec!["playing", "done"]);
}

#[test]
fn a_watch_registered_before_the_resume_keeps_the_game() {
    let app = "950304";
    let folder = tempfile::tempdir().expect("a temp app folder");
    keep_record(folder.path(), app, &[(5000, stamp(5000))]);
    let path = followed_path(folder.path(), app);
    let before = std::fs::read(&path).expect("the record");
    let next = rig_keeping(app, folder.path());
    next.world.script(5000, PARADOX_LAUNCHER, 0, u64::MAX);
    next.watch.stop.watches.insert(app, rig_watch_handle());
    assert_eq!(next.resume(), counts(0, 0, 1));
    assert_eq!(next.world.statuses(), Vec::<String>::new());
    assert_eq!(std::fs::read(&path).expect("the record stays"), before);
}

/// A game launched by a link while GameLib starts has a record and no watch yet: it is not one to resume.
#[test]
fn a_launch_of_this_start_is_not_resumed() {
    let app = "950305";
    let folder = tempfile::tempdir().expect("a temp app folder");
    keep_record(folder.path(), app, &[(5000, stamp(5000))]);
    let next = rig_keeping(app, folder.path());
    next.world.script(5000, PARADOX_LAUNCHER, 0, u64::MAX);
    next.launch(app);
    assert_eq!(next.resume(), counts(0, 0, 1));
    assert!(next.watch.stop.watches.get(app).is_none());
    assert_eq!(next.world.statuses(), vec!["playing"]);
    assert_eq!(record_pids(folder.path(), app), Some(vec![SPAWN_PID]));
}

#[test]
fn a_play_after_the_resume_joins_the_resumed_follow() {
    let app = "950306";
    let folder = tempfile::tempdir().expect("a temp app folder");
    keep_record(folder.path(), app, &[(5000, stamp(5000))]);
    let next = rig_keeping(app, folder.path());
    next.world.script(5000, PARADOX_LAUNCHER, 0, 60_000);
    assert_eq!(next.resume(), counts(1, 0, 0));
    next.wait_statuses(1);
    let joined = watch::start_watch(&next.ctx, &next.watch, app, quick(), None);
    assert_eq!(joined.status, WatchStatus::AlreadyWatching);
    assert_eq!(
        next.world.shutdown.held(),
        vec![watch::WATCH_REGISTRANT],
        "no second thread"
    );
    next.wait_follow_over(app);
    assert_eq!(next.world.statuses(), vec!["playing", "done"]);
}

// --- what a record must never do -----------------------------------------------------------------

/// A record is only a claim: one that names a live process that is not the game (Steam itself here) shows Playing at
/// most. Stop signals nothing on its word.
#[test]
fn a_forged_record_never_gets_the_process_it_names_signalled() {
    let app = "950401";
    let folder = tempfile::tempdir().expect("a temp app folder");
    keep_record(folder.path(), app, &[(STEAM_PID, stamp(STEAM_PID))]);
    let next = rig_keeping(app, folder.path());
    assert_eq!(next.resume(), counts(1, 0, 0));
    next.wait_statuses(1);
    let run = stop_button(&next, app);
    assert_eq!(run.outcome.kind(), "no-process");
    wait_watches_gone(&next);
    assert_eq!(next.world.statuses(), vec!["playing", "done"]);
    assert!(locked(&next.world.signals).is_empty());
    assert!(locked(&next.world.alive).contains(&STEAM_PID));
}

#[test]
fn a_record_whose_app_id_is_no_number_is_removed_and_starts_nothing() {
    let app = "not-an-app";
    let folder = tempfile::tempdir().expect("a temp app folder");
    keep_record(folder.path(), app, &[(5000, stamp(5000))]);
    let next = rig_keeping(app, folder.path());
    next.world.script(5000, PARADOX_LAUNCHER, 0, u64::MAX);
    assert_eq!(next.resume(), counts(0, 1, 0));
    assert!(next.watch.stop.watches.get(app).is_none());
    assert_eq!(next.world.statuses(), Vec::<String>::new());
    assert_eq!(record_pids(folder.path(), app), None);
}

/// Steam's libraries hold no app.
struct NoLibraries;

impl SteamLibraries for NoLibraries {
    fn steam_libraries(&self) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
}

/// A library that is not mounted yet is no proof that the game is gone.
#[test]
fn a_proven_record_with_no_install_folder_is_left() {
    let app = "950402";
    let folder = tempfile::tempdir().expect("a temp app folder");
    keep_record(folder.path(), app, &[(5000, stamp(5000))]);
    let mut next = rig_keeping(app, folder.path());
    next.watch.stop.libraries = Arc::new(NoLibraries);
    next.world.script(5000, PARADOX_LAUNCHER, 0, u64::MAX);
    assert_eq!(next.resume(), counts(0, 0, 1));
    assert_eq!(next.world.statuses(), Vec::<String>::new());
    assert_eq!(record_pids(folder.path(), app), Some(vec![5000]));
}

#[test]
fn nothing_is_written_through_a_linked_launches_folder() {
    let app = "950403";
    let folder = tempfile::tempdir().expect("a temp app folder");
    let elsewhere = tempfile::tempdir().expect("another folder");
    std::os::unix::fs::symlink(elsewhere.path(), folder.path().join("launches")).expect("a link");
    let rig = rig_keeping(app, folder.path());
    rig.game_runs(app, 0, 12_000);
    rig.launch(app);
    rig.leader_exits(500, false);
    rig.wait_follow_over(app);
    assert_eq!(rig.world.statuses(), vec!["playing", "done"]);
    assert_eq!(
        std::fs::read_dir(elsewhere.path())
            .expect("the other folder")
            .count(),
        0
    );
    let warnings: Vec<String> = lines_for(app)
        .into_iter()
        .filter(|l| l.starts_with("WARN"))
        .collect();
    assert_eq!(
        warnings,
        [format!(
            "WARN SteamGame.follow: appId {app}: could not keep its record (not-regular)"
        )]
    );
}

#[test]
fn the_shutdown_token_ends_a_resumed_follow_and_keeps_its_record() {
    let app = "950404";
    let folder = tempfile::tempdir().expect("a temp app folder");
    keep_record(folder.path(), app, &[(5000, stamp(5000))]);
    let next = rig_keeping(app, folder.path());
    next.world.script(5000, PARADOX_LAUNCHER, 0, u64::MAX);
    assert_eq!(next.resume(), counts(1, 0, 0));
    next.wait_statuses(1);
    assert_eq!(next.world.shutdown.held(), vec![watch::WATCH_REGISTRANT]);
    close_gamelib(&next);
    assert_eq!(next.world.statuses(), vec!["playing"]);
    assert_eq!(record_pids(folder.path(), app), Some(vec![5000]));
}

/// A resumed follow's lines carry the appId and fixed words only: the record's pids and the folders are not logged,
/// also when its scans fail.
#[test]
fn a_resumed_follow_logs_no_pid_and_no_path() {
    let run = |app: &str, scans_fail: bool| {
        let folder = tempfile::tempdir().expect("a temp app folder");
        keep_record(folder.path(), app, &[(61_234, stamp(61_234))]);
        let next = rig_keeping(app, folder.path());
        next.declare_launcher();
        next.world.ps_fails.store(scans_fail, Ordering::SeqCst);
        next.world.script(61_234, PARADOX_LAUNCHER, 0, 20_000);
        next.world.script(61_235, &stellaris(), 5_000, 10_000);
        next.steam_attaches(12_000, app, 61_236);
        next.steam_removes(30_000, app);
        assert_eq!(next.resume(), counts(1, 0, 0));
        next.wait_follow_over(app);
        assert_eq!(next.world.statuses(), vec!["playing", "done"]);
        lines_for(app)
    };
    for (app, scans_fail) in [("950405", false), ("950406", true)] {
        let lines = run(app, scans_fail);
        assert!(has(&lines, "follow ended"), "{lines:?}");
        assert_eq!(
            has(&lines, "consecutive scan failures"),
            scans_fail,
            "{lines:?}"
        );
        for line in &lines {
            assert!(!line.contains('/'), "a path in a line: {line}");
            assert!(!line.contains("6123"), "a pid in a line: {line}");
        }
    }
}
