//! Recording ports for the native helper's tests (96-04): a scripted spawner, a virtual clock, a recording
//! frontend and opener, a capturing logger, and a `HelperCtx` builder over a temp state root.
//!
//! The module is shared two ways: the integration tests reach it as `mod helper_ports;`, and the crate's unit
//! tests compile it in as `helper::test_ports` (the crate names itself `gamelib_steambridge` under `cfg(test)`).
//! Every port records what it was asked and answers what the test scripted. Nothing here spawns a process,
//! opens a socket or reads the real HOME. Secret hygiene (T-28-04): nothing derives `Debug`.
#![allow(dead_code)]

use std::collections::{BTreeSet, HashMap, VecDeque};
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
use gamelib_steambridge::helper::protocol::{
    STATUS_ERR, STATUS_OK, WHOAMI_ERR_REASON_ACCESSOR_MISSING, WHOAMI_ERR_REASON_NOT_LOGGED_ON,
    WHOAMI_ERR_REASON_NOT_SIGNED_IN,
};
use gamelib_steambridge::helper::registry::Registry;
use gamelib_steaminstall::ports::{Frontend, HelperOutput, HelperRun, Opener};
use serde_json::{json, Value};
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

thread_local! {
    /// The lines this thread logged since `clear_captured_here`. The global `CAPTURED` is shared by parallel tests, so a
    /// test that counts a literal line (one every test of a kind writes) reads this view instead. A test whose code
    /// logs on the test's own thread (a current-thread runtime) sees exactly its own lines.
    static CAPTURED_HERE: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        locked(&CAPTURED).push((record.level(), record.args().to_string()));
        CAPTURED_HERE.with(|here| here.borrow_mut().push(record.args().to_string()));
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

/// Forgets the lines this thread logged so far (see `CAPTURED_HERE`).
pub fn clear_captured_here() {
    CAPTURED_HERE.with(|here| here.borrow_mut().clear());
}

/// The lines this thread logged since `clear_captured_here`, in order.
pub fn captured_here() -> Vec<String> {
    CAPTURED_HERE.with(|here| here.borrow().clone())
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

// ---------------------------------------------------------------------------------------------
// The recording-driven ports (96-12)
// ---------------------------------------------------------------------------------------------
//
// One recorded `helper_ready` case becomes one scripted world: a spawner that delivers each recorded timeline
// at its virtual time, a probe built from the recorded connections, a pin, offline choice and notice sequence
// that answer what the recording's `rust` and `steamfilesReads` hold, and a bounded run that answers each
// recorded `--steam-playing-session` reply. Every port records what the Rust asked and takes its answer from a
// queue the step loaded, so a call the recording does not hold is a problem, and so is a recorded call the Rust
// never made ([`CasePorts::finish`]).

/// The packaged helper the recordings spell `<HELPER>`.
pub const RECORDED_HELPER_BIN: &str = "/fixed/bin/steam-bridge-helper";

/// How a recording spells the state root.
pub const STATE_TOKEN: &str = "<STATE>";

/// The `rust` channel the pinned-dylib resolver was recorded on.
const PIN_CHANNEL: &str = "steam_api_pin_resolve";

/// The `rust` channel the notice sequence was recorded on.
const SEQ_CHANNEL: &str = "steampoll_next_notice_seq";

/// Where the seeded `loginusers.vdf` sits under the fake HOME (darwin).
const LOGINUSERS: &str = "Library/Application Support/Steam/config/loginusers.vdf";

fn list(value: &Value) -> Vec<Value> {
    value.as_array().cloned().unwrap_or_default()
}

/// What the scripted ports collected during one step.
#[derive(Default)]
struct Shared {
    /// The helper spawns and bounded runs the Rust made, in the order it made them, as the recording projects
    /// them.
    calls: Vec<Value>,
    problems: Vec<String>,
}

fn problem(shared: &Mutex<Shared>, text: String) {
    locked(shared).problems.push(text);
}

fn hex_bytes(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .filter_map(|i| u8::from_str_radix(text.get(i * 2..i * 2 + 2)?, 16).ok())
        .collect()
}

/// The `ProbeResult` the machine sees for one recorded connection: the same stages `TcpHelperProbe` runs, read
/// off the answered frames (a `"silent"` answer is no answer within the stage's bound).
pub fn probe_result_of(connection: &Value) -> ProbeResult {
    if connection["refused"].as_bool() == Some(true) {
        return ProbeResult::default();
    }
    let frames = list(&connection["frames"]);
    let answer = |slot: u64| -> Option<(u8, Vec<u8>)> {
        let frame = frames.iter().find(|f| f["slot"].as_u64() == Some(slot))?;
        let answered = frame["answer"].as_object()?;
        let status = u8::try_from(answered.get("status")?.as_u64()?).ok()?;
        let blob = hex_bytes(
            answered
                .get("retBlobHex")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        );
        Some((status, blob))
    };
    match answer(0) {
        Some((STATUS_OK, _)) => {}
        _ => return ProbeResult::default(),
    }
    let seen = ProbeResult {
        health_ok: true,
        ..ProbeResult::default()
    };
    match answer(2) {
        Some((STATUS_OK, _)) => {}
        _ => return seen,
    }
    let seen = ProbeResult {
        auth_ok: true,
        ..seen
    };
    let Some((status, blob)) = answer(1) else {
        return ProbeResult {
            whoami_timed_out: true,
            ..seen
        };
    };
    let reason = (status == STATUS_ERR && blob.len() == 1).then(|| blob[0]);
    ProbeResult {
        whoami_ok: status == STATUS_OK,
        accessor_missing: reason == Some(WHOAMI_ERR_REASON_ACCESSOR_MISSING),
        not_signed_in: reason == Some(WHOAMI_ERR_REASON_NOT_SIGNED_IN),
        not_logged_on: reason == Some(WHOAMI_ERR_REASON_NOT_LOGGED_ON),
        ..seen
    }
}

/// Starts each helper with the next recorded spawn's timeline: the items at offset 0 arrive the moment the
/// spawn returns (the TypeScript child wrote them before the first await), the later ones at their virtual time.
pub struct CaseSpawner {
    inner: Arc<ScriptedSpawner>,
    clock: Arc<VirtualClock>,
    state_root: PathBuf,
    queue: Mutex<VecDeque<Value>>,
    shared: Arc<Mutex<Shared>>,
}

impl CaseSpawner {
    /// Every request the Rust made over the whole case, in order.
    pub fn requests(&self) -> Vec<SpawnRequest> {
        self.inner.requests()
    }

    /// The stop token each request was handed, in order.
    pub fn stop_tokens(&self) -> Vec<CancellationToken> {
        self.inner.stop_tokens()
    }
}

impl HelperSpawner for CaseSpawner {
    fn spawn(
        &self,
        req: SpawnRequest,
        on_line: OnLine,
        on_exit: OnExit,
        stop: CancellationToken,
    ) -> Result<(), &'static str> {
        let index = self.inner.requests().len();
        let mut argv = vec![if req.program == Path::new(RECORDED_HELPER_BIN) {
            "<HELPER>".to_string()
        } else {
            req.program.to_string_lossy().into_owned()
        }];
        argv.extend(req.argv.iter().cloned());
        // The TS harness's fake ambient environment held `PATH`; the Rust passes additions over the inherited one.
        let mut env_keys: BTreeSet<String> = BTreeSet::from(["PATH".to_string()]);
        env_keys.extend(req.env.iter().map(|(k, _)| k.clone()));
        locked(&self.shared).calls.push(json!({
            "argv": argv,
            "timeoutMs": null,
            "cwd": req
                .cwd
                .to_string_lossy()
                .replace(self.state_root.to_string_lossy().as_ref(), STATE_TOKEN)
                .replace(std::path::MAIN_SEPARATOR, "/"),
            "envKeys": env_keys.into_iter().collect::<Vec<_>>(),
            "spawnedAtMs": self.clock.now_ms(),
        }));

        let recorded = locked(&self.queue).pop_front();
        let mut timeline = Vec::new();
        match recorded {
            Some(spawn) => {
                for entry in list(&spawn["reply"]["timeline"]) {
                    let after = entry["afterMs"].as_u64().unwrap_or(0);
                    for item in list(&entry["items"]) {
                        timeline.push((after, item));
                    }
                }
            }
            None => problem(
                &self.shared,
                "the Rust spawned a helper the recording does not hold".to_string(),
            ),
        }

        let mut now = Vec::new();
        for (after, item) in timeline {
            if after == 0 {
                now.push(item);
            } else if let Some(chunk) = item["chunk"].as_str() {
                self.inner
                    .script_line(index, after, pipe_of(&item["pipe"]), chunk);
            } else if item.get("exit").is_some() {
                match exit_of(&item["exit"]) {
                    Some(exit) => self.inner.script_exit(index, after, exit),
                    None => problem(&self.shared, "a recorded signal exit has no replay".into()),
                }
            }
        }
        self.inner.spawn(req, on_line, on_exit, stop)?;
        for item in now {
            if let Some(chunk) = item["chunk"].as_str() {
                self.inner.deliver(index, pipe_of(&item["pipe"]), chunk);
            } else if item.get("exit").is_some() {
                match exit_of(&item["exit"]) {
                    Some(exit) => self.inner.exit(index, exit),
                    None => problem(&self.shared, "a recorded signal exit has no replay".into()),
                }
            }
            // A recorded `close` has no Rust event: the spawner drains both pipes before it reports the exit
            // (`helper_spawn/deltas.json`, `[close]`).
        }
        Ok(())
    }
}

fn pipe_of(pipe: &Value) -> Pipe {
    if pipe.as_str() == Some("stdout") {
        Pipe::Stdout
    } else {
        Pipe::Stderr
    }
}

fn exit_of(exit: &Value) -> Option<HelperExit> {
    if !exit["signal"].is_null() {
        return None;
    }
    Some(HelperExit {
        code: exit["code"].as_i64().and_then(|c| i32::try_from(c).ok()),
        signal: None,
    })
}

/// Answers each bounded run with the next recorded reply and records its argv and bound.
pub struct CaseRun {
    queue: Mutex<VecDeque<Value>>,
    shared: Arc<Mutex<Shared>>,
}

impl HelperRun for CaseRun {
    fn run(&self, argv: Vec<String>, timeout: Duration) -> HelperOutput {
        let shown: Vec<String> = argv
            .iter()
            .enumerate()
            .map(|(i, a)| {
                if i == 0 && a == RECORDED_HELPER_BIN {
                    "<HELPER>".to_string()
                } else {
                    a.clone()
                }
            })
            .collect();
        locked(&self.shared).calls.push(json!({
            "argv": shown,
            "timeoutMs": timeout.as_millis() as u64,
        }));
        let Some(reply) = locked(&self.queue).pop_front() else {
            problem(
                &self.shared,
                "the Rust ran a bounded helper the recording does not hold".to_string(),
            );
            return HelperOutput::default();
        };
        // A recorded rejection is a run that threw: a `HelperRun` cannot throw (`other_session/deltas.json`).
        if reply.get("reject").is_some() {
            return HelperOutput::default();
        }
        HelperOutput {
            stdout: reply["stdout"].as_str().unwrap_or_default().to_string(),
            stderr: reply["stderr"].as_str().unwrap_or_default().to_string(),
            code: reply["code"].as_i64().and_then(|c| i32::try_from(c).ok()),
        }
    }
}

/// Answers each probe with the next recorded connection, after checking it is the connection the Rust made (the
/// port and the virtual time), and spends the time the recorded connection stayed open.
pub struct CaseProbe {
    queue: Mutex<VecDeque<Value>>,
    clock: Arc<VirtualClock>,
    shared: Arc<Mutex<Shared>>,
}

impl HelperProbe for CaseProbe {
    fn probe(&self, port: u16, secret: &str) -> ProbeResult {
        let now = self.clock.now_ms();
        let Some(connection) = locked(&self.queue).pop_front() else {
            problem(
                &self.shared,
                format!(
                    "the Rust probed port {port} at {now} ms, the recording holds no further connection"
                ),
            );
            return ProbeResult::default();
        };
        if connection["port"].as_u64() != Some(u64::from(port)) {
            problem(
                &self.shared,
                format!(
                    "the Rust probed port {port}, the recording holds a connection to {}",
                    connection["port"]
                ),
            );
        }
        if connection["atMs"].as_u64() != Some(now) {
            problem(
                &self.shared,
                format!(
                    "the Rust probed at {now} ms, the recording holds the connection at {} ms",
                    connection["atMs"]
                ),
            );
        }
        if secret.is_empty() {
            problem(&self.shared, "the Rust probed with no launch secret".into());
        }
        let open_ms = connection["destroyedAtMs"]
            .as_u64()
            .unwrap_or(now)
            .saturating_sub(now);
        self.clock.advance(open_ms);
        probe_result_of(&connection)
    }
}

/// The pinned-dylib resolver answering the recorded `steam_api_pin_resolve` reply. A reply with no path is a
/// pin that outlived its wait (UNPINNED): the shell's pin port spends that wait (96-13), so here it passes in
/// virtual time up to the recorded spawn.
pub struct CasePin {
    queue: Mutex<VecDeque<Value>>,
    first_spawn_at: Mutex<Option<u64>>,
    clock: Arc<VirtualClock>,
    shared: Arc<Mutex<Shared>>,
}

impl SteamApiPin for CasePin {
    fn resolve(&self) -> Option<PathBuf> {
        let Some(call) = locked(&self.queue).pop_front() else {
            problem(
                &self.shared,
                "the Rust resolved the pin more often than the recording holds".to_string(),
            );
            return None;
        };
        match call["reply"]["path"].as_str() {
            Some(path) => Some(PathBuf::from(path)),
            None => {
                if let Some(at) = *locked(&self.first_spawn_at) {
                    let now = self.clock.now_ms();
                    self.clock.advance(at.saturating_sub(now));
                }
                None
            }
        }
    }
}

/// The offline-mode choice, read by the real `steamfiles_read_loginusers_offline_mode` reader from the case's
/// seeded `loginusers.vdf` under the fake HOME. A missing file answers `None`.
pub struct CaseOffline {
    home: PathBuf,
    reads: AtomicUsize,
}

impl CaseOffline {
    /// How many times the machine asked.
    pub fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
}

impl OfflineChoice for CaseOffline {
    fn wants_offline_mode(&self) -> Option<bool> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let path = LOGINUSERS
            .split('/')
            .fold(self.home.clone(), |path, part| path.join(part));
        let answer = gamelib_steamfiles::dispatch(
            "steamfiles_read_loginusers_offline_mode",
            &[json!({ "path": path.to_string_lossy() })],
        )
        .ok()?;
        answer["wantsOfflineMode"].as_bool()
    }
}

