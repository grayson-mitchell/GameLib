//! Whether the renderer is ready, and the pushes held until it is (98.4-07).
//!
//! The renderer reports `frontendReady` once its listeners are up; a push sent to it before that is lost. A link that arrives
//! with a starting GameLib (a cold link) may decide, before the renderer exists, that it wants the renderer to open an install
//! dialog. That push is handed to [`FrontendReady::when_ready`], which runs it at once when the renderer is ready and otherwise
//! holds it, in order, until [`FrontendReady::mark_ready`] releases every held push exactly once.
//!
//! In-app dialogs wait the same way (98.4 WR-02): a launch a cold link starts can fail in milliseconds, long before the renderer
//! listens, and its `showDialog` frame would be lost. The shell's emitter hands every push to [`FrontendReady::deliver`], which
//! holds that one channel and sends every other at once.
//!
//! The flag is also the "is this a cold link" signal (`gamelib_app::links::is_cold`): a link is cold while it is unset.
//!
//! Bounded: at most [`HELD_CAP`] pushes are held; one more is dropped with a fixed log line, so a link storm before the renderer
//! is up cannot grow memory without bound (T-98.4-20).
//!
//! # The `frontendReady` send (98.4-09, D-08)
//!
//! The renderer's `frontendReady` is served here, over `gamelib_app::app_shell::frontend_ready`: the ready mark (which releases the
//! held pushes and starts the download queue's resume timing), the readopted games' announce on every call, the Snap warning, the
//! early return under `--no-gui`, and the once-per-process boot work (the Windows VC runtime check and the read-only stores
//! notice). The send arm only hands off: the run is the `frontend-ready` thread's, because the VC check waits for up to fifteen
//! seconds and must not hold the `app-shell` slice's one worker. The check's probe is a `gamelib-proc` helper (`SpecProcRunner`, label
//! `vc-redist-probe`, own process group or Job, window hidden on Windows) on a thread named `vc-redist-probe` that holds a shutdown
//! registrant for exactly the probe's life; the run ends with the app's shutdown token and is bounded at
//! `gamelib_app::app_shell::VC_PROBE_TIMEOUT_MS`.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use gamelib_app::app_shell::{
    self as app_shell, FrontendReadyFacts, FrontendReadyPorts, InAppDialog, VcProbe,
    VC_PROBE_TIMEOUT_MS,
};
use gamelib_app::{LogLevel, Platform};
use gamelib_core::emitter::FrontendEmitter;
use gamelib_core::process::{ProcSpec, SpecOutput, SpecRunner};
use gamelib_i18n::Catalog;
use gamelib_log::{Level, Prefix};

use crate::in_app_dialog::{self, DialogButton, DialogFrame, RaisePolicy};
use crate::links_native::render_text;
use crate::native_router::{AppOp, NativeCtx};
use crate::shell_log;

/// A push held until the renderer is ready.
pub(crate) type HeldPush = Box<dyn FnOnce() + Send>;

/// The most pushes held at once.
pub(crate) const HELD_CAP: usize = 16;

/// The one push channel that waits for the renderer: a dialog sent before its listener is up is never shown.
const HELD_CHANNEL: &str = "showDialog";

/// The renderer-ready flag and the queue of pushes held until it is set.
pub(crate) struct FrontendReady {
    ready: AtomicBool,
    held: Mutex<VecDeque<HeldPush>>,
}

impl FrontendReady {
    pub(crate) fn new() -> FrontendReady {
        FrontendReady {
            ready: AtomicBool::new(false),
            held: Mutex::new(VecDeque::new()),
        }
    }

    /// Whether the renderer has reported ready.
    pub(crate) fn is_ready(&self) -> bool {
        self.ready.load(Ordering::SeqCst)
    }

    /// Marks the renderer ready and runs every held push, in the order they were held. Calling it again runs nothing: each push
    /// runs once.
    pub(crate) fn mark_ready(&self) {
        // The flag is set under the queue's lock, so a push that checks the flag then queues cannot slip between the two.
        let released = {
            let mut held = self
                .held
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            self.ready.store(true, Ordering::SeqCst);
            std::mem::take(&mut *held)
        };
        for push in released {
            push();
        }
    }

