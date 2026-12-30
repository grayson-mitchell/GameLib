//! One stand-in for every port a bridged session reaches, for the two session-level proofs of 96.2-13
//! (`shutdown_session.rs`: a quit during a run; `two_sessions.rs`: two games at once).
//!
//! The goldens record one session at a time, so their replay ports (`session_ports`) answer one recording. These proofs
//! need ports they can steer instead: an ensure that blocks until released (a launch held inside its helper ensure), a
//! lister whose text the test sets, a deadline whose armed effect the test fires, and a wine launcher that is either a
//! launcher that never ends or a real `sleep` child started the way production starts one (a `gamelib-proc` helper run
//! that reports its pid to the spec's `pid_sink`).
//!
//! Every call a port receives is one line of the ordered log, tagged with whether the quit had already begun when it was
//! made, so a test can assert that nothing at all was done after the quit (Pitfall 3). Nothing here derives `Debug`
//! (T-28-04) and nothing reads a path but the fixture game folder the test makes.
#![allow(dead_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_core::process::{BoxFuture, ProcSpec};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::launch::deadline::CancelReason;
use gamelib_proc::kill_tree::StampedPid;
use gamelib_steambridge::bottle::stop::StopAnswer;
use gamelib_steambridge::bottle::BottleFacts;
use gamelib_steambridge::helper::cloud_sync::CloudVerdict;
use gamelib_steambridge::helper::ready::ReadyStatus;
use gamelib_steambridge::helper::secret::new_secret;
use gamelib_steambridge::ports::BridgeEngine;
use gamelib_steambridge::session::launch::{decode_launch_input, LaunchInput};
use gamelib_steambridge::session::ports::{
    BottleControl, CrashSink, EnsureAnswer, HelperControl, ProcessLister, RedistRun,
    SessionDeadline, SessionDialogs, SessionLibrary, WineChild, WineExit, WineLaunch,
    WineLaunchSpec,
};
use gamelib_steambridge::session::reactions::{ReactionEffects, ReactionPlan};
use gamelib_steambridge::session::SessionCtx;
use gamelib_steaminstall::bridge_facts::bottle_dir;
use gamelib_steaminstall::ports::Frontend;
use serde_json::{json, Map, Value};
use tokio::sync::watch;

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A launch held inside its helper ensure until the test releases it.
pub struct Hold {
    /// Set when the ensure was reached (the launch is inside it).
    pub entered: AtomicBool,
    released: tokio::sync::Notify,
}

impl Hold {
    /// Yields until the launch is inside the held ensure. A launch passes work on plain threads on the way there, which
    /// no count of yields covers, so the bound is real time. It only yields: awaiting a timer would move a paused clock.
    pub async fn wait_entered(&self) {
        let started = std::time::Instant::now();
        while !self.entered.load(Ordering::SeqCst) {
            assert!(
                started.elapsed() < EFFECT_WAIT,
                "waited {EFFECT_WAIT:?} for the launch to reach its helper ensure"
            );
            yields().await;
            std::thread::yield_now();
        }
    }

    /// Lets the held ensure answer.
    pub fn release(&self) {
        self.released.notify_one();
    }
}

/// What the wine launcher is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Launcher {
    /// A launcher that never ends and has no pid (the test ports of the tail tests).
    Pending,
    /// A real `sleep 60`, started as a `gamelib-proc` helper run, its pid reported to the spec's `pid_sink` as production
    /// reports it.
    RealSleep,
    /// A launcher whose end the test delivers by hand ([`Rig::settle_wrapper`]), as the session reactions' rig fires the
    /// wrapper's exit after the monitor's stop (97.2-08).
    Steered,
}

/// The registrants a session effect holds while it runs. Part of an effect's work is on a plain OS thread (the ledger
/// mark), which no count of yields waits for: the effect is over when it lets go of its name. The live record's own name
/// and the overlay's timer and watch outlive a step, so they are not waited for.
const EFFECT_REGISTRANTS: &[&str] = &[
    "steambridge-deadline",
    "steambridge-drm-relog",
    "steambridge-server-reap",
    "steambridge-session-end",
    "steambridge-wine-exit",
];