/// The notice sequence answering the recorded `steampoll_next_notice_seq` replies in order.
pub struct CaseSeq {
    queue: Mutex<VecDeque<f64>>,
    shared: Arc<Mutex<Shared>>,
}

impl NoticeSeq for CaseSeq {
    fn next(&self) -> f64 {
        match locked(&self.queue).pop_front() {
            Some(seq) => seq,
            None => {
                problem(
                    &self.shared,
                    "the Rust asked for more notice sequence numbers than the recording holds"
                        .into(),
                );
                0.0
            }
        }
    }
}

/// The titles the recording's wait notices carried, by appId.
pub struct CaseLibrary {
    titles: HashMap<String, String>,
}

impl HelperLibrary for CaseLibrary {
    fn title(&self, app_id: &str) -> Option<String> {
        self.titles.get(app_id).cloned()
    }
}

/// One recorded case's scripted world.
pub struct CasePorts {
    pub clock: Arc<VirtualClock>,
    pub frontend: Arc<RecordingFrontend>,
    pub opener: Arc<RecordingOpener>,
    pub spawner: Arc<CaseSpawner>,
    pub offline: Arc<CaseOffline>,
    probe: Arc<CaseProbe>,
    pin: Arc<CasePin>,
    seq: Arc<CaseSeq>,
    run: Arc<CaseRun>,
    library: Arc<CaseLibrary>,
    shared: Arc<Mutex<Shared>>,
    platform: &'static str,
    seen: Mutex<(usize, usize)>,
}