    /// Sends one push on `channel`: a dialog waits for the renderer ([`FrontendReady::when_ready`]), every other channel goes
    /// at once.
    pub(crate) fn deliver(&self, channel: &str, push: HeldPush) {
        if channel == HELD_CHANNEL {
            self.when_ready(push);
        } else {
            push();
        }
    }

    /// Runs `push` now when the renderer is ready, otherwise holds it until [`FrontendReady::mark_ready`]. A push that does not
    /// fit in the queue is dropped and logged.
    pub(crate) fn when_ready(&self, push: HeldPush) {
        let mut held = self
            .held
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.ready.load(Ordering::SeqCst) {
            drop(held);
            push();
            return;
        }
        if held.len() >= HELD_CAP {
            drop(held);
            shell_log("frontend ready: the queue of held pushes is full, dropping one");
            return;
        }
        held.push_back(push);
    }
}

/// The process's one flag and queue.
pub(crate) fn global() -> &'static Arc<FrontendReady> {
    static GLOBAL: OnceLock<Arc<FrontendReady>> = OnceLock::new();
    GLOBAL.get_or_init(|| Arc::new(FrontendReady::new()))
}

/// The renderer reported `frontendReady`: releases the held pushes of the process's queue.
pub(crate) fn mark_ready() {
    global().mark_ready();
}

/// The registrant name the VC probe holds for its life.
const VC_PROBE_REGISTRANT: &str = "vc-redist-probe";

/// How long past the probe's own bound the run waits for its answer, so a probe thread that is gone cannot hold the run for good.
const VC_PROBE_WAIT_SLACK: Duration = Duration::from_secs(5);

/// What `frontendReady` reads and asks of the app: the facts of the machine and the launch, the ready mark, the readopted games'
/// announce, the two settings, the probe's runner and the notice. Production is [`DispatchReadyHost`]; a test hands a fake, so the
/// send runs with no sidecar, no engine and no PowerShell.
pub(crate) trait ReadyHost: Send + Sync {
    fn platform(&self) -> Platform;
    /// Whether GameLib runs as a Snap.
    fn is_snap(&self) -> bool;
    /// Whether the app runs with `--no-gui`.
    fn cli_no_gui(&self) -> bool;
    /// `true` to the first caller of the process only: the boot work runs once.
    fn claim_first(&self) -> bool;
    /// Marks the renderer ready (releasing the held pushes) and starts the download queue's resume timing.
    fn mark_ready(&self);
    /// Tells the games layer the renderer listens (it re-sends `Playing` for each game that runs: a reloaded page has lost
    /// its statuses, and its display-sleep hold follows them).
    fn announce_readopted_games(&self) -> Result<(), String>;
    /// The `showSnapWarning` setting (default true).
    fn show_snap_warning(&self) -> bool;
    /// The `skipVcRuntime` setting (default false).
    fn skip_vc_runtime(&self) -> bool;
    /// The runner the VC probe's process goes through.
    fn vc_runner(&self) -> Arc<dyn SpecRunner>;
    /// Raises the read-only stores notice.
    fn read_only_notice(&self, emitter: &dyn FrontendEmitter) -> Result<(), String>;
    /// The profile's catalogue now.
    fn catalog(&self) -> Arc<Catalog>;
}

/// The one flag that makes the boot work once per process.
static BOOT_WORK_CLAIMED: AtomicBool = AtomicBool::new(false);

/// The production [`ReadyHost`].
pub(crate) struct DispatchReadyHost;

/// One boolean of the `store/config` row (the renderer's `configStore`), or `default` when it is absent, not a boolean or unreadable.
fn config_store_bool(user_data: &std::path::Path, key: &str, default: bool) -> bool {
    let Some(row) = gamelib_store::table::row_for_key("store/config") else {
        return default;
    };
    let Some(name) = row.name.as_deref() else {
        return default;
    };
    let path = user_data.join(&row.dir).join(format!("{name}.json"));
    let Ok(store) = crate::store_boot::host().open_row(row, path) else {
        return default;
    };
    store
        .get(key)
        .and_then(|value| match value.to_value() {
            serde_json::Value::Bool(flag) => Some(flag),
            _ => None,
        })
        .unwrap_or(default)
}

