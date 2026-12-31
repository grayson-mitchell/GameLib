//! Launch without Steam on Windows and Linux (quick 261229-vij): the verdict, the launch, its end and the fallback to
//! Steam, through `gamelib_steamlaunch::direct` over an install folder in a fake HOME.
//!
//! The exes are real PE bytes, taken from the recorded `direct_bridge_verdict` cases of the steambridge crate, and are
//! judged by the real in-process scanners. Files are the production [`StdFiles`]; only Steam, the clock and the process
//! table are scripted. No game runs: the start is a port that keeps what it was asked and the exit callback.

mod common;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Once};
use std::time::{Duration, Instant};

use common::FakeHome;
use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::Catalog;
use gamelib_launch::game::end::GameEnd;
#[cfg(unix)]
use gamelib_launch::game::followed::followed_games;
use gamelib_steambridge::prod::InProcessScans;
use gamelib_steambridge::session::ports::GameScripts;
use gamelib_steamlaunch::direct::{
    self, DirectExit, DirectGames, DirectHost, DirectLaunchKind, DirectLaunchOutcome,
    DirectLaunchVerdict, DirectRun, FollowHost, KnownFixDrm, LaunchPics, NoticeSeq, OnDirectExit,
    Reason, SteamBottle, Verdict, Warning,
};
use gamelib_steamlaunch::launch_miss::LaunchMisses;
use gamelib_steamlaunch::play;
use gamelib_steamlaunch::ports::{
    AuthTrigger, Clock, EngineOps, FlightBegin, Flights, Frontend, GameSpawn, GameStarted,
    InstallOps, LaunchCtx, LaunchOwner, LaunchPaths, LaunchStore, LaunchStoreName, NetworkState,
    Notifier, OnGameExit, Opener, PollOps, ProcSpawn, Recent, Signal, Signalled, SpawnOutput,
    SpawnRequest, StampedKill, SteamWindow, StoreEnrich,
};
#[cfg(unix)]
use gamelib_steamlaunch::ports::{FileStat, Files};
use gamelib_steamlaunch::procscan::ProcFacts;
use gamelib_steamlaunch::prod::StdFiles;
use gamelib_steamlaunch::stop::{SteamLibraries, StopHost, TrackedRuns};
use gamelib_steamlaunch::watch::{PollRunningClaims, WatchHost, WatchOptions, WatchRegistry};
use serde_json::{json, Value};

const BUILDID: &str = "4711";
const LIMIT: Duration = Duration::from_secs(10);
const ARGUMENTS: &str = "-windowed -name \"two words\"";

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------------------------------------
// The log capture
// ---------------------------------------------------------------------------------------------

static RECORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        locked(&RECORDS).push(format!("{} {}", record.level(), record.args()));
    }
    fn flush(&self) {}
}

fn install_logger() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        static CAPTURE: Capture = Capture;
        let _ = log::set_logger(&CAPTURE);
        log::set_max_level(log::LevelFilter::Info);
    });
}

/// The warn lines that name `app_id` (every test has its own appId).
fn warns_for(app_id: &str) -> Vec<String> {
    locked(&RECORDS)
        .iter()
        .filter(|l| l.starts_with("WARN") && l.contains(app_id))
        .cloned()
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The bytes
// ---------------------------------------------------------------------------------------------

/// The launch exe of one recorded `direct_bridge_verdict` case.
fn recorded_exe(case: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("gamelib-steambridge")
        .join("tests")
        .join("fixtures")
        .join("golden")
        .join("direct_bridge_verdict")
        .join(format!("direct_bridge_verdict--{case}.json"));
    let case: Value = serde_json::from_str(&fs::read_to_string(path).expect("a recorded case"))
        .expect("a recorded case is JSON");
    let hex = case["seed"]["config"]["binaries"]
        .as_object()
        .expect("the case's binaries")
        .iter()
        .find(|(path, _)| path.ends_with("LaunchFixture.exe"))
        .and_then(|(_, binary)| binary["hex"].as_str())
        .expect("the launch exe's bytes")
        .to_string();
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex"))
        .collect()
}

fn clean_exe() -> Vec<u8> {
    recorded_exe("clean-applies-with-no-warning")
}

fn steam_api_exe() -> Vec<u8> {
    recorded_exe("steam-api-import-applies-with-the-steam-api-warning")
}

fn steamstub_exe() -> Vec<u8> {
    recorded_exe("steamstub-bind-section-steam-drm")
}

fn ceg_exe() -> Vec<u8> {
    recorded_exe("ceg-markers-steam-drm")
}

// ---------------------------------------------------------------------------------------------
// The scripted world
// ---------------------------------------------------------------------------------------------

struct World {
    app_id: String,
    install: PathBuf,
    /// The Steam library roots.
    libraries: Mutex<Vec<String>>,
    /// The `installdir` each appId's manifest in a library names (the compatibility tools).
    installdirs: Mutex<HashMap<(String, String), String>>,
    /// The appinfo PICS answers; `Null` is no entry.
    appinfo: Mutex<Value>,
    pics_reads: AtomicU64,
    known_ceg: AtomicBool,
    /// Whether the RunningAppID poller reports the game.
    claim: AtomicBool,
    records: Mutex<HashMap<String, Value>>,
    runs: Mutex<Vec<DirectRun>>,
    exits: Mutex<Vec<OnDirectExit>>,
    start_error: Mutex<Option<String>>,
    /// The game's `launcherArgs` setting.
    launcher_args: Mutex<Option<&'static str>>,
    statuses: Mutex<Vec<String>>,
    notices: Mutex<Vec<String>>,
    /// `before <prefix>` and `after`, in order.
    scripts: Mutex<Vec<String>>,
    /// The pid and the folder of each game that was started.
    started: Mutex<Vec<(u32, String)>>,
    now: AtomicU64,
    shutdown: Shutdown,
}

impl LaunchOwner for World {
    fn op(&self, _: &str, _: Value) -> Result<Value, String> {
        Err("world:owner".to_string())
    }
    fn entry(&self, _: &str) -> Option<Value> {
        Some(json!({
            "title": "Host Game",
            "is_installed": true,
            "install": { "install_path": self.install.to_string_lossy() },
        }))
    }
    fn metadata(&self, _: &str) -> Option<Value> {
        None
    }
    fn bridge_failed(&self, _: &str) -> bool {
        false
    }
    fn running_bridged_app_id(&self) -> Result<u32, String> {
        Ok(0)
    }
}

impl PollOps for World {
    fn op(&self, op: &str, _: Value) -> Result<Value, String> {
        match op {
            "steampoll_acf_read_update" => Ok(json!({ "buildid": BUILDID })),
            "steampoll_running_last_app_id" => Ok(json!(if self.claim.load(Ordering::SeqCst) {
                self.app_id.as_str()
            } else {
                "0"
            })),
            "steampoll_next_notice_seq" => Ok(json!(1)),
            _ => Ok(Value::Null),
        }
    }
}

impl InstallOps for World {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        if op != "steaminstall_read_acf_installdir" {
            return Err("world:install".to_string());
        }
        let word = |key: &str| args[key].as_str().unwrap_or_default().to_string();
        let held = locked(&self.installdirs)
            .get(&(word("steamappsDir"), word("appId")))
            .cloned();
        Ok(held.map_or(Value::Null, Value::from))
    }
}