/// The ports of `case` (a recorded `helper_ready` case), over `home` (the fake HOME holding its seeded files)
/// and `state_root` (the helper's state root).
pub fn case_ports(case: &Value, home: &Path, state_root: &Path) -> CasePorts {
    let shared = Arc::new(Mutex::new(Shared::default()));
    let clock = VirtualClock::new(0);
    let inner = ScriptedSpawner::on_clock(&clock);
    let mut titles = HashMap::new();
    for step in list(&case["steps"]) {
        for emit in list(&step["emits"]) {
            let notice = &emit["args"][0];
            if let (Some(app_id), Some(title)) =
                (notice["appId"].as_str(), notice["title"].as_str())
            {
                titles.insert(app_id.to_string(), title.to_string());
            }
        }
    }
    CasePorts {
        spawner: Arc::new(CaseSpawner {
            inner,
            clock: clock.clone(),
            state_root: state_root.to_path_buf(),
            queue: Mutex::new(VecDeque::new()),
            shared: shared.clone(),
        }),
        probe: Arc::new(CaseProbe {
            queue: Mutex::new(VecDeque::new()),
            clock: clock.clone(),
            shared: shared.clone(),
        }),
        pin: Arc::new(CasePin {
            queue: Mutex::new(VecDeque::new()),
            first_spawn_at: Mutex::new(None),
            clock: clock.clone(),
            shared: shared.clone(),
        }),
        offline: Arc::new(CaseOffline {
            home: home.to_path_buf(),
            reads: AtomicUsize::new(0),
        }),
        seq: Arc::new(CaseSeq {
            queue: Mutex::new(VecDeque::new()),
            shared: shared.clone(),
        }),
        run: Arc::new(CaseRun {
            queue: Mutex::new(VecDeque::new()),
            shared: shared.clone(),
        }),
        library: Arc::new(CaseLibrary { titles }),
        platform: match case["platform"].as_str() {
            Some("linux") => "linux",
            Some("win32") => "win32",
            _ => "darwin",
        },
        frontend: RecordingFrontend::new(),
        opener: RecordingOpener::new(),
        clock,
        shared,
        seen: Mutex::new((0, 0)),
    }
}

