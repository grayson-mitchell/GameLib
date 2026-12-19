//! The shell's side of the GOG services (Phase 92.1, STO-02, D-17, D-20, D-21): the one [`GogCtx`] and the `rustInvoke`
//! arms over the Tauri-free `gamelib-gog` crate.
//!
//! The ops here sit behind cross-runner channels, so they stay sidecar-reached (D-20, D-21): the 92.1 router calls them
//! through `requestRustInvoke`, and no native channel is registered in this file. The renderer never reaches them.
//!
//! The context holds the shell's real login window ([`humble_login::ShellLoginWindow`], installed by [`install`]). A unit
//! test builds a context without one ([`build_ctx`]), because a window needs an `AppHandle`.
//!
//! One `Arc<GogCtx>` is built in `run_setup` right after the legendary context, over that same `Arc<LaunchCtx>`: a runner
//! call shares the launch context's abort table and shutdown token, so the TS abort registry's forward to
//! `launch_runner_abort` ends a Rust gogdl run. Building it spawns nothing and waits on nothing; the boot task
//! ([`install`] starts it, 92.1-08) is the one thing that runs after it. An op before [`install`] answers `<op>:not-ready`.
//!
//! **The boot task (D-17, 92.1-08).** [`install`] starts one bounded task and returns at once. It holds a `gog-boot-task`
//! registrant, runs `gamelib_gog::boot::init_bounded` (the library load and refresh, with no Mac arch probe) under
//! [`BOOT_INIT_TIMEOUT`], waits [`SWEEP_DELAY`] (the TS 20 s, so the first screens are not competing with `lipo`) and then
//! runs the Mac arch sweep over the shell's probe ([`GogShellMacArchProbe`]: `lipo` and `file` through a `gog-mac-arch`
//! `ProcRunner::helper`, each bounded) under the same bound. Both steps and the wait end with the shutdown token, which
//! releases the registrants and leaves no partial cache write (the refresh writes both caches once, at the end of a pass).
//!
//! **Ordering with the version-change cache clear (D-11).** The renderer's `clearCache` send on a version change lands after
//! the boot refresh started. The two are serialized by the refresh's clear generation (92-18): a clear landing inside a pass
//! drops that pass's batch and the flight runs another from what the clear left, at most three passes. A refresh the boot op
//! started is the library's shared single flight, so it ends with the shutdown token, not with the boot bound: a caller that
//! joined it is still answered when the boot task is cut.
//!
//! **The online legs and the boot calls (92.1-10, D-17, D-21).** The sidecar no longer constructs the GOG TypeScript manager, so
//! this boot is the only GOG init. The init runs its online legs itself when the engine is online and answers them owed when it is
//! not (the engine starts offline until the sidecar's monitor reports); an owed set is kept in the [`OnlineGate`]. After the init
//! the task calls `playtime::drain_when_online` (the TS Block G), `presence::set_when_online` (Block H: the presence set and the keep-alive it arms) and, if the engine came online meanwhile, the transition. The
//! sidecar's `engine_set_online` arm calls [`on_online_transition`] on each false-to-true change: one bounded task (a `gog-online`
//! registrant, [`BOOT_INIT_TIMEOUT`]) runs `boot::when_online` when it is owed and `presence::on_online`, which pays the owed presence
//! set and the owed playtime drain, each once. A second transition while one runs starts nothing.
//!
//! **The hand-offs.** The boot's `redistQueue` element is given to the download queue in this process ([`RedistHandOff`], 93-18): at
//! once when the queue's handle is set, held (bounded) until [`release_held_redist`] otherwise. Each 32-bit verdict the sweep records
//! goes to the sidecar as the one-way frame `gogMacArchVerdict` ([`HandOffs`], 92.1-11): held (bounded) until the sidecar's READY, then
//! sent after the full mirror frame, and sent at once after it. Its listener offers the Windows version.
//!
//! What the shell supplies and the crate never reads: the platform (`cfg!(target_os)`), the app folder, user-data folder and
//! tools path (the launch context's engine paths, which are the ones `appPaths.ts` derives) and, per call, the runner host
//! (the environment a child inherits and the `PATH`, [`launch_dispatch::runner_host`]), which the sidecar must not send
//! (T-88.1-14).
//!
//! T-28-04 / T-91-43: nothing here formats an argument, a path, a token or an app name into a log line or an error. A
//! rejected call answers the fixed `<op>:bad-args` literal, before and after the install, and the crate decodes the
//! arguments strictly again.

use super::*;

use std::collections::VecDeque;

use gamelib_core::paths::{LogRunner, LogTarget};
use gamelib_downloads::handle::{Command as DownloadsCommand, DownloadsHandle};
use gamelib_engine::config as engine_config;
use gamelib_gog::boot::{self, MacArchProbe, MacArchVerdict};
use gamelib_gog::ctx::{GogCtx, GogPaths, Platform};
use gamelib_gog::runner::SeamFuture;
use gamelib_gog::{playtime, presence};
use gamelib_launch::ctx::LaunchCtx;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json as StoreJson;
use serde_json::json;

use crate::inprocess_args::{
    GogAchievementsArgs, GogChangePinnedStatusArgs, GogCheckOfflineInstallerArgs,
    GogExecutableArgs, GogExtraInfoArgs, GogImportArgs, GogLaunchOptionsArgs,
    GogListUpdateableArgs, GogMoveInstallArgs, GogPlaytimeGetArgs, GogPresenceSettingChangedArgs,
    GogProductApiArgs, GogRefreshArgs, GogUninstallArgs,
};
use crate::ipc_contract::{
    GogApplyMacArchArgs, GogClearCacheArgs, GogInstallArgs, GogInstallInfoArgs,
    GogLibrarySnapshotArgs, GogRedistQueueElementArgs, GogRefreshInstalledArgs, GogRepairArgs,
    GogSyncSavesArgs, GogUpdateArgs,
};

/// The one context, set once by [`install`].
static GOG_CTX: OnceLock<Arc<GogCtx>> = OnceLock::new();

/// The installed context, or `None` before [`install`] (and in a unit test that built its own).
pub(crate) fn gog_ctx() -> Option<&'static Arc<GogCtx>> {
    GOG_CTX.get()
}

/// The platform the crate is told about (it never asks the OS itself).
fn platform() -> Platform {
    if cfg!(target_os = "macos") {
        Platform::Mac
    } else if cfg!(target_os = "windows") {
        Platform::Windows
    } else {
        Platform::Linux
    }
}

/// Builds the context from its parts. Split from [`install`] so a unit test can build one over a fake home. Nothing here
/// spawns, connects or waits. The paths are the launch context's engine paths (`appPaths.ts`'s `appFolder`, `userData` and
/// `toolsPath`), laid out as `deriveGogPaths` lays them out.
pub(crate) fn build_ctx(launch: Arc<LaunchCtx>, platform: Platform) -> GogCtx {
    let paths = GogPaths::derive(
        &launch.engine.paths.app_folder,
        &launch.engine.paths.user_data,
        &launch.engine.paths.tools_path,
    );
    GogCtx::new(launch, paths, platform)
}

/// Builds the one context and stores it. Called from `run_setup` after the legendary context; without a launch context there
/// is nothing to build over and every GOG channel keeps answering not-ready. A second call is ignored (the first context
/// stays). The context carries the shell's login window (D-17): the sign-out's storage and cookie steps drive it, and without
/// one a wipe step fails at its start.
pub(crate) fn install(app: &AppHandle) {
    let Some(launch) = launch_dispatch::launch_ctx() else {
        return;
    };
    let ctx = build_ctx(Arc::clone(launch), platform())
        .with_login_window(Arc::new(humble_login::ShellLoginWindow::new(app.clone())));
    // A second call keeps the first context, and its boot task.
    let ctx = Arc::new(ctx);
    if GOG_CTX.set(Arc::clone(&ctx)).is_err() {
        return;
    }
    // D-17: the Rust library loads and refreshes from boot on. Returns at once; the work is bounded.
    drop(start_boot(ctx, gamelib_core::shutdown::global().clone()));
}

/// The whole boot init, and then the Mac arch sweep, each must end inside this (shutdown contract rule 4: boot work is
/// bounded). It is the legendary library's one bound, shared so the stores cannot drift, and the crate's own
/// [`boot::BOOT_INIT_TIMEOUT`] (a test holds the two equal). It sits under the sidecar's 60 s cap. A slower disk or a hung tool
/// loses only the rest of that step, which starts over next boot (a title without a recorded verdict is probed again).
const BOOT_INIT_TIMEOUT: Duration = gamelib_legendary::library::LIBRARY_INIT_TIMEOUT;

/// The registrant the boot task holds while it runs.
const BOOT_REGISTRANT: &str = "gog-boot-task";

/// How long the boot task waits after the init before the Mac arch sweep (the TS `scheduleMacArchSweep`'s 20 s, now the shell's,
/// because the crate's sweep begins at once).
const SWEEP_DELAY: Duration = Duration::from_secs(20);

/// The Mac arch sweep's probe (the GOG twin of the legendary shell's, 91.1-15): the verdict of one installed native build, over
/// `lipo -archs` and then `file` on the build's Mach-O files, each spawned through `gamelib-proc` as a `SpawnClass::Helper`
/// and bounded by `gamelib_steampoll::mac_arch::PROBE_TIMEOUT` (5 s). The locator, the tools and the verdict table are the
/// Steam path's, the same code the TS `utils/macArch.ts` ran for both stores, so the stores cannot disagree about a binary.
///
/// Total: a build with no Mach-O file, a tool that failed or timed out and a verdict table that cannot tell are all `None`,
/// and a failure is never a `32` (T-18-03-03). At most eight files are probed per title (the locator's cap); the boot task
/// wraps the whole sweep in [`BOOT_INIT_TIMEOUT`], and a timed-out sweep drops the future, which kills the child in flight.
struct GogShellMacArchProbe {
    runner: gamelib_proc::runner::ProcRunner,
}

impl GogShellMacArchProbe {
    fn new() -> GogShellMacArchProbe {
        GogShellMacArchProbe {
            runner: gamelib_proc::runner::ProcRunner::helper("gog-mac-arch"),
        }
    }
}

impl MacArchProbe for GogShellMacArchProbe {
    fn verdict<'a>(
        &'a self,
        _app_name: &'a str,
        install_path: &'a str,
        executable: Option<&'a str>,
    ) -> SeamFuture<'a, Option<MacArchVerdict>> {
        Box::pin(async move {
            let candidates = gamelib_steampoll::mac_arch::locate_macho_candidates(
                std::path::Path::new(install_path),
                executable,
            );
            // The union over the candidates, as `checkInstalledMacArch` takes it: any 64-bit slice wins.
            let mut archs: Vec<String> = Vec::new();
            for candidate in &candidates {
                archs.extend(
                    gamelib_steampoll::mac_arch::macho_archs(&self.runner, candidate).await,
                );
            }
            match gamelib_steampoll::mac_arch::verdict_from_archs(&archs)?.as_str() {
                "32" => Some(MacArchVerdict::Bits32),
                "64" => Some(MacArchVerdict::Bits64),
                _ => None,
            }
        })
    }
}

/// The registrant an online-transition task holds while it runs.
const ONLINE_REGISTRANT: &str = "gog-online";

/// What the boot's init left owing the online transition: the three online legs (the manifests restore, the redist check and the
/// user reconcile).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Legs {
    /// The init has not ended: it reads the engine's online flag itself and runs the legs if it is set.
    Pending,
    /// The init found the engine offline (or was cut): the next online transition runs them.
    Owed,
    /// Run, in the init or at a transition.
    Done,
}

#[derive(Debug)]
struct GateState {
    legs: Legs,
    running: bool,
}

/// The one-way frame that hands a native Mac title recorded as 32-bit (`{ appName }`) to the sidecar's Windows-reinstall offer
/// (92.1-11, D-17). Keep in lockstep with `sidecarInternal.ts` (`gogMacArchVerdict`).
const MAC_ARCH_VERDICT_FRAME: &str = "gogMacArchVerdict";

/// Most hand-offs held: verdict frames for the sidecar's READY (a boot produces at most `MAX_SWEEP_PROBES`, 20) and, counted
/// separately, redistributables elements for the download queue's handle (a boot produces one). The cap is a bound on memory, not a
/// limit a boot reaches in practice (T-92.1-29, T-93-43).
const MAX_HELD_HAND_OFFS: usize = 16;

/// The one fixed line logged when the hold is full and its oldest frame is dropped: no title, path or app name.
const HAND_OFF_DROPPED: &str =
    "gog hand-off frames: held frames reached the cap, the oldest was dropped";