/// The user-data directory the stores were opened under, when the shell has one.
fn user_data_dir() -> Option<std::path::PathBuf> {
    crate::engine_dispatch::engine_ctx().map(|engine| engine.paths.user_data.clone())
}

/// Re-sends `Playing` for each running Steam game a launch watch follows or the RunningAppID poller reports.
fn announce_steam_games() {
    if let Some(installed) = gamelib_steamlaunch::ctx::current() {
        gamelib_steamlaunch::watch::announce_playing(
            &installed.base,
            &installed.hosts.stop.watches,
        );
    }
    if let Some(facade) = gamelib_steampoll::dispatch::facade::current() {
        facade.running.announce();
    }
}

impl ReadyHost for DispatchReadyHost {
    fn platform(&self) -> Platform {
        if cfg!(target_os = "macos") {
            Platform::Mac
        } else if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }

    fn is_snap(&self) -> bool {
        std::env::var_os("SNAP").is_some_and(|value| !value.is_empty())
    }

    fn cli_no_gui(&self) -> bool {
        crate::single_instance::cli_no_gui(&std::env::args().skip(1).collect::<Vec<_>>())
    }

    fn claim_first(&self) -> bool {
        !BOOT_WORK_CLAIMED.swap(true, Ordering::SeqCst)
    }

    fn mark_ready(&self) {
        // The download queue's startup wait is timed from the first `frontendReady` (93-08, D-04).
        crate::downloads_dispatch::on_frontend_ready();
        // 99-06: after the queue's call, the held update check, which waits longer than the queue does.
        crate::app_update_native::on_frontend_ready();
        // The interrupted Steam installs the queue does not hold. Not when GameLib only starts a game.
        if !self.cli_no_gui() {
            crate::steam_reconcile::on_frontend_ready();
        }
        // 98.4-07: the renderer can now be pushed to, so a link's held pushes are released and a later link is not a cold one.
        mark_ready();
    }

    fn announce_readopted_games(&self) -> Result<(), String> {
        crate::steambridge_dispatch::announce_bridged_games();
        announce_steam_games();
        crate::launch_dispatch::rpc_launch_readopted_announce(&[]).map(|_| ())
    }

    fn show_snap_warning(&self) -> bool {
        user_data_dir().is_none_or(|dir| config_store_bool(&dir, "showSnapWarning", true))
    }

    fn skip_vc_runtime(&self) -> bool {
        user_data_dir().is_some_and(|dir| config_store_bool(&dir, "skipVcRuntime", false))
    }

    fn vc_runner(&self) -> Arc<dyn SpecRunner> {
        Arc::new(gamelib_proc::spec::SpecProcRunner)
    }

    fn read_only_notice(&self, emitter: &dyn FrontendEmitter) -> Result<(), String> {
        crate::store_native::read_only_notice(emitter);
        Ok(())
    }

    fn catalog(&self) -> Arc<Catalog> {
        crate::quit_native::production_catalog()
    }
}

/// The level a crate line is written at. `Debug` is written as `Info`: the crate asks for no debug line here.
fn level_of(level: LogLevel) -> Level {
    match level {
        LogLevel::Debug => Level::Debug,
        LogLevel::Info => Level::Info,
        LogLevel::Warning => Level::Warning,
        LogLevel::Error => Level::Error,
    }
}

/// What the VC probe's thread answers: the run's output as the crate reads it, or why there is none. A run the app's shutdown ended
/// is the app exiting; one with no exit code that did not time out never started.
fn probe_answer(out: SpecOutput, elapsed_ms: u64) -> Result<VcProbe, String> {
    if out.cancelled {
        return Err("the app is exiting".to_string());
    }
    if out.code.is_none() && !out.timed_out {
        return Err("the probe could not be run".to_string());
    }
    Ok(VcProbe {
        code: out.code,
        stdout: out.stdout,
        stderr: out.stderr,
        timed_out: out.timed_out,
        elapsed_ms,
    })
}

/// The probe's process: one bounded PowerShell, in its own group, hidden on Windows.
fn probe_spec(program: &str, args: &[String], timeout_ms: u64) -> ProcSpec {
    let mut spec = ProcSpec::new(VC_PROBE_REGISTRANT, program);
    spec.argv = args.to_vec();
    spec.timeout = Some(Duration::from_millis(timeout_ms));
    spec.hide_window = true;
    spec
}

