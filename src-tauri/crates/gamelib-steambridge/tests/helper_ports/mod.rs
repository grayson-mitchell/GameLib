//! Recording ports for the native helper's tests (96-04): a scripted spawner, a virtual clock, a recording
//! frontend and opener, a capturing logger, and a `HelperCtx` builder over a temp state root.
//!
//! The module is shared two ways: the integration tests reach it as `mod helper_ports;`, and the crate's unit
//! tests compile it in as `helper::test_ports` (the crate names itself `gamelib_steambridge` under `cfg(test)`).
//! Every port records what it was asked and answers what the test scripted. Nothing here spawns a process,
//! opens a socket or reads the real HOME. Secret hygiene (T-28-04): nothing derives `Debug`.
#![allow(dead_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Once};
use std::time::Duration;

use gamelib_core::process::Pipe;
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::helper::ports::{
    HelperClock, HelperCtx, HelperExit, HelperLibrary, HelperProbe, HelperSpawner, NoticeSeq,
    OfflineChoice, OnExit, OnLine, ProbeResult, Slept, SpawnRequest, SteamApiPin,
    SteamWaitSchedule,
};
use gamelib_steambridge::helper::registry::Registry;
use gamelib_steaminstall::ports::{Frontend, HelperOutput, HelperRun, Opener};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The packaged helper binary the built context names. Nothing is run from it.
pub const HELPER_PATH: &str = "/gamelib-steambridge-test/bridge_helper";

// ---------------------------------------------------------------------------------------------
// The scripted spawner
// ---------------------------------------------------------------------------------------------

struct Run {
    request: SpawnRequest,
    on_line: Mutex<OnLine>,
    on_exit: Mutex<Option<OnExit>>,
    stop: CancellationToken,
}

/// Records each [`SpawnRequest`] and keeps the callbacks, so a test delivers `(Pipe, chunk)` items and an exit
/// the way the production spawner would.
pub struct ScriptedSpawner {
    refuse: Option<&'static str>,
    runs: Mutex<Vec<Arc<Run>>>,
    /// The clock the timed lines run on (96-07), `None` for a spawner that only delivers by hand.
    clock: Option<Arc<VirtualClock>>,
    /// Lines and exits to deliver at an offset from the spawn, once the clock passes it.
    scripts: Mutex<Vec<Script>>,
}

/// One timed delivery for spawn `index`, `offset_ms` after that spawn.
struct Script {
    index: usize,
    offset_ms: u64,
    what: ScriptWhat,
}

enum ScriptWhat {
    Line(Pipe, String),
    Exit(HelperExit),
}

impl ScriptedSpawner {
    /// A spawner that accepts every request.
    pub fn new() -> Arc<ScriptedSpawner> {
        Arc::new(ScriptedSpawner {
            refuse: None,
            runs: Mutex::new(Vec::new()),
            clock: None,
            scripts: Mutex::new(Vec::new()),
        })
    }

    /// A spawner whose scripted lines and exits (see [`ScriptedSpawner::script_line`]) are delivered when
    /// `clock` passes their time.
    pub fn on_clock(clock: &Arc<VirtualClock>) -> Arc<ScriptedSpawner> {
        Arc::new(ScriptedSpawner {
            refuse: None,
            runs: Mutex::new(Vec::new()),
            clock: Some(clock.clone()),
            scripts: Mutex::new(Vec::new()),
        })
    }

    /// Delivers `text` on `pipe` to spawn `index`, `offset_ms` of virtual time after that spawn (the next clock
    /// sleep that reaches it). Needs [`ScriptedSpawner::on_clock`].
    pub fn script_line(&self, index: usize, offset_ms: u64, pipe: Pipe, text: &str) {
        locked(&self.scripts).push(Script {
            index,
            offset_ms,
            what: ScriptWhat::Line(pipe, text.to_string()),
        });
    }

    /// Ends spawn `index` `offset_ms` of virtual time after it was spawned. Needs
    /// [`ScriptedSpawner::on_clock`].
    pub fn script_exit(&self, index: usize, offset_ms: u64, exit: HelperExit) {
        locked(&self.scripts).push(Script {
            index,
            offset_ms,
            what: ScriptWhat::Exit(exit),
        });
    }