/// How long an effect may hold its name before the test fails (real time, the clock may be paused).
const EFFECT_WAIT: Duration = Duration::from_secs(10);

/// Every port of a session, over one ordered log.
pub struct Rig {
    quit: Shutdown,
    calls: Mutex<Vec<(String, bool)>>,
    holds: Mutex<HashMap<String, Arc<Hold>>>,
    effects: Mutex<HashMap<String, Arc<dyn Fn() + Send + Sync>>>,
    /// What the lister answers: nothing until [`Rig::set_listing`], then that text, every poll.
    listing: watch::Sender<Option<String>>,
    launcher: Launcher,
    spawns: Mutex<Vec<String>>,
    refuse_ensure_for: AtomicBool,
    /// The exit of each [`Launcher::Steered`] child, per app, in spawn order; `None` once delivered.
    exits: Mutex<HashMap<String, Vec<Option<tokio::sync::oneshot::Sender<WineExit>>>>>,
    /// The crash sink of each spec, per app, in spawn order.
    crash_sinks: Mutex<HashMap<String, Vec<CrashSink>>>,
}

impl Rig {
    /// A rig whose "the quit began" is `quit`'s token.
    pub fn new(quit: Shutdown, launcher: Launcher) -> Arc<Rig> {
        Arc::new(Rig {
            quit,
            calls: Mutex::new(Vec::new()),
            holds: Mutex::new(HashMap::new()),
            effects: Mutex::new(HashMap::new()),
            listing: watch::Sender::new(None),
            launcher,
            spawns: Mutex::new(Vec::new()),
            refuse_ensure_for: AtomicBool::new(false),
            exits: Mutex::new(HashMap::new()),
            crash_sinks: Mutex::new(HashMap::new()),
        })
    }

    /// Delivers the `nth` (from 0, in spawn order) [`Launcher::Steered`] child of `app_id`'s exit with `code`, as the
    /// wrapper's own exit. `false` when there is no such child or it had already ended.
    pub fn settle_wrapper(&self, app_id: &str, nth: usize, code: Option<i32>) -> bool {
        let sender = locked(&self.exits)
            .get_mut(app_id)
            .and_then(|children| children.get_mut(nth))
            .and_then(Option::take);
        match sender {
            Some(sender) => sender.send(WineExit { code, error: None }).is_ok(),
            None => false,
        }
    }

    /// Reports Wine's crash line from the `nth` (from 0, in spawn order) launcher of `app_id`, as its output would.
    /// `false` when there is no such launcher.
    pub fn report_crash(&self, app_id: &str, nth: usize) -> bool {
        let sink = locked(&self.crash_sinks)
            .get(app_id)
            .and_then(|children| children.get(nth))
            .cloned();
        sink.map(|sink| sink()).is_some()
    }

    /// A context over this rig as every port, on `shutdown`, with the user's home at `home` and the platform the monitor
    /// needs. `tasks` is a test's own runtime (a paused clock); `None` runs the tasks on the session runtime.
    pub fn ctx(
        self: &Arc<Self>,
        shutdown: Shutdown,
        home: &Path,
        tasks: Option<tokio::runtime::Handle>,
    ) -> SessionCtx {
        let ctx = SessionCtx::new(shutdown)
            .with_platform("darwin")
            .with_frontend(self.clone())
            .with_lister(self.clone())
            .with_deadline(self.clone())
            .with_bottle(self.clone())
            .with_helper(self.clone())
            .with_library(self.clone())
            .with_dialogs(self.clone())
            .with_engine(self.clone())
            .with_redist(self.clone())
            .with_wine(self.clone())
            .with_user_home(home.to_path_buf());
        match tasks {
            Some(handle) => ctx.with_task_handle(handle),
            None => ctx,
        }
    }

    fn note(&self, call: impl Into<String>) {
        let quitting = self.quit.token().is_cancelled();
        locked(&self.calls).push((call.into(), quitting));
    }