/// What a started probe leaves behind: the channel its answer arrives on, or why it could not be started.
type StartedProbe = Result<Receiver<Result<VcProbe, String>>, String>;

/// The ports `app_shell::frontend_ready` runs over, for one run.
struct ShellPorts<'a> {
    ctx: &'a NativeCtx,
    host: &'a dyn ReadyHost,
    catalog: Arc<Catalog>,
    probe: RefCell<Option<StartedProbe>>,
}

impl ShellPorts<'_> {
    fn text(&self, text: &gamelib_app::links::Text) -> String {
        render_text(&self.catalog, text)
    }
}

impl FrontendReadyPorts for ShellPorts<'_> {
    fn log(&self, level: LogLevel, message: &str) {
        gamelib_log::log(Prefix::Backend, level_of(level), message);
    }

    fn warn(&self, parts: &[&str]) {
        shell_eprintln!("{}", parts.join(" "));
    }

    fn mark_frontend_ready(&self) {
        self.host.mark_ready();
    }

    fn announce_readopted_games(&self) -> Result<(), String> {
        self.host.announce_readopted_games()
    }

    fn show_snap_warning(&self) -> bool {
        self.host.show_snap_warning()
    }

    fn show_dialog(&self, dialog: &InAppDialog) {
        let buttons = dialog
            .buttons
            .iter()
            .map(|button| DialogButton {
                text: self.text(&button.text),
                action: button.action.map(str::to_string),
            })
            .collect();
        let frame = DialogFrame::new(
            &self.text(&dialog.title),
            &self.text(&dialog.message),
            "MESSAGE",
        )
        .with_buttons(buttons);
        in_app_dialog::show(
            self.ctx.emitter.as_ref(),
            &frame,
            RaisePolicy::IfHiddenByGameLib,
            &|| {
                let _ = self.ctx.host.app_call(AppOp::RaiseMainWindow, Vec::new());
            },
        );
    }

    fn skip_vc_runtime(&self) -> bool {
        self.host.skip_vc_runtime()
    }

    fn start_vc_probe(&self, program: &str, args: &[&str], timeout_ms: u64) {
        let runner = self.host.vc_runner();
        let program = program.to_string();
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
        let shutdown = gamelib_core::shutdown::global();
        // Held for exactly the probe's life: moved into the thread, dropped when it ends (or when it could not start).
        let registrant = shutdown.register(VC_PROBE_REGISTRANT);
        let (tx, rx) = channel();
        let started = Instant::now();
        let spawned = thread::Builder::new()
            .name("vc-redist-probe".to_string())
            .spawn(move || {
                let _held = registrant;
                let spec = probe_spec(&program, &args, timeout_ms);
                let out = tauri::async_runtime::block_on(runner.run(spec, None));
                let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                let _ = tx.send(probe_answer(out, elapsed_ms));
            });
        *self.probe.borrow_mut() = Some(match spawned {
            Ok(_) => Ok(rx),
            Err(_) => Err("could not start the probe thread".to_string()),
        });
    }

    fn wait_vc_probe(&self) -> Result<VcProbe, String> {
        let started = self
            .probe
            .borrow_mut()
            .take()
            .ok_or_else(|| "no probe was started".to_string())??;
        started
            .recv_timeout(Duration::from_millis(VC_PROBE_TIMEOUT_MS) + VC_PROBE_WAIT_SLACK)
            .map_err(|_| "the probe did not answer".to_string())?
    }

    fn read_only_notice(&self) -> Result<(), String> {
        self.host.read_only_notice(self.ctx.emitter.as_ref())
    }
}

/// One `frontendReady` run over `ctx`'s host: the facts, then the crate's sequence.
fn run_frontend_ready(ctx: &NativeCtx) {
    let host = Arc::clone(&ctx.ready_host);
    let facts = FrontendReadyFacts {
        first: host.claim_first(),
        is_snap: host.is_snap(),
        cli_no_gui: host.cli_no_gui(),
        platform: host.platform(),
    };
    let ports = ShellPorts {
        ctx,
        host: host.as_ref(),
        catalog: host.catalog(),
        probe: RefCell::new(None),
    };
    app_shell::frontend_ready(facts, &ports);
}