    /// A spawner that answers `Err(word)` to every request (and records none).
    pub fn refusing(word: &'static str) -> Arc<ScriptedSpawner> {
        Arc::new(ScriptedSpawner {
            refuse: Some(word),
            runs: Mutex::new(Vec::new()),
            clock: None,
            scripts: Mutex::new(Vec::new()),
        })
    }

    /// Every request recorded, in order.
    pub fn requests(&self) -> Vec<SpawnRequest> {
        locked(&self.runs)
            .iter()
            .map(|r| r.request.clone())
            .collect()
    }

    /// The stop token each request was handed, in order.
    pub fn stop_tokens(&self) -> Vec<CancellationToken> {
        locked(&self.runs).iter().map(|r| r.stop.clone()).collect()
    }

    fn run(&self, index: usize) -> Arc<Run> {
        locked(&self.runs)
            .get(index)
            .cloned()
            .unwrap_or_else(|| panic!("no spawn number {index} was recorded"))
    }

    /// Hands spawn `index` a chunk of text on `pipe`, as the child's output arriving.
    pub fn deliver(&self, index: usize, pipe: Pipe, text: &str) {
        let run = self.run(index);
        let mut on_line = locked(&run.on_line);
        (*on_line)(pipe, text);
    }

    /// Ends spawn `index` as the child's exit. A second exit for the same spawn does nothing.
    pub fn exit(&self, index: usize, exit: HelperExit) {
        let run = self.run(index);
        let on_exit = locked(&run.on_exit).take();
        if let Some(on_exit) = on_exit {
            on_exit(exit);
        }
    }
}