    /// Every call so far, in order.
    pub fn calls(&self) -> Vec<String> {
        locked(&self.calls).iter().map(|(c, _)| c.clone()).collect()
    }

    /// The calls made once the quit had begun: a session that did anything after the quit shows up here.
    pub fn calls_after_quit(&self) -> Vec<String> {
        locked(&self.calls)
            .iter()
            .filter(|(_, quitting)| *quitting)
            .map(|(c, _)| c.clone())
            .collect()
    }

    /// The calls whose text starts with `prefix`, in order.
    pub fn calls_starting(&self, prefix: &str) -> Vec<String> {
        self.calls()
            .into_iter()
            .filter(|c| c.starts_with(prefix))
            .collect()
    }

    /// The appIds the wine launcher was asked to start, in order.
    pub fn spawned(&self) -> Vec<String> {
        locked(&self.spawns).clone()
    }

    /// Makes `app_id`'s helper ensure block until the returned hold is released.
    pub fn hold_ensure(&self, app_id: &str) -> Arc<Hold> {
        let hold = Arc::new(Hold {
            entered: AtomicBool::new(false),
            released: tokio::sync::Notify::new(),
        });
        locked(&self.holds).insert(app_id.to_string(), hold.clone());
        hold
    }

    /// Answers a helper ensure `Rejected`, so a launch ends without a game.
    pub fn refuse_ensure(&self) {
        self.refuse_ensure_for.store(true, Ordering::SeqCst);
    }

    /// Lets the session tasks run until no effect is in flight. It only yields: awaiting a timer would move a paused clock.
    pub async fn settle(&self) {
        let started = std::time::Instant::now();
        loop {
            yields().await;
            let mut held = self.quit.held();
            held.retain(|name| EFFECT_REGISTRANTS.contains(name));
            if held.is_empty() {
                break;
            }
            assert!(
                started.elapsed() < EFFECT_WAIT,
                "waited {EFFECT_WAIT:?} for the session effects to end; still held: {held:?}"
            );
            std::thread::yield_now();
        }
        // A thread lets go of its name just before it sends its answer: let the task that waits for the answer run.
        std::thread::yield_now();
        yields().await;
    }

    /// Fires the launch deadline `app_id` armed (the engine's timer going off), once.
    pub fn fire_deadline(&self, app_id: &str) -> bool {
        let effect = locked(&self.effects).remove(app_id);
        match effect {
            Some(effect) => {
                effect();
                true
            }
            None => false,
        }
    }

    /// `true` while a deadline is armed for `app_id`.
    pub fn deadline_armed(&self, app_id: &str) -> bool {
        locked(&self.effects).contains_key(app_id)
    }

    /// The text every later listing answers (a `ps -axo pid=,command=` listing).
    pub fn set_listing(&self, text: &str) {
        self.listing.send_replace(Some(text.to_string()));
    }
}

impl Frontend for Rig {
    fn emit(&self, channel: &str, payload: Value) {
        let status = payload
            .get(0)
            .unwrap_or(&payload)
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let app = payload
            .get(0)
            .unwrap_or(&payload)
            .get("appName")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        self.note(format!("frame {channel} {app} {status}"));
    }
    fn bus(&self, event: &str, _payload: Value) {
        self.note(format!("bus {event}"));
    }
}

async fn yields() {
    for _ in 0..64 {
        tokio::task::yield_now().await;
    }
}

impl ProcessLister for Rig {
    fn list(&self) -> BoxFuture<Result<String, &'static str>> {
        // A poll that comes before the test set a listing waits for it. The paused clock moves by itself while a launch
        // waits on a plain thread, so a poll can come first, and a future that never woke would leave that monitor deaf.
        let mut listing = self.listing.subscribe();
        Box::pin(async move {
            let text = listing.wait_for(Option::is_some).await.map(|t| t.clone());
            match text {
                Ok(text) => Ok(text.unwrap_or_default()),
                Err(_) => std::future::pending().await,
            }
        })
    }
}