/// The `frontendReady` send job: hands the run to a thread of its own and returns at once. A thread that cannot start is a fixed log
/// line and a rejection; the ready mark is then made here, so the renderer's links are never held for good.
pub(crate) fn on_frontend_ready(ctx: &Arc<NativeCtx>) -> Result<(), String> {
    let run_ctx = Arc::clone(ctx);
    let spawned = thread::Builder::new()
        .name("frontend-ready".to_string())
        .spawn(move || run_frontend_ready(&run_ctx));
    match spawned {
        Ok(_) => Ok(()),
        Err(_) => {
            shell_log("frontendReady: the run could not be started");
            ctx.ready_host.mark_ready();
            Err("frontendReady: could not start the run".to_string())
        }
    }
}

/// A [`ReadyHost`] that records what the run asked, over its own flag and queue (never the process's). Test-only: it is the default of
/// `NativeCtx::for_tests`, and a test sets its facts before handing it to a router.
#[cfg(test)]
pub(crate) struct RecordingReadyHost {
    pub(crate) events: Mutex<Vec<String>>,
    pub(crate) ready: Arc<FrontendReady>,
    claimed: AtomicBool,
    pub(crate) platform: Platform,
    pub(crate) snap: bool,
    pub(crate) no_gui: bool,
    pub(crate) snap_warning: bool,
    pub(crate) skip_vc: bool,
    pub(crate) announce_fails: bool,
    pub(crate) runner: Arc<ScriptedRunner>,
}

/// A runner that answers one scripted output and records every run.
#[cfg(test)]
pub(crate) struct ScriptedRunner {
    pub(crate) out: Mutex<SpecOutput>,
    pub(crate) runs: Mutex<Vec<ProcSpec>>,
}

#[cfg(test)]
impl SpecRunner for ScriptedRunner {
    fn run(
        &self,
        spec: ProcSpec,
        _on_line: Option<gamelib_core::process::LineSink>,
    ) -> gamelib_core::process::BoxFuture<SpecOutput> {
        self.runs.lock().unwrap().push(spec);
        let out = self.out.lock().unwrap().clone();
        Box::pin(async move { out })
    }
}

#[cfg(test)]
impl RecordingReadyHost {
    pub(crate) fn new() -> RecordingReadyHost {
        RecordingReadyHost {
            events: Mutex::new(Vec::new()),
            ready: Arc::new(FrontendReady::new()),
            claimed: AtomicBool::new(false),
            platform: Platform::Mac,
            snap: false,
            no_gui: false,
            snap_warning: true,
            skip_vc: false,
            announce_fails: false,
            runner: Arc::new(ScriptedRunner {
                out: Mutex::new(Default::default()),
                runs: Mutex::new(Vec::new()),
            }),
        }
    }

    fn note(&self, event: &str) {
        self.events.lock().unwrap().push(event.to_string());
    }

    pub(crate) fn events(&self) -> Vec<String> {
        self.events.lock().unwrap().clone()
    }
}