#[derive(Debug)]
struct HandOffState {
    /// The sidecar's READY line arrived: a frame goes out at once.
    ready: bool,
    /// Frames produced before READY, in order, for [`HandOffs::release`].
    held: Vec<(&'static str, Value)>,
}

/// The boot's one-way hand-off frames to the TypeScript side (92.1-11): they are produced by the boot task, which can finish before
/// the sidecar exists, and every frame sent before then is dropped (the same gap 91.2-36 closed for the Epic verdicts). So a frame
/// is held, bounded, until [`on_sidecar_ready_gog`] releases them after the full mirror frame; after READY it goes out at once.
#[derive(Debug)]
pub(crate) struct HandOffs {
    state: Mutex<HandOffState>,
}

impl HandOffs {
    const fn new() -> HandOffs {
        HandOffs {
            state: Mutex::new(HandOffState {
                ready: false,
                held: Vec::new(),
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HandOffState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Sends `args` on `channel` through the context's UI once the sidecar is ready, or holds it until then. A context with no UI
    /// (a CLI run) sends nothing. Never called under a library lock: `send_to_sidecar` can block on a stalled pipe.
    fn send(&self, ctx: &GogCtx, channel: &'static str, args: Value) {
        let Some(ui) = ctx.launch.engine.ui.clone() else {
            return;
        };
        let now = {
            let mut state = self.lock();
            if state.ready {
                Some(args)
            } else {
                if state.held.len() >= MAX_HELD_HAND_OFFS {
                    state.held.remove(0);
                    ctx.launch
                        .log_sink
                        .general(Prefix::Gog, Level::Warning, HAND_OFF_DROPPED);
                }
                state.held.push((channel, args));
                None
            }
        };
        if let Some(args) = now {
            ui.send_to_sidecar(channel, vec![args]);
        }
    }

    /// READY: stops holding and takes what was held, in order. Under one lock, so a frame racing the release is either taken here
    /// or sent at once, never both and never neither.
    fn release(&self) -> Vec<(&'static str, Value)> {
        let mut state = self.lock();
        state.ready = true;
        std::mem::take(&mut state.held)
    }
}

/// The one fixed line logged when the hold is full and its oldest element is dropped: no title, path or app name.
const REDIST_HOLD_DROPPED: &str =
    "gog redistributables hand-off: held elements reached the cap, the oldest was dropped";

/// The one fixed line for an element the download queue did not take: nothing from the element or the error.
const REDIST_REFUSED: &str = "[shell] gog: the download queue refused the redistributables update";

/// The boot's redistributables update (a download-queue element) on its way to the download queue (93-18, D-12, D-16). The boot task
/// can answer it before the queue's actor is booted, so an element with no handle to go to is held, bounded, until
/// [`release_held_redist`].
#[derive(Debug)]
pub(crate) struct RedistHandOff {
    held: Mutex<VecDeque<Value>>,
}

impl RedistHandOff {
    const fn new() -> RedistHandOff {
        RedistHandOff {
            held: Mutex::new(VecDeque::new()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, VecDeque<Value>> {
        self.held.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Gives `element` to the queue behind `handle`, after anything still held, or holds it when there is no handle yet. `handle` is
    /// read under the hold's lock: a handle set after it answered `None` is followed by a [`RedistHandOff::release`] that waits for
    /// this push, so no element is left behind.
    fn give<'h>(
        &self,
        ctx: &GogCtx,
        handle: impl FnOnce() -> Option<&'h DownloadsHandle>,
        element: Value,
    ) {
        let mut held = self.lock();
        if held.len() >= MAX_HELD_HAND_OFFS {
            held.pop_front();
            ctx.launch
                .log_sink
                .general(Prefix::Gog, Level::Warning, REDIST_HOLD_DROPPED);
        }
        held.push_back(element);
        if let Some(handle) = handle() {
            enqueue_redist(handle, &mut held);
        }
    }

    /// Gives everything held to the queue behind `handle`, in order.
    fn release(&self, handle: &DownloadsHandle) {
        enqueue_redist(handle, &mut self.lock());
    }
}

/// Empties `held` into the queue, in order, leaving out an element whose app is already in the queue's published snapshot or was
/// given earlier in this pass. Never waits: a queue that has no room or no actor costs that element and one fixed line, and the next
/// boot finds the update due again.
fn enqueue_redist(handle: &DownloadsHandle, held: &mut VecDeque<Value>) {
    if held.is_empty() {
        return;
    }
    let mut queued: Vec<String> = handle
        .snapshot()
        .elements
        .iter()
        .filter_map(|element| redist_app(&element.to_value()))
        .collect();
    for element in held.drain(..) {
        let app = redist_app(&element);
        if app.as_ref().is_some_and(|app| queued.contains(app)) {
            continue;
        }
        let command = DownloadsCommand::Enqueue {
            element: StoreJson::from(element),
        };
        if handle.try_send(command).is_err() {
            shell_eprintln!("{REDIST_REFUSED}");
        } else {
            queued.extend(app);
        }
    }
}

fn redist_app(element: &Value) -> Option<String> {
    element
        .pointer("/params/appName")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// Gives the download queue the redistributables elements held while it had no handle. [`downloads_dispatch::install`] calls this
/// right after it sets the handle; it never waits.
pub(crate) fn release_held_redist(handle: &DownloadsHandle) {
    ONLINE_GATE.redist.release(handle);
}

/// The shell's one record of the boot's owed online legs, of whether a transition task is running and of what the boot hands off
/// ([`HandOffs`], [`RedistHandOff`]). Held beside [`GOG_CTX`]; a unit
/// test builds its own.
#[derive(Debug)]
pub(crate) struct OnlineGate {
    state: Mutex<GateState>,
    /// The boot's hand-off frames and whether the sidecar is ready for them: one per boot, so it lives with the boot's other record.
    hand_offs: HandOffs,
    /// The boot's redistributables element while the download queue has no handle.
    redist: RedistHandOff,
}

impl OnlineGate {
    const fn new() -> OnlineGate {
        OnlineGate {
            state: Mutex::new(GateState {
                legs: Legs::Pending,
                running: false,
            }),
            hand_offs: HandOffs::new(),
            redist: RedistHandOff::new(),
        }
    }

    fn hand_offs(&self) -> &HandOffs {
        &self.hand_offs
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, GateState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The boot's init ended: what it left owing.
    fn record_boot(&self, legs: Legs) {
        self.lock().legs = legs;
    }

    /// Claims the one running slot: `false` when a transition task already runs (a second transition starts nothing).
    fn begin(&self) -> bool {
        let mut state = self.lock();
        !std::mem::replace(&mut state.running, true)
    }

    fn finish(&self) {
        self.lock().running = false;
    }

    /// Takes the owed online legs (`true` once: they are then done).
    fn take_owed_legs(&self) -> bool {
        let mut state = self.lock();
        let owed = state.legs == Legs::Owed;
        if owed {
            state.legs = Legs::Done;
        }
        owed
    }

    /// Gives the legs back: the task that took them was cut by its bound before they finished.
    fn owe_legs_again(&self) {
        self.lock().legs = Legs::Owed;
    }
}

/// The one gate.
static ONLINE_GATE: OnlineGate = OnlineGate::new();

/// Frees the gate's running slot when a transition task ends, whichever way (a panic included).
struct RunningSlot(&'static OnlineGate);

impl Drop for RunningSlot {
    fn drop(&mut self) {
        self.0.finish();
    }
}

/// Runs `work` under the token and `bound`: an exit that begins, or the bound passing, drops it (and kills a child it holds).
async fn within<F: std::future::Future>(
    token: &gamelib_launch::CancellationToken,
    bound: Duration,
    work: F,
) -> bool {
    tokio::select! {
        biased;
        _ = token.cancelled() => false,
        done = tokio::time::timeout(bound, work) => done.is_ok(),
    }
}

/// One online transition: the owed legs, then the presence set and playtime drain the boot owed ([`presence::on_online`]). Bounded by
/// `bound` and the token; a cut leaves a leg run it had taken owed again (the restore is idempotent).
async fn online_transition(
    ctx: Arc<GogCtx>,
    shutdown: gamelib_core::shutdown::Shutdown,
    host: gamelib_launch::runner::call_runner::RunnerHost,
    gate: &'static OnlineGate,
    bound: Duration,
    slot: RunningSlot,
) {
    let _slot = slot;
    let _registrant = shutdown.register(ONLINE_REGISTRANT);
    let owed = gate.take_owed_legs();
    let finished = within(&shutdown.token(), bound, async {
        if owed {
            // The `redistQueue` it answers goes to the download queue (93-18).
            let answer = boot::when_online(&ctx, &host).await;
            hand_off_redist(&ctx, &gate.redist, answer.redist_queue);
        }
        presence::on_online(&ctx, &host).await;
    })
    .await;
    if owed && !finished && !shutdown.token().is_cancelled() {
        gate.owe_legs_again();
    }
}

/// Starts one [`online_transition`] on the shell's runtime and returns at once, or starts nothing when one is running.
fn start_online_transition(
    ctx: Arc<GogCtx>,
    shutdown: gamelib_core::shutdown::Shutdown,
    host: gamelib_launch::runner::call_runner::RunnerHost,
    gate: &'static OnlineGate,
    bound: Duration,
) -> Option<tauri::async_runtime::JoinHandle<()>> {
    if !gate.begin() {
        return None;
    }
    Some(tauri::async_runtime::spawn(online_transition(
        ctx,
        shutdown,
        host,
        gate,
        bound,
        RunningSlot(gate),
    )))
}

/// The registrant a `disableGOGPresence` change holds while its request runs.
const PRESENCE_CHANGE_REGISTRANT: &str = "gog-presence-setting";

/// The longest one presence change is waited for.
const PRESENCE_CHANGE_BOUND: Duration = Duration::from_secs(30);

/// The one fixed line for a presence change that failed or was cut by its bound or an exit.
const PRESENCE_CHANGE_FAILED: &str = "gog presence: the setting change did not finish";

/// The global `disableGOGPresence` setting changed (98.1-05): `settings_native::apply_setting` calls this. Switched
/// off for good deletes the status, switched on again posts it (`presence::setting_changed`, through the
/// crate's own op). That is a network request, so it runs on the shell's runtime and the settings write is
/// answered without waiting for it. Before [`install`] there is nothing to run.
pub(crate) fn on_presence_setting_changed(disabled: bool) {
    let Some(ctx) = gog_ctx() else {
        return;
    };
    drop(start_presence_change(
        Arc::clone(ctx),
        gamelib_core::shutdown::global().clone(),
        launch_dispatch::runner_host(),
        disabled,
    ));
}

/// [`on_presence_setting_changed`] over a given context, shutdown and host: holds a registrant while the
/// request runs, bounded by [`PRESENCE_CHANGE_BOUND`] and the token.
fn start_presence_change(
    ctx: Arc<GogCtx>,
    shutdown: gamelib_core::shutdown::Shutdown,
    host: Value,
    disabled: bool,
) -> tauri::async_runtime::JoinHandle<()> {
    const OP: &str = "gog_presence_setting_changed";
    let registrant = shutdown.register(PRESENCE_CHANGE_REGISTRANT);
    tauri::async_runtime::spawn(async move {
        let _registrant = registrant;
        let args = [json!(disabled)];
        let mut finished = false;
        if generated_decode(OP, &args).is_ok() {
            let call = prepare_call(&ctx, OP, &args, || host);
            within(&shutdown.token(), PRESENCE_CHANGE_BOUND, async {
                finished = gamelib_gog::dispatch(OP, &call, &ctx).await.is_ok();
            })
            .await;
        }
        if !finished {
            ctx.launch
                .log_sink
                .general(Prefix::Gog, Level::Warning, PRESENCE_CHANGE_FAILED);
        }
    })
}

/// The sidecar's online monitor went from offline to online (the `engine_set_online` arm calls this): runs what the boot owed. Before
/// [`install`] there is nothing to run.
pub(crate) fn on_online_transition() {
    let Some(ctx) = gog_ctx() else {
        return;
    };
    let host = serde_json::from_value(launch_dispatch::runner_host()).unwrap_or_default();
    drop(start_online_transition(
        Arc::clone(ctx),
        gamelib_core::shutdown::global().clone(),
        host,
        &ONLINE_GATE,
        BOOT_INIT_TIMEOUT,
    ));
}

/// The boot work with its seams given: `probe` is the Mac arch probe (none off a Mac, where there is no native build to
/// measure), `sweep_delay` is the wait before the sweep and `bound` is what each step may take. [`boot`] is this
/// over the production values.
///
/// The init runs with no probe (the crate's init would sweep at once). It leaves its online legs done or owed to `gate`; then the
/// task runs the queued playtime drain (or owes it to the transition) under the same bound, and starts a transition itself when the
/// engine is online by then (a flip that landed while the init was still reading the flag would otherwise find nothing recorded).
/// After that the wait is token-aware: an exit that begins during it skips the sweep. The sweep runs under [`BOOT_INIT_TIMEOUT`] and
/// the token; a timed-out or cut sweep drops its future, which kills the probe's child in flight.
async fn boot_with(
    ctx: Arc<GogCtx>,
    shutdown: gamelib_core::shutdown::Shutdown,
    host: gamelib_launch::runner::call_runner::RunnerHost,
    probe: Option<Arc<dyn MacArchProbe>>,
    sweep_delay: Duration,
    bound: Duration,
    gate: &'static OnlineGate,
) {
    let _registrant = shutdown.register(BOOT_REGISTRANT);
    let token = shutdown.token();
    // The gog runner log rotates once per boot, ahead of the init's first write (92.1-11).
    claim_runner_log_rotation(&ctx);
    let outcome = boot::run_bounded(&ctx, &host, None, bound).await;
    match &outcome {
        Some(done) => {
            gate.record_boot(if done.legs.is_some() {
                Legs::Done
            } else {
                Legs::Owed
            });
            // The redistributables element the init's online legs answered (92.1-11, D-17).
            let redist = done
                .legs
                .as_ref()
                .and_then(|legs| legs.redist_queue.clone());
            hand_off_redist(&ctx, &gate.redist, redist);
        }
        None => {
            // The init did not complete: the bound passed or the exit began. The library the refresh wrote is whole (a refresh
            // writes both caches once, at the end of a pass), and the rest waits for the next boot.
            gate.record_boot(Legs::Owed);
            shell_eprintln!(
                "[shell] gog: the boot library init did not finish in {}s; the rest waits for the next boot",
                bound.as_secs()
            );
        }
    }
    // TS Block G (92.1-10): the queued playtime drain, after the init cleared a stranded lock.
    within(&token, bound, playtime::drain_when_online(&ctx, &host)).await;
    // TS Block H (92.1-10): the presence set when online, which arms the keep-alive; owed to the transition when offline.
    within(&token, bound, presence::set_when_online(&ctx, &host)).await;
    if ctx.launch.engine.is_online() {
        drop(start_online_transition(
            Arc::clone(&ctx),
            shutdown.clone(),
            host.clone(),
            gate,
            bound,
        ));
    }
    let Some(probe) = probe else {
        return;
    };
    tokio::select! {
        biased;
        _ = token.cancelled() => return,
        _ = tokio::time::sleep(sweep_delay) => {}
    }
    tokio::select! {
        biased;
        _ = token.cancelled() => {}
        done = tokio::time::timeout(bound, boot::mac_arch::sweep(&ctx, Some(&*probe))) => {
            match done {
                // Each title the sweep recorded as 32-bit offers the Windows version (92.1-11, D-17).
                Ok(applied) => hand_off_mac_arch(&ctx, gate.hand_offs(), &applied),
                Err(_) => shell_eprintln!(
                    "[shell] gog: the boot Mac arch sweep did not finish in {}s; the rest waits for the next boot",
                    bound.as_secs()
                ),
            }
        }
    }
}

/// The boot's claim on the gog runner log's rotation (92.1-11, 92-18 second owed line): the previous session's `gog.log` moves to
/// `gog.log.old` once per boot, before the init's first write, and the pass's `Games List` lands in the new file. The crate never
/// claims it (its writes are `rotate: false`), and the TS runner log writer that claimed it on its first write is gone, so the shell
/// does, as an entry-less batch: the log writer rotates on the batch and creates no file for it. Nothing is claimed when the stored
/// `disableLogs` is set (the TS writer was never created then), so a disabled log keeps its last file. The claim is a plain
/// submission through the context's sink: a frame the writer's queue loses is owed to the target's next batch by the writer itself.
fn claim_runner_log_rotation(ctx: &GogCtx) {
    if stored_disable_logs(ctx) {
        return;
    }
    ctx.launch.log_sink.submit(vec![gamelib_log::TargetBatch {
        target: LogTarget::Runner(LogRunner::Gog),
        rotate: true,
        entries: Vec::new(),
    }]);
}

/// Hands the boot's redistributables update (the download-queue element, when one is due) to the download queue. Nothing for none.
fn hand_off_redist(ctx: &GogCtx, redist: &RedistHandOff, element: Option<Value>) {
    hand_off_redist_over(ctx, redist, downloads_dispatch::handle, element);
}

/// [`hand_off_redist`] over a given source of the queue's handle.
fn hand_off_redist_over<'h>(
    ctx: &GogCtx,
    redist: &RedistHandOff,
    handle: impl FnOnce() -> Option<&'h DownloadsHandle>,
    element: Option<Value>,
) {
    if let Some(element) = element.filter(|element| !element.is_null()) {
        redist.give(ctx, handle, element);
    }
}

/// Hands each title the sweep recorded as 32-bit to the sidecar's Windows-reinstall offer (`{ appName }`); a 64-bit verdict needs
/// nothing from the TypeScript side.
fn hand_off_mac_arch(ctx: &GogCtx, hand_offs: &HandOffs, applied: &[(String, MacArchVerdict)]) {
    for (app_name, verdict) in applied {
        if *verdict == MacArchVerdict::Bits32 {
            hand_offs.send(ctx, MAC_ARCH_VERDICT_FRAME, json!({ "appName": app_name }));
        }
    }
}

/// Offers the Windows version of `app_name` for a native Mac build recorded as 32-bit, after a queued install's arch check
/// (93-15): the sweep's own `gogMacArchVerdict` hand-off, held for READY as the sweep's is. Nothing before the context is installed.
pub(crate) fn offer_windows_reinstall(app_name: &str) {
    if let Some(ctx) = gog_ctx() {
        offer_windows_reinstall_over(ctx, ONLINE_GATE.hand_offs(), app_name);
    }
}

fn offer_windows_reinstall_over(ctx: &GogCtx, hand_offs: &HandOffs, app_name: &str) {
    hand_off_mac_arch(
        ctx,
        hand_offs,
        &[(app_name.to_owned(), MacArchVerdict::Bits32)],
    );
}

/// The probe a context's boot task sweeps with: the real one on a Mac, none elsewhere (only a Mac has a native build to measure).
pub(crate) fn production_probe(platform: Platform) -> Option<Arc<dyn MacArchProbe>> {
    (platform == Platform::Mac)
        .then(|| Arc::new(GogShellMacArchProbe::new()) as Arc<dyn MacArchProbe>)
}

/// The boot work over the production seams: the process's runner host and [`production_probe`].
async fn boot(ctx: Arc<GogCtx>, shutdown: gamelib_core::shutdown::Shutdown) {
    let host = serde_json::from_value(launch_dispatch::runner_host()).unwrap_or_default();
    let probe = production_probe(ctx.platform);
    boot_with(
        ctx,
        shutdown,
        host,
        probe,
        SWEEP_DELAY,
        BOOT_INIT_TIMEOUT,
        &ONLINE_GATE,
    )
    .await;
}

/// Starts [`boot`] on the shell's async runtime and returns at once. The handle ends when the work does.
fn start_boot(
    ctx: Arc<GogCtx>,
    shutdown: gamelib_core::shutdown::Shutdown,
) -> tauri::async_runtime::JoinHandle<()> {
    tauri::async_runtime::spawn(boot(ctx, shutdown))
}

/// The generated decode of each channel's own arguments (the contract's strict zod tuples, read as the shell's `from_args`), by
/// op: a bad call is the fixed `<op>:bad-args` before anything else happens, never echoing what was sent. An op with no
/// generated decode here is not an arm and is refused the same way.
fn generated_decode(op: &str, args: &[Value]) -> Result<(), String> {
    match op {
        "gog_library_snapshot" => GogLibrarySnapshotArgs::from_args(args).map(|_| ()),
        "gog_install_info" => GogInstallInfoArgs::from_args(args).map(|_| ()),
        "gog_list_updateable" => GogListUpdateableArgs::from_args(args).map(|_| ()),
        "gog_extra_info" => GogExtraInfoArgs::from_args(args).map(|_| ()),
        "gog_launch_options" => GogLaunchOptionsArgs::from_args(args).map(|_| ()),
        "gog_refresh" => GogRefreshArgs::from_args(args).map(|_| ()),
        "gog_refresh_installed" => GogRefreshInstalledArgs::from_args(args).map(|_| ()),
        "gog_apply_mac_arch" => GogApplyMacArchArgs::from_args(args).map(|_| ()),
        "gog_change_pinned_status" => GogChangePinnedStatusArgs::from_args(args).map(|_| ()),
        "gog_executable" => GogExecutableArgs::from_args(args).map(|_| ()),
        "gog_product_api" => GogProductApiArgs::from_args(args).map(|_| ()),
        "gog_check_offline_installer" => GogCheckOfflineInstallerArgs::from_args(args).map(|_| ()),
        "gog_uninstall" => GogUninstallArgs::from_args(args).map(|_| ()),
        "gog_install" => GogInstallArgs::from_args(args).map(|_| ()),
        "gog_update" => GogUpdateArgs::from_args(args).map(|_| ()),
        "gog_move_install" => GogMoveInstallArgs::from_args(args).map(|_| ()),
        "gog_repair" => GogRepairArgs::from_args(args).map(|_| ()),
        "gog_import" => GogImportArgs::from_args(args).map(|_| ()),
        "gog_sync_saves" => GogSyncSavesArgs::from_args(args).map(|_| ()),
        "gog_redist_queue_element" => GogRedistQueueElementArgs::from_args(args).map(|_| ()),
        // 92.3-19: `gog_probe_session` has no `rustInvoke` channel (so no generated decode): the sign-in owner calls it in process
        // with no arguments, and anything else is the fixed text.
        "gog_probe_session" if args.is_empty() => Ok(()),
        "gog_clear_cache" => GogClearCacheArgs::from_args(args).map(|_| ()),
        "gog_presence_setting_changed" => {
            GogPresenceSettingChangedArgs::from_args(args).map(|_| ())
        }
        "gog_achievements" => GogAchievementsArgs::from_args(args).map(|_| ()),
        "gog_playtime_get" => GogPlaytimeGetArgs::from_args(args).map(|_| ()),
        _ => Err([op, ":bad-args"].concat()),
    }
}

/// The most arguments each op takes from the sidecar (the host is the shell's, appended after). The generated decode reads the
/// leading values and ignores a surplus, so a call with too many is refused here with the fixed text.
fn max_args(op: &str) -> usize {
    match op {
        "gog_install_info" | "gog_uninstall" | "gog_move_install" => 3,
        "gog_apply_mac_arch"
        | "gog_change_pinned_status"
        | "gog_product_api"
        | "gog_update"
        | "gog_import"
        | "gog_achievements" => 2,
        "gog_extra_info"
        | "gog_launch_options"
        | "gog_refresh"
        | "gog_executable"
        | "gog_check_offline_installer"
        | "gog_install"
        | "gog_repair"
        | "gog_sync_saves"
        | "gog_redist_queue_element"
        | "gog_clear_cache"
        | "gog_presence_setting_changed"
        | "gog_playtime_get" => 1,
        // `gog_library_snapshot`, `gog_list_updateable`, `gog_refresh_installed`, `gog_probe_session` and anything else: none.
        _ => 0,
    }
}

/// The ops that change the GOG library state, so queue a mirror frame when they do. Each replies only after the mirror writer has
/// handed its frames to the sidecar ([`wait_for_mirror_frames`]), so a reader that awaits one of these and then reads the mirror
/// sees the library after the op, never before it.
const LIBRARY_CHANGING_OPS: &[&str] = &[
    "gog_apply_mac_arch",
    "gog_change_pinned_status",
    "gog_clear_cache",
    "gog_import",
    "gog_install",
    "gog_move_install",
    "gog_refresh",
    "gog_refresh_installed",
    "gog_repair",
    "gog_uninstall",
    "gog_update",
];

/// The longest a reply waits for the mirror writer to go idle. The writer sends to the sidecar's stdin; a stalled pipe must not
/// withhold an op's own result, so past this the reply goes out and one fixed warning line says so.
const MIRROR_REPLY_BOUND: Duration = Duration::from_secs(2);

/// The one fixed line logged when [`MIRROR_REPLY_BOUND`] passes: no title, path or argument.
const MIRROR_WAIT_WARNING: &str = "gog library mirror: reply sent before the writer went idle";

/// Before a library-changing op replies, waits (bounded by [`MIRROR_REPLY_BOUND`]) until every frame queued so far is out, so the
/// frame reaches the sidecar ahead of the reply on the one ordered pipe. Reads and every other op do not wait.
pub(crate) fn wait_for_mirror_frames(ctx: &GogCtx, op: &str) {
    if !LIBRARY_CHANGING_OPS.contains(&op) {
        return;
    }
    if !gamelib_gog::mirror::wait_idle(ctx, MIRROR_REPLY_BOUND) {
        ctx.launch
            .log_sink
            .general(Prefix::Gog, Level::Warning, MIRROR_WAIT_WARNING);
    }
}

/// The global `disableLogs` setting as stored (the factory default, `false`, when nothing is stored): the `Games List` log's switch.
/// `gog_refresh` takes it from here, never from the sidecar (92-18 owed line, T-92.1-03).
fn stored_disable_logs(ctx: &GogCtx) -> bool {
    let facts = crate::legendary_dispatch::settings_facts(&|key| std::env::var(key).ok());
    engine_config::global_settings_merged(&ctx.launch.engine, &facts)
        .get("disableLogs")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// The argument list the crate is handed for `op`, from what the sidecar sent: `gog_refresh` gets `[{ disableLogs }]` from the
/// stored global setting (whatever the sidecar sent is dropped), and the runner host (the shell's own facts, T-88.1-14) is appended
/// after the sent arguments for the ops in the crate's `runner_host_ops`. A `gog_install_info` call with a left-out middle argument
/// reaches the crate with it as `null` (the wire's own spelling) or left out (the op accepts both); the host is always last.
fn prepare_call(
    ctx: &GogCtx,
    op: &str,
    args: &[Value],
    host: impl FnOnce() -> Value,
) -> Vec<Value> {
    let mut call = if op == "gog_refresh" {
        vec![json!({ "disableLogs": stored_disable_logs(ctx) })]
    } else {
        args.to_vec()
    };
    if gamelib_gog::runner_host_ops().contains(&op) {
        call.push(host());
    }
    call
}

/// The body of the GOG arms over a given context and host: `op` is the op the arm names (a string literal the parity test
/// holds equal to the arm's own name), `args` are what the sidecar sent. The generated decode and the arity run first, so a
/// bad call is the same fixed `<op>:bad-args` before and after the install, then `<op>:not-ready` without a context, then the
/// crate over [`prepare_call`]'s arguments. A library-changing op replies only after the mirror writer went idle (or the bound
/// passed). `host` is the shell's own facts, taken only once the context is there. These arms run on the dispatcher's worker thread
/// for this one request, never inside a runtime, so the crate's own `dispatch_sync` drives the op there.
pub(crate) fn rpc_gog_op_over(
    ctx: Option<&Arc<GogCtx>>,
    op: &'static str,
    args: &[Value],
    host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    generated_decode(op, args)?;
    if args.len() > max_args(op) {
        return Err([op, ":bad-args"].concat());
    }
    let ctx = ctx.ok_or_else(|| [op, ":not-ready"].concat())?;
    let call = prepare_call(ctx, op, args, host);
    let answer = gamelib_gog::dispatch_sync(op, &call, ctx);
    wait_for_mirror_frames(ctx, op);
    answer
}

/// The GOG `rustInvoke` arms: one shared body for every op the 92.1 router calls, each arm of the router naming its own op.
pub(crate) fn rpc_gog_op(op: &'static str, args: &[Value]) -> Result<Value, String> {
    rpc_gog_op_over(gog_ctx(), op, args, launch_dispatch::runner_host)
}

/// Sidecar READY (92.1-01, 92-18 owed line): queues one full mirror frame at the library's current `rev`, because every frame sent
/// before the sidecar existed was dropped. Does nothing without a context. Never blocks: the mirror's writer thread sends it,
/// through the context's `EngineUi` (the shell's `ShellEngineUi`, whose `send_to_sidecar` writes the sidecar's stdin). The crate's
/// writer logs `gog library mirror: full frame sent rev=<n> games=<n>` when it hands the frame over.
pub(crate) fn on_sidecar_ready_gog() {
    on_sidecar_ready_gog_over(gog_ctx());
}

/// [`on_sidecar_ready_gog`] over a given context.
pub(crate) fn on_sidecar_ready_gog_over(ctx: Option<&Arc<GogCtx>>) {
    drop(on_sidecar_ready_gog_with(ctx, ONLINE_GATE.hand_offs()));
}

/// [`on_sidecar_ready_gog_over`] over given hand-offs: the full mirror frame is queued, then the hand-off frames the boot produced
/// before READY go out, in order, once (92.1-11). They go from their own short-lived thread, never the caller's: READY arrives on the
/// sidecar's stdout reader thread, and a blocking write to the sidecar's stdin there could deadlock against a sidecar blocked writing
/// stdout. The thread first waits (bounded by [`MIRROR_REPLY_BOUND`]) for the mirror writer to hand the full frame over, so the
/// listeners find the library before an offer asks for a title. No `Registrant`, on purpose (rule 2 asks for one only for work the
/// exit must wait for): it sends at most [`MAX_HELD_HAND_OFFS`] one-way frames and ends on its own, and a frame lost at exit costs one
/// offer, never a state. It spawns no child. Answers the thread's handle, or `None` when nothing was held, there is
/// no context or the context has no UI.
fn on_sidecar_ready_gog_with(
    ctx: Option<&Arc<GogCtx>>,
    hand_offs: &HandOffs,
) -> Option<std::thread::JoinHandle<()>> {
    let ctx = ctx?;
    gamelib_gog::mirror::resend_full(ctx);
    let held = hand_offs.release();
    if held.is_empty() {
        return None;
    }
    let ui = ctx.launch.engine.ui.clone()?;
    let ctx = Arc::clone(ctx);
    std::thread::Builder::new()
        .name("gog-held-frames".to_string())
        .spawn(move || {
            gamelib_gog::mirror::wait_idle(&ctx, MIRROR_REPLY_BOUND);
            for (channel, args) in held {
                ui.send_to_sidecar(channel, vec![args]);
            }
        })
        .ok()
}

/// The `gog-presence` exit drain (92.1-11, D-17, 92-20 first owed line): the quit-time presence DELETE, which the TS quit teardown's
/// `deletePresence` used to run. It takes the bound `handle_exit` hands it (`ExitBudget::DEFAULT`'s drain budget) and adds no wait
/// of its own (Rust shutdown contract rule 3): the crate runs the delete under that bound, and a delete still running at it is
/// dropped, not joined. Answers `true` when it overran, so the drain holds itself open and the deadline line names `gog-presence`.
/// No context (before [`install`]) answers `false` at once. Runs on the drain's own thread, never inside a runtime.
pub(crate) fn presence_exit_drain(bound: Duration) -> bool {
    let host = serde_json::from_value(launch_dispatch::runner_host()).unwrap_or_default();
    presence_exit_drain_over(gog_ctx(), &host, bound)
}

/// [`presence_exit_drain`] over a given context and runner host.
fn presence_exit_drain_over(
    ctx: Option<&Arc<GogCtx>>,
    host: &gamelib_launch::runner::call_runner::RunnerHost,
    bound: Duration,
) -> bool {
    match ctx {
        Some(ctx) => gamelib_gog::quit_drain_sync(ctx, host, bound),
        None => false,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use gamelib_downloads::handle::{ActorEnds, QueueSnapshot};

    use std::sync::Mutex;
    use std::time::Instant;

    use gamelib_gog::stores::{store, GogStore};
    use gamelib_launch::runner::stream::LaunchLogSink;
    use gamelib_store::json::Json;
    use gamelib_testutil::FakeHome;

    use std::sync::atomic::{AtomicUsize, Ordering};

    use gamelib_gog::http::{Http, HttpFuture, Request, Response};
    use gamelib_gog::runner::GogRunner;
    use gamelib_gog::stores::{cache, GogCache};
    use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
    use gamelib_launch::runner::stream::OutputSink;

    use crate::legendary_dispatch::tests::{
        launch_over, launch_over_with, sidecar_recording_ui, sidecar_recording_ui_after, SeenFrames,
    };

    /// The ops whose app channel is native (the `gog` slice, `gog_native.rs`): they are in the crate's `ops`, and no `rustInvoke` arm
    /// reaches them. 92.1-04 names the first four; 92.1-09 adds the two Cyberpunk REDmod channels (`gog_native.rs`); 92.1-13 adds the
    /// sign-in pair, `authGOG`'s `gog_login` and `logoutGOG`'s `gog_logout`; 92.3-11 adds `getDefaultSavePath`'s `gog_default_save_paths`.
    /// 98.2-11 adds `gog_force_uninstall`: its channel is retired, and the launch hook calls the function in process.
    const NATIVE_ONLY_OPS: &[&str] = &[
        "gog_branch_password_get",
        "gog_branch_password_set",
        "gog_cyberpunk_mods",
        "gog_default_save_paths",
        "gog_force_uninstall",
        "gog_login",
        "gog_logout",
        "gog_set_cyberpunk_mod_config",
        "gog_linux_installer_languages",
        "gog_version",
    ];

    /// A context built without a window, over a fake home.
    pub(crate) fn bare_ctx(home: &FakeHome) -> Arc<GogCtx> {
        Arc::new(build_ctx(launch_over(home.root()), Platform::Linux))
    }

    fn host() -> Value {
        json!({ "env": { "GAMELIB_TEST": "1" }, "path": "/host/bin" })
    }

    #[test]
    fn gog_dispatch_library_snapshot_is_not_ready_before_install() {
        assert_eq!(
            rpc_gog_op_over(None, "gog_library_snapshot", &[], host).unwrap_err(),
            "gog_library_snapshot:not-ready"
        );
        // The process-wide context is unset in a unit test: the production entry answers the same.
        assert_eq!(
            rpc_gog_op("gog_library_snapshot", &[]).unwrap_err(),
            "gog_library_snapshot:not-ready"
        );
    }

    #[test]
    fn gog_dispatch_library_snapshot_answers_the_crates_snapshot_over_an_installed_context() {
        let home = FakeHome::new("gog-shell-snapshot-");
        let ctx = bare_ctx(&home);
        let answer = rpc_gog_op_over(Some(&ctx), "gog_library_snapshot", &[], || {
            panic!("gog_library_snapshot takes no runner host")
        })
        .unwrap();
        let mut keys: Vec<&str> = answer
            .as_object()
            .expect("the snapshot is an object")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, ["games", "installed", "missingInstallFolders", "rev"]);
        assert_eq!(answer, gamelib_gog::mirror::snapshot(&ctx).to_value());
    }

    #[test]
    fn gog_dispatch_bad_args_answer_the_fixed_text_before_and_after_install_and_never_echo() {
        let home = FakeHome::new("gog-shell-badargs-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-snapshot-argument-31";
        for ctx in [None, Some(&installed)] {
            for args in [
                vec![json!(secret)],
                vec![json!({ "x": secret })],
                vec![json!(1), json!(secret)],
            ] {
                let err = rpc_gog_op_over(ctx, "gog_library_snapshot", &args, host).unwrap_err();
                assert_eq!(err, "gog_library_snapshot:bad-args");
                assert!(!err.contains(secret), "the answer echoed the input");
            }
            // An op with no generated decode is not an arm: refused with the same fixed text.
            let err = rpc_gog_op_over(ctx, "gog_not_an_arm", &[json!(secret)], host).unwrap_err();
            assert_eq!(err, "gog_not_an_arm:bad-args");
            assert!(!err.contains(secret));
        }
    }

    /// What a context logged, as the message text only (the level and prefix are fixed by the call under test).
    #[derive(Default)]
    struct RecordingLogSink {
        lines: Mutex<Vec<String>>,
    }

    impl LaunchLogSink for RecordingLogSink {
        fn stamp(&self) -> (u64, i32) {
            (0, 0)
        }
        fn submit(&self, _batches: Vec<gamelib_log::TargetBatch>) {}
        fn general(&self, _prefix: Prefix, _level: Level, msg: &str) {
            self.lines.lock().unwrap().push(msg.to_string());
        }
    }

    /// A context over a fake home whose UI is the recording sidecar sink (`before` runs ahead of each frame: a slow or stalled
    /// pipe) and whose log sink is `sink`, with `installed.json` seeded with `apps` (so the first `gog_refresh_installed` gains
    /// them and queues one frame). Every record's install folder is the system temp folder, which an op that deletes must never
    /// be pointed at: [`mirror_ctx_with_records`] takes the records.
    fn mirror_ctx_with_installed(
        home: &FakeHome,
        seen: &SeenFrames,
        sink: &Arc<RecordingLogSink>,
        before: impl Fn() + Send + Sync + 'static,
        apps: &[&str],
    ) -> Arc<GogCtx> {
        let folder = std::env::temp_dir().to_string_lossy().into_owned();
        let records = apps
            .iter()
            .map(|app| installed_record(app, &folder))
            .collect();
        mirror_ctx_with_records(home, seen, sink, before, records)
    }

    /// One `installed.json` entry for `app` installed at `folder`.
    fn installed_record(app: &str, folder: &str) -> Value {
        json!({
            "appName": app,
            "install_path": folder,
            "executable": folder,
            "install_size": "1.00 GB",
            "is_dlc": false,
            "version": "1.0",
            "platform": "osx",
            "buildId": "1",
            "language": "en-US",
            "installedDLCs": [],
            "installedWithDLCs": false
        })
    }

    /// [`mirror_ctx_with_installed`] over given `installed.json` records.
    fn mirror_ctx_with_records(
        home: &FakeHome,
        seen: &SeenFrames,
        sink: &Arc<RecordingLogSink>,
        before: impl Fn() + Send + Sync + 'static,
        records: Vec<Value>,
    ) -> Arc<GogCtx> {
        let launch = Arc::try_unwrap(launch_over_with(
            home.root(),
            Some(sidecar_recording_ui_after(seen, before)),
        ))
        .ok()
        .expect("the launch context has one owner")
        .with_log_sink(sink.clone());
        let ctx = Arc::new(build_ctx(Arc::new(launch), Platform::Linux));
        store(&ctx, GogStore::Installed)
            .expect("the installed store")
            .set("installed", Json::from(Value::Array(records)))
            .expect("the write");
        ctx
    }

    fn gog_frames(seen: &SeenFrames) -> Vec<Value> {
        seen.lock()
            .unwrap()
            .iter()
            .filter(|(channel, _)| channel == "gogLibraryChanged")
            .filter_map(|(_, args)| args.first().cloned())
            .collect()
    }

    #[test]
    fn gog_dispatch_install_info_reaches_the_crate_with_the_host_last_and_a_left_out_argument_as_sent(
    ) {
        let home = FakeHome::new("gog-shell-install-info-");
        let ctx = bare_ctx(&home);
        let call = |args: &[Value]| prepare_call(&ctx, "gog_install_info", args, host);
        assert_eq!(
            call(&[json!("123"), Value::Null, Value::Null]),
            vec![json!("123"), Value::Null, Value::Null, host()]
        );
        assert_eq!(call(&[json!("123")]), vec![json!("123"), host()]);
        assert_eq!(
            call(&[json!("123"), json!("windows"), json!({ "branch": "beta" })]),
            vec![
                json!("123"),
                json!("windows"),
                json!({ "branch": "beta" }),
                host()
            ]
        );
        // The sent shapes the contract allows decode (the crate pads a left-out middle one); none of them is refused here.
        for args in [
            vec![json!("123")],
            vec![json!("123"), Value::Null],
            vec![json!("123"), Value::Null, Value::Null],
            vec![json!("123"), json!("osx"), json!({ "build": "1" })],
        ] {
            assert!(generated_decode("gog_install_info", &args).is_ok());
            assert!(args.len() <= max_args("gog_install_info"));
        }
    }

    #[test]
    fn gog_dispatch_only_the_crates_runner_host_ops_get_the_host_appended() {
        let home = FakeHome::new("gog-shell-host-ops-");
        let ctx = bare_ctx(&home);
        for op in gamelib_gog::runner_host_ops() {
            if !gamelib_gog::ops().contains(&op) || op == "gog_refresh" {
                continue;
            }
            let args: Vec<Value> = match op {
                "gog_install_info" | "gog_check_offline_installer" => vec![json!("123")],
                _ => vec![],
            };
            let call = prepare_call(&ctx, op, &args, host);
            assert_eq!(call.last(), Some(&host()), "{op}");
            assert_eq!(call.len(), args.len() + 1, "{op}");
        }
        for op in [
            "gog_library_snapshot",
            "gog_extra_info",
            "gog_launch_options",
            "gog_executable",
            "gog_product_api",
            "gog_refresh_installed",
            "gog_apply_mac_arch",
            "gog_change_pinned_status",
            "gog_redist_queue_element",
            "gog_clear_cache",
        ] {
            let args = [json!("123")];
            let call = prepare_call(&ctx, op, &args, || panic!("{op} takes no runner host"));
            assert_eq!(call, args.to_vec(), "{op}");
        }
    }

    /// Writes the stored global settings (`config.json` under the app folder) with `disableLogs` as given.
    fn store_disable_logs(home: &FakeHome, value: bool) {
        std::fs::write(
            home.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "disableLogs": value } }).to_string(),
        )
        .unwrap();
    }

    #[test]
    fn gog_dispatch_refresh_takes_disable_logs_from_the_stored_setting_never_from_the_sidecar() {
        // Nothing stored: the factory default, false, whatever the sidecar sent.
        let home = FakeHome::new("gog-shell-refresh-default-");
        let ctx = bare_ctx(&home);
        for sent in [
            vec![],
            vec![json!({})],
            vec![Value::Null],
            vec![json!({ "disableLogs": true })],
        ] {
            assert_eq!(
                prepare_call(&ctx, "gog_refresh", &sent, host),
                vec![json!({ "disableLogs": false }), host()]
            );
        }
        // Stored true: true, and a sidecar's false does not undo it.
        let home = FakeHome::new("gog-shell-refresh-stored-");
        store_disable_logs(&home, true);
        let ctx = bare_ctx(&home);
        for sent in [vec![json!({})], vec![json!({ "disableLogs": false })]] {
            assert_eq!(
                prepare_call(&ctx, "gog_refresh", &sent, host),
                vec![json!({ "disableLogs": true }), host()]
            );
        }
        // Stored false: false, and a sidecar's true does not set it.
        let home = FakeHome::new("gog-shell-refresh-stored-false-");
        store_disable_logs(&home, false);
        let ctx = bare_ctx(&home);
        assert_eq!(
            prepare_call(&ctx, "gog_refresh", &[json!({ "disableLogs": true })], host),
            vec![json!({ "disableLogs": false }), host()]
        );
    }

    #[test]
    fn gog_dispatch_every_channel_answers_the_fixed_bad_args_text_for_a_wrong_shape_and_never_echoes(
    ) {
        let home = FakeHome::new("gog-shell-badargs-all-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-argument-77c";
        let cases: Vec<(&'static str, Vec<Vec<Value>>)> = vec![
            (
                "gog_library_snapshot",
                vec![vec![json!(secret)], vec![json!({ "x": secret })]],
            ),
            ("gog_list_updateable", vec![vec![json!(secret)]]),
            ("gog_refresh_installed", vec![vec![json!(secret)]]),
            (
                "gog_install_info",
                vec![
                    vec![],
                    vec![json!(1)],
                    vec![json!("1"), json!(1)],
                    vec![json!("1"), Value::Null, json!(secret)],
                    vec![json!("1"), Value::Null, Value::Null, json!(secret)],
                ],
            ),
            (
                "gog_refresh",
                vec![
                    vec![json!(1)],
                    vec![json!({ "disableLogs": secret })],
                    vec![json!({}), json!(secret)],
                ],
            ),
            (
                "gog_apply_mac_arch",
                vec![
                    vec![json!("1")],
                    vec![json!("1"), json!(5)],
                    vec![json!("1"), json!("32"), json!(secret)],
                ],
            ),
            (
                "gog_change_pinned_status",
                vec![
                    vec![json!("1")],
                    vec![json!("1"), json!(secret)],
                    vec![json!("1"), json!(true), json!(secret)],
                ],
            ),
            (
                "gog_product_api",
                vec![
                    vec![json!("1")],
                    vec![json!("1"), json!(secret)],
                    vec![json!("1"), json!([1])],
                    vec![json!("1"), json!([]), json!(secret)],
                ],
            ),
        ];
        // The census is the shell's since 92.3-13, so the generated decode reads only `protectedRoots` of the removal object.
        let secret_census = json!({ "protectedRoots": secret });
        let install = json!({ "appName": "1", "path": "/p", "platformToInstall": "Windows" });
        let cases: Vec<(&'static str, Vec<Vec<Value>>)> = {
            let mut cases = cases;
            cases.push((
                "gog_uninstall",
                vec![
                    vec![],
                    vec![json!("1")],
                    vec![json!("1"), json!({})],
                    vec![json!("1"), json!({}), secret_census.clone()],
                    vec![json!(1), json!({}), json!({ "knownInstalls": null })],
                    vec![
                        json!("1"),
                        json!({}),
                        json!({ "knownInstalls": null }),
                        json!(secret),
                    ],
                ],
            ));
            cases.push((
                "gog_install",
                vec![
                    vec![],
                    vec![json!(1)],
                    vec![json!("1")],
                    vec![json!({ "appName": "1", "path": "/p" })],
                    vec![json!({ "appName": 1, "path": "/p", "platformToInstall": "Windows" })],
                    vec![install.clone(), json!(secret)],
                ],
            ));
            cases.push((
                "gog_update",
                vec![
                    vec![],
                    vec![json!(1)],
                    vec![json!("1"), json!(5)],
                    vec![json!("1"), Value::Null, json!(secret)],
                ],
            ));
            cases.push((
                "gog_move_install",
                vec![
                    vec![json!("1")],
                    vec![json!("1"), json!("/p")],
                    vec![json!("1"), json!(1), json!({ "knownInstalls": null })],
                    vec![json!("1"), json!("/p"), secret_census],
                    vec![
                        json!("1"),
                        json!("/p"),
                        json!({ "knownInstalls": null }),
                        json!(secret),
                    ],
                ],
            ));
            cases.push((
                "gog_import",
                vec![
                    vec![json!("1")],
                    vec![json!("1"), json!(1)],
                    vec![json!("1"), json!("/p"), json!(secret)],
                ],
            ));
            cases.push((
                "gog_sync_saves",
                vec![
                    vec![],
                    vec![json!({ "appName": "1", "arg": "--accept-path" })],
                    vec![json!({ "appName": "1", "arg": secret })],
                    vec![json!({ "appName": "1", "arg": "--skip-upload", "locations": secret })],
                    vec![
                        json!({ "appName": "1", "arg": "--skip-upload" }),
                        json!(secret),
                    ],
                ],
            ));
            cases.push((
                "gog_redist_queue_element",
                vec![
                    vec![],
                    vec![json!(1)],
                    vec![json!({})],
                    vec![json!({ "gameInfo": {}, "queuedAppNames": secret })],
                    vec![json!({ "gameInfo": {} }), json!(secret)],
                ],
            ));
            cases.push((
                "gog_probe_session",
                vec![vec![json!(secret)], vec![json!({ "x": secret })]],
            ));
            cases.push((
                "gog_clear_cache",
                vec![
                    vec![],
                    vec![json!(1)],
                    vec![json!({ "keepInstalled": secret })],
                    vec![json!({}), json!(secret)],
                ],
            ));
            cases.push((
                "gog_presence_setting_changed",
                vec![
                    vec![],
                    vec![json!(1)],
                    vec![json!(secret)],
                    vec![json!(true), json!(secret)],
                ],
            ));
            cases.push((
                "gog_achievements",
                vec![
                    vec![],
                    vec![json!(1)],
                    vec![json!("1"), json!(5)],
                    vec![json!("1"), json!("en"), json!(secret)],
                ],
            ));
            cases.push((
                "gog_achievements_clear",
                vec![
                    vec![json!(1)],
                    vec![json!({ "x": secret })],
                    vec![json!("1"), json!(secret)],
                ],
            ));
            cases.push((
                "gog_playtime_get",
                vec![vec![], vec![json!(1)], vec![json!("1"), json!(secret)]],
            ));
            cases
        };
        let one_string_ops = [
            "gog_extra_info",
            "gog_launch_options",
            "gog_executable",
            "gog_check_offline_installer",
            "gog_repair",
        ];
        let mut all: Vec<(&'static str, Vec<Vec<Value>>)> = cases;
        for op in one_string_ops {
            all.push((
                op,
                vec![
                    vec![],
                    vec![json!(1)],
                    vec![json!({ "x": secret })],
                    vec![json!("1"), json!(secret)],
                ],
            ));
        }
        // Every channel the crate lists as an app op is covered by a case, but the ops whose channel is native (92.1-04: the `gog` slice's
        // `gog_native.rs` answers them, validated by its own handlers and the manifest vectors) have no `rustInvoke` arm here.
        let mut covered: Vec<&str> = all.iter().map(|(op, _)| *op).collect();
        covered.sort_unstable();
        let rust_invoke_ops: Vec<&str> = gamelib_gog::ops()
            .into_iter()
            .filter(|op| !NATIVE_ONLY_OPS.contains(op))
            .collect();
        assert_eq!(covered, rust_invoke_ops);
        for op in NATIVE_ONLY_OPS {
            assert!(gamelib_gog::ops().contains(op), "{op}");
            assert!(generated_decode(op, &[]).is_err(), "{op} has a decode");
        }
        for (op, shapes) in &all {
            for args in shapes {
                for ctx in [None, Some(&installed)] {
                    let err = rpc_gog_op_over(ctx, op, args, host).unwrap_err();
                    assert_eq!(err, format!("{op}:bad-args"), "{op} {args:?}");
                    assert!(!err.contains(secret), "{op}: the answer echoed the input");
                }
            }
        }
    }

    /// `gog_uninstall`'s three arguments as the TS facade sends them: the app, the remove flags and the census (`null` is a census that
    /// could not be read).
    fn uninstall_args(app: &str, removal: Value) -> Vec<Value> {
        vec![json!(app), json!({ "shouldRemovePrefix": false }), removal]
    }

    #[test]
    fn gog_dispatch_uninstall_reaches_the_crate_with_the_host_appended_and_the_census_as_sent() {
        let home = FakeHome::new("gog-shell-uninstall-route-");
        let ctx = bare_ctx(&home);
        let sent = uninstall_args("123", json!({ "knownInstalls": null }));
        // The shell appends the runner host after the three sent arguments.
        let call = prepare_call(&ctx, "gog_uninstall", &sent, host);
        assert_eq!(call.len(), 4);
        assert_eq!(&call[..3], &sent[..]);
        assert_eq!(call[3], host());
        // The three sent shapes the contract allows decode, and none is refused by the arity.
        for removal in [
            json!({ "knownInstalls": null }),
            json!({ "knownInstalls": [] }),
            json!({
                "knownInstalls": [{ "key": "legendary/a", "path": "/games/a" }],
                "protectedRoots": ["/games"],
                "knownTitles": { "legendary/a": "A" }
            }),
        ] {
            let args = uninstall_args("123", removal);
            assert!(generated_decode("gog_uninstall", &args).is_ok());
            assert!(args.len() <= max_args("gog_uninstall"));
        }
        // Over an installed context the call is the crate's: an app that is not installed is its own fixed `failed`, which is
        // neither the shell's `bad-args` nor `not-ready`.
        assert_eq!(
            rpc_gog_op_over(Some(&ctx), "gog_uninstall", &sent, host).unwrap_err(),
            "gog_uninstall:failed"
        );
        assert_eq!(
            rpc_gog_op_over(None, "gog_uninstall", &sent, host).unwrap_err(),
            "gog_uninstall:not-ready"
        );
    }

    #[test]
    fn gog_dispatch_uninstall_refuses_an_extra_member_in_any_object_and_never_echoes_it() {
        let home = FakeHome::new("gog-shell-uninstall-strict-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-uninstall-member-9d";
        let census = || json!({ "knownInstalls": null });
        // The generated decode reads the shape and the types; the crate, behind it, refuses a member that is not in the contract
        // (`deny_unknown_fields`). So a wrong type or a missing census is refused before the install too, and an extra member by
        // the crate, once the context is there.
        let wrong_shape: Vec<Vec<Value>> = vec![
            uninstall_args("123", json!({ "protectedRoots": secret })),
            // Too few and too many arguments.
            vec![json!("123"), json!({})],
            vec![json!("123"), json!({}), census(), json!(secret)],
            vec![json!(secret), json!({ "shouldRemovePrefix": 1 }), census()],
        ];
        let extra_member: Vec<Vec<Value>> = vec![
            // A census member of a wrong type: the generated decode no longer names it, so the crate refuses it.
            uninstall_args("123", json!({ "knownInstalls": secret })),
            uninstall_args("123", json!({ "knownInstalls": null, "extra": secret })),
            uninstall_args(
                "123",
                json!({ "knownInstalls": [{ "key": "k", "path": "/p", "extra": secret }] }),
            ),
            vec![json!("123"), json!({ "extra": secret }), census()],
            uninstall_args(
                "123",
                json!({ "knownInstalls": null, "knownTitles": [secret] }),
            ),
        ];
        for (args, contexts) in wrong_shape
            .iter()
            .map(|args| (args, vec![None, Some(&installed)]))
            .chain(
                extra_member
                    .iter()
                    .map(|args| (args, vec![Some(&installed)])),
            )
        {
            for ctx in contexts {
                let err = rpc_gog_op_over(ctx, "gog_uninstall", args, host).unwrap_err();
                assert_eq!(err, "gog_uninstall:bad-args", "{args:?}");
                assert!(!err.contains(secret), "the answer echoed the input");
            }
        }
    }

    /// An uninstall that deletes an install folder replies only after the library frame it queued is out (`gog_uninstall` is a
    /// library-changing op). The folder is under the fake home, never a shared one.
    #[test]
    fn gog_dispatch_uninstall_replies_after_the_installed_list_frame_was_handed_to_the_ui() {
        let home = FakeHome::new("gog-shell-uninstall-order-");
        let folder = home.root().join("Games").join("Uninstall Me");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("data.bin"), b"x").unwrap();
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = mirror_ctx_with_records(
            &home,
            &seen,
            &sink,
            || std::thread::sleep(Duration::from_millis(100)),
            vec![installed_record("1000000009", &folder.to_string_lossy())],
        );
        // The installed map holds the game (and that first frame is out) before the uninstall removes it.
        gamelib_gog::library::overlay::refresh_installed(&ctx);
        assert!(gamelib_gog::mirror::wait_idle(&ctx, Duration::from_secs(5)));
        let before = gog_frames(&seen).len();
        let args = uninstall_args("1000000009", json!({ "knownInstalls": [] }));
        let answer = rpc_gog_op_over(Some(&ctx), "gog_uninstall", &args, host).unwrap();
        assert!(
            answer.get("refused").is_none() && answer.get("failed").is_none(),
            "the uninstall ran: {answer:?}"
        );
        assert!(!folder.exists(), "the install folder was deleted");
        let frames = gog_frames(&seen);
        assert!(
            frames.len() > before,
            "the frame was out before the reply: {frames:?}"
        );
        assert!(LIBRARY_CHANGING_OPS.contains(&"gog_uninstall"));
    }

    /// The crate's strict decode of an install: a member the contract does not name (`sdlList`, `dependencies`, `unattended`) is the
    /// fixed `gog_install:bad-args`, never an install that quietly ignores it (92-21).
    #[test]
    fn gog_dispatch_install_refuses_sdl_list_dependencies_and_unattended_and_never_echoes_them() {
        let home = FakeHome::new("gog-shell-install-strict-");
        let installed = bare_ctx(&home);
        let secret = "SECRET-install-member-4e";
        let base =
            || json!({ "appName": "1000000001", "path": "/games", "platformToInstall": "Windows" });
        for member in ["sdlList", "dependencies", "unattended", "password"] {
            let mut object = base();
            object[member] = json!(secret);
            let err =
                rpc_gog_op_over(Some(&installed), "gog_install", &[object], host).unwrap_err();
            assert_eq!(err, "gog_install:bad-args", "{member}");
            assert!(!err.contains(secret));
        }
        // The same members in an update's overwrites (its `dependencies` is the `gog-redist` entry's own and decodes).
        for member in ["sdlList", "unattended", "password"] {
            let err = rpc_gog_op_over(
                Some(&installed),
                "gog_update",
                &[json!("1000000001"), json!({ member: secret })],
                host,
            )
            .unwrap_err();
            assert_eq!(err, "gog_update:bad-args", "{member}");
            assert!(!err.contains(secret));
        }
        // A plain install decodes: the sent shape reaches the crate's decoder with the host after it.
        let call = prepare_call(&installed, "gog_install", &[base()], host);
        assert_eq!(call, vec![base(), host()]);
        assert!(gamelib_gog::game::decode_install("gog_install", &call).is_ok());
    }

    /// `gog_update` is `[appName, overwrites | null, host]`, the overwrites may be left out: both sent shapes reach the crate's decoder.
    #[test]
    fn gog_dispatch_update_with_the_overwrites_null_or_left_out_both_reach_the_crate() {
        let home = FakeHome::new("gog-shell-update-shapes-");
        let ctx = bare_ctx(&home);
        for sent in [
            vec![json!("123")],
            vec![json!("123"), Value::Null],
            vec![json!("123"), json!({ "build": "9", "dlcs": ["a"] })],
            vec![json!("gog-redist"), json!({ "dependencies": ["vcredist"] })],
        ] {
            assert!(generated_decode("gog_update", &sent).is_ok(), "{sent:?}");
            assert!(sent.len() <= max_args("gog_update"));
            let call = prepare_call(&ctx, "gog_update", &sent, host);
            assert_eq!(call.last(), Some(&host()));
            let (app, overwrites, _) = gamelib_gog::game::decode_update("gog_update", &call)
                .unwrap_or_else(|e| panic!("{sent:?} -> {e}"));
            assert_eq!(app, sent[0].as_str().unwrap());
            assert_eq!(
                overwrites.is_some(),
                sent.get(1).is_some_and(|o| !o.is_null())
            );
        }
    }

    /// `gog_sync_saves` with `locations: null` (or left out) is the TS `undefined`: the crate decodes both as no locations, and a list
    /// stays a list.
    #[test]
    fn gog_dispatch_sync_saves_locations_null_reaches_the_crate_as_undefined() {
        let home = FakeHome::new("gog-shell-sync-locations-");
        let ctx = bare_ctx(&home);
        let sent = |locations: Option<Value>| {
            let mut object = json!({ "appName": "1000000001", "arg": "--skip-upload" });
            if let Some(locations) = locations {
                object["locations"] = locations;
            }
            vec![object]
        };
        for (locations, expect_some) in [
            (None, false),
            (Some(Value::Null), false),
            (Some(json!([{ "name": "Saves", "location": "/s" }])), true),
        ] {
            let args = sent(locations);
            assert!(generated_decode("gog_sync_saves", &args).is_ok());
            let call = prepare_call(&ctx, "gog_sync_saves", &args, host);
            let (decoded, _) = gamelib_gog::saves::decode_sync("gog_sync_saves", &call).unwrap();
            assert_eq!(decoded.locations.is_some(), expect_some);
        }
        // The direction word is one of the four, here and in the crate.
        let args = vec![json!({ "appName": "1", "arg": "--accept-path" })];
        assert_eq!(
            rpc_gog_op_over(Some(&ctx), "gog_sync_saves", &args, host).unwrap_err(),
            "gog_sync_saves:bad-args"
        );
    }

    /// Install, update, move, repair, import and force-uninstall change the installed list, so each replies only after the mirror writer
    /// went idle; the reads and the save and probe ops do not wait.
    #[test]
    fn gog_dispatch_the_write_ops_are_library_changing_and_the_save_and_probe_ops_are_not() {
        for op in [
            "gog_install",
            "gog_update",
            "gog_move_install",
            "gog_repair",
            "gog_import",
            "gog_uninstall",
        ] {
            assert!(LIBRARY_CHANGING_OPS.contains(&op), "{op}");
        }
        for op in [
            "gog_sync_saves",
            "gog_redist_queue_element",
            "gog_probe_session",
        ] {
            assert!(!LIBRARY_CHANGING_OPS.contains(&op), "{op}");
        }
    }

    /// `gog_clear_cache` reaches the crate over an installed context: the four caches are emptied, the answer is `null`, a member the
    /// contract does not name is the crate's fixed `bad-args`, and it replies after the mirror writer went idle (it is library-changing).
    #[test]
    fn gog_dispatch_clear_cache_empties_the_caches_answers_null_and_refuses_an_extra_member() {
        use gamelib_gog::stores::{cache, GogCache};
        let home = FakeHome::new("gog-shell-clear-cache-");
        let ctx = bare_ctx(&home);
        for which in [
            GogCache::ApiInfo,
            GogCache::InstallInfo,
            GogCache::Achievements,
        ] {
            cache(&ctx, which)
                .unwrap()
                .set("k", Json::from(json!(1)))
                .unwrap();
        }
        let no_host = || panic!("gog_clear_cache takes no runner host");
        let args = [json!({ "keepInstalled": false })];
        assert_eq!(
            rpc_gog_op_over(Some(&ctx), "gog_clear_cache", &args, no_host).unwrap(),
            Value::Null
        );
        for which in [
            GogCache::ApiInfo,
            GogCache::InstallInfo,
            GogCache::Achievements,
        ] {
            assert!(
                cache(&ctx, which).unwrap().entries().is_empty(),
                "{which:?}"
            );
        }
        let secret = "SECRET-clear-cache-member-2b";
        let err = rpc_gog_op_over(
            Some(&ctx),
            "gog_clear_cache",
            &[json!({ "extra": secret })],
            no_host,
        )
        .unwrap_err();
        assert_eq!(err, "gog_clear_cache:bad-args");
        assert!(!err.contains(secret));
        assert!(LIBRARY_CHANGING_OPS.contains(&"gog_clear_cache"));
    }

    /// The presence, achievements and playtime channels: the optional arguments (`lang`, `appName`) may be left out or `null`, and the
    /// shell appends the host to the three ops that take one and to no other.
    #[test]
    fn gog_dispatch_achievements_presence_and_playtime_take_their_optional_arguments_and_the_host()
    {
        let home = FakeHome::new("gog-shell-presence-ops-");
        let ctx = bare_ctx(&home);
        for sent in [
            vec![json!("123")],
            vec![json!("123"), Value::Null],
            vec![json!("123"), json!("en-US")],
        ] {
            assert!(
                generated_decode("gog_achievements", &sent).is_ok(),
                "{sent:?}"
            );
            assert!(sent.len() <= max_args("gog_achievements"));
            let call = prepare_call(&ctx, "gog_achievements", &sent, host);
            assert_eq!(&call[..sent.len()], &sent[..]);
            assert_eq!(call.last(), Some(&host()));
        }
        let call = prepare_call(&ctx, "gog_presence_setting_changed", &[json!(true)], host);
        assert_eq!(call, vec![json!(true), host()]);
        let call = prepare_call(&ctx, "gog_playtime_get", &[json!("123")], host);
        assert_eq!(call, vec![json!("123"), host()]);
    }

    /// A library-changing op replies only after its frame is out. The sidecar sink is slow (100 ms a frame), so a reply that did not
    /// wait would find the recording empty; the test never calls `wait_idle` itself.
    #[test]
    fn gog_dispatch_a_library_changing_op_replies_after_its_frame_was_handed_to_the_ui() {
        let home = FakeHome::new("gog-shell-reply-order-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = mirror_ctx_with_installed(
            &home,
            &seen,
            &sink,
            || std::thread::sleep(Duration::from_millis(100)),
            &["1000000001"],
        );
        let answer = rpc_gog_op_over(Some(&ctx), "gog_refresh_installed", &[], || {
            panic!("gog_refresh_installed takes no runner host")
        })
        .unwrap();
        assert_eq!(answer, Value::Null);
        let frames = gog_frames(&seen);
        assert_eq!(
            frames.len(),
            1,
            "the frame was out before the reply: {frames:?}"
        );
        assert_eq!(frames[0]["rev"], json!(1));
        assert!(sink.lines.lock().unwrap().is_empty(), "nothing was logged");
    }

    /// A read op does not wait: a writer held busy by the UI (a pipe that stalled) does not delay `gog_launch_options`.
    #[test]
    fn gog_dispatch_a_read_op_does_not_wait_for_the_mirror_writer() {
        let home = FakeHome::new("gog-shell-read-nowait-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let held = Arc::clone(&gate);
        let ctx = mirror_ctx_with_installed(
            &home,
            &seen,
            &sink,
            move || {
                let mut open = held.0.lock().unwrap();
                while !*open {
                    open = held.1.wait(open).unwrap();
                }
            },
            &["1000000001"],
        );
        // The write queues a frame and the writer blocks inside the sink on it.
        gamelib_gog::library::overlay::refresh_installed(&ctx);
        let started = Instant::now();
        let _ = rpc_gog_op_over(
            Some(&ctx),
            "gog_launch_options",
            &[json!("1000000001")],
            || panic!("gog_launch_options takes no runner host"),
        );
        let waited = started.elapsed();
        assert!(
            !gamelib_gog::mirror::wait_idle(&ctx, Duration::from_millis(10)),
            "the writer is still held, so the read really ran against a busy writer"
        );
        // Let the writer finish before the context goes away.
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        assert!(gamelib_gog::mirror::wait_idle(&ctx, Duration::from_secs(5)));
        assert!(
            waited < MIRROR_REPLY_BOUND / 2,
            "a read waited {waited:?} for the writer"
        );
    }

    /// A writer that never goes idle does not withhold the op's own answer: the reply goes out after [`MIRROR_REPLY_BOUND`], with
    /// one fixed line in the log.
    #[test]
    fn gog_dispatch_a_stalled_writer_delays_the_reply_by_the_bound_and_logs_one_fixed_line() {
        let home = FakeHome::new("gog-shell-stalled-writer-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let gate = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let held = Arc::clone(&gate);
        let ctx = mirror_ctx_with_installed(
            &home,
            &seen,
            &sink,
            move || {
                let mut open = held.0.lock().unwrap();
                while !*open {
                    open = held.1.wait(open).unwrap();
                }
            },
            &["1000000001"],
        );
        let started = Instant::now();
        let answer = rpc_gog_op_over(Some(&ctx), "gog_refresh_installed", &[], || {
            panic!("gog_refresh_installed takes no runner host")
        });
        let waited = started.elapsed();
        *gate.0.lock().unwrap() = true;
        gate.1.notify_all();
        assert!(gamelib_gog::mirror::wait_idle(&ctx, Duration::from_secs(5)));
        assert!(
            answer.is_ok(),
            "the op's own result is never withheld: {answer:?}"
        );
        assert!(waited >= MIRROR_REPLY_BOUND, "waited only {waited:?}");
        assert!(waited < MIRROR_REPLY_BOUND * 3, "waited {waited:?}");
        assert_eq!(
            *sink.lines.lock().unwrap(),
            vec![MIRROR_WAIT_WARNING.to_string()]
        );
    }

    /// READY asks for the whole picture again: exactly one `gogLibraryChanged` frame at the library's current `rev`, not one per
    /// entry, through the context's real sidecar sink (a headless context only bumps `rev`).
    #[test]
    fn gog_dispatch_sidecar_ready_resends_one_full_mirror_frame_through_the_contexts_ui() {
        let home = FakeHome::new("gog-shell-ready-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let ctx =
            mirror_ctx_with_installed(&home, &seen, &sink, || {}, &["1000000001", "1000000002"]);
        // Before the sidecar existed a library write sent a frame that went nowhere.
        gamelib_gog::library::overlay::refresh_installed(&ctx);
        assert!(gamelib_gog::mirror::wait_idle(&ctx, Duration::from_secs(5)));
        let before = gog_frames(&seen).len();

        on_sidecar_ready_gog_over(Some(&ctx));
        assert!(gamelib_gog::mirror::wait_idle(&ctx, Duration::from_secs(5)));
        let frames = gog_frames(&seen);
        assert_eq!(frames.len(), before + 1, "one frame, not one per entry");
        let frame = frames.last().unwrap();
        assert_eq!(frame["full"], json!(true));
        assert_eq!(frame["games"], json!([]));
        assert_eq!(frame["installed"].as_array().unwrap().len(), 2);
        assert_eq!(
            frame["rev"],
            gamelib_gog::mirror::snapshot(&ctx).to_value()["rev"],
            "a full frame at the library's current rev"
        );
        // The crate's writer logs the counts of the full frame it handed over.
        assert!(
            sink.lines
                .lock()
                .unwrap()
                .iter()
                .any(|line| line.starts_with(gamelib_gog::mirror::FULL_FRAME_LOG)),
            "the full frame line was not logged"
        );
    }

    /// A READY before `install` (no context): nothing to resend and nothing to panic over.
    #[test]
    fn gog_dispatch_sidecar_ready_with_no_context_sends_nothing() {
        on_sidecar_ready_gog_over(None);
        // The process-wide context is unset in a unit test, so the production entry is the same no-op.
        on_sidecar_ready_gog();
        assert!(gog_ctx().is_none());
    }

    /// The UI behind the mirror must be a real `send_to_sidecar`, because a headless context only bumps `rev`: the shell's UI writes the
    /// sidecar's stdin, and the reader thread calls the READY resend. A test cannot spawn the sidecar, so the call sites are pinned in
    /// the source.
    #[test]
    fn gog_dispatch_the_ready_line_resends_and_run_setup_installs_the_context() {
        let sidecar = include_str!("sidecar.rs");
        assert!(sidecar.contains("crate::gog_dispatch::on_sidecar_ready_gog();"));
        let main = include_str!("main.rs");
        assert!(main.contains("gog_dispatch::install(app.handle());"));
        let engine = include_str!("engine_dispatch.rs");
        assert!(engine.contains("sidecar: Box::new(send_frame_to_sidecar),"));
        let production = production_source();
        assert!(production.contains("gamelib_gog::mirror::resend_full(ctx)"));
    }

    #[test]
    fn gog_dispatch_install_builds_over_the_launch_context_and_logs_nothing() {
        let source = production_source();
        // The install is built over the launch context (the TS abort registry's forward ends the run through it) and waits
        // for it: no launch context, no GOG one.
        assert!(source.contains("launch_dispatch::launch_ctx()"));
        assert!(source.contains("Arc::clone(launch)"));
        assert!(source.contains("humble_login::ShellLoginWindow::new(app.clone())"));
        // T-28-04: no argument, path, token or app name is formatted into a log line or an answer.
        assert!(!source.contains("format!("));
        assert!(!source.contains("shell_log"));
        // The arm appends the shell's runner host, never one the sidecar sent.
        assert!(source.contains("launch_dispatch::runner_host"));
        assert!(source.contains("GogLibrarySnapshotArgs::from_args(args)"));
        // `gog_refresh`'s `disableLogs` is the stored global setting's, and the library-changing ops wait for the mirror writer.
        assert!(source.contains("\"disableLogs\": stored_disable_logs(ctx)"));
        assert!(source.contains("LIBRARY_CHANGING_OPS.contains(&op)"));
    }

    // ---------------------------------------------------------------------------------------------------------
    // The boot task (92.1-08, D-17)
    // ---------------------------------------------------------------------------------------------------------

    /// How long a test waits for a thing that should take milliseconds.
    const LIMIT: Duration = Duration::from_secs(30);

    /// A runner for a boot test: the `gogdl auth` run answers a token object, every other run fails (no gogdl runs in a unit test).
    #[derive(Default)]
    struct BootRunner {
        runs: AtomicUsize,
    }

    impl GogRunner for BootRunner {
        fn run<'a>(
            &'a self,
            args: RunnerCallArgs,
            _host: &'a RunnerHost,
            _sink: Arc<dyn OutputSink>,
        ) -> SeamFuture<'a, ExecResult> {
            Box::pin(async move {
                self.runs.fetch_add(1, Ordering::SeqCst);
                let auth = args.command_parts.get(2).map(String::as_str) == Some("auth");
                ExecResult {
                    stdout: if auth {
                        r#"{"access_token":"tok","user_id":"4242","expires_in":3600}"#.to_string()
                    } else {
                        String::new()
                    },
                    stderr: String::new(),
                    full_command: String::new(),
                    error: (!auth).then(|| "no gogdl in a unit test".to_string()),
                    abort: None,
                }
            })
        }
    }

    /// GOG as far as a boot refresh asks: a two-game galaxy listing and a gamesdb answer per game; every other URL is a 404. With
    /// `stall` set, no request ever answers (a refresh that cannot end).
    struct BootHttp {
        stall: bool,
        arrived: AtomicUsize,
        /// The URL of each request, in arrival order.
        urls: Mutex<Vec<String>>,
    }

    impl BootHttp {
        fn new(stall: bool) -> Arc<BootHttp> {
            Arc::new(BootHttp {
                stall,
                arrived: AtomicUsize::new(0),
                urls: Mutex::new(Vec::new()),
            })
        }

        /// How many requests went to the presence host.
        fn presence_requests(&self) -> usize {
            self.urls
                .lock()
                .unwrap()
                .iter()
                .filter(|url| url.contains("presence.gog.com"))
                .count()
        }

        fn answer(status: u16, body: Value) -> Result<Response, gamelib_gog::http::HttpError> {
            Ok(Response {
                status,
                headers: vec![("etag".to_string(), "W/\"e\"".to_string())],
                body: serde_json::to_vec(&body).unwrap(),
            })
        }
    }

    impl Http for BootHttp {
        fn send(&self, request: Request) -> HttpFuture<'_> {
            Box::pin(async move {
                self.arrived.fetch_add(1, Ordering::SeqCst);
                self.urls.lock().unwrap().push(request.url.clone());
                if self.stall {
                    return std::future::pending().await;
                }
                if request.url.contains("galaxy-library") {
                    return BootHttp::answer(
                        200,
                        json!({ "items": [
                            { "platform_id": "gog", "external_id": "1000000001", "certificate": "c" },
                            { "platform_id": "gog", "external_id": "1000000002", "certificate": "c" },
                        ] }),
                    );
                }
                for (id, title) in [("1000000001", "Alpha"), ("1000000002", "Beta")] {
                    if request.url.contains(id) {
                        return BootHttp::answer(
                            200,
                            json!({
                                "id": format!("r{id}"), "type": "game", "external_id": id,
                                "game": { "visible_in_library": true, "developers": [{ "name": "Dev" }],
                                          "genres": [{ "name": { "*": "Indie" } }], "title": { "*": title } },
                                "title": { "*": title }, "summary": { "*": "s" },
                                "supported_operating_systems": []
                            }),
                        );
                    }
                }
                BootHttp::answer(404, json!({}))
            })
        }
    }

    /// A boot context over a fake home: the stub runner and HTTP, the recording sidecar UI when `seen` is given, `records` seeded
    /// into `installed.json`, and the signed-in flag when `signed_in`.
    fn boot_ctx(
        home: &FakeHome,
        seen: Option<&SeenFrames>,
        platform: Platform,
        http: Arc<BootHttp>,
        records: Vec<Value>,
        signed_in: bool,
    ) -> (Arc<GogCtx>, Arc<BootRunner>) {
        // The gogdl binary the runner is asked for: the alternative-binary setting names one, so no bundled binary is looked for.
        std::fs::write(
            home.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altGogdlBin": "/opt/gogdl/gogdl" } })
                .to_string(),
        )
        .unwrap();
        let launch = match seen {
            Some(seen) => launch_over_with(home.root(), Some(sidecar_recording_ui(seen))),
            None => launch_over(home.root()),
        };
        let runner = Arc::new(BootRunner::default());
        let ctx = Arc::new(
            build_ctx(launch, platform)
                .with_runner(runner.clone())
                .with_http(http),
        );
        if signed_in {
            store(&ctx, GogStore::Config)
                .expect("the config store")
                .set("isLoggedIn", Json::Bool(true))
                .expect("the flag");
        }
        if !records.is_empty() {
            store(&ctx, GogStore::Installed)
                .expect("the installed store")
                .set("installed", Json::from(Value::Array(records)))
                .expect("the write");
        }
        (ctx, runner)
    }

    fn game_names(ctx: &GogCtx) -> Vec<String> {
        gamelib_gog::mirror::snapshot(ctx)
            .games
            .iter()
            .filter_map(|game| game.get("app_name").and_then(Json::as_str))
            .map(str::to_string)
            .collect()
    }

    /// Waits (on the shell's runtime) until `ready`, or fails the test.
    async fn until(what: &str, mut ready: impl FnMut() -> bool) {
        let started = Instant::now();
        while !ready() {
            assert!(started.elapsed() < LIMIT, "waited too long for {what}");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    #[test]
    fn gog_dispatch_the_boot_bound_is_the_crates_and_the_legendary_librarys() {
        assert_eq!(BOOT_INIT_TIMEOUT, boot::BOOT_INIT_TIMEOUT);
        assert_eq!(
            BOOT_INIT_TIMEOUT,
            gamelib_legendary::library::LIBRARY_INIT_TIMEOUT
        );
        assert_eq!(SWEEP_DELAY, Duration::from_secs(20));
    }

    /// The tracer: `start_boot` over a stubbed GOG whose library has two games returns at once, the task loads and refreshes the
    /// library, the snapshot holds both games, and the one full frame the sidecar's READY line asks for carries them.
    #[test]
    fn gog_dispatch_boot_loads_a_two_game_library_and_the_full_frame_carries_it() {
        let home = FakeHome::new("gog-shell-boot-library-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let (ctx, _runner) = boot_ctx(
            &home,
            Some(&seen),
            Platform::Linux,
            BootHttp::new(false),
            Vec::new(),
            true,
        );

        let started = Instant::now();
        let handle = start_boot(Arc::clone(&ctx), ctx.shutdown().clone());
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "start_boot blocked"
        );
        tauri::async_runtime::block_on(handle).expect("the boot task ended");

        let names = game_names(&ctx);
        for expected in ["1000000001", "1000000002"] {
            assert!(
                names.iter().any(|name| name == expected),
                "the library lacks {expected}: {names:?}"
            );
        }
        assert!(gamelib_gog::mirror::wait_idle(&ctx, Duration::from_secs(5)));

        // The sidecar is ready: one full frame, with both games in it.
        on_sidecar_ready_gog_over(Some(&ctx));
        assert!(gamelib_gog::mirror::wait_idle(&ctx, Duration::from_secs(5)));
        let frames = gog_frames(&seen);
        let full: Vec<&Value> = frames
            .iter()
            .filter(|frame| frame["full"] == true)
            .collect();
        assert_eq!(full.len(), 1, "one full frame: {frames:?}");
        let in_frame: Vec<&str> = full[0]["games"]
            .as_array()
            .expect("the frame's games")
            .iter()
            .filter_map(|game| game["app_name"].as_str())
            .collect();
        assert!(in_frame.contains(&"1000000001") && in_frame.contains(&"1000000002"));
    }

    /// A boot whose init cannot end inside its bound: the task ends at the bound (not later), releases its registrants and
    /// leaves no library write behind.
    #[test]
    fn gog_dispatch_boot_ends_at_its_bound_when_the_init_does_not() {
        let home = FakeHome::new("gog-shell-boot-bound-");
        let http = BootHttp::new(true);
        let (ctx, _runner) = boot_ctx(&home, None, Platform::Linux, http.clone(), Vec::new(), true);
        let started = Instant::now();
        tauri::async_runtime::block_on(boot_with(
            Arc::clone(&ctx),
            ctx.shutdown().clone(),
            RunnerHost::default(),
            None,
            Duration::ZERO,
            Duration::from_millis(300),
            leaked_gate(),
        ));
        assert!(
            http.arrived.load(Ordering::SeqCst) >= 1,
            "the refresh never asked"
        );
        assert!(started.elapsed() >= Duration::from_millis(300));
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the bound did not cut the init"
        );
        assert_eq!(
            ctx.shutdown().drain(Duration::from_secs(1)),
            Vec::<&'static str>::new()
        );
        assert!(cache(&ctx, GogCache::Library)
            .unwrap()
            .get_opt("games")
            .is_none());
    }

    /// Probe edge (shutdown): the token cancelled while the init is held on a request ends the task, and the registrant count
    /// returns to zero within the exit budget, with no cache write.
    #[test]
    fn gog_dispatch_boot_cut_by_the_token_during_a_stalled_init_releases_its_registrants_and_writes_no_cache(
    ) {
        let home = FakeHome::new("gog-shell-boot-token-");
        let http = BootHttp::new(true);
        let (ctx, _runner) = boot_ctx(&home, None, Platform::Linux, http.clone(), Vec::new(), true);
        let shutdown = ctx.shutdown().clone();
        let handle = start_boot(Arc::clone(&ctx), shutdown.clone());
        tauri::async_runtime::block_on(until("the refresh's first request", || {
            http.arrived.load(Ordering::SeqCst) >= 1
        }));

        let budget = gamelib_core::shutdown::ExitBudget::DEFAULT.drain_budget();
        let drained = Instant::now();
        // The exit path: cancel the token, then wait for the registrants.
        assert_eq!(shutdown.drain(budget), Vec::<&'static str>::new());
        assert!(drained.elapsed() < budget, "the boot held the exit");
        tauri::async_runtime::block_on(handle).expect("the boot task ended");
        assert!(cache(&ctx, GogCache::Library)
            .unwrap()
            .get_opt("games")
            .is_none());
        assert!(cache(&ctx, GogCache::ApiInfo)
            .unwrap()
            .get_opt("games")
            .is_none());
    }

    /// The sweep waits: on a Mac context with an installed native build, the probe is asked once, no earlier than the delay after the
    /// boot began, and its verdict is recorded and applied.
    #[test]
    fn gog_dispatch_boot_sweeps_no_earlier_than_the_delay() {
        struct RecordingProbe {
            asked: Mutex<Vec<(String, Instant)>>,
        }
        impl MacArchProbe for RecordingProbe {
            fn verdict<'a>(
                &'a self,
                app_name: &'a str,
                _install_path: &'a str,
                _executable: Option<&'a str>,
            ) -> SeamFuture<'a, Option<MacArchVerdict>> {
                Box::pin(async move {
                    self.asked
                        .lock()
                        .unwrap()
                        .push((app_name.to_string(), Instant::now()));
                    Some(MacArchVerdict::Bits64)
                })
            }
        }
        let home = FakeHome::new("gog-shell-boot-sweep-");
        let folder = std::env::temp_dir().to_string_lossy().into_owned();
        let (ctx, _runner) = boot_ctx(
            &home,
            None,
            Platform::Mac,
            BootHttp::new(false),
            vec![installed_record("2000000001", &folder)],
            false,
        );
        let probe = Arc::new(RecordingProbe {
            asked: Mutex::new(Vec::new()),
        });
        let delay = Duration::from_millis(400);
        let started = Instant::now();
        tauri::async_runtime::block_on(boot_with(
            Arc::clone(&ctx),
            ctx.shutdown().clone(),
            RunnerHost::default(),
            Some(probe.clone() as Arc<dyn MacArchProbe>),
            delay,
            BOOT_INIT_TIMEOUT,
            leaked_gate(),
        ));
        let asked = probe.asked.lock().unwrap();
        assert_eq!(asked.len(), 1, "one installed native build, one probe");
        assert_eq!(asked[0].0, "2000000001");
        assert!(
            asked[0].1.duration_since(started) >= delay,
            "the sweep began before the delay passed"
        );
        assert_eq!(
            boot::mac_arch::recorded(&ctx, "2000000001").as_deref(),
            Some("64")
        );
    }

    /// The sweep is skipped when the token is cancelled during the wait: the task ends at once, the probe is never asked and no
    /// registrant is left.
    #[test]
    fn gog_dispatch_boot_skips_the_sweep_when_the_token_is_cancelled_during_the_wait() {
        struct NeverAsked;
        impl MacArchProbe for NeverAsked {
            fn verdict<'a>(
                &'a self,
                _app_name: &'a str,
                _install_path: &'a str,
                _executable: Option<&'a str>,
            ) -> SeamFuture<'a, Option<MacArchVerdict>> {
                panic!("the sweep ran after the token was cancelled")
            }
        }
        let home = FakeHome::new("gog-shell-boot-sweep-cancel-");
        let folder = std::env::temp_dir().to_string_lossy().into_owned();
        let (ctx, runner) = boot_ctx(
            &home,
            None,
            Platform::Mac,
            BootHttp::new(false),
            vec![installed_record("2000000001", &folder)],
            false,
        );
        let shutdown = ctx.shutdown().clone();
        let started = Instant::now();
        let task = tauri::async_runtime::spawn(boot_with(
            Arc::clone(&ctx),
            shutdown.clone(),
            RunnerHost::default(),
            Some(Arc::new(NeverAsked) as Arc<dyn MacArchProbe>),
            Duration::from_secs(60),
            BOOT_INIT_TIMEOUT,
            leaked_gate(),
        ));
        // The init has run once the online leg asked for the credentials; the task is then in its wait.
        tauri::async_runtime::block_on(async {
            until("the online leg's auth run", || {
                runner.runs.load(Ordering::SeqCst) >= 1
            })
            .await;
            tokio::time::sleep(Duration::from_millis(300)).await;
        });
        let budget = gamelib_core::shutdown::ExitBudget::DEFAULT.drain_budget();
        assert_eq!(shutdown.drain(budget), Vec::<&'static str>::new());
        tauri::async_runtime::block_on(task).expect("the boot task ended");
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the task waited out the delay"
        );
    }

    /// Only a Mac context gets the real probe; another host has no native build to measure.
    #[test]
    fn gog_dispatch_only_a_mac_context_gets_the_real_mac_arch_probe() {
        assert!(production_probe(Platform::Mac).is_some());
        assert!(production_probe(Platform::Linux).is_none());
        assert!(production_probe(Platform::Windows).is_none());
    }

    /// The real probe over real `lipo` and `file` (macOS only): a bundle holding a universal binary is `64`, one holding only an
    /// i386 slice is `32`, and a bundle with nothing to measure is no verdict, never a `32`.
    #[cfg(target_os = "macos")]
    #[test]
    fn gog_dispatch_the_mac_arch_probe_measures_real_mach_o_files() {
        fn bundle(root: &std::path::Path, bytes: &[u8]) -> String {
            let macos = root.join("Game.app").join("Contents").join("MacOS");
            std::fs::create_dir_all(&macos).unwrap();
            std::fs::write(macos.join("game"), bytes).unwrap();
            root.to_string_lossy().into_owned()
        }
        let home = FakeHome::new("gog-shell-probe-real-");
        let probe = GogShellMacArchProbe::new();
        let universal = std::fs::read("/bin/ls").unwrap();
        // A thin 32-bit Mach-O header: magic, CPU_TYPE_I386, subtype, MH_EXECUTE and empty load commands.
        let mut i386 = Vec::new();
        for word in [0xfeed_faceu32, 7, 3, 2, 0, 0, 0] {
            i386.extend_from_slice(&word.to_le_bytes());
        }
        i386.extend_from_slice(&[0u8; 64]);
        let sixty_four = bundle(&home.root().join("a"), &universal);
        let thirty_two = bundle(&home.root().join("b"), &i386);
        let junk = bundle(&home.root().join("c"), b"not a Mach-O file");
        tauri::async_runtime::block_on(async {
            assert_eq!(
                probe.verdict("A", &sixty_four, None).await,
                Some(MacArchVerdict::Bits64)
            );
            assert_eq!(
                probe.verdict("B", &thirty_two, Some("Game.app")).await,
                Some(MacArchVerdict::Bits32)
            );
            assert_eq!(probe.verdict("C", &junk, None).await, None);
        });
    }

    /// The boot task is wired and its fixed lines carry only a number of seconds (T-28-04: no path, token or app name).
    #[test]
    fn gog_dispatch_install_starts_one_bounded_boot_task_with_fixed_lines() {
        let source = production_source();
        assert!(source.contains("drop(start_boot(ctx, gamelib_core::shutdown::global().clone()));"));
        assert!(source.contains("boot::run_bounded(&ctx, &host, None, bound)"));
        assert!(source.contains("\"[shell] gog: the boot library init did not finish in {}s;"));
        assert!(source.contains("ProcRunner::helper(\"gog-mac-arch\")"));
        assert!(source.contains("\"gog-boot-task\""));
    }

    impl OnlineGate {
        /// What the boot left owing.
        fn legs(&self) -> Legs {
            self.lock().legs
        }

        /// Whether a transition task holds the running slot.
        fn running(&self) -> bool {
            self.lock().running
        }
    }

    /// A gate no other test shares (`boot_with` and the transition take a `'static` one).
    fn leaked_gate() -> &'static OnlineGate {
        Box::leak(Box::new(OnlineGate::new()))
    }

    /// Waits until the gate's transition task has ended.
    async fn idle(gate: &'static OnlineGate) {
        until("the transition task to end", || !gate.running()).await;
    }

    fn mac_installed(ctx_records: &str) -> Vec<Value> {
        vec![installed_record(
            ctx_records,
            &std::env::temp_dir().to_string_lossy(),
        )]
    }

    #[test]
    fn gog_dispatch_the_gate_hands_out_one_running_slot_and_the_owed_legs_once() {
        let gate = leaked_gate();
        assert_eq!(gate.legs(), Legs::Pending);
        assert!(
            !gate.take_owed_legs(),
            "nothing is owed before the init ends"
        );
        gate.record_boot(Legs::Owed);
        assert!(gate.begin());
        assert!(
            !gate.begin(),
            "a second transition starts nothing while one runs"
        );
        gate.finish();
        assert!(gate.begin(), "the slot is free once the task ended");
        gate.finish();
        assert!(gate.take_owed_legs());
        assert!(!gate.take_owed_legs(), "the legs are paid once");
        assert_eq!(gate.legs(), Legs::Done);
        gate.owe_legs_again();
        assert!(gate.take_owed_legs());
    }

    /// An init that found the engine offline owes its online legs; the first transition runs them (the credentials run is the
    /// first leg's mark), the second runs none, and a boot that ran them itself leaves nothing owed.
    #[test]
    fn gog_dispatch_an_offline_boot_owes_its_legs_and_the_transition_runs_them_once() {
        let home = FakeHome::new("gog-shell-online-owed-");
        let (ctx, runner) = boot_ctx(
            &home,
            None,
            Platform::Linux,
            BootHttp::new(false),
            mac_installed("2000000001"),
            true,
        );
        ctx.launch.engine.set_online(false);
        let gate = leaked_gate();
        tauri::async_runtime::block_on(boot_with(
            Arc::clone(&ctx),
            ctx.shutdown().clone(),
            RunnerHost::default(),
            None,
            Duration::ZERO,
            BOOT_INIT_TIMEOUT,
            gate,
        ));
        assert_eq!(gate.legs(), Legs::Owed, "an offline init owes its legs");
        assert!(!gate.running(), "an offline boot starts no transition");
        let before = runner.runs.load(Ordering::SeqCst);

        ctx.launch.engine.set_online(true);
        let first = start_online_transition(
            Arc::clone(&ctx),
            ctx.shutdown().clone(),
            RunnerHost::default(),
            gate,
            BOOT_INIT_TIMEOUT,
        )
        .expect("the first transition starts");
        tauri::async_runtime::block_on(first).expect("the transition task ended");
        let after_first = runner.runs.load(Ordering::SeqCst);
        assert!(after_first > before, "the owed legs did not run");
        assert_eq!(gate.legs(), Legs::Done);

        let second = start_online_transition(
            Arc::clone(&ctx),
            ctx.shutdown().clone(),
            RunnerHost::default(),
            gate,
            BOOT_INIT_TIMEOUT,
        )
        .expect("the second transition starts once the first ended");
        tauri::async_runtime::block_on(second).expect("the transition task ended");
        assert_eq!(
            runner.runs.load(Ordering::SeqCst),
            after_first,
            "the legs ran twice"
        );
        assert_eq!(
            ctx.shutdown().drain(Duration::from_secs(1)),
            Vec::<&'static str>::new()
        );
    }

    #[test]
    fn gog_dispatch_an_online_boot_runs_its_legs_and_the_transition_runs_none() {
        let home = FakeHome::new("gog-shell-online-done-");
        let (ctx, runner) = boot_ctx(
            &home,
            None,
            Platform::Linux,
            BootHttp::new(false),
            mac_installed("2000000001"),
            true,
        );
        let gate = leaked_gate();
        tauri::async_runtime::block_on(async {
            boot_with(
                Arc::clone(&ctx),
                ctx.shutdown().clone(),
                RunnerHost::default(),
                None,
                Duration::ZERO,
                BOOT_INIT_TIMEOUT,
                gate,
            )
            .await;
            idle(gate).await;
        });
        assert_eq!(gate.legs(), Legs::Done, "an online init ran its legs");
        let before = runner.runs.load(Ordering::SeqCst);
        assert!(before >= 1, "the online legs never asked for credentials");
        let task = start_online_transition(
            Arc::clone(&ctx),
            ctx.shutdown().clone(),
            RunnerHost::default(),
            gate,
            BOOT_INIT_TIMEOUT,
        )
        .expect("the transition starts");
        tauri::async_runtime::block_on(task).expect("the transition task ended");
        assert_eq!(
            runner.runs.load(Ordering::SeqCst),
            before,
            "the legs ran again"
        );
    }

    /// A second transition while one runs starts nothing, and the slot frees when the task ends.
    #[test]
    fn gog_dispatch_a_second_transition_while_one_runs_starts_nothing() {
        let home = FakeHome::new("gog-shell-online-second-");
        let ctx = bare_ctx(&home);
        let gate = leaked_gate();
        assert!(gate.begin());
        assert!(start_online_transition(
            Arc::clone(&ctx),
            ctx.shutdown().clone(),
            RunnerHost::default(),
            gate,
            BOOT_INIT_TIMEOUT,
        )
        .is_none());
        gate.finish();
        let task = start_online_transition(
            Arc::clone(&ctx),
            ctx.shutdown().clone(),
            RunnerHost::default(),
            gate,
            BOOT_INIT_TIMEOUT,
        )
        .expect("a free slot starts a task");
        tauri::async_runtime::block_on(task).expect("the transition task ended");
        assert!(!gate.running(), "the slot was not freed");
    }

    /// The transition is bounded: owed legs over a network that never answers end at the bound, the registrant is released and the
    /// legs are owed again for the next transition.
    #[test]
    fn gog_dispatch_a_transition_over_a_stalled_network_ends_at_its_bound_and_owes_the_legs_again()
    {
        let home = FakeHome::new("gog-shell-online-bound-");
        let (ctx, _runner) = boot_ctx(
            &home,
            None,
            Platform::Linux,
            BootHttp::new(true),
            mac_installed("2000000001"),
            true,
        );
        ctx.launch.engine.set_online(false);
        let gate = leaked_gate();
        gate.record_boot(Legs::Owed);
        ctx.launch.engine.set_online(true);
        let started = Instant::now();
        let task = start_online_transition(
            Arc::clone(&ctx),
            ctx.shutdown().clone(),
            RunnerHost::default(),
            gate,
            Duration::from_millis(300),
        )
        .expect("the transition starts");
        tauri::async_runtime::block_on(task).expect("the transition task ended");
        assert!(started.elapsed() >= Duration::from_millis(300));
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "the bound did not cut the legs"
        );
        assert_eq!(gate.legs(), Legs::Owed, "a cut leg run is owed again");
        assert_eq!(
            ctx.shutdown().drain(Duration::from_secs(1)),
            Vec::<&'static str>::new()
        );
    }

    /// The boot and the transition are wired as the plan names them: the drain after the init, the settle when online, one
    /// `gog-online` registrant and the bound.
    #[test]
    fn gog_dispatch_the_boot_drains_and_the_transition_is_one_bounded_gog_online_task() {
        let source = production_source();
        assert!(source.contains("playtime::drain_when_online(&ctx, &host)"));
        assert!(source.contains("const ONLINE_REGISTRANT: &str = \"gog-online\";"));
        assert!(source.contains("boot::when_online(&ctx, &host)"));
        assert!(source.contains("presence::on_online(&ctx, &host)"));
        assert!(source.contains("pub(crate) fn on_online_transition()"));
        assert!(source.contains("        BOOT_INIT_TIMEOUT,\n    ))"));
    }

    /// An online boot posts the presence once and leaves the keep-alive armed; the exit's drain ends the keep-alive and every
    /// registrant (the probe edge: one keep-alive, Rust's).
    #[test]
    fn gog_dispatch_an_online_boot_posts_presence_once_and_arms_the_keep_alive() {
        let home = FakeHome::new("gog-shell-presence-online-");
        let http = BootHttp::new(false);
        let (ctx, _runner) = boot_ctx(&home, None, Platform::Linux, http.clone(), Vec::new(), true);
        let gate = leaked_gate();
        tauri::async_runtime::block_on(async {
            boot_with(
                Arc::clone(&ctx),
                ctx.shutdown().clone(),
                RunnerHost::default(),
                None,
                Duration::ZERO,
                BOOT_INIT_TIMEOUT,
                gate,
            )
            .await;
            idle(gate).await;
        });
        assert_eq!(http.presence_requests(), 1, "one presence post at boot");
        assert!(ctx.presence().keep_alive_armed(), "the keep-alive is armed");
        assert!(!ctx.presence().presence_owed());
        assert_eq!(
            ctx.shutdown().drain(Duration::from_secs(1)),
            Vec::<&'static str>::new()
        );
        assert!(!ctx.presence().keep_alive_armed(), "the exit ended it");
    }

    /// An offline boot owes the presence: nothing is posted and no keep-alive is armed until the transition, which posts once
    /// (a second transition posts nothing more).
    #[test]
    fn gog_dispatch_an_offline_boot_owes_presence_and_the_transition_posts_it_once() {
        let home = FakeHome::new("gog-shell-presence-offline-");
        let http = BootHttp::new(false);
        let (ctx, _runner) = boot_ctx(&home, None, Platform::Linux, http.clone(), Vec::new(), true);
        ctx.launch.engine.set_online(false);
        let gate = leaked_gate();
        tauri::async_runtime::block_on(boot_with(
            Arc::clone(&ctx),
            ctx.shutdown().clone(),
            RunnerHost::default(),
            None,
            Duration::ZERO,
            BOOT_INIT_TIMEOUT,
            gate,
        ));
        assert_eq!(http.presence_requests(), 0, "nothing is posted offline");
        assert!(ctx.presence().presence_owed());
        assert!(!ctx.presence().keep_alive_armed());

        ctx.launch.engine.set_online(true);
        for _ in 0..2 {
            let task = start_online_transition(
                Arc::clone(&ctx),
                ctx.shutdown().clone(),
                RunnerHost::default(),
                gate,
                BOOT_INIT_TIMEOUT,
            )
            .expect("the transition starts");
            tauri::async_runtime::block_on(task).expect("the transition task ended");
        }
        assert_eq!(
            http.presence_requests(),
            1,
            "the owed presence is paid once"
        );
        assert!(!ctx.presence().presence_owed());
        assert!(ctx.presence().keep_alive_armed());
        assert_eq!(
            ctx.shutdown().drain(Duration::from_secs(1)),
            Vec::<&'static str>::new()
        );
    }

    #[test]
    fn gog_dispatch_the_boot_task_sets_presence_when_online_after_the_drain() {
        let source = production_source();
        let drain = source
            .find("playtime::drain_when_online(&ctx, &host)")
            .unwrap();
        let set = source
            .find("presence::set_when_online(&ctx, &host)")
            .unwrap();
        assert!(
            drain < set,
            "the drain comes first, as the TS blocks were ordered"
        );
    }

    // ---------------------------------------------------------------------------------------------------------
    // The boot's hand-offs to the sidecar (92.1-11, D-17, T-92.1-28, T-92.1-29)
    // ---------------------------------------------------------------------------------------------------------

    /// The hand-off frames a recording UI saw, as `(channel, args)`, in order.
    fn hand_off_frames(seen: &SeenFrames) -> Vec<(String, Value)> {
        seen.lock()
            .unwrap()
            .iter()
            .filter(|(channel, _)| channel == MAC_ARCH_VERDICT_FRAME)
            .map(|(channel, args)| {
                (
                    channel.clone(),
                    args.first().cloned().unwrap_or(Value::Null),
                )
            })
            .collect()
    }

    fn channels(seen: &SeenFrames) -> Vec<String> {
        seen.lock()
            .unwrap()
            .iter()
            .map(|(channel, _)| channel.clone())
            .collect()
    }

    /// A frame produced before READY is sent once at READY, after the full mirror frame; one produced after READY is sent at once.
    #[test]
    fn gog_dispatch_a_hand_off_before_ready_is_held_and_sent_once_after_the_full_frame_and_one_after_ready_at_once(
    ) {
        let home = FakeHome::new("gog-shell-handoff-ready-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = mirror_ctx_with_installed(&home, &seen, &sink, || {}, &[]);
        let hand_offs = HandOffs::new();

        hand_offs.send(
            &ctx,
            MAC_ARCH_VERDICT_FRAME,
            json!({ "appName": "2000000000" }),
        );
        hand_offs.send(
            &ctx,
            MAC_ARCH_VERDICT_FRAME,
            json!({ "appName": "2000000001" }),
        );
        assert!(
            hand_off_frames(&seen).is_empty(),
            "nothing is sent before READY"
        );

        let thread =
            on_sidecar_ready_gog_with(Some(&ctx), &hand_offs).expect("two frames were held");
        thread.join().expect("the sending thread ended");
        let sent = hand_off_frames(&seen);
        assert_eq!(
            sent,
            vec![
                (
                    MAC_ARCH_VERDICT_FRAME.to_string(),
                    json!({ "appName": "2000000000" })
                ),
                (
                    MAC_ARCH_VERDICT_FRAME.to_string(),
                    json!({ "appName": "2000000001" })
                ),
            ],
            "held frames go out in order, once"
        );
        let all = channels(&seen);
        let full = all
            .iter()
            .position(|c| c == "gogLibraryChanged")
            .expect("the full frame");
        let first = all
            .iter()
            .position(|c| c == MAC_ARCH_VERDICT_FRAME)
            .expect("the first hand-off frame");
        assert!(
            full < first,
            "the full mirror frame precedes the hand-offs: {all:?}"
        );

        // A second READY finds nothing held; a frame after READY goes out at once.
        assert!(on_sidecar_ready_gog_with(Some(&ctx), &hand_offs).is_none());
        assert_eq!(hand_off_frames(&seen).len(), 2);
        hand_offs.send(
            &ctx,
            MAC_ARCH_VERDICT_FRAME,
            json!({ "appName": "2000000002" }),
        );
        let sent = hand_off_frames(&seen);
        assert_eq!(sent.len(), 3);
        assert_eq!(sent[2].1, json!({ "appName": "2000000002" }));
    }

    /// T-92.1-29: the hold is bounded at the cap, the oldest frame is dropped with one fixed line, and the rest keep their order.
    #[test]
    fn gog_dispatch_the_hold_is_capped_and_drops_the_oldest_with_one_fixed_line() {
        let home = FakeHome::new("gog-shell-handoff-cap-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = mirror_ctx_with_installed(&home, &seen, &sink, || {}, &[]);
        let hand_offs = HandOffs::new();
        for n in 0..MAX_HELD_HAND_OFFS {
            hand_offs.send(
                &ctx,
                MAC_ARCH_VERDICT_FRAME,
                json!({ "appName": format!("A{n}") }),
            );
        }
        assert!(
            !sink
                .lines
                .lock()
                .unwrap()
                .iter()
                .any(|l| l == HAND_OFF_DROPPED),
            "nothing is dropped at the cap"
        );
        hand_offs.send(
            &ctx,
            MAC_ARCH_VERDICT_FRAME,
            json!({ "appName": "SECRET-extra" }),
        );
        assert_eq!(
            sink.lines
                .lock()
                .unwrap()
                .iter()
                .filter(|l| *l == HAND_OFF_DROPPED)
                .count(),
            1
        );
        assert!(
            !HAND_OFF_DROPPED.contains("A0") && !HAND_OFF_DROPPED.contains("SECRET"),
            "the line names no app"
        );
        let held = hand_offs.release();
        assert_eq!(held.len(), MAX_HELD_HAND_OFFS);
        assert_eq!(
            held[0].1,
            json!({ "appName": "A1" }),
            "the oldest was dropped"
        );
        assert_eq!(
            held[MAX_HELD_HAND_OFFS - 1].1,
            json!({ "appName": "SECRET-extra" })
        );
    }

    /// A context with no UI sends and holds nothing (a CLI run); READY with no context does nothing.
    #[test]
    fn gog_dispatch_a_context_with_no_ui_holds_nothing_and_ready_with_no_context_does_nothing() {
        let home = FakeHome::new("gog-shell-handoff-noui-");
        let ctx = bare_ctx(&home);
        let hand_offs = HandOffs::new();
        hand_offs.send(&ctx, MAC_ARCH_VERDICT_FRAME, json!({ "appName": "A" }));
        assert!(hand_offs.release().is_empty());
        assert!(on_sidecar_ready_gog_with(None, &hand_offs).is_none());
    }

    fn redist_element(app: &str) -> Value {
        json!({ "type": "update", "params": { "appName": app, "runner": "gog" } })
    }

    fn redist_handle() -> (DownloadsHandle, ActorEnds) {
        DownloadsHandle::channel(64, QueueSnapshot::default())
    }

    /// The app names of the enqueues the handle's actor would have received, in order.
    fn enqueued(ends: &mut ActorEnds) -> Vec<String> {
        std::iter::from_fn(|| ends.commands.try_recv().ok())
            .map(|command| match command {
                DownloadsCommand::Enqueue { element } => {
                    redist_app(&element.to_value()).expect("an app name")
                }
                other => panic!("expected an enqueue, got {other:?}"),
            })
            .collect()
    }

    /// With the queue's handle set, the element is enqueued as it is, once, and nothing goes to the sidecar, at READY or before.
    #[test]
    fn gog_dispatch_a_redist_element_is_enqueued_in_process_and_sends_no_frame() {
        let home = FakeHome::new("gog-shell-handoff-redist-handle-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = mirror_ctx_with_installed(&home, &seen, &sink, || {}, &[]);
        let gate = leaked_gate();
        let (handle, mut ends) = redist_handle();
        let element = redist_element("gog-redist");

        hand_off_redist_over(&ctx, &gate.redist, || Some(&handle), Some(element.clone()));

        assert_eq!(
            std::iter::from_fn(|| ends.commands.try_recv().ok()).collect::<Vec<_>>(),
            vec![DownloadsCommand::Enqueue {
                element: StoreJson::from(element)
            }]
        );
        assert!(gate.redist.lock().is_empty());
        assert!(on_sidecar_ready_gog_with(Some(&ctx), gate.hand_offs()).is_none());
        assert!(
            !channels(&seen).iter().any(|c| c.contains("Redist")),
            "no redistributables frame"
        );
    }

    /// The dedupe: an element for the same app already in the handle's snapshot leaves nothing to enqueue.
    #[test]
    fn gog_dispatch_a_redist_element_already_queued_is_not_enqueued() {
        let home = FakeHome::new("gog-shell-handoff-redist-queued-");
        let ctx = bare_ctx(&home);
        let redist = RedistHandOff::new();
        let (handle, mut ends) = redist_handle();
        ends.snapshots.send_replace(QueueSnapshot {
            elements: vec![StoreJson::from(redist_element("gog-redist"))],
            ..QueueSnapshot::default()
        });

        hand_off_redist_over(
            &ctx,
            &redist,
            || Some(&handle),
            Some(redist_element("gog-redist")),
        );
        assert!(enqueued(&mut ends).is_empty());
        assert!(redist.lock().is_empty());

        hand_off_redist_over(
            &ctx,
            &redist,
            || Some(&handle),
            Some(redist_element("other")),
        );
        assert_eq!(enqueued(&mut ends), ["other"]);
    }

    /// Before the handle is set an element is held; the release enqueues what was held, in order and once per app.
    #[test]
    fn gog_dispatch_a_redist_element_before_the_handle_is_held_and_enqueued_at_release() {
        let home = FakeHome::new("gog-shell-handoff-redist-held-");
        let ctx = bare_ctx(&home);
        let redist = RedistHandOff::new();
        for app in ["first", "second", "first"] {
            hand_off_redist_over(&ctx, &redist, || None, Some(redist_element(app)));
        }
        assert_eq!(redist.lock().len(), 3);

        let (handle, mut ends) = redist_handle();
        redist.release(&handle);
        assert_eq!(enqueued(&mut ends), ["first", "second"]);
        assert!(redist.lock().is_empty());
        redist.release(&handle);
        assert!(enqueued(&mut ends).is_empty(), "a release is not repeated");
    }

    /// A hand-off that finds the handle set while elements are still held goes behind them.
    #[test]
    fn gog_dispatch_a_redist_element_with_the_handle_set_goes_behind_the_held_ones() {
        let home = FakeHome::new("gog-shell-handoff-redist-order-");
        let ctx = bare_ctx(&home);
        let redist = RedistHandOff::new();
        hand_off_redist_over(&ctx, &redist, || None, Some(redist_element("first")));
        let (handle, mut ends) = redist_handle();
        hand_off_redist_over(
            &ctx,
            &redist,
            || Some(&handle),
            Some(redist_element("second")),
        );
        assert_eq!(enqueued(&mut ends), ["first", "second"]);
    }

    /// T-93-43: the hold is bounded at the cap and the oldest element is dropped with one fixed line.
    #[test]
    fn gog_dispatch_the_redist_hold_is_capped_and_drops_the_oldest_with_one_fixed_line() {
        let home = FakeHome::new("gog-shell-handoff-redist-cap-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = mirror_ctx_with_installed(&home, &seen, &sink, || {}, &[]);
        let redist = RedistHandOff::new();
        let dropped = || {
            let lines = sink.lines.lock().unwrap();
            lines.iter().filter(|l| *l == REDIST_HOLD_DROPPED).count()
        };
        for n in 0..MAX_HELD_HAND_OFFS {
            hand_off_redist_over(
                &ctx,
                &redist,
                || None,
                Some(redist_element(&format!("A{n}"))),
            );
        }
        assert_eq!(dropped(), 0, "nothing is dropped at the cap");
        hand_off_redist_over(&ctx, &redist, || None, Some(redist_element("last")));
        assert_eq!(dropped(), 1);

        let (handle, mut ends) = redist_handle();
        redist.release(&handle);
        let mut expected: Vec<String> = (1..MAX_HELD_HAND_OFFS).map(|n| format!("A{n}")).collect();
        expected.push("last".to_owned());
        assert_eq!(enqueued(&mut ends), expected, "the oldest was dropped");
    }

    #[test]
    fn gog_dispatch_no_redist_element_does_nothing() {
        let home = FakeHome::new("gog-shell-handoff-redist-none-");
        let ctx = bare_ctx(&home);
        let redist = RedistHandOff::new();
        let (handle, mut ends) = redist_handle();
        hand_off_redist_over(&ctx, &redist, || Some(&handle), None);
        hand_off_redist_over(&ctx, &redist, || Some(&handle), Some(Value::Null));
        hand_off_redist_over(&ctx, &redist, || None, None);
        assert!(enqueued(&mut ends).is_empty());
        assert!(redist.lock().is_empty());
    }

    /// An online boot's init answers the redistributables element (no manifest yet, so an update is due) and hands it over: with no
    /// queue booted it is held, and the queue's release enqueues it once, in the shape the download queue takes.
    #[test]
    fn gog_dispatch_an_online_boot_hands_the_redist_element_to_the_queue() {
        let home = FakeHome::new("gog-shell-handoff-redist-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let (ctx, _runner) = boot_ctx(
            &home,
            Some(&seen),
            Platform::Linux,
            BootHttp::new(false),
            Vec::new(),
            true,
        );
        let gate = leaked_gate();
        tauri::async_runtime::block_on(async {
            boot_with(
                Arc::clone(&ctx),
                ctx.shutdown().clone(),
                RunnerHost::default(),
                None,
                Duration::ZERO,
                BOOT_INIT_TIMEOUT,
                gate,
            )
            .await;
            idle(gate).await;
        });
        assert!(
            gate.hand_offs().lock().held.is_empty(),
            "no frame is held for the sidecar"
        );
        let (handle, mut ends) = redist_handle();
        gate.redist.release(&handle);
        let element = match ends.commands.try_recv() {
            Ok(DownloadsCommand::Enqueue { element }) => element.to_value(),
            other => panic!("expected one enqueue, got {other:?}"),
        };
        assert!(ends.commands.try_recv().is_err(), "one element");
        assert_eq!(element["params"]["appName"], "gog-redist");
        assert_eq!(element["params"]["runner"], "gog");
        assert_eq!(element["type"], "update");
    }

    /// An offline boot owes its online legs, so the redistributables element is the transition's: nothing before it, one element after.
    #[test]
    fn gog_dispatch_the_online_transition_hands_the_redist_element_over_once() {
        let home = FakeHome::new("gog-shell-handoff-transition-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let (ctx, _runner) = boot_ctx(
            &home,
            Some(&seen),
            Platform::Linux,
            BootHttp::new(false),
            Vec::new(),
            true,
        );
        ctx.launch.engine.set_online(false);
        let gate = leaked_gate();
        tauri::async_runtime::block_on(boot_with(
            Arc::clone(&ctx),
            ctx.shutdown().clone(),
            RunnerHost::default(),
            None,
            Duration::ZERO,
            BOOT_INIT_TIMEOUT,
            gate,
        ));
        assert!(gate.redist.lock().is_empty(), "offline: no element yet");
        ctx.launch.engine.set_online(true);
        for _ in 0..2 {
            let task = start_online_transition(
                Arc::clone(&ctx),
                ctx.shutdown().clone(),
                RunnerHost::default(),
                gate,
                BOOT_INIT_TIMEOUT,
            )
            .expect("the transition starts");
            tauri::async_runtime::block_on(task).expect("the transition task ended");
        }
        let held: Vec<Value> = gate.redist.lock().iter().cloned().collect();
        assert_eq!(held.len(), 1, "the owed legs ran once: {held:?}");
        assert_eq!(held[0]["params"]["appName"], "gog-redist");
    }

    #[test]
    fn gog_dispatch_a_queued_installs_offer_is_held_for_ready_as_the_sweeps_frame() {
        let home = FakeHome::new("gog-shell-handoff-offer-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let (ctx, _runner) = boot_ctx(
            &home,
            Some(&seen),
            Platform::Mac,
            BootHttp::new(false),
            Vec::new(),
            false,
        );
        let gate = leaked_gate();
        offer_windows_reinstall_over(&ctx, gate.hand_offs(), "2000000001");
        let held = gate.hand_offs().lock().held.clone();
        assert_eq!(
            held,
            vec![(MAC_ARCH_VERDICT_FRAME, json!({ "appName": "2000000001" }))]
        );
    }

    /// The sweep's 32-bit verdicts, and only those, are handed over as `{ appName }` (the 64-bit one needs nothing from the TS).
    #[test]
    fn gog_dispatch_the_sweep_hands_over_each_32_bit_verdict_by_name_and_no_64_bit_one() {
        struct ByName;
        impl MacArchProbe for ByName {
            fn verdict<'a>(
                &'a self,
                app_name: &'a str,
                _install_path: &'a str,
                _executable: Option<&'a str>,
            ) -> SeamFuture<'a, Option<MacArchVerdict>> {
                Box::pin(async move {
                    Some(if app_name == "2000000001" {
                        MacArchVerdict::Bits32
                    } else {
                        MacArchVerdict::Bits64
                    })
                })
            }
        }
        let home = FakeHome::new("gog-shell-handoff-verdict-");
        let seen: SeenFrames = Arc::new(Mutex::new(Vec::new()));
        let folder = std::env::temp_dir().to_string_lossy().into_owned();
        let (ctx, _runner) = boot_ctx(
            &home,
            Some(&seen),
            Platform::Mac,
            BootHttp::new(false),
            vec![
                installed_record("2000000001", &folder),
                installed_record("2000000002", &folder),
            ],
            false,
        );
        let gate = leaked_gate();
        tauri::async_runtime::block_on(boot_with(
            Arc::clone(&ctx),
            ctx.shutdown().clone(),
            RunnerHost::default(),
            Some(Arc::new(ByName) as Arc<dyn MacArchProbe>),
            Duration::ZERO,
            BOOT_INIT_TIMEOUT,
            gate,
        ));
        // READY after the boot: the held verdict frame goes out; a signed-out boot has no redistributables element.
        let thread =
            on_sidecar_ready_gog_with(Some(&ctx), gate.hand_offs()).expect("one frame was held");
        thread.join().expect("the sending thread ended");
        assert_eq!(
            hand_off_frames(&seen),
            vec![(
                MAC_ARCH_VERDICT_FRAME.to_string(),
                json!({ "appName": "2000000001" })
            )]
        );
    }

    #[test]
    fn gog_dispatch_the_hand_off_channels_and_the_ready_flush_are_the_wired_ones() {
        let source = production_source();
        assert_eq!(MAC_ARCH_VERDICT_FRAME, "gogMacArchVerdict");
        // The queue's boot releases the held redistributables right after it has a handle.
        let downloads = include_str!("downloads_dispatch.rs");
        let set = downloads.find("HANDLE.set(handle)").unwrap();
        let released = downloads
            .find("crate::gog_dispatch::release_held_redist(handle);")
            .unwrap();
        assert!(set < released);
        // The READY hook releases the hand-offs after queueing the full frame.
        let resend = source
            .find("gamelib_gog::mirror::resend_full(ctx);")
            .unwrap();
        let release = source.find("hand_offs.release()").unwrap();
        assert!(resend < release);
    }

    // ---------------------------------------------------------------------------------------------------------
    // The gog runner log rotates once per boot (92.1-11, 92-18 second owed line)
    // ---------------------------------------------------------------------------------------------------------

    /// A sink over a real log writer rooted at the fake home, so the rotation is the writer's own.
    struct WriterSink {
        logger: gamelib_log::Logger,
    }

    struct FixedNow;
    impl gamelib_core::clock::Clock for FixedNow {
        fn now_ms(&self) -> u64 {
            1_795_133_109_000
        }
    }

    impl WriterSink {
        fn over(home: &FakeHome) -> Arc<WriterSink> {
            let platform = gamelib_core::paths::Platform::current();
            let root = home.root().to_string_lossy().into_owned();
            Arc::new(WriterSink {
                logger: gamelib_log::Logger::start(gamelib_log::LogConfig {
                    platform,
                    user_data: gamelib_core::paths::join(platform, &root, &["userData"]),
                    log_dir: root,
                    clock: Arc::new(FixedNow),
                    tz: Arc::new(gamelib_log::SystemTz),
                }),
            })
        }

        fn flush(&self) {
            assert!(
                self.logger.flush(Duration::from_secs(10)),
                "the log writer did not flush"
            );
        }
    }

    impl LaunchLogSink for WriterSink {
        fn stamp(&self) -> (u64, i32) {
            (1_795_133_109_000, 0)
        }
        fn submit(&self, batches: Vec<gamelib_log::TargetBatch>) {
            self.logger.submit(batches);
        }
        fn general(&self, prefix: Prefix, level: Level, msg: &str) {
            self.logger.log(prefix, level, msg);
        }
    }

    /// An online, signed-in boot context over `home` whose logs go through `sink`; `disable_logs` is the stored global setting.
    fn logged_boot_ctx(home: &FakeHome, sink: Arc<WriterSink>, disable_logs: bool) -> Arc<GogCtx> {
        std::fs::write(
            home.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": {
                "altGogdlBin": "/opt/gogdl/gogdl", "disableLogs": disable_logs
            } })
            .to_string(),
        )
        .unwrap();
        let launch = Arc::try_unwrap(launch_over(home.root()))
            .ok()
            .expect("the launch context has one owner")
            .with_log_sink(sink);
        let ctx = Arc::new(
            build_ctx(Arc::new(launch), Platform::Linux)
                .with_runner(Arc::new(BootRunner::default()))
                .with_http(BootHttp::new(false)),
        );
        store(&ctx, GogStore::Config)
            .expect("the config store")
            .set("isLoggedIn", Json::Bool(true))
            .expect("the flag");
        ctx
    }

    fn boot_once(ctx: &Arc<GogCtx>) {
        tauri::async_runtime::block_on(boot_with(
            Arc::clone(ctx),
            ctx.shutdown().clone(),
            RunnerHost::default(),
            None,
            Duration::ZERO,
            BOOT_INIT_TIMEOUT,
            leaked_gate(),
        ));
    }

    fn gog_log_path(home: &FakeHome) -> String {
        gamelib_core::paths::join(
            gamelib_core::paths::Platform::current(),
            &home.root().to_string_lossy(),
            &["runners", "gog.log"],
        )
    }

    /// The previous session's gog runner log moves to `.old` once, the boot's `Games List` lands in the new file, and a second
    /// refresh in the same boot appends to it (rotates nothing).
    #[test]
    fn gog_dispatch_the_boot_rotates_the_gog_runner_log_once_and_a_second_refresh_appends() {
        let home = FakeHome::new("gog-shell-runner-log-");
        let log = gog_log_path(&home);
        std::fs::create_dir_all(std::path::Path::new(&log).parent().unwrap()).unwrap();
        std::fs::write(&log, "previous session\n").unwrap();
        std::fs::write(format!("{log}.old"), "two sessions ago\n").unwrap();
        let sink = WriterSink::over(&home);
        let ctx = logged_boot_ctx(&home, sink.clone(), false);

        boot_once(&ctx);
        sink.flush();
        assert_eq!(
            std::fs::read_to_string(format!("{log}.old")).unwrap(),
            "previous session\n",
            "the previous log moved to .old, once"
        );
        let after_boot = std::fs::read_to_string(&log).expect("the boot wrote the new log");
        assert!(!after_boot.contains("previous session"));
        assert_eq!(after_boot.matches("Games List:").count(), 1, "{after_boot}");

        // A second refresh in the same boot rotates nothing: its list is appended behind the first.
        rpc_gog_op_over(Some(&ctx), "gog_refresh", &[json!({})], host)
            .expect("the refresh answered");
        sink.flush();
        assert_eq!(
            std::fs::read_to_string(format!("{log}.old")).unwrap(),
            "previous session\n",
            "a second refresh did not rotate again"
        );
        let after_second = std::fs::read_to_string(&log).unwrap();
        assert_eq!(
            after_second.matches("Games List:").count(),
            2,
            "{after_second}"
        );
        assert!(after_second.starts_with(&after_boot));
    }

    /// 98.2-15: the library refresh's in-process GOG call is the arm's own body, so the stored `disableLogs` decides whether
    /// the `Games List` log is written, as it does for a `rustInvoke` refresh.
    #[test]
    fn gog_dispatch_the_in_process_refresh_honours_the_stored_disable_logs() {
        for (label, stored, logged) in [
            ("on", Some(true), false),
            ("off", Some(false), true),
            ("unset", None, true),
        ] {
            let home = FakeHome::new("gog-shell-in-process-refresh-");
            let log = gog_log_path(&home);
            let sink = WriterSink::over(&home);
            let ctx = logged_boot_ctx(&home, sink.clone(), stored.unwrap_or(false));
            if stored.is_none() {
                std::fs::write(
                    home.root().join("config.json"),
                    json!({ "version": "v0", "defaultSettings": {
                        "altGogdlBin": "/opt/gogdl/gogdl"
                    } })
                    .to_string(),
                )
                .unwrap();
            }
            crate::refresh_native::gog_refresh_over(Some(&ctx), host)
                .expect("the refresh answered");
            sink.flush();
            let text = std::fs::read_to_string(&log).unwrap_or_default();
            assert_eq!(text.contains("Games List:"), logged, "{label}: {text}");
        }
    }

    /// With `disableLogs` stored, the boot claims nothing: the previous log stays where it was and no `.old` appears.
    #[test]
    fn gog_dispatch_a_disabled_log_is_not_rotated_at_boot() {
        let home = FakeHome::new("gog-shell-runner-log-off-");
        let log = gog_log_path(&home);
        std::fs::create_dir_all(std::path::Path::new(&log).parent().unwrap()).unwrap();
        std::fs::write(&log, "previous session\n").unwrap();
        let sink = WriterSink::over(&home);
        let ctx = logged_boot_ctx(&home, sink.clone(), true);

        boot_once(&ctx);
        sink.flush();
        assert_eq!(std::fs::read_to_string(&log).unwrap(), "previous session\n");
        assert!(!std::path::Path::new(&format!("{log}.old")).exists());
    }

    /// The claim is the boot task's own, ahead of the init (the crate's writes are `rotate: false`).
    #[test]
    fn gog_dispatch_the_rotation_claim_precedes_the_init_in_the_boot_task() {
        let source = production_source();
        let claim = source.find("claim_runner_log_rotation(&ctx);").unwrap();
        let init = source
            .find("boot::run_bounded(&ctx, &host, None, bound)")
            .unwrap();
        assert!(claim < init);
        assert!(source.contains("LogTarget::Runner(LogRunner::Gog)"));
    }

    // ---------------------------------------------------------------------------------------------------------
    // The quit-time presence drain (92.1-11, D-17, T-92.1-27)
    // ---------------------------------------------------------------------------------------------------------

    #[test]
    fn gog_dispatch_the_presence_exit_drain_with_no_context_answers_false_at_once() {
        let started = Instant::now();
        assert!(!presence_exit_drain_over(
            None,
            &RunnerHost::default(),
            Duration::from_secs(3)
        ));
        // The production entry is the same before the install (the process-wide context is unset in a unit test).
        assert!(!presence_exit_drain(Duration::from_secs(3)));
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    /// A signed-in online context: the drain sends the one DELETE and, once it is answered, the drain did not overrun.
    #[test]
    fn gog_dispatch_the_presence_exit_drain_sends_one_delete_and_does_not_overrun_an_answered_one()
    {
        let home = FakeHome::new("gog-shell-presence-drain-");
        let http = BootHttp::new(false);
        let (ctx, _runner) = boot_ctx(&home, None, Platform::Linux, http.clone(), Vec::new(), true);
        let overran =
            presence_exit_drain_over(Some(&ctx), &RunnerHost::default(), Duration::from_secs(3));
        assert!(!overran, "an answered delete is not an overrun");
        assert_eq!(http.presence_requests(), 1, "one presence DELETE");
    }

    /// The probe edge (exit budget): a DELETE that never answers ends the drain at its bound, with the overrun answer, so the
    /// exit still finishes inside the 5 s budget and the deadline line can name `gog-presence`.
    #[test]
    fn gog_dispatch_the_presence_exit_drain_over_a_stalled_delete_answers_the_overrun_within_the_bound(
    ) {
        let home = FakeHome::new("gog-shell-presence-drain-stall-");
        let http = BootHttp::new(true);
        let (ctx, _runner) = boot_ctx(&home, None, Platform::Linux, http.clone(), Vec::new(), true);
        let bound = Duration::from_millis(300);
        let started = Instant::now();
        let overran = presence_exit_drain_over(Some(&ctx), &RunnerHost::default(), bound);
        let took = started.elapsed();
        assert!(overran, "a delete that never answers is an overrun");
        assert_eq!(
            http.presence_requests(),
            1,
            "the delete was sent and stalled"
        );
        assert!(took >= bound, "the drain ended before its bound: {took:?}");
        assert!(
            took < bound + Duration::from_secs(2),
            "the drain overstayed its bound: {took:?}"
        );
    }

    /// Called from inside a runtime it runs nothing (a runtime thread must not block): the exit drains run on plain threads.
    #[test]
    fn gog_dispatch_the_presence_exit_drain_inside_a_runtime_runs_nothing() {
        let home = FakeHome::new("gog-shell-presence-drain-rt-");
        let http = BootHttp::new(true);
        let (ctx, _runner) = boot_ctx(&home, None, Platform::Linux, http.clone(), Vec::new(), true);
        let overran = tauri::async_runtime::block_on(async {
            presence_exit_drain_over(
                Some(&ctx),
                &RunnerHost::default(),
                Duration::from_millis(50),
            )
        });
        assert!(!overran);
        assert_eq!(http.presence_requests(), 0);
    }

    /// The production half of this file (the test module cut off).
    fn production_source() -> &'static str {
        let source = include_str!("gog_dispatch.rs");
        &source[..source.find("#[cfg(test)]").unwrap()]
    }
}