impl HelperSpawner for ScriptedSpawner {
    fn spawn(
        &self,
        req: SpawnRequest,
        on_line: OnLine,
        on_exit: OnExit,
        stop: CancellationToken,
    ) -> Result<(), &'static str> {
        if let Some(word) = self.refuse {
            return Err(word);
        }
        let run = Arc::new(Run {
            request: req,
            on_line: Mutex::new(on_line),
            on_exit: Mutex::new(Some(on_exit)),
            stop,
        });
        let index = {
            let mut runs = locked(&self.runs);
            runs.push(run.clone());
            runs.len() - 1
        };
        if let Some(clock) = &self.clock {
            let now = clock.now_ms();
            for script in locked(&self.scripts).iter().filter(|s| s.index == index) {
                let run = run.clone();
                let action: Box<dyn FnOnce() + Send> = match &script.what {
                    ScriptWhat::Line(pipe, text) => {
                        let (pipe, text) = (*pipe, text.clone());
                        Box::new(move || {
                            let mut on_line = locked(&run.on_line);
                            (*on_line)(pipe, &text);
                        })
                    }
                    ScriptWhat::Exit(exit) => {
                        let exit = *exit;
                        Box::new(move || {
                            let on_exit = locked(&run.on_exit).take();
                            if let Some(on_exit) = on_exit {
                                on_exit(exit);
                            }
                        })
                    }
                };
                clock.schedule(now + script.offset_ms, action);
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// The virtual clock
// ---------------------------------------------------------------------------------------------

/// `now_ms` and `sleep` advance one counter and wait for nothing; `sleep` answers `ShuttingDown` once the flag is
/// set.
pub struct VirtualClock {
    now: AtomicU64,
    shutting_down: AtomicBool,
    slept: Mutex<Vec<u64>>,
    /// Deliveries and shutdowns waiting for the clock to pass their time: `(at_ms, action)`, in the order added.
    due: Mutex<Vec<(u64, Due)>>,
}

enum Due {
    Run(Box<dyn FnOnce() + Send>),
    Shutdown,
}

impl VirtualClock {
    /// A clock at `start_ms`.
    pub fn new(start_ms: u64) -> Arc<VirtualClock> {
        Arc::new(VirtualClock {
            now: AtomicU64::new(start_ms),
            shutting_down: AtomicBool::new(false),
            slept: Mutex::new(Vec::new()),
            due: Mutex::new(Vec::new()),
        })
    }

    /// Runs `action` the first time a `sleep` brings the clock to `at_ms` or past it.
    pub fn schedule(&self, at_ms: u64, action: Box<dyn FnOnce() + Send>) {
        locked(&self.due).push((at_ms, Due::Run(action)));
    }

    /// Makes the first `sleep` that reaches `at_ms` answer `ShuttingDown`, as a quit arriving mid-wait.
    pub fn schedule_shutdown(&self, at_ms: u64) {
        locked(&self.due).push((at_ms, Due::Shutdown));
    }

    /// Runs everything whose time has come, earliest first, outside the lock.
    fn fire_due(&self) {
        loop {
            let now = self.now.load(Ordering::SeqCst);
            let next = {
                let mut due = locked(&self.due);
                let at = due
                    .iter()
                    .enumerate()
                    .filter(|(_, (at, _))| *at <= now)
                    .min_by_key(|(i, (at, _))| (*at, *i))
                    .map(|(i, _)| i);
                at.map(|i| due.remove(i).1)
            };
            match next {
                Some(Due::Run(action)) => action(),
                Some(Due::Shutdown) => self.begin_shutdown(),
                None => return,
            }
        }
    }

    /// Makes every later `sleep` answer `ShuttingDown`.
    pub fn begin_shutdown(&self) {
        self.shutting_down.store(true, Ordering::SeqCst);
    }

    /// Moves the clock on without a sleep.
    pub fn advance(&self, ms: u64) {
        self.now.fetch_add(ms, Ordering::SeqCst);
    }

    /// Every sleep asked, in order.
    pub fn slept(&self) -> Vec<u64> {
        locked(&self.slept).clone()
    }
}

impl HelperClock for VirtualClock {
    fn now_ms(&self) -> u64 {
        self.now.load(Ordering::SeqCst)
    }

    fn sleep(&self, ms: u64) -> Slept {
        if self.shutting_down.load(Ordering::SeqCst) {
            return Slept::ShuttingDown;
        }
        locked(&self.slept).push(ms);
        self.now.fetch_add(ms, Ordering::SeqCst);
        self.fire_due();
        if self.shutting_down.load(Ordering::SeqCst) {
            return Slept::ShuttingDown;
        }
        Slept::Done
    }
}

// ---------------------------------------------------------------------------------------------
// The recording frontend and opener
// ---------------------------------------------------------------------------------------------

/// Records every frontend message and bus event.
#[derive(Default)]
pub struct RecordingFrontend {
    emits: Mutex<Vec<(String, Value)>>,
    bus: Mutex<Vec<(String, Value)>>,
}

impl RecordingFrontend {
    pub fn new() -> Arc<RecordingFrontend> {
        Arc::new(RecordingFrontend::default())
    }

    pub fn emits(&self) -> Vec<(String, Value)> {
        locked(&self.emits).clone()
    }

    pub fn bus_events(&self) -> Vec<(String, Value)> {
        locked(&self.bus).clone()
    }
}

impl Frontend for RecordingFrontend {
    fn emit(&self, channel: &str, payload: Value) {
        locked(&self.emits).push((channel.to_string(), payload));
    }

    fn bus(&self, event: &str, payload: Value) {
        locked(&self.bus).push((event.to_string(), payload));
    }
}

/// Records every URL it was asked to open and answers `Ok`.
#[derive(Default)]
pub struct RecordingOpener {
    opened: Mutex<Vec<String>>,
}

impl RecordingOpener {
    pub fn new() -> Arc<RecordingOpener> {
        Arc::new(RecordingOpener::default())
    }

    pub fn opened(&self) -> Vec<String> {
        locked(&self.opened).clone()
    }
}

impl Opener for RecordingOpener {
    fn open(&self, url: &str) -> Result<(), String> {
        locked(&self.opened).push(url.to_string());
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// The ports a spawn test does not exercise
// ---------------------------------------------------------------------------------------------

/// Answers every other port with its empty answer: no probe result, no pin, no offline choice, no library
/// entry, a sequence of zero, and a helper run with no output.
pub struct Quiet;

impl HelperProbe for Quiet {
    fn probe(&self, _: u16, _: &str) -> ProbeResult {
        ProbeResult::default()
    }
}

impl SteamApiPin for Quiet {
    fn resolve(&self) -> Option<PathBuf> {
        None
    }
}

impl OfflineChoice for Quiet {
    fn wants_offline_mode(&self) -> Option<bool> {
        None
    }
}

impl HelperLibrary for Quiet {
    fn title(&self, _: &str) -> Option<String> {
        None
    }
}

impl NoticeSeq for Quiet {
    fn next(&self) -> f64 {
        0.0
    }
}

impl HelperRun for Quiet {
    fn run(&self, _: Vec<String>, _: Duration) -> HelperOutput {
        HelperOutput::default()
    }
}

// ---------------------------------------------------------------------------------------------
// The scripted ports of the readiness machine (96-07)
// ---------------------------------------------------------------------------------------------

/// The first port a scripted LISTEN line announces: spawn `index` listens on `PROBE_PORT_BASE + index`, so a
/// [`ScriptedProbe`] keys its answers by spawn.
pub const PROBE_PORT_BASE: u16 = 40_000;

/// The port spawn `index` announces.
pub fn spawn_port(index: usize) -> u16 {
    PROBE_PORT_BASE + index as u16
}

/// The helper's LISTEN stderr line for spawn `index`, as it echoes the `--appid` it was given.
pub fn listen_line(index: usize, listen_app_id: &str) -> String {
    format!(
        "[ts] LISTEN 127.0.0.1:{} appid={listen_app_id} mode=full\n",
        spawn_port(index)
    )
}

/// The helper's READY stderr line.
pub fn ready_line(outcome: &str, listen_app_id: &str) -> String {
    format!("[ts] READY  init={outcome} appid={listen_app_id}\n")
}

/// The helper's `InitFlat failed` stderr line carrying `err`.
pub fn init_failed_line(err: &str, listen_app_id: &str) -> String {
    format!(
        "[ts] INIT   InitFlat failed r=1 err={err} appid={listen_app_id} (is Steam running + signed in?) -- serving\n"
    )
}

/// `ProbeResult` with WHOAMI answered ok.
pub fn probe_ok() -> ProbeResult {
    ProbeResult {
        health_ok: true,
        auth_ok: true,
        whoami_ok: true,
        ..ProbeResult::default()
    }
}

/// `ProbeResult` with WHOAMI refused and no reason byte (init did not work against Steam).
pub fn probe_not_inited() -> ProbeResult {
    ProbeResult {
        health_ok: true,
        auth_ok: true,
        ..ProbeResult::default()
    }
}

/// Answers the probe per port: each call takes the next result scripted for that port, and the last one
/// repeats. A port with nothing scripted answers [`ProbeResult::default`] (nothing seen).
#[derive(Default)]
pub struct ScriptedProbe {
    by_port: Mutex<HashMap<u16, Vec<ProbeResult>>>,
    calls: Mutex<Vec<u16>>,
}

impl ScriptedProbe {
    pub fn new() -> Arc<ScriptedProbe> {
        Arc::new(ScriptedProbe::default())
    }

    /// Scripts the answers of spawn `index` (its port is [`spawn_port`]).
    pub fn for_spawn(&self, index: usize, results: Vec<ProbeResult>) {
        locked(&self.by_port).insert(spawn_port(index), results);
    }

    /// The port of every probe, in order.
    pub fn calls(&self) -> Vec<u16> {
        locked(&self.calls).clone()
    }
}

impl HelperProbe for ScriptedProbe {
    fn probe(&self, port: u16, _: &str) -> ProbeResult {
        locked(&self.calls).push(port);
        let mut by_port = locked(&self.by_port);
        match by_port.get_mut(&port) {
            Some(results) if results.len() > 1 => results.remove(0),
            Some(results) if results.len() == 1 => results[0],
            _ => ProbeResult::default(),
        }
    }
}

/// The notice sequence counting 1, 2, 3 ...
#[derive(Default)]
pub struct CountingSeq {
    last: AtomicUsize,
}

impl CountingSeq {
    pub fn new() -> Arc<CountingSeq> {
        Arc::new(CountingSeq::default())
    }
}

impl NoticeSeq for CountingSeq {
    fn next(&self) -> f64 {
        (self.last.fetch_add(1, Ordering::SeqCst) + 1) as f64
    }
}

/// The offline-mode choice, counting how often it was asked.
pub struct ScriptedOffline {
    answer: Option<bool>,
    asked: AtomicUsize,
}

impl ScriptedOffline {
    pub fn new(answer: Option<bool>) -> Arc<ScriptedOffline> {
        Arc::new(ScriptedOffline {
            answer,
            asked: AtomicUsize::new(0),
        })
    }

    pub fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }
}

impl OfflineChoice for ScriptedOffline {
    fn wants_offline_mode(&self) -> Option<bool> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.answer
    }
}

/// A library with one title.
pub struct ScriptedLibrary {
    app_id: String,
    title: String,
}

impl ScriptedLibrary {
    pub fn new(app_id: &str, title: &str) -> Arc<ScriptedLibrary> {
        Arc::new(ScriptedLibrary {
            app_id: app_id.to_string(),
            title: title.to_string(),
        })
    }
}

impl HelperLibrary for ScriptedLibrary {
    fn title(&self, app_id: &str) -> Option<String> {
        (app_id == self.app_id).then(|| self.title.clone())
    }
}

/// A pinned-dylib resolver that counts its resolutions.
pub struct ScriptedPin {
    pin: Option<PathBuf>,
    resolved: AtomicUsize,
}

impl ScriptedPin {
    pub fn new(pin: Option<&str>) -> Arc<ScriptedPin> {
        Arc::new(ScriptedPin {
            pin: pin.map(PathBuf::from),
            resolved: AtomicUsize::new(0),
        })
    }

    pub fn resolved(&self) -> usize {
        self.resolved.load(Ordering::SeqCst)
    }
}

impl SteamApiPin for ScriptedPin {
    fn resolve(&self) -> Option<PathBuf> {
        self.resolved.fetch_add(1, Ordering::SeqCst);
        self.pin.clone()
    }
}

// ---------------------------------------------------------------------------------------------
// The context builder
// ---------------------------------------------------------------------------------------------

/// A helper context over `spawner` as macOS, with a fresh virtual clock, frontend, opener, registry and
/// shutdown, and `state_root` as the state root.
pub fn helper_ctx(spawner: Arc<ScriptedSpawner>, state_root: &Path) -> HelperCtx {
    helper_ctx_with(
        spawner,
        VirtualClock::new(0),
        RecordingFrontend::new(),
        RecordingOpener::new(),
        state_root,
    )
}

/// [`helper_ctx`] with the clock, frontend and opener the test keeps a handle on.
pub fn helper_ctx_with(
    spawner: Arc<ScriptedSpawner>,
    clock: Arc<VirtualClock>,
    frontend: Arc<RecordingFrontend>,
    opener: Arc<RecordingOpener>,
    state_root: &Path,
) -> HelperCtx {
    let quiet = Arc::new(Quiet);
    HelperCtx {
        spawner,
        probe: quiet.clone(),
        clock,
        pin: quiet.clone(),
        offline: quiet.clone(),
        library: quiet.clone(),
        notice_seq: quiet.clone(),
        frontend,
        opener,
        helper_run: quiet,
        helper_path: Some(PathBuf::from(HELPER_PATH)),
        state_root: state_root.to_path_buf(),
        platform: "darwin",
        other_session_check_enabled: Arc::new(|| true),
        steam_wait: SteamWaitSchedule::DEFAULT,
        shutdown: Shutdown::new(),
        registry: Arc::new(Registry::new()),
    }
}

// ---------------------------------------------------------------------------------------------
// The capturing logger
// ---------------------------------------------------------------------------------------------

struct Capture;

static CAPTURE: Capture = Capture;
static CAPTURED: Mutex<Vec<(log::Level, String)>> = Mutex::new(Vec::new());
static INSTALL: Once = Once::new();

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        locked(&CAPTURED).push((record.level(), record.args().to_string()));
    }

    fn flush(&self) {}
}

/// Installs the capturing logger once for the process. Tests share it, so each filters by its own appId.
pub fn capture_logs() {
    INSTALL.call_once(|| {
        let _ = log::set_logger(&CAPTURE);
        log::set_max_level(log::LevelFilter::Trace);
    });
}

/// Every log line captured so far, with its level.
pub fn captured() -> Vec<(log::Level, String)> {
    locked(&CAPTURED).clone()
}

/// The captured lines that contain `needle`.
pub fn captured_containing(needle: &str) -> Vec<(log::Level, String)> {
    captured()
        .into_iter()
        .filter(|(_, line)| line.contains(needle))
        .collect()
}