impl CasePorts {
    /// The helper context over these ports and `state_root`, with a fresh registry: build it once per case, the
    /// registry carries the entries from step to step.
    pub fn ctx(&self, state_root: &Path) -> HelperCtx {
        let mut ctx = helper_ctx_with(
            ScriptedSpawner::new(),
            self.clock.clone(),
            self.frontend.clone(),
            self.opener.clone(),
            state_root,
        );
        ctx.spawner = self.spawner.clone();
        ctx.probe = self.probe.clone();
        ctx.pin = self.pin.clone();
        ctx.offline = self.offline.clone();
        ctx.notice_seq = self.seq.clone();
        ctx.library = self.library.clone();
        ctx.helper_run = self.run.clone();
        ctx.helper_path = Some(PathBuf::from(RECORDED_HELPER_BIN));
        ctx.platform = self.platform;
        ctx
    }

    /// Loads one recorded step: its helper spawns, bounded runs, probe connections, pin calls and notice
    /// sequence numbers. What the previous step left unused is reported by [`CasePorts::finish`], so call that
    /// first.
    pub fn begin(&self, step: &Value) {
        let (runs, spawns): (Vec<Value>, Vec<Value>) = list(&step["spawns"])
            .into_iter()
            .partition(|s| !s["timeoutMs"].is_null());
        *locked(&self.spawner.queue) = spawns.iter().cloned().collect();
        *locked(&self.run.queue) = runs.iter().map(|r| r["reply"].clone()).collect();
        *locked(&self.probe.queue) = list(&step["result"]["frames"]).into_iter().collect();
        let rust = list(&step["rust"]);
        *locked(&self.pin.queue) = rust
            .iter()
            .filter(|c| c["channel"].as_str() == Some(PIN_CHANNEL))
            .cloned()
            .collect();
        *locked(&self.pin.first_spawn_at) = spawns
            .first()
            .and_then(|s| s["reply"]["spawnedAtMs"].as_u64());
        *locked(&self.seq.queue) = rust
            .iter()
            .filter(|c| c["channel"].as_str() == Some(SEQ_CHANNEL))
            .filter_map(|c| c["reply"].as_f64())
            .collect();
        for call in &rust {
            let channel = call["channel"].as_str().unwrap_or_default();
            if channel != PIN_CHANNEL && channel != SEQ_CHANNEL {
                problem(
                    &self.shared,
                    format!(
                        "the recording holds a call on `{channel}`, which no port here answers"
                    ),
                );
            }
        }
        locked(&self.shared).calls.clear();
        *locked(&self.seen) = (self.frontend.emits().len(), self.opener.opened().len());
    }