#[cfg(test)]
impl ReadyHost for RecordingReadyHost {
    fn platform(&self) -> Platform {
        self.platform
    }
    fn is_snap(&self) -> bool {
        self.snap
    }
    fn cli_no_gui(&self) -> bool {
        self.no_gui
    }
    fn claim_first(&self) -> bool {
        !self.claimed.swap(true, Ordering::SeqCst)
    }
    fn mark_ready(&self) {
        self.note("ready");
        self.ready.mark_ready();
    }
    fn announce_readopted_games(&self) -> Result<(), String> {
        self.note("announce");
        if self.announce_fails {
            Err("x".to_string())
        } else {
            Ok(())
        }
    }
    fn show_snap_warning(&self) -> bool {
        self.snap_warning
    }
    fn skip_vc_runtime(&self) -> bool {
        self.skip_vc
    }
    fn vc_runner(&self) -> Arc<dyn SpecRunner> {
        self.runner.clone()
    }
    fn read_only_notice(&self, _emitter: &dyn FrontendEmitter) -> Result<(), String> {
        self.note("notice");
        Ok(())
    }
    fn catalog(&self) -> Arc<Catalog> {
        Arc::new(Catalog::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn recorder() -> (Arc<Mutex<Vec<usize>>>, impl Fn(usize) -> HeldPush) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let make = {
            let seen = Arc::clone(&seen);
            move |n: usize| -> HeldPush {
                let seen = Arc::clone(&seen);
                Box::new(move || seen.lock().unwrap().push(n))
            }
        };
        (seen, make)
    }

    #[test]
    fn is_ready_is_false_then_true() {
        let ready = FrontendReady::new();
        assert!(!ready.is_ready());
        ready.mark_ready();
        assert!(ready.is_ready());
    }

    #[test]
    fn when_ready_runs_at_once_after_ready() {
        let ready = FrontendReady::new();
        let (seen, push) = recorder();
        ready.mark_ready();
        ready.when_ready(push(1));
        assert_eq!(*seen.lock().unwrap(), vec![1]);
    }

    #[test]
    fn a_dialog_raised_before_ready_waits_and_every_other_push_goes_at_once() {
        let ready = FrontendReady::new();
        let (seen, push) = recorder();
        ready.deliver("showDialog", push(1));
        ready.deliver("gameStatusUpdate", push(2));
        assert_eq!(*seen.lock().unwrap(), vec![2], "the dialog is held");
        ready.mark_ready();
        ready.deliver("showDialog", push(3));
        assert_eq!(*seen.lock().unwrap(), vec![2, 1, 3]);
    }

    /// The shell's one Rust emitter goes through the gate, so no dialog emitter has to remember it.
    #[test]
    fn the_shell_emitter_delivers_through_the_ready_gate() {
        let source = include_str!("steampoll_dispatch.rs");
        let emitter = source
            .split("for TauriFrontendEmitter {")
            .nth(1)
            .and_then(|rest| rest.split("\n}\n").next())
            .expect("the emitter impl");
        assert!(emitter.contains("global().deliver("));
    }

    #[test]
    fn held_pushes_keep_order_and_run_once() {
        let ready = FrontendReady::new();
        let (seen, push) = recorder();
        ready.when_ready(push(1));
        ready.when_ready(push(2));
        ready.when_ready(push(3));
        assert!(seen.lock().unwrap().is_empty(), "nothing runs before ready");
        ready.mark_ready();
        assert_eq!(*seen.lock().unwrap(), vec![1, 2, 3]);
        ready.mark_ready();
        assert_eq!(
            *seen.lock().unwrap(),
            vec![1, 2, 3],
            "a second ready runs nothing"
        );
    }

    #[test]
    fn the_queue_is_bounded_and_drops_the_overflow() {
        let ready = FrontendReady::new();
        let ran = Arc::new(AtomicUsize::new(0));
        for _ in 0..(HELD_CAP + 5) {
            let ran = Arc::clone(&ran);
            ready.when_ready(Box::new(move || {
                ran.fetch_add(1, Ordering::SeqCst);
            }));
        }
        ready.mark_ready();
        assert_eq!(ran.load(Ordering::SeqCst), HELD_CAP);
    }

    // ---- the `frontendReady` send over a router with no sidecar (98.4-09) ----

    use crate::native_router::{NativeHost, NativeRouter};
    use gamelib_core::shutdown::Shutdown;
    use serde_json::{json, Value};

    struct NoHost;
    impl NativeHost for NoHost {
        fn open_url(&self, _url: String) {}
        fn reveal_path(&self, _path: String) {}
    }

    struct Frames(Mutex<Vec<(String, Vec<Value>)>>);
    impl FrontendEmitter for Frames {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.0.lock().unwrap().push((channel.to_string(), args));
        }
    }

    /// A router over `NativeCtx::for_tests` (no process or pipe behind it) whose ready host is `host`.
    fn ready_router(host: &Arc<RecordingReadyHost>) -> (NativeRouter, Arc<Frames>) {
        let frames = Arc::new(Frames(Mutex::new(Vec::new())));
        let mut ctx = NativeCtx::for_tests(Arc::new(NoHost), None);
        ctx.ready_host = host.clone();
        ctx.emitter = frames.clone();
        (
            NativeRouter::with_shutdown(Arc::new(ctx), Shutdown::new()),
            frames,
        )
    }

    /// Waits until `done` holds (at most five seconds), then lets a stray extra effect land.
    fn settle(done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
        thread::sleep(Duration::from_millis(150));
    }