impl SessionDeadline for Rig {
    fn arm(&self, app_id: &str, effect: Box<dyn Fn() + Send + Sync>) -> Result<(), String> {
        self.note(format!("arm {app_id}"));
        locked(&self.effects).insert(app_id.to_string(), Arc::from(effect));
        Ok(())
    }
    fn cancel(&self, app_id: &str, reason: CancelReason) -> bool {
        self.note(format!("cancel {app_id} {}", reason.as_str()));
        locked(&self.effects).remove(app_id).is_some()
    }
    fn stand_down(&self, app_id: &str) -> bool {
        self.note(format!("stand-down {app_id}"));
        locked(&self.effects).remove(app_id).is_some()
    }
}

impl BottleControl for Rig {
    fn kill(&self, app_id: &str, _facts: &BottleFacts, _timeout_ms: u64) -> BoxFuture<bool> {
        self.note(format!("kill {app_id}"));
        Box::pin(async { true })
    }
    fn stop(&self, app_id: &str, _facts: &BottleFacts) -> BoxFuture<StopAnswer> {
        self.note(format!("bottle-stop {app_id}"));
        Box::pin(async { StopAnswer::Stopped })
    }
    fn settle_schedule(&self, app_id: &str, _bottle: &str) -> bool {
        self.note(format!("settle-schedule {app_id}"));
        false
    }
    fn settle_cancel(&self, app_id: &str) -> BoxFuture<bool> {
        self.note(format!("settle-cancel {app_id}"));
        Box::pin(async { true })
    }
}

impl HelperControl for Rig {
    // No helper here serves Steam Cloud, so there is none to stop.
    fn stop_cloud(&self, _app_id: &str) -> BoxFuture<bool> {
        Box::pin(async { false })
    }

    fn ensure(&self, app_id: &str, _offline: bool, _running: bool) -> BoxFuture<EnsureAnswer> {
        self.note(format!("ensure {app_id}"));
        let hold = locked(&self.holds).get(app_id).cloned();
        let refuse = self.refuse_ensure_for.load(Ordering::SeqCst);
        Box::pin(async move {
            if let Some(hold) = hold {
                hold.entered.store(true, Ordering::SeqCst);
                hold.released.notified().await;
            }
            if refuse {
                return EnsureAnswer::Rejected("scripted-refusal");
            }
            EnsureAnswer::Ready {
                status: ReadyStatus::Ready,
                port: 40123,
                secret: new_secret().expect("a secret"),
                cloud: CloudVerdict::NOT_ASKED,
            }
        })
    }
    fn stop(&self, app_id: &str) -> BoxFuture<bool> {
        self.note(format!("helper-stop {app_id}"));
        Box::pin(async { true })
    }
}

impl SessionLibrary for Rig {
    fn mark_failed(&self, app_id: &str) -> BoxFuture<()> {
        self.note(format!("mark-failed {app_id}"));
        Box::pin(async {})
    }
    fn set_running(&self, app_id: &str, running: bool) {
        self.note(format!("running {app_id} {running}"));
    }
    fn title(&self, app_id: &str) -> String {
        app_id.to_string()
    }
    fn selection_label(&self, _app_id: &str) -> Option<String> {
        None
    }
    fn clear_selection(&self, app_id: &str) -> BoxFuture<()> {
        self.note(format!("clear-selection {app_id}"));
        Box::pin(async {})
    }
}

impl SessionDialogs for Rig {
    fn show(
        &self,
        app_id: &str,
        kind: &str,
        _title_key: &str,
        _body_key: &str,
        _params: &Map<String, Value>,
    ) {
        self.note(format!("dialog {app_id} {kind}"));
    }
}

impl RedistRun for Rig {
    fn run(&self, _args: &Value) -> Result<Value, String> {
        self.note("redist");
        Ok(json!({ "status": "settled", "installed": [], "failed": [] }))
    }
}

impl BridgeEngine for Rig {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.note(format!("engine {op} {}", args["bottleName"]));
        Ok(json!(true))
    }
}