impl StoreEnrich for World {
    fn enrich(&self, _: Value, _: Duration) -> Result<Value, String> {
        Err("world:enrich".to_string())
    }
}

impl EngineOps for World {
    fn op(&self, _: &str, _: Value) -> Result<Value, String> {
        Err("world:engine".to_string())
    }
}

impl AuthTrigger for World {
    fn note(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

impl Flights for World {
    fn begin(&self, _: &str, _: &str) -> Result<FlightBegin, String> {
        Ok(FlightBegin::Lead("flight".to_string()))
    }
    fn wait(&self, _: &str) -> Result<Value, String> {
        Err("world:flights".to_string())
    }
    fn end(&self, _: &str, _: Value) -> bool {
        true
    }
}

impl Recent for World {
    fn add(&self, _: Value) -> Result<(), String> {
        Ok(())
    }
}

impl Notifier for World {
    fn show(&self, _: &str, _: &str) -> Result<Value, String> {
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
        let word = |key: &str| payload[0][key].as_str().unwrap_or("?").to_string();
        match channel {
            "gameStatusUpdate" => locked(&self.statuses).push(word("status")),
            "steamRequestNotice" => locked(&self.notices).push(word("kind")),
            _ => {}
        }
    }
    fn bus(&self, _: &str, _: Value) {}
    fn raise_main_window(&self) {}
}

impl Opener for World {
    fn open(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

impl NetworkState for World {
    fn offline(&self) -> bool {
        false
    }
}

impl ProcSpawn for World {
    /// The follow's process listing: nothing runs under the install folder.
    fn spawn(&self, _: SpawnRequest) -> SpawnOutput {
        SpawnOutput {
            code: Some(0),
            ..SpawnOutput::default()
        }
    }
    fn spawn_game(&self, _: GameSpawn, _: OnGameExit) -> Result<GameStarted, String> {
        Err("world:spawn".to_string())
    }
}

impl StampedKill for World {
    fn stamp_of(&self, _: u32) -> Option<u64> {
        None
    }
    fn signal(&self, _: u32, _: u64, _: Signal) -> Result<Signalled, String> {
        Err("world:kill".to_string())
    }
}

impl LaunchStore for World {
    fn get(&self, _: LaunchStoreName, key: &str) -> Option<Value> {
        locked(&self.records).get(key).cloned()
    }
    fn set(&self, _: LaunchStoreName, key: &str, value: Value) -> Result<(), String> {
        locked(&self.records).insert(key.to_string(), value);
        Ok(())
    }
    fn remove(&self, _: LaunchStoreName, key: &str) -> Result<bool, String> {
        Ok(locked(&self.records).remove(key).is_some())
    }
    fn keys(&self, _: LaunchStoreName) -> Vec<String> {
        locked(&self.records).keys().cloned().collect()
    }
    fn global_settings(&self) -> Option<Value> {
        let root = locked(&self.libraries).first().cloned()?;
        Some(json!({ "defaultSteamPath": root }))
    }
    fn game_settings(&self, _: &str) -> Option<Value> {
        let mut settings = json!({ "launchWithoutSteam": true });
        if let Some(text) = *locked(&self.launcher_args) {
            settings["launcherArgs"] = json!(text);
        }
        Some(settings)
    }
    fn bridge_record(&self, _: &str) -> Option<Value> {
        None
    }
    fn replace_bridge_record(&self, _: &str, _: Option<Value>) -> Result<bool, String> {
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
        self.now
            .fetch_add(duration.as_millis() as u64, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(1));
        true
    }
}

impl LaunchPics for World {
    fn launch_product_info(&self, app_id: u32) -> Result<Option<Value>, String> {
        self.pics_reads.fetch_add(1, Ordering::SeqCst);
        let appinfo = locked(&self.appinfo).clone();
        if appinfo.is_null() {
            return Ok(Some(json!({ "apps": {} })));
        }
        Ok(Some(
            json!({ "apps": { app_id.to_string(): { "appinfo": appinfo } } }),
        ))
    }
}

impl KnownFixDrm for World {
    fn drm(&self, _: &str) -> Result<Option<Value>, String> {
        Ok(self.known_ceg.load(Ordering::SeqCst).then(|| json!("ceg")))
    }
}

impl SteamBottle for World {
    fn stored_name(&self) -> Option<String> {
        None
    }
}

impl DirectGames for World {
    fn start(
        &self,
        _: &LaunchCtx,
        run: DirectRun,
        on_exit: OnDirectExit,
    ) -> Result<GameStarted, String> {
        locked(&self.runs).push(run);
        if let Some(error) = locked(&self.start_error).clone() {
            return Err(error);
        }
        locked(&self.exits).push(on_exit);
        Ok(GameStarted {
            pid: 4_000,
            stamp: Some(1),
        })
    }
}

impl GameScripts for World {
    fn before(&self, _: &str, prefix: Option<PathBuf>) -> gamelib_core::process::BoxFuture<bool> {
        let prefix = prefix.map_or_else(
            || "no prefix".to_string(),
            |p| p.to_string_lossy().into_owned(),
        );
        locked(&self.scripts).push(format!("before {prefix}"));
        Box::pin(async { true })
    }
    fn owe(&self, _: &str, _: Option<PathBuf>) {}
    fn started(&self, _: &str, pid: u32, _: Option<u64>, install_path: &str) {
        locked(&self.started).push((pid, install_path.to_string()));
    }
    fn after(&self, _: &str) {
        locked(&self.scripts).push("after".to_string());
    }
}

impl SteamLibraries for World {
    fn steam_libraries(&self) -> Result<Vec<String>, String> {
        Ok(locked(&self.libraries).clone())
    }
}

impl ProcFacts for World {
    fn read_exe(&self, _: u32) -> Option<String> {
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
    fn kill_tracked(&self, _: &str, _: &str) -> Result<usize, String> {
        Ok(0)
    }
}

impl LaunchMisses for World {
    fn missed(&self, _: &LaunchCtx, _: &str) {}
}

// ---------------------------------------------------------------------------------------------
// The rig
// ---------------------------------------------------------------------------------------------

struct Rig {
    _home: FakeHome,
    /// The first Steam library, which holds the game.
    library: PathBuf,
    install: PathBuf,
    world: Arc<World>,
    ctx: LaunchCtx,
    host: Arc<DirectHost>,
}

fn rig(platform: &'static str, app_id: &str) -> Rig {
    install_logger();
    let home = FakeHome::new();
    let library = home.path().join("Steam Library");
    let install = library.join("steamapps").join("common").join("Host Game");
    fs::create_dir_all(&install).expect("the install folder");
    let world = Arc::new(World {
        app_id: app_id.to_string(),
        install: install.clone(),
        libraries: Mutex::new(vec![library.to_string_lossy().into_owned()]),
        installdirs: Mutex::new(HashMap::new()),
        appinfo: Mutex::new(Value::Null),
        pics_reads: AtomicU64::new(0),
        known_ceg: AtomicBool::new(false),
        claim: AtomicBool::new(false),
        records: Mutex::new(HashMap::new()),
        runs: Mutex::new(Vec::new()),
        exits: Mutex::new(Vec::new()),
        start_error: Mutex::new(None),
        launcher_args: Mutex::new(None),
        statuses: Mutex::new(Vec::new()),
        notices: Mutex::new(Vec::new()),
        scripts: Mutex::new(Vec::new()),
        started: Mutex::new(Vec::new()),
        now: AtomicU64::new(1_800_000_000_000),
        shutdown: Shutdown::new(),
    });
    let at = |name: &str| home.path().join(name);
    let ctx = LaunchCtx {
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
        files: Arc::new(StdFiles),
        paths: LaunchPaths {
            home: home.path().to_path_buf(),
            app_folder: at("app"),
            user_data: at("app"),
            fixes: at("fixes"),
            bundled_fixes: at("bundled"),
            local_fixes: at("local"),
            built_bridge_shim64: at("steam_api64.dll"),
        },
        catalog: Arc::new(Catalog::default()),
        platform,
        arch: "x64",
        self_pids: Vec::new(),
        shutdown: world.shutdown.clone(),
    };
    let watch = WatchHost {
        stop: StopHost {
            libraries: world.clone(),
            procs: world.clone(),
            tracked: world.clone(),
            watches: Arc::new(WatchRegistry::keeping(at("app"))),
        },
        claims: Arc::new(PollRunningClaims),
        misses: world.clone(),
    };
    let host = Arc::new(DirectHost {
        pics: world.clone(),
        known_fix: world.clone(),
        steam_bottle: world.clone(),
        games: world.clone(),
        notice_seq: Arc::new(NoticeSeq::new()),
        follow: Some(FollowHost {
            watch,
            options: WatchOptions {
                poll: Duration::from_millis(200),
                start_window: Duration::from_millis(3_000),
                ..WatchOptions::default()
            },
        }),
        bridge: None,
        scripts: world.clone(),
        pe_scans: Arc::new(InProcessScans),
        libraries: world.clone(),
    });
    Rig {
        _home: home,
        library,
        install,
        world,
        ctx,
        host,
    }
}

/// One launch entry for `os`, at PICS index `index`.
fn entry(os: &str, executable: &str) -> Value {
    json!({ "executable": executable, "arguments": ARGUMENTS, "config": { "oslist": os } })
}

/// An appinfo holding these launch entries in this order.
fn appinfo(entries: &[Value]) -> Value {
    let launch: serde_json::Map<String, Value> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| (i.to_string(), e.clone()))
        .collect();
    json!({ "config": { "launch": launch } })
}

impl Rig {
    /// Writes `bytes` at `relative` (with `/`) under the install folder.
    fn put(&self, relative: &str, bytes: &[u8]) -> PathBuf {
        let path = relative
            .split('/')
            .fold(self.install.clone(), |path, part| path.join(part));
        fs::create_dir_all(path.parent().expect("a parent")).expect("folders");
        fs::write(&path, bytes).expect("a file");
        path
    }

    fn entries(&self, entries: &[Value]) {
        *locked(&self.world.appinfo) = appinfo(entries);
    }

    /// A Windows game whose one launch entry names `Game.exe`, holding `bytes`.
    fn windows_game(&self, bytes: &[u8]) -> PathBuf {
        self.entries(&[entry("windows", "Game.exe")]);
        self.put("Game.exe", bytes)
    }

    fn verdict(&self) -> Verdict {
        let DirectLaunchVerdict::Answered(verdict) =
            direct::direct_launch_verdict(&self.ctx, &self.host, &self.world.app_id);
        verdict
    }

    /// The verdict's kind, warning and launch binary.
    fn applies(&self) -> (DirectLaunchKind, Warning, Option<PathBuf>) {
        match self.verdict() {
            Verdict::Applies {
                kind,
                warning,
                launch,
            } => (kind, warning, launch.binary_path.map(PathBuf::from)),
            no => panic!("does not apply: {no:?}"),
        }
    }

    fn launch(&self) -> DirectLaunchOutcome {
        direct::launch_without_steam(&self.ctx, &self.host, &self.world.app_id)
    }

    fn pics_reads(&self) -> u64 {
        self.world.pics_reads.load(Ordering::SeqCst)
    }

    fn cached(&self) -> Option<Value> {
        locked(&self.world.records).get(&self.world.app_id).cloned()
    }

    fn run(&self) -> DirectRun {
        locked(&self.world.runs).last().cloned().expect("a start")
    }

    fn statuses(&self) -> Vec<String> {
        locked(&self.world.statuses).clone()
    }

    fn notices(&self) -> Vec<String> {
        locked(&self.world.notices).clone()
    }

    fn scripts(&self) -> Vec<String> {
        locked(&self.world.scripts).clone()
    }

    /// The leader ends `after_ms` after it started.
    fn leader_exits(&self, after_ms: u64, killed_by_us: bool) {
        self.world.now.fetch_add(after_ms, Ordering::SeqCst);
        let on_exit = locked(&self.world.exits).remove(0);
        on_exit(DirectExit {
            code: Some(0),
            killed_by_us,
        });
    }

    fn wait_until(&self, what: &str, mut done: impl FnMut(&Rig) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(start.elapsed() < LIMIT, "never happened: {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Each kept record: its appId and pids.
    #[cfg(unix)]
    fn recorded(&self) -> Vec<(String, Vec<u32>)> {
        followed_games(&self.ctx.paths.app_folder)
            .into_iter()
            .map(|game| (game.app_id, game.pids.iter().map(|p| p.pid).collect()))
            .collect()
    }

    fn wait_follow_over(&self) {
        let watches = Arc::clone(
            &self
                .host
                .follow
                .as_ref()
                .expect("a follow")
                .watch
                .stop
                .watches,
        );
        self.wait_until("the follow ends", |rig| {
            watches.get(&rig.world.app_id).is_none()
        });
        self.wait_until("the after script", |rig| {
            rig.scripts().iter().any(|s| s == "after")
        });
    }
}

// ---------------------------------------------------------------------------------------------
// Windows
// ---------------------------------------------------------------------------------------------

#[test]
fn a_clean_windows_game_applies_launches_its_exe_and_is_cached() {
    let rig = rig("win32", "920001");
    let exe = rig.windows_game(&clean_exe());

    assert_eq!(
        rig.applies(),
        (DirectLaunchKind::Windows, Warning::None, Some(exe.clone()))
    );
    assert_eq!(rig.pics_reads(), 1);
    let record = rig.cached().expect("the verdict is cached");
    assert_eq!(record["kind"], json!("windows"));
    assert_eq!(record["buildid"], json!(BUILDID));
    assert_eq!(rig.applies().1, Warning::None);
    assert_eq!(rig.pics_reads(), 1, "a cached verdict reads no PICS");

    assert_eq!(rig.launch(), DirectLaunchOutcome::Started);
    let run = rig.run();
    assert_eq!(
        run.argv,
        vec![
            exe.to_string_lossy().into_owned(),
            "-windowed".to_string(),
            "-name".to_string(),
            "two words".to_string(),
        ]
    );
    assert_eq!(run.cwd, rig.install);
    assert_eq!(run.env, Some(Vec::new()), "no variable is added (D-04)");
    assert_eq!(run.end, GameEnd::Exit);
    assert_eq!(rig.statuses(), ["playing"]);
    assert_eq!(rig.scripts(), ["before no prefix"]);
    // What the next start finds the game by.
    let folder = rig.install.to_string_lossy().into_owned();
    assert_eq!(*locked(&rig.world.started), [(4_000, folder)]);

    rig.leader_exits(60_000, false);
    rig.wait_follow_over();
    assert_eq!(rig.statuses(), ["playing", "done"]);
    assert_eq!(rig.scripts(), ["before no prefix", "after"]);
    assert!(rig.notices().is_empty());
}

/// Quick 261230-vqa: the user's launch arguments follow the launch entry's.
#[test]
fn the_users_launch_arguments_come_after_the_launch_entrys() {
    let rig = rig("win32", "920041");
    rig.windows_game(&clean_exe());
    *locked(&rig.world.launcher_args) = Some("-mine 'a b'");
    assert_eq!(rig.launch(), DirectLaunchOutcome::Started);
    assert_eq!(
        rig.run().argv[1..],
        ["-windowed", "-name", "two words", "-mine", "a b"]
    );
}

#[test]
fn the_steam_api_warns_whether_imported_or_shipped_below_the_exe() {
    let rig1 = rig("win32", "920002");
    rig1.windows_game(&steam_api_exe());
    assert_eq!(rig1.applies().1, Warning::SteamApi);

    let rig2 = rig("win32", "920003");
    rig2.windows_game(&clean_exe());
    rig2.put("Plugins/x86_64/steam_api64.dll", b"a library");
    assert_eq!(rig2.applies().1, Warning::SteamApi);
}

#[test]
fn steamstub_and_ceg_are_steam_drm_and_play_uses_steam() {
    for (app_id, bytes) in [("920004", steamstub_exe()), ("920005", ceg_exe())] {
        let rig = rig("win32", app_id);
        rig.windows_game(&bytes);
        assert_eq!(rig.verdict(), Verdict::No(Reason::SteamDrm), "{app_id}");
        assert_eq!(
            rig.launch(),
            DirectLaunchOutcome::ViaSteam {
                reason: "steam-drm".to_string()
            }
        );
        assert!(locked(&rig.world.runs).is_empty());
        assert!(rig.scripts().is_empty());
    }
}

#[test]
fn an_exe_that_is_no_pe_is_unknown_and_not_cached() {
    let rig = rig("win32", "920006");
    rig.windows_game(b"#!/bin/sh\nexit 0\n");
    assert_eq!(rig.applies().1, Warning::Unknown);
    assert_eq!(rig.cached(), None);
}

#[test]
fn a_known_fix_ceg_is_steam_drm_with_no_pics_read() {
    let rig = rig("win32", "920007");
    rig.windows_game(&clean_exe());
    rig.world.known_ceg.store(true, Ordering::SeqCst);
    assert_eq!(rig.verdict(), Verdict::No(Reason::SteamDrm));
    assert_eq!(rig.pics_reads(), 0);
}

#[test]
fn the_launch_entry_is_picked_by_branch_then_type_then_arch() {
    let typed = |exe: &str, kind: &str, arch: &str| json!({ "executable": exe, "type": kind, "config": { "oslist": "windows", "osarch": arch } });
    let beta = json!({ "executable": "beta.exe", "type": "default", "config": { "betakey": "beta", "oslist": "windows" } });
    for (app_id, entries, picked) in [
        (
            "920008",
            vec![beta, typed("public.exe", "default", "64")],
            "public.exe",
        ),
        (
            "920009",
            vec![
                typed("config.exe", "config", "64"),
                typed("default.exe", "default", "64"),
            ],
            "default.exe",
        ),
        (
            "920010",
            vec![
                typed("x86.exe", "default", "32"),
                typed("x64.exe", "default", "64"),
            ],
            "x64.exe",
        ),
        (
            "920011",
            vec![
                entry("macos", "Game.app"),
                json!({ "executable": "untagged.exe" }),
            ],
            "untagged.exe",
        ),
    ] {
        let rig = rig("win32", app_id);
        for name in [
            "beta.exe",
            "public.exe",
            "config.exe",
            "default.exe",
            "x86.exe",
            "x64.exe",
            "untagged.exe",
        ] {
            rig.put(name, &clean_exe());
        }
        rig.entries(&entries);
        assert_eq!(rig.applies().2, Some(rig.install.join(picked)), "{app_id}");
    }
}

#[test]
fn a_backslash_executable_resolves_and_an_unsafe_one_is_no_binary() {
    let rig1 = rig("win32", "920012");
    let exe = rig1.put("bin/Game.exe", &clean_exe());
    rig1.entries(&[entry("windows", "bin\\Game.exe")]);
    assert_eq!(rig1.applies().2, Some(exe));

    for (app_id, unsafe_path) in [
        ("920013", "..\\x.exe"),
        ("920014", "C:\\x.exe"),
        ("920015", "steam://run/x.exe"),
    ] {
        let rig = rig("win32", app_id);
        rig.put("x.exe", &clean_exe());
        fs::write(
            rig.library.join("steamapps").join("common").join("x.exe"),
            clean_exe(),
        )
        .expect("a file outside the install");
        rig.entries(&[entry("windows", unsafe_path)]);
        assert_eq!(
            rig.applies(),
            (DirectLaunchKind::Windows, Warning::Unknown, None),
            "{unsafe_path}"
        );
        assert_eq!(
            rig.launch(),
            DirectLaunchOutcome::ViaSteam {
                reason: "no launch binary".to_string()
            }
        );
    }
}

#[test]
fn the_workingdir_is_used_only_when_it_exists_inside_the_install() {
    for (app_id, workingdir, sub) in [
        ("920016", Some("bin\\data"), Some("bin/data")),
        ("920017", Some("  "), None),
        ("920018", Some("nowhere"), None),
        ("920019", Some("..\\.."), None),
        ("920020", None, None),
    ] {
        let rig = rig("win32", app_id);
        rig.put("Game.exe", &clean_exe());
        fs::create_dir_all(rig.install.join("bin").join("data")).expect("a working folder");
        let mut launch = entry("windows", "Game.exe");
        if let Some(workingdir) = workingdir {
            launch["workingdir"] = json!(workingdir);
        }
        rig.entries(&[launch]);
        assert_eq!(rig.launch(), DirectLaunchOutcome::Started);
        let want = sub.map_or_else(|| rig.install.clone(), |s| rig.install.join(s));
        assert_eq!(rig.run().cwd, want, "{workingdir:?}");
    }
}

#[test]
fn a_game_that_needs_administrator_rights_is_handed_to_steam() {
    let rig = rig("win32", "920021");
    rig.windows_game(&clean_exe());
    *locked(&rig.world.start_error) = Some(direct::ELEVATION_REQUIRED.to_string());
    let outcome = rig.launch();
    assert!(
        matches!(outcome, DirectLaunchOutcome::ViaSteam { .. }),
        "{outcome:?}"
    );
    assert_eq!(rig.scripts(), ["before no prefix", "after"]);
    assert!(rig.notices().is_empty());
    assert!(rig.statuses().is_empty());
    assert_eq!(warns_for("920021").len(), 1, "{:?}", warns_for("920021"));
}

#[test]
fn any_other_start_error_is_not_started_with_the_failed_notice() {
    let rig = rig("win32", "920022");
    rig.windows_game(&clean_exe());
    *locked(&rig.world.start_error) = Some("No such file or directory".to_string());
    assert_eq!(rig.launch(), DirectLaunchOutcome::NotStarted);
    assert_eq!(rig.notices(), [direct::NOTICE_FAILED]);
    assert_eq!(rig.scripts(), ["before no prefix", "after"]);
}

#[test]
fn only_the_elevation_code_is_the_elevation_answer() {
    let elevation = std::io::Error::from_raw_os_error(740);
    assert_eq!(
        direct::spawn_error_text(&elevation),
        direct::ELEVATION_REQUIRED
    );
    let other = std::io::Error::from_raw_os_error(2);
    assert_eq!(direct::spawn_error_text(&other), other.to_string());
}

#[test]
fn an_early_end_with_no_successor_offers_to_play_with_steam() {
    let rig = rig("win32", "920023");
    rig.windows_game(&clean_exe());
    assert_eq!(rig.launch(), DirectLaunchOutcome::Started);
    rig.leader_exits(5_000, false);
    rig.wait_follow_over();
    assert_eq!(rig.notices(), [direct::NOTICE_EXIT_OFFER_PLAY]);
    assert_eq!(rig.statuses(), ["playing", "done"]);
}

#[test]
fn steam_taking_the_launch_over_is_reported() {
    let rig = rig("win32", "920024");
    rig.windows_game(&clean_exe());
    assert_eq!(rig.launch(), DirectLaunchOutcome::Started);
    rig.world.claim.store(true, Ordering::SeqCst);
    rig.leader_exits(5_000, false);
    rig.wait_until("the took-over notice", |rig| !rig.notices().is_empty());
    rig.world.claim.store(false, Ordering::SeqCst);
    rig.wait_follow_over();
    assert_eq!(rig.notices(), [direct::NOTICE_EXIT_STEAM_TOOK_OVER]);
}

#[test]
fn a_stop_offers_nothing() {
    let rig = rig("win32", "920025");
    rig.windows_game(&clean_exe());
    assert_eq!(rig.launch(), DirectLaunchOutcome::Started);
    rig.leader_exits(5_000, true);
    assert!(rig.notices().is_empty());
    assert_eq!(rig.statuses(), ["playing", "done"]);
    assert_eq!(rig.scripts(), ["before no prefix", "after"]);
}

#[test]
fn the_child_environment_drops_inherited_steam_ids_for_the_new_launches() {
    let pair = |k: &str, v: &str| (k.to_string(), v.to_string());
    let inherited = vec![
        pair("PATH", "/bin"),
        pair("SteamAppId", "1"),
        pair("SteamGameId", "2"),
        pair("SteamOverlayGameId", "3"),
        pair("STEAM_COMPAT_DATA_PATH", "/elsewhere"),
        pair("STEAM_COMPAT_MOUNTS", "/other"),
        pair("STEAM_RUNTIME", "kept"),
    ];
    let set = [pair("STEAM_COMPAT_DATA_PATH", "/here")];
    assert_eq!(
        direct::child_env(inherited.clone(), Some(&set)),
        vec![
            pair("PATH", "/bin"),
            pair("STEAM_RUNTIME", "kept"),
            pair("STEAM_COMPAT_DATA_PATH", "/here"),
        ]
    );
    assert_eq!(
        direct::child_env(inherited.clone(), None),
        inherited,
        "mac-native gets the environment as it is"
    );
}

#[test]
fn the_new_kinds_never_need_adoption() {
    for kind in [
        DirectLaunchKind::Windows,
        DirectLaunchKind::LinuxNative,
        DirectLaunchKind::Proton,
    ] {
        let verdict = DirectLaunchVerdict::Answered(Verdict::Applies {
            kind,
            warning: Warning::SteamApi,
            launch: Default::default(),
        });
        assert!(
            !play::without_steam_needs_adoption(true, &verdict),
            "{}",
            kind.as_str()
        );
    }
}

#[test]
fn a_host_that_is_none_of_the_three_is_unsupported() {
    let rig = rig("freebsd", "920026");
    rig.windows_game(&clean_exe());
    assert_eq!(rig.verdict(), Verdict::No(Reason::HostUnsupported));
}

// ---------------------------------------------------------------------------------------------
// Linux
// ---------------------------------------------------------------------------------------------

/// A minimal static 64-bit ELF: a header and one loadable segment, no dynamic segment.
#[cfg(unix)]
fn static_elf() -> Vec<u8> {
    let mut bytes = vec![0u8; 64 + 56];
    bytes[..6].copy_from_slice(b"\x7fELF\x02\x01");
    bytes[32] = 64; // e_phoff
    bytes[54] = 56; // e_phentsize
    bytes[56] = 1; // e_phnum
    bytes[64] = 1; // PT_LOAD
    bytes
}

/// The production files as a Linux disk reads names: under `root`, a path is there only as it is spelled.
#[cfg(unix)]
struct CaseExact {
    root: PathBuf,
}

#[cfg(unix)]
impl CaseExact {
    fn spelled(&self, path: &Path) -> bool {
        if path == self.root || !path.starts_with(&self.root) {
            return true;
        }
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return true;
        };
        let listed = fs::read_dir(parent)
            .is_ok_and(|mut entries| entries.any(|e| e.is_ok_and(|e| e.file_name() == name)));
        listed && self.spelled(parent)
    }
}

#[cfg(unix)]
impl Files for CaseExact {
    fn stat(&self, path: &Path) -> Option<FileStat> {
        self.spelled(path).then(|| StdFiles.stat(path)).flatten()
    }
    fn read(&self, path: &Path, max_len: u64) -> Result<Vec<u8>, String> {
        StdFiles.read(path, max_len)
    }
    fn read_range(&self, path: &Path, offset: u64, len: u64) -> Result<Vec<u8>, String> {
        StdFiles.read_range(path, offset, len)
    }
    fn list_dir(&self, path: &Path, max_entries: usize) -> Result<Vec<String>, String> {
        StdFiles.list_dir(path, max_entries)
    }
}

/// A Linux rig whose files tell names apart by case.
#[cfg(unix)]
fn linux_rig(app_id: &str) -> Rig {
    let mut rig = rig("linux", app_id);
    rig.ctx.files = Arc::new(CaseExact {
        root: rig.install.clone(),
    });
    rig
}

#[cfg(unix)]
#[test]
fn a_native_linux_game_starts_its_own_binary() {
    let rig = linux_rig("930001");
    rig.entries(&[entry("windows", "Game.exe"), entry("linux", "Game.x86_64")]);
    rig.put("Game.exe", &clean_exe());
    let binary = rig.put("Game.x86_64", &static_elf());

    assert_eq!(
        rig.applies(),
        (
            DirectLaunchKind::LinuxNative,
            Warning::None,
            Some(binary.clone())
        ),
        "both builds are on disk: native"
    );
    assert_eq!(rig.cached().expect("cached")["kind"], json!("linux-native"));
    assert_eq!(rig.launch(), DirectLaunchOutcome::Started);
    let run = rig.run();
    assert_eq!(run.argv[0], binary.to_string_lossy());
    assert_eq!(run.argv[1..], ["-windowed", "-name", "two words"]);
    assert_eq!(run.cwd, rig.install);
    assert_eq!(run.env, Some(Vec::new()));
    assert_eq!(run.end, GameEnd::Exit);
    assert_eq!(rig.recorded(), [("930001".to_string(), vec![4_000])]);
    rig.leader_exits(60_000, false);
    rig.wait_follow_over();
    assert_eq!(rig.statuses(), ["playing", "done"]);
    assert_eq!(rig.scripts(), ["before no prefix", "after"]);
}

#[cfg(unix)]
#[test]
fn a_shipped_libsteam_api_warns_and_a_script_is_unknown_and_still_starts() {
    let shipped = linux_rig("930002");
    shipped.entries(&[entry("linux", "Game.x86_64")]);
    shipped.put("Game.x86_64", &static_elf());
    shipped.put("Game_Data/Plugins/libsteam_api.so", b"a library");
    assert_eq!(shipped.applies().1, Warning::SteamApi);

    let script = linux_rig("930003");
    script.entries(&[entry("linux", "start.sh")]);
    script.put("start.sh", b"#!/bin/sh\nexec ./game\n");
    assert_eq!(script.applies().1, Warning::Unknown);
    assert_eq!(script.launch(), DirectLaunchOutcome::Started);
}

#[cfg(unix)]
#[test]
fn a_linux_build_that_is_not_on_disk_is_not_native() {
    let rig = linux_rig("930004");
    rig.entries(&[entry("linux", "Game.x86_64"), entry("windows", "Game.exe")]);
    rig.put("Game.exe", &clean_exe());
    // A Windows game with no prefix: what the exe is like is stored, the answer is not an offer.
    assert_eq!(rig.verdict(), Verdict::No(Reason::RouteUnsupported));
    assert_eq!(rig.cached().expect("cached")["kind"], json!("proton"));
    assert!(matches!(rig.launch(), DirectLaunchOutcome::ViaSteam { .. }));
}

#[cfg(unix)]
#[test]
fn an_untagged_entry_is_linux_unless_its_name_is_a_windows_one() {
    for (app_id, name, native) in [
        ("930005", "game.x86_64", true),
        ("930006", "start.sh", true),
        ("930007", "Game.EXE", false),
        ("930008", "run.bat", false),
    ] {
        let rig = linux_rig(app_id);
        rig.entries(&[json!({ "executable": name })]);
        let binary = rig.put(name, &static_elf());
        if native {
            assert_eq!(rig.applies().2, Some(binary), "{name}");
        } else {
            let verdict = rig.verdict();
            assert!(
                !matches!(
                    verdict,
                    Verdict::Applies {
                        kind: DirectLaunchKind::LinuxNative,
                        ..
                    }
                ),
                "{name}: {verdict:?}"
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn only_a_windows_entry_is_matched_without_case() {
    let windows = linux_rig("930009");
    windows.entries(&[entry("windows", "Bin\\game.exe")]);
    windows.put("bin/Game.exe", &clean_exe());
    // Found: a Windows game, which has no prefix here.
    assert_eq!(windows.verdict(), Verdict::No(Reason::RouteUnsupported));

    let native = linux_rig("930010");
    native.entries(&[entry("linux", "Game.x86_64")]);
    native.put("game.x86_64", &static_elf());
    assert_eq!(
        native.applies(),
        (DirectLaunchKind::LinuxNative, Warning::Unknown, None)
    );
    assert!(matches!(
        native.launch(),
        DirectLaunchOutcome::ViaSteam { .. }
    ));
}

#[cfg(unix)]
#[test]
fn a_cached_native_verdict_whose_binary_is_gone_is_computed_again() {
    let rig = linux_rig("930011");
    rig.entries(&[entry("linux", "Game.x86_64")]);
    let binary = rig.put("Game.x86_64", &static_elf());
    assert_eq!(rig.applies().1, Warning::None);
    assert_eq!(rig.pics_reads(), 1);
    fs::remove_file(binary).expect("remove the binary");
    assert_eq!(rig.applies().2, None);
    assert_eq!(rig.pics_reads(), 2);
}

#[cfg(unix)]
#[test]
fn on_linux_steam_drm_is_answered_again_each_time() {
    // A Steam DRM answer needs no prefix, and one there does not change it.
    let stub = linux_rig("930012");
    stub.windows_game(&steamstub_exe());
    assert_eq!(stub.verdict(), Verdict::No(Reason::SteamDrm));
    assert_eq!(stub.cached(), None);
    Proton::install(&stub);
    assert_eq!(stub.verdict(), Verdict::No(Reason::SteamDrm));
    assert!(matches!(
        stub.launch(),
        DirectLaunchOutcome::ViaSteam { .. }
    ));

    let known = linux_rig("930013");
    known.windows_game(&clean_exe());
    known.world.known_ceg.store(true, Ordering::SeqCst);
    assert_eq!(known.verdict(), Verdict::No(Reason::SteamDrm));
    assert_eq!(known.pics_reads(), 0);
    assert_eq!(known.cached(), None);
}

// ---------------------------------------------------------------------------------------------
// Windows games on Linux
// ---------------------------------------------------------------------------------------------

/// The prefix Steam made for the rig's game, a Proton 9 and the runtime it requires, both in a second
/// library, and a Steam client folder. The two tool programs are shell stand-ins that say what they were given.
#[cfg(unix)]
struct Proton {
    proton: PathBuf,
    runtime: PathBuf,
    compat: PathBuf,
    client: PathBuf,
}

#[cfg(unix)]
impl Proton {
    fn install(rig: &Rig) -> Proton {
        use std::os::unix::fs::PermissionsExt;

        let home = rig.ctx.paths.home.clone();
        let library = home.join("Tools Library");
        let common = library.join("steamapps").join("common");
        let proton = common.join("Proton 9.0 (Beta)");
        let runtime = common.join("SteamLinuxRuntime_sniper");
        let compat = rig
            .library
            .join("steamapps")
            .join("compatdata")
            .join(&rig.world.app_id);
        let client = home.join("client");
        for folder in [&proton, &runtime, &client, &compat.join("pfx")] {
            fs::create_dir_all(folder).expect("folders");
        }
        fs::write(
            proton.join("toolmanifest.vdf"),
            "\"manifest\" { \"version\" \"2\" \"commandline\" \"/proton %verb%\" \"require_tool_appid\" \"1628350\" }",
        )
        .expect("a manifest");
        fs::write(
            runtime.join("toolmanifest.vdf"),
            "\"manifest\" { \"version\" \"2\" \"commandline\" \"/_v2-entry-point --verb=%verb% --\" }",
        )
        .expect("a manifest");
        let script = |path: PathBuf, body: &str| {
            fs::write(&path, format!("#!/bin/sh\n{body}")).expect("a script");
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("executable");
        };
        script(
            runtime.join("_v2-entry-point"),
            "echo \"runtime $1 $2\"\nshift 2\nexec \"$@\"\n",
        );
        script(
            proton.join("proton"),
            "echo \"proton $1\"\nshift\n\
             echo \"data $STEAM_COMPAT_DATA_PATH\"\n\
             echo \"client $STEAM_COMPAT_CLIENT_INSTALL_PATH\"\n\
             echo \"install $STEAM_COMPAT_INSTALL_PATH\"\n\
             echo \"ids ${SteamAppId-unset} ${SteamGameId-unset}\"\n\
             for word in \"$@\"; do echo \"word $word\"; done\n",
        );
        fs::write(
            compat.join("config_info"),
            format!(
                "9.0-200\n{}/files/share/fonts/\n{}\n1700000000.0\n",
                proton.display(),
                client.display()
            ),
        )
        .expect("the record");
        {
            let mut libraries = locked(&rig.world.libraries);
            let tools = library.to_string_lossy().into_owned();
            if !libraries.contains(&tools) {
                libraries.push(tools);
            }
        }
        let steamapps = library.join("steamapps").to_string_lossy().into_owned();
        locked(&rig.world.installdirs).insert(
            (steamapps, "1628350".to_string()),
            "SteamLinuxRuntime_sniper".to_string(),
        );
        Proton {
            proton,
            runtime,
            compat,
            client,
        }
    }

    /// The words Steam's command has before the exe.
    fn command(&self) -> Vec<String> {
        let word = |path: PathBuf| path.to_string_lossy().into_owned();
        vec![
            word(self.runtime.join("_v2-entry-point")),
            "--verb=waitforexitandrun".to_string(),
            "--".to_string(),
            word(self.proton.join("proton")),
            "waitforexitandrun".to_string(),
        ]
    }
}

#[cfg(unix)]
#[test]
fn a_windows_game_runs_under_the_proton_of_its_prefix() {
    let rig = linux_rig("930020");
    let exe = rig.windows_game(&clean_exe());
    let steam = Proton::install(&rig);

    assert_eq!(
        rig.applies(),
        (DirectLaunchKind::Proton, Warning::None, Some(exe.clone()))
    );
    assert_eq!(rig.cached().expect("cached")["kind"], json!("proton"));
    assert_eq!(rig.launch(), DirectLaunchOutcome::Started);
    let run = rig.run();
    let mut argv = steam.command();
    argv.extend([&*exe.to_string_lossy(), "-windowed", "-name", "two words"].map(str::to_string));
    assert_eq!(run.argv, argv);
    assert_eq!(run.cwd, rig.install);
    assert_eq!(run.end, GameEnd::Close);
    let env = run.env.expect("the compatibility variables");
    assert_eq!(env.len(), 5);
    assert!(env
        .iter()
        .all(|(name, _)| name.starts_with("STEAM_COMPAT_")));
    // Its processes run from Proton's folder, where neither the follow nor Stop looks: no record.
    assert_eq!(rig.recorded(), []);
    rig.leader_exits(60_000, false);
    rig.wait_follow_over();
    assert_eq!(rig.statuses(), ["playing", "done"]);
    let prefix = steam.compat.join("pfx");
    assert_eq!(
        rig.scripts(),
        [format!("before {}", prefix.display()), "after".to_string()]
    );
}

#[cfg(unix)]
#[test]
fn the_prefix_and_its_proton_are_asked_on_every_question() {
    let rig = linux_rig("930021");
    rig.windows_game(&steam_api_exe());
    assert_eq!(rig.verdict(), Verdict::No(Reason::RouteUnsupported));

    // The game has now run through Steam once.
    let steam = Proton::install(&rig);
    assert_eq!(rig.applies().1, Warning::SteamApi);
    assert_eq!(rig.pics_reads(), 1, "the exe was judged once");

    fs::remove_dir_all(&steam.proton).expect("remove Proton");
    assert_eq!(rig.verdict(), Verdict::No(Reason::RouteUnsupported));
    assert!(matches!(rig.launch(), DirectLaunchOutcome::ViaSteam { .. }));
    assert!(locked(&rig.world.runs).is_empty());
    assert!(rig.scripts().is_empty());
}

#[cfg(unix)]
#[test]
fn the_built_command_really_runs_through_the_runtime_and_proton() {
    use std::process::Command;

    let rig = linux_rig("930022");
    let exe = rig.windows_game(&clean_exe());
    let steam = Proton::install(&rig);
    assert_eq!(rig.launch(), DirectLaunchOutcome::Started);
    let run = rig.run();

    // What the production port does with the run: its environment rule, its folder, its words.
    let inherited = vec![
        ("PATH".to_string(), "/usr/bin:/bin".to_string()),
        (
            "HOME".to_string(),
            rig.ctx.paths.home.to_string_lossy().into_owned(),
        ),
        ("SteamAppId".to_string(), "1".to_string()),
        ("SteamGameId".to_string(), "1".to_string()),
    ];
    let env = direct::child_env(inherited, run.env.as_deref());
    let mut tries = 0;
    let output = loop {
        let output = Command::new(&run.argv[0])
            .args(&run.argv[1..])
            .current_dir(&run.cwd)
            .env_clear()
            .envs(env.iter().cloned())
            .output();
        // A test thread forking while a script is being written makes Linux answer "text file busy".
        let busy = match &output {
            Ok(out) => out.status.code() == Some(126),
            Err(e) => e.raw_os_error() == Some(26),
        };
        tries += 1;
        if !busy || tries == 20 {
            break output.expect("the command runs");
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(output.status.success(), "{output:?}");
    let said = String::from_utf8_lossy(&output.stdout);
    let expected = [
        "runtime --verb=waitforexitandrun --".to_string(),
        "proton waitforexitandrun".to_string(),
        format!("data {}", steam.compat.display()),
        format!("client {}", steam.client.display()),
        format!("install {}", rig.install.display()),
        "ids unset unset".to_string(),
        format!("word {}", exe.display()),
        "word -windowed".to_string(),
        "word -name".to_string(),
        "word two words".to_string(),
    ];
    assert_eq!(said.lines().collect::<Vec<_>>(), expected);
}

// ---------------------------------------------------------------------------------------------
// Review fixes: the entry, a forced Steam Play, a script offline
// ---------------------------------------------------------------------------------------------

/// A launch entry of `kind` (PICS `type`), tagged for `os` when one is given.
fn typed_entry(executable: &str, kind: &str, os: Option<&str>) -> Value {
    let mut entry = json!({ "executable": executable, "type": kind });
    if let Some(os) = os {
        entry["config"] = json!({ "oslist": os });
    }
    entry
}

#[test]
fn an_untagged_default_entry_beats_a_tagged_tool() {
    let rig = rig("win32", "940001");
    rig.entries(&[
        typed_entry("Config.exe", "config", Some("windows")),
        typed_entry("Game.exe", "default", None),
    ]);
    rig.put("Config.exe", &clean_exe());
    let game = rig.put("Game.exe", &clean_exe());
    assert_eq!(rig.applies().2, Some(game));
}

#[test]
fn a_tagged_entry_still_beats_an_untagged_one_of_its_type() {
    let rig = rig("win32", "940002");
    rig.entries(&[
        typed_entry("Other.exe", "default", None),
        typed_entry("Game.exe", "default", Some("windows")),
    ]);
    rig.put("Other.exe", &clean_exe());
    let game = rig.put("Game.exe", &clean_exe());
    assert_eq!(rig.applies().2, Some(game));
}

#[cfg(unix)]
#[test]
fn on_linux_an_untagged_default_entry_beats_a_tagged_tool() {
    let rig = linux_rig("940003");
    rig.entries(&[
        typed_entry("editor.sh", "config", Some("linux")),
        typed_entry("game.sh", "default", None),
    ]);
    rig.put("editor.sh", b"#!/bin/sh\n");
    let game = rig.put("game.sh", b"#!/bin/sh\n");
    assert_eq!(rig.applies().2, Some(game));
}

#[cfg(unix)]
impl Rig {
    /// Writes the game's appmanifest in its library, with `UserConfig` holding `source` when one is given.
    fn manifest(&self, source: Option<&str>) {
        let held = source.map_or_else(String::new, |source| {
            format!("\"platform_override_source\" \"{source}\"")
        });
        fs::write(
            self.library
                .join("steamapps")
                .join(format!("appmanifest_{}.acf", self.world.app_id)),
            format!("\"AppState\" {{ \"UserConfig\" {{ {held} }} }}"),
        )
        .expect("the appmanifest");
    }
}

#[cfg(unix)]
#[test]
fn a_forced_windows_build_is_not_started_as_native() {
    let rig = linux_rig("940004");
    rig.entries(&[entry("linux", "Game.x86_64"), entry("windows", "Game.exe")]);
    let binary = rig.put("Game.x86_64", &static_elf());
    let exe = rig.put("Game.exe", &clean_exe());
    Proton::install(&rig);
    rig.manifest(None);
    let native = (DirectLaunchKind::LinuxNative, Warning::None, Some(binary));
    assert_eq!(rig.applies(), native);

    // Forced after the native verdict was cached: that record is not answered.
    rig.manifest(Some("Windows"));
    let proton = (DirectLaunchKind::Proton, Warning::None, Some(exe));
    assert_eq!(rig.applies(), proton);
    assert_eq!(rig.applies(), proton);
    assert_eq!(rig.pics_reads(), 2, "the forced verdict is cached too");

    // And no longer forced: the Proton record is not answered either.
    rig.manifest(Some("linux"));
    assert_eq!(rig.applies(), native);
}

#[cfg(unix)]
#[test]
fn a_native_script_that_was_checked_starts_offline() {
    let rig = linux_rig("940005");
    rig.entries(&[entry("linux", "start.sh")]);
    rig.put("start.sh", b"#!/bin/sh\nexec ./game\n");
    assert_eq!(rig.applies().1, Warning::Unknown);
    assert!(rig.cached().is_some());

    *locked(&rig.world.appinfo) = Value::Null;
    assert_eq!(rig.launch(), DirectLaunchOutcome::Started);
    assert_eq!(rig.pics_reads(), 1);

    // Not a script: a file that is no binary and says no interpreter stays unchecked.
    let other = linux_rig("940006");
    other.entries(&[entry("linux", "Game.x86_64")]);
    other.put("Game.x86_64", b"not a program");
    assert_eq!(other.applies().1, Warning::Unknown);
    assert_eq!(other.cached(), None);
}

#[test]
fn a_batch_file_that_was_checked_starts_offline() {
    let rig = rig("win32", "940007");
    rig.entries(&[entry("windows", "Start.BAT")]);
    rig.put("Start.BAT", b"@echo off\r\n");
    assert_eq!(rig.applies().1, Warning::Unknown);
    assert!(rig.cached().is_some());

    *locked(&rig.world.appinfo) = Value::Null;
    assert_eq!(rig.launch(), DirectLaunchOutcome::Started);
    assert_eq!(rig.pics_reads(), 1);

    let broken = self::rig("win32", "940008");
    broken.windows_game(b"MZ and nothing else");
    assert_eq!(broken.applies().1, Warning::Unknown);
    assert_eq!(broken.cached(), None);
}