    fn dialog_titles(frames: &Frames) -> Vec<String> {
        frames
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|(channel, _)| channel == "showDialog")
            .map(|(_, args)| args[0].as_str().unwrap_or_default().to_string())
            .collect()
    }

    #[test]
    fn sidecar_absent_frontend_ready_marks_ready_and_announces() {
        let host = Arc::new(RecordingReadyHost::new());
        let (router, _frames) = ready_router(&host);
        let released = Arc::new(AtomicUsize::new(0));
        let held = Arc::clone(&released);
        host.ready.when_ready(Box::new(move || {
            held.fetch_add(1, Ordering::SeqCst);
        }));
        assert_eq!(released.load(Ordering::SeqCst), 0, "held until ready");

        assert_eq!(router.route_send("frontendReady", &[]), Some(Ok(())));
        settle(|| host.events().len() >= 3);
        assert!(host.ready.is_ready());
        assert_eq!(released.load(Ordering::SeqCst), 1, "the held push ran");
        assert_eq!(host.events(), vec!["ready", "announce", "notice"]);

        // A renderer reload: it announces again (its status listeners start empty) and does no second one-shot work.
        assert_eq!(router.route_send("frontendReady", &[]), Some(Ok(())));
        settle(|| host.events().len() >= 5);
        assert_eq!(
            host.events(),
            vec!["ready", "announce", "notice", "ready", "announce"]
        );
        assert_eq!(released.load(Ordering::SeqCst), 1, "each push runs once");
    }

    #[test]
    fn sidecar_absent_frontend_ready_shows_the_snap_warning_once_when_unsuppressed() {
        let mut fake = RecordingReadyHost::new();
        fake.snap = true;
        fake.platform = Platform::Linux;
        let host = Arc::new(fake);
        let (router, frames) = ready_router(&host);
        assert_eq!(router.route_send("frontendReady", &[]), Some(Ok(())));
        settle(|| !dialog_titles(&frames).is_empty());
        assert_eq!(dialog_titles(&frames), vec!["GameLib is running as a Snap"]);
        let frame = frames.0.lock().unwrap()[0].1.clone();
        assert_eq!(frame[2], "MESSAGE");
        assert_eq!(frame[3][0]["text"], "OK");
        assert_eq!(frame[3][1]["action"], "snapWarningSuppress");

        // A suppressed warning shows nothing; a machine that is not a Snap never asks.
        let mut quiet = RecordingReadyHost::new();
        quiet.snap = true;
        quiet.snap_warning = false;
        let quiet = Arc::new(quiet);
        let (router, frames) = ready_router(&quiet);
        assert_eq!(router.route_send("frontendReady", &[]), Some(Ok(())));
        settle(|| quiet.events().len() >= 3);
        assert!(dialog_titles(&frames).is_empty());
        let plain = Arc::new(RecordingReadyHost::new());
        let (router, frames) = ready_router(&plain);
        assert_eq!(router.route_send("frontendReady", &[]), Some(Ok(())));
        settle(|| plain.events().len() >= 3);
        assert!(dialog_titles(&frames).is_empty());
    }

    #[test]
    fn sidecar_absent_frontend_ready_returns_early_under_no_gui() {
        let mut fake = RecordingReadyHost::new();
        fake.no_gui = true;
        fake.platform = Platform::Windows;
        let host = Arc::new(fake);
        let (router, frames) = ready_router(&host);
        assert_eq!(router.route_send("frontendReady", &[]), Some(Ok(())));
        settle(|| host.events().len() >= 2);
        assert_eq!(host.events(), vec!["ready", "announce"]);
        assert!(host.runner.runs.lock().unwrap().is_empty(), "no probe");
        assert!(dialog_titles(&frames).is_empty());
    }

    fn windows_host(stdout: &str, code: Option<i32>) -> Arc<RecordingReadyHost> {
        let mut fake = RecordingReadyHost::new();
        fake.platform = Platform::Windows;
        *fake.runner.out.lock().unwrap() = SpecOutput {
            code,
            stdout: stdout.to_string(),
            ..Default::default()
        };
        Arc::new(fake)
    }

    #[test]
    fn sidecar_absent_frontend_ready_probes_the_vc_runtime_once_through_the_runner() {
        let four = "Microsoft Visual C++ 2022 x64\n".repeat(4);
        let host = windows_host(&four, Some(0));
        let (router, frames) = ready_router(&host);
        assert_eq!(router.route_send("frontendReady", &[]), Some(Ok(())));
        settle(|| !host.runner.runs.lock().unwrap().is_empty());
        {
            let runs = host.runner.runs.lock().unwrap();
            assert_eq!(runs.len(), 1);
            assert_eq!(runs[0].program, "powershell.exe");
            assert_eq!(runs[0].argv[0], "-NoProfile");
            assert_eq!(
                runs[0].timeout,
                Some(Duration::from_millis(VC_PROBE_TIMEOUT_MS))
            );
            assert!(runs[0].hide_window, "no console flash on Windows");
            assert_eq!(runs[0].label, "vc-redist-probe");
        }
        assert!(host.events().contains(&"notice".to_string()));
        assert!(
            dialog_titles(&frames).is_empty(),
            "four runtimes: no dialog"
        );

        assert_eq!(router.route_send("frontendReady", &[]), Some(Ok(())));
        settle(|| host.events().len() >= 6);
        assert_eq!(
            host.runner.runs.lock().unwrap().len(),
            1,
            "one probe per process"
        );
    }

    #[test]
    fn sidecar_absent_frontend_ready_offers_the_runtimes_when_fewer_than_four_are_found() {
        let host = windows_host("Microsoft Visual C++ 2022 x64\n", Some(0));
        let (router, frames) = ready_router(&host);
        assert_eq!(router.route_send("frontendReady", &[]), Some(Ok(())));
        settle(|| !dialog_titles(&frames).is_empty());
        assert_eq!(dialog_titles(&frames), vec!["VCRuntime not installed"]);
        let frame = frames.0.lock().unwrap()[0].1.clone();
        assert_eq!(frame[3][0]["action"], "vcRuntimeDownload");
        assert_eq!(frame[3][2]["action"], "vcRuntimeSkip");
    }

    #[test]
    fn sidecar_absent_frontend_ready_skips_the_probe_when_the_user_skipped_it() {
        let mut fake = RecordingReadyHost::new();
        fake.platform = Platform::Windows;
        fake.skip_vc = true;
        let host = Arc::new(fake);
        let (router, _frames) = ready_router(&host);
        assert_eq!(router.route_send("frontendReady", &[]), Some(Ok(())));
        settle(|| host.events().len() >= 3);
        assert!(host.runner.runs.lock().unwrap().is_empty());
    }

    #[test]
    fn a_frontend_ready_send_with_an_argument_is_refused() {
        let host = Arc::new(RecordingReadyHost::new());
        let (router, _frames) = ready_router(&host);
        for args in [vec![json!("x")], vec![Value::Null]] {
            assert_eq!(router.route_send("frontendReady", &args), Some(Ok(())));
        }
        settle(|| false);
        assert!(host.events().is_empty());
    }

    #[test]
    fn probe_answer_tells_a_timeout_from_a_probe_that_never_ran() {
        let timed = probe_answer(
            SpecOutput {
                timed_out: true,
                ..Default::default()
            },
            15_001,
        )
        .unwrap();
        assert!(timed.timed_out && timed.code.is_none());
        assert!(
            probe_answer(SpecOutput::default(), 40).is_err(),
            "never ran"
        );
        let exiting = SpecOutput {
            cancelled: true,
            ..Default::default()
        };
        assert_eq!(
            probe_answer(exiting, 40),
            Err("the app is exiting".to_string())
        );
        let ok = probe_answer(
            SpecOutput {
                code: Some(0),
                stdout: "x".into(),
                ..Default::default()
            },
            40,
        )
        .unwrap();
        assert!(!ok.timed_out);
        assert_eq!(ok.code, Some(0));
    }

    #[test]
    fn the_vc_probe_runs_through_gamelib_proc_with_a_registrant_for_its_life() {
        let source = include_str!("frontend_ready_native.rs");
        assert!(source.contains("gamelib_proc::spec::SpecProcRunner"));
        assert!(source.contains(".name(\"vc-redist-probe\".to_string())"));
        assert!(source.contains("shutdown.register(VC_PROBE_REGISTRANT)"));
        assert!(source.contains("spec.hide_window = true"));
    }
}