impl WineLaunch for Rig {
    fn spawn(&self, spec: WineLaunchSpec) -> Result<WineChild, String> {
        self.note(format!("spawn {}", spec.app_id));
        locked(&self.spawns).push(spec.app_id.clone());
        locked(&self.crash_sinks)
            .entry(spec.app_id.clone())
            .or_default()
            .push(spec.crash_sink.clone());
        match self.launcher {
            Launcher::Pending => {
                let exit: BoxFuture<WineExit> = Box::pin(std::future::pending());
                Ok(WineChild { exit })
            }
            Launcher::Steered => {
                let (tx, rx) = tokio::sync::oneshot::channel();
                locked(&self.exits)
                    .entry(spec.app_id.clone())
                    .or_default()
                    .push(Some(tx));
                // A child whose end is never delivered never ends (a dropped sender is not an end).
                let exit: BoxFuture<WineExit> = Box::pin(async move {
                    match rx.await {
                        Ok(exit) => exit,
                        Err(_) => std::future::pending().await,
                    }
                });
                Ok(WineChild { exit })
            }
            Launcher::RealSleep => {
                // The production shape: a Helper-class run through `gamelib-proc` that tells the spec's sink its pid, which
                // is stamped here as the shell's wine output stamps it, and an exit future that resolves when it ends.
                let mut run = ProcSpec::new("steambridge-test-launcher", "/bin/sleep");
                run.argv = vec!["60".to_string()];
                run.max_buffer = 0;
                let sink = spec.pid_sink.clone();
                run.on_spawn = Some(Arc::new(move |pid| {
                    if let Some(stamp) = gamelib_proc::probe::start_time(pid) {
                        sink(StampedPid { pid, stamp });
                    }
                }));
                let exit = gamelib_steambridge::session::runtime::spawn_joined(async move {
                    use gamelib_core::process::SpecRunner;
                    let out = gamelib_proc::spec::SpecProcRunner.run(run, None).await;
                    WineExit {
                        code: out.code,
                        error: None,
                    }
                })?;
                Ok(WineChild {
                    exit: Box::pin(async move {
                        exit.await.unwrap_or(WineExit {
                            code: None,
                            error: Some("task-ended".to_string()),
                        })
                    }),
                })
            }
        }
    }
}

/// The folder a fixture game lives in, inside its own per-game bottle under `home`, and its exe (neither is created).
pub fn game_paths(home: &Path, app_id: &str) -> (PathBuf, PathBuf) {
    let root = bottle_dir(home, &format!("GameLibSteamBridge-{app_id}"))
        .join("drive_c")
        .join("Program Files (x86)")
        .join("Steam")
        .join("steamapps")
        .join("common")
        .join("Launch Fixture Game");
    let exe = root.join("LaunchFixture.exe");
    (root, exe)
}

/// Makes the fixture game's folder under `home` and answers `(install root, exe)`.
pub fn make_game(home: &Path, app_id: &str) -> (PathBuf, PathBuf) {
    let (root, exe) = game_paths(home, app_id);
    std::fs::create_dir_all(&root).expect("the game folder");
    (root, exe)
}

/// The launch op's input for `app_id`, the way the TypeScript head prepares it (a helper, no arms, the app's own bottle).
pub fn launch_json(app_id: &str, exe: &Path, root: &Path) -> Value {
    let bottle = format!("GameLibSteamBridge-{app_id}");
    json!({
        "appId": app_id,
        "offline": false,
        "title": "Launch Fixture",
        "exePath": exe.to_string_lossy(),
        "installRoot": root.to_string_lossy(),
        "helper": {
            "shimPaths": [exe.with_file_name("steam_api.dll").to_string_lossy()],
            "fixLines": [],
            "interfaceVersions": []
        },
        "settings": {
            "wineVersion": {
                "bin": "/cx/bin/wine",
                "name": "CrossOver",
                "type": "crossover",
                "wineserver": "/cx/bin/wineserver"
            },
            "enviromentOptions": [],
            "wineCrossoverBottle": bottle
        },
        "redistSettings": { "wineCrossoverBottle": bottle },
        "commandParts": [exe.to_string_lossy()],
        "startFolder": exe.parent().expect("a folder").to_string_lossy(),
        "facts": {},
        "arms": { "withoutSteam": false, "drm": false, "overlay": false },
        "wineLog": null,
        "overlayShimLines": []
    })
}