    /// The spawns and bounded runs the Rust made this step, as the recording's `spawns` project them.
    pub fn calls(&self) -> Vec<Value> {
        locked(&self.shared).calls.clone()
    }

    /// The frontend messages this step, as the recording's `emits`.
    pub fn emits(&self) -> Vec<Value> {
        let (from, _) = *locked(&self.seen);
        self.frontend
            .emits()
            .into_iter()
            .skip(from)
            .map(|(channel, payload)| json!({ "channel": channel, "args": payload }))
            .collect()
    }

    /// The URLs opened this step.
    pub fn opens(&self) -> Vec<String> {
        let (_, from) = *locked(&self.seen);
        self.opener.opened().into_iter().skip(from).collect()
    }

    /// Everything wrong with the step: each call the Rust made that the recording does not hold, and each
    /// recorded call the Rust never made.
    pub fn finish(&self) -> Vec<String> {
        let mut problems = std::mem::take(&mut locked(&self.shared).problems);
        for (what, left) in [
            ("helper spawn(s)", locked(&self.spawner.queue).len()),
            ("bounded run(s)", locked(&self.run.queue).len()),
            ("probe connection(s)", locked(&self.probe.queue).len()),
            ("pin resolution(s)", locked(&self.pin.queue).len()),
            ("notice sequence call(s)", locked(&self.seq.queue).len()),
        ] {
            if left > 0 {
                problems.push(format!(
                    "the recording holds {left} {what} the Rust never made"
                ));
            }
        }
        problems
    }
}