/// [`launch_json`], decoded.
pub fn launch_input(app_id: &str, exe: &Path, root: &Path) -> LaunchInput {
    decode_launch_input(&[launch_json(app_id, exe, root)]).expect("a well-formed input decodes")
}

/// The input of an in-process launch (97.2-08): `arms` is `(without Steam, DRM, overlay)`, a launch with an arm has no helper
/// (the head's rule), `monitored` false is a launch with no install root (so no process monitor), and `plan` is what the
/// op runs the reactions from.
pub fn launch_input_with(
    app_id: &str,
    exe: &Path,
    root: &Path,
    arms: (bool, bool, bool),
    monitored: bool,
    plan: Option<ReactionPlan>,
) -> LaunchInput {
    let mut value = launch_json(app_id, exe, root);
    value["arms"] = json!({ "withoutSteam": arms.0, "drm": arms.1, "overlay": arms.2 });
    value["helper"] = Value::Null;
    if !monitored {
        value["installRoot"] = Value::Null;
    }
    let mut input = decode_launch_input(&[value]).expect("a well-formed input decodes");
    input.plan = plan.unwrap_or_default();
    input
}

/// The [`ReactionEffects`] a reactions rig runs against: every effect is one line, `<ms> <effect>`, with the milliseconds
/// read off the paused clock since the recorder was made. Built inside the test's runtime.
pub struct RecordingEffects {
    start: Mutex<tokio::time::Instant>,
    lines: Mutex<Vec<String>>,
}

impl RecordingEffects {
    pub fn new() -> Arc<RecordingEffects> {
        Arc::new(RecordingEffects {
            start: Mutex::new(tokio::time::Instant::now()),
            lines: Mutex::new(Vec::new()),
        })
    }

    /// Makes now the time every later line counts from (a test calls it once the launch has returned).
    pub fn zero(&self) {
        *locked(&self.start) = tokio::time::Instant::now();
    }

    fn note(&self, effect: String) {
        let ms = locked(&self.start).elapsed().as_millis();
        locked(&self.lines).push(format!("{ms} {effect}"));
    }

    /// Every effect so far, in order, each as `<ms> <effect>`.
    pub fn lines(&self) -> Vec<String> {
        locked(&self.lines).clone()
    }

    /// [`RecordingEffects::lines`] without the times.
    pub fn names(&self) -> Vec<String> {
        self.lines()
            .into_iter()
            .map(|line| {
                line.split_once(' ')
                    .map_or(line.clone(), |(_, e)| e.to_string())
            })
            .collect()
    }
}

impl ReactionEffects for RecordingEffects {
    fn relog_drm_trace(&self, _app_id: &str, trace: &Path) {
        self.note(format!("relog {}", trace.to_string_lossy()));
    }
    fn start_attach_watch(&self, _app_id: &str, _launch_started_ms: i64, timeout_ms: u64) {
        self.note(format!("watch {timeout_ms}"));
    }
    fn report_overlay_exit(&self, _app_id: &str) -> BoxFuture<()> {
        self.note("exit".to_string());
        Box::pin(async {})
    }
    fn report_direct_launch_early_exit(&self, _app_id: &str, elapsed_ms: u64) {
        self.note(format!("early {elapsed_ms}"));
    }
    fn push_direct_launch_failed(&self, _app_id: &str) {
        self.note("failed-notice".to_string());
    }
    fn notify_drm_launch_failed(&self, _app_id: &str, failure: &str) {
        self.note(format!("drm {failure}"));
    }
}

/// Waits (real time) until `ready` holds, panicking after `within`.
pub fn wait_for(what: &str, within: Duration, mut ready: impl FnMut() -> bool) {
    let started = std::time::Instant::now();
    while !ready() {
        assert!(started.elapsed() < within, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}
