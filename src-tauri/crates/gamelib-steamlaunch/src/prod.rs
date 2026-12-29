//! The Tauri-free production port implementations (90.2-05).
//!
//! Each one calls its crate in process. Every method is synchronous. The ports' rule is a plain thread,
//! never an async task; the few that drive a future build a current-thread runtime for that one call, on
//! a thread of their own when called inside a runtime, so they also run from a blocking-pool worker
//! (90.2-41).
//!
//! | Port | Production |
//! | --- | --- |
//! | [`LaunchOwner`] | [`SteamlibOwner`]: `gamelib_steamlib` dispatch and its installed owner |
//! | [`PollOps`] | [`SteampollOps`]: `gamelib_steampoll::dispatch` |
//! | [`InstallOps`] | [`SteaminstallOps`]: `gamelib_steaminstall::ops::dispatch` over the installed ctx |
//! | [`StoreEnrich`] | [`SteamcmStoreEnrich`]: `gamelib_steamcm::dispatch("steamcm_store_enrich")` |
//! | [`AuthTrigger`] | [`SteamsvcAuthTrigger`]: the installed Steam services |
//! | [`Flights`] | [`FunnelFlights`]: `gamelib_launch` `LaunchFlights` |
//! | [`Recent`] | [`InfoRecent`]: `gamelib_info::recent::add` |
//! | [`ProcSpawn`] | [`ProcSpawner`]: `gamelib_proc` (`SpecProcRunner`, `ProcGameSpawner`) |
//! | [`StampedKill`] | [`ProcStampedKill`]: `gamelib_proc::probe` and `signal_stamped_pid` (90.2-11) |
//! | [`LaunchStore`] | [`HostLaunchStore`]: the shell's `gamelib_store` host |
//! | [`Clock`] | [`SystemClock`] |
//! | [`Files`] | [`StdFiles`] |
//! | [`BridgeProbes`] (`direct`, 97-06) | [`ProdBridgeProbes`]: the direct ports and `gamelib-steambridge`'s file reads and PE scans |
//! | [`ProcFacts`] (`procscan`) | [`HostProcFacts`] |
//! | [`SteamLibraries`] (`stop`) | [`SettingsSteamLibraries`] |
//! | [`TrackedRuns`] (`stop`) | [`FunnelTrackedRuns`]: `gamelib_launch` `launch_tracked_kill` |
//!
//! [`Frontend`](crate::ports::Frontend), [`Opener`](crate::ports::Opener),
//! [`Notifier`](crate::ports::Notifier), [`SteamWindow`](crate::ports::SteamWindow),
//! [`NetworkState`](crate::ports::NetworkState) and [`EngineOps`](crate::ports::EngineOps) are the
//! shell's (90.2-20), as are the [`LaunchPaths`](crate::ports::LaunchPaths).
//!
//! [`StampedKill::signal`] is 90.2-06's `signal_stamped_pid` (wired by 90.2-11). [`LaunchOwner::running_bridged_app_id`] reads 90.2-07's owner
//! `running_bridged_app_id` and answers [`NOT_READY`] only before the owner is installed, so a caller
//! that needs the running bridged app refuses then.
//!
//! Processes (D-19): helpers run through `gamelib_proc::SpecProcRunner` (`SpawnClass::Helper`: own
//! process group or kill-on-close Job, registered in the `ChildSet`, ended by the app-wide shutdown
//! token and by this spawner's own); the direct launch runs through `gamelib_launch`'s
//! `ProcGameSpawner` (`gamelib_proc::spawn_game_tracked`, `SpawnClass::Game`). Nothing here builds a
//! process by hand; the one signal is `gamelib_proc::signal_stamped_pid`, to a single stamped pid.
//!
//! Secret hygiene (T-28-04): no argument or reply is logged or formatted into an error; failures carry
//! fixed codes.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gamelib_core::process::{ProcSpec, SpecRunner};
use gamelib_core::shutdown::Shutdown;
use gamelib_info::cache_view::js_date_string;
use gamelib_info::ctx::InfoCtx;
use gamelib_info::recent::{self, AddArgs};
use gamelib_launch::funnel::flights::{Enter, FlightGuard, FlightJoin, LaunchFlights};
use gamelib_launch::game::spawn::{GameSpawn as LaunchGameSpawn, GameSpawner, ProcGameSpawner};
use gamelib_proc::{
    probe, signal_stamped_pid, SpecProcRunner, StampedOutcome, StampedPid, StampedSignal,
};
use gamelib_steambridge::drm_stamp::{
    detect_exe_steam_drm_with, detect_launch_drm_wrapper_with, DrmSignal, Wrapper,
};
use gamelib_steambridge::install::root::resolve_bridge_game_install_root;
use gamelib_steambridge::launch_exe::resolve_launch_exe;
use gamelib_steambridge::ports::{BridgeCtx, PeScans};
use gamelib_steambridge::walk::{
    find_runtime_loaded_steam_api_dlls, find_unreal_layout, resolve_walk_root,
};
use gamelib_steaminstall::bridge_facts::{
    bottle_dir, bridge_bottle_name_for, find_bridge_install_bottle,
};
use gamelib_steaminstall::update::UpdateSettings;
use gamelib_steamlib::owner::Owner;
use gamelib_steamsvc::trigger::SteamAuthTrigger;
use gamelib_store::host::{plain_segment, CasOutcome, Origin, Store, StoreHost};
use gamelib_store::json::Json;
use gamelib_store::table::row_for_key;
use serde_json::Value;

use crate::direct::{
    bridge_direct_launch_verdict, known_fix_says_ceg, read_launch_entry, BridgeInstall,
    BridgeProbes, BridgeVerdicts, KnownFixDrm, LaunchEntry, LaunchPics, PeDrm, PeImports, Reason,
    Verdict,
};
use crate::ports::{
    AuthTrigger, Clock, FileStat, Files, FlightBegin, Flights, GameExit, GameSpawn, GameStarted,
    InstallOps, LaunchCtx, LaunchOwner, LaunchStore, LaunchStoreName, NetworkState, OnGameExit,
    PollOps, ProcSpawn, Recent, Signal, Signalled, SpawnClass, SpawnOutput, SpawnRequest,
    SpawnWait, StampedKill, StoreEnrich, NOT_READY, TIMEOUT,
};
use crate::procscan::ProcFacts;
use crate::stop::{SteamLibraries, TrackedRuns};

/// The `Err` a future-driving method answers when its runtime thread cannot start or panics.
pub const RUNTIME_FAILED: &str = "steamlaunch:runtime";
/// The `Err` [`SteamsvcAuthTrigger`] answers before the shell installed the Steam services.
pub const SERVICES_NOT_READY: &str = "steamsvc:not-ready";
/// The `Err` of a store key that cannot be one record (empty, dotted, reserved or too long).
pub const BAD_KEY: &str = "steamlaunch:bad-key";
/// The `Err` of a store write the host refused.
pub const STORE_WRITE: &str = "steamlaunch:store-write";
/// The `Err` of a spawn the OS refused (the game binary, a thread).
pub const SPAWN_FAILED: &str = "steamlaunch:spawn-failed";

/// How long a [`SpawnWait::Detached`] helper may run before it is ended. Only `open -g` is detached
/// today, which hands the URL to the OS and exits at once.
pub const DETACHED_BOUND: Duration = Duration::from_secs(30);
/// How long Play waits to learn whether a [`SpawnWait::Detached`] helper started (90.5-06 todo 21). A
/// spawn error, or an exit that is not zero, inside it answers as a failure; a helper still running at the
/// bound is treated as started and keeps running (to [`DETACHED_BOUND`]) behind the answer.
pub const DETACHED_START_WAIT: Duration = Duration::from_secs(2);
/// The capture cap on one helper's stdout and on its stderr (a `ps -A -ww` on a busy host is well
/// under it).
pub const HELPER_MAX_BUFFER: usize = 4 * 1024 * 1024;
/// How often [`SystemClock::sleep`] looks at the shutdown token: the most an exit waits on a sleeper.
pub const SLEEP_SLICE: Duration = Duration::from_millis(50);
/// The most join ids [`FunnelFlights`] keeps for waits that have not come yet; the oldest goes first.
pub const MAX_PARKED_JOINS: usize = 256;
/// The longest store key the launch stores take (an appId is at most 10 digits).
pub const MAX_KEY_LEN: usize = 64;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// A port's one argument object as the dispatcher's argument list: `Null` is no argument (`[]`).
fn wire_args(args: Value) -> Vec<Value> {
    if args.is_null() {
        Vec::new()
    } else {
        vec![args]
    }
}

/// Runs `fut` to completion on a current-thread runtime built for this one call. Called from a plain
/// thread it runs there; called from inside a tokio runtime (a blocking-pool worker, where `block_on`
/// would panic) it runs on one fresh thread named `steamlaunch-block-on` that builds the runtime and is
/// joined before this returns. The caller holds its own shutdown registrant and the future carries its
/// own bound, so no wait without a limit is added (T-90.2-96). A thread that cannot start, or a panic,
/// answers `steamlaunch:runtime`.
fn block_on_local<F>(fut: F) -> Result<F::Output, String>
where
    F: std::future::Future + Send,
    F::Output: Send,
{
    fn run<F: std::future::Future>(fut: F) -> Result<F::Output, String> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|_| RUNTIME_FAILED.to_string())?;
        Ok(runtime.block_on(fut))
    }
    if tokio::runtime::Handle::try_current().is_err() {
        return run(fut);
    }
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("steamlaunch-block-on".into())
            .spawn_scoped(scope, move || run(fut))
            .map_err(|_| RUNTIME_FAILED.to_string())?
            .join()
            .map_err(|_| RUNTIME_FAILED.to_string())?
    })
}

// ---------------------------------------------------------------------------------------------
// The owner, the poll crate, the install crate, the CM client and the services
// ---------------------------------------------------------------------------------------------

/// [`LaunchOwner`] over `gamelib_steamlib`: ops through its dispatcher, reads through the owner the
/// shell installed (`dispatch::facade`). Before the owner is installed every read answers absent.
pub struct SteamlibOwner;

fn owner() -> Option<Owner> {
    gamelib_steamlib::dispatch::facade::current()
}

impl LaunchOwner for SteamlibOwner {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        gamelib_steamlib::dispatch::dispatch(op, &wire_args(args))
    }

    fn entry(&self, app_id: &str) -> Option<Value> {
        owner()?.get(app_id).map(|entry| entry.to_value())
    }

    fn metadata(&self, app_id: &str) -> Option<Value> {
        owner()?
            .metadata_entry(app_id)
            .map(|entry| entry.to_value())
    }

    fn bridge_failed(&self, app_id: &str) -> bool {
        owner().is_some_and(|o| o.bridge_failed_ids().iter().any(|id| id == app_id))
    }

    fn running_bridged_app_id(&self) -> Result<u32, String> {
        // The owner's per-boot bridge-session set (96.2-10), which the Rust bridge session writes. Before the owner is installed the answer is "cannot say", so a caller
        // refuses rather than reading an empty set as "nothing runs".
        owner()
            .map(|o| o.running_bridged_app_id())
            .ok_or_else(|| NOT_READY.to_string())
    }
}

/// [`PollOps`] over `gamelib_steampoll::dispatch`.
pub struct SteampollOps;

impl PollOps for SteampollOps {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        gamelib_steampoll::dispatch(op, &wire_args(args))
    }
}

/// [`InstallOps`] over `gamelib_steaminstall::ops::dispatch` with the install ctx the shell installed
/// (`ctx::current()`; none answers the install crate's own not-ready) and the shell's settings facts.
pub struct SteaminstallOps {
    settings: Box<dyn Fn() -> UpdateSettings + Send + Sync>,
}

impl SteaminstallOps {
    /// `settings` is read on every op, so a changed Steam path is seen by the next one.
    pub fn new(settings: Box<dyn Fn() -> UpdateSettings + Send + Sync>) -> SteaminstallOps {
        SteaminstallOps { settings }
    }
}

impl InstallOps for SteaminstallOps {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        let ctx = gamelib_steaminstall::ctx::current();
        gamelib_steaminstall::ops::dispatch(
            op,
            ctx.as_deref(),
            &(self.settings)(),
            &wire_args(args),
        )
    }
}

/// [`StoreEnrich`] over `gamelib_steamcm::dispatch("steamcm_store_enrich")`. The steamcm facade drives
/// the call on its own runtime and refuses inside any runtime, so it runs on a thread of its own and
/// this waits for it within `bound`. A call past the bound answers [`TIMEOUT`] and its thread is left
/// to finish on its own (steamcm's HTTP client bounds every request), its late answer dropped; it holds
/// no registrant, so exit never waits on it.
pub struct SteamcmStoreEnrich;

impl StoreEnrich for SteamcmStoreEnrich {
    fn enrich(&self, args: Value, bound: Duration) -> Result<Value, String> {
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("steamlaunch-enrich".into())
            .spawn(move || {
                let _ = tx.send(gamelib_steamcm::dispatch("steamcm_store_enrich", &[args]));
            })
            .map_err(|_| SPAWN_FAILED.to_string())?;
        match rx.recv_timeout(bound) {
            Ok(reply) => reply,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(TIMEOUT.to_string()),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Err("steamcm_store_enrich:panic".to_string())
            }
        }
    }
}

/// GameLib's own Steam account as a SteamID64, from the persisted sign-in of the installed Steam
/// services. No services, no stored id or one that does not parse is `None`.
pub fn persisted_steam_id64() -> Option<u64> {
    gamelib_steamsvc::services::current()?
        .policy
        .persisted_steam_id64()?
        .parse()
        .ok()
}

/// [`AuthTrigger`] over the installed Steam services (`gamelib_steamsvc::services::current()`).
pub struct SteamsvcAuthTrigger;

impl AuthTrigger for SteamsvcAuthTrigger {
    fn note(&self, trigger: &str) -> Result<(), String> {
        let Some(trigger) = SteamAuthTrigger::from_label(trigger) else {
            return Err("steamsvc_note_auth_trigger:bad-args".to_string());
        };
        let Some(services) = gamelib_steamsvc::services::current() else {
            return Err(SERVICES_NOT_READY.to_string());
        };
        services.note_auth_trigger(trigger);
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// The launch funnel and recents
// ---------------------------------------------------------------------------------------------

/// [`Flights`] over the shell's one `LaunchFlights` table. A lead this crate takes keeps its
/// `FlightGuard` here (never in the table's sidecar-owned side table, which a sidecar restart
/// releases); a join keeps its `FlightJoin` until its wait. Ids are minted here, opaque to callers.
pub struct FunnelFlights {
    flights: LaunchFlights,
    shutdown: Shutdown,
    leads: Mutex<HashMap<String, FlightGuard>>,
    joins: Mutex<VecDeque<(String, FlightJoin)>>,
    minted: Mutex<u64>,
}

impl FunnelFlights {
    /// `flights` is the funnel's table (a clone shares it); a wait races `shutdown`'s token.
    pub fn new(flights: LaunchFlights, shutdown: Shutdown) -> FunnelFlights {
        FunnelFlights {
            flights,
            shutdown,
            leads: Mutex::new(HashMap::new()),
            joins: Mutex::new(VecDeque::new()),
            minted: Mutex::new(0),
        }
    }

    fn mint(&self, kind: &str) -> String {
        let mut minted = locked(&self.minted);
        *minted += 1;
        format!("steamlaunch-{kind}-{:016x}", *minted)
    }
}

impl Flights for FunnelFlights {
    fn begin(&self, runner: &str, app_name: &str) -> Result<FlightBegin, String> {
        match self.flights.enter(runner, app_name) {
            Enter::Lead(guard) => {
                let id = self.mint("lead");
                locked(&self.leads).insert(id.clone(), guard);
                Ok(FlightBegin::Lead(id))
            }
            Enter::Join(join) => {
                let id = self.mint("join");
                let mut joins = locked(&self.joins);
                if joins.len() >= MAX_PARKED_JOINS {
                    // The oldest join goes; its wait, if it ever comes, answers abandoned.
                    joins.pop_front();
                }
                joins.push_back((id.clone(), join));
                Ok(FlightBegin::Join(id))
            }
        }
    }

    fn wait(&self, join_id: &str) -> Result<Value, String> {
        let join = {
            let mut joins = locked(&self.joins);
            let at = joins.iter().position(|(id, _)| id == join_id);
            at.and_then(|at| joins.remove(at)).map(|(_, join)| join)
        };
        let Some(join) = join else {
            return Err(gamelib_launch::funnel::flights::ABANDONED.to_string());
        };
        let shutdown = self.shutdown.clone();
        block_on_local(async move { join.wait(&shutdown).await })?.map_err(str::to_string)
    }

    fn end(&self, flight_id: &str, result: Value) -> bool {
        if let Some(guard) = locked(&self.leads).remove(flight_id) {
            guard.settle(result);
            return true;
        }
        false
    }
}

/// [`Recent`] over `gamelib_info::recent::add` with the shell's info context.
pub struct InfoRecent {
    ctx: Arc<InfoCtx>,
}

impl InfoRecent {
    pub fn new(ctx: Arc<InfoCtx>) -> InfoRecent {
        InfoRecent { ctx }
    }
}

impl Recent for InfoRecent {
    fn add(&self, args: Value) -> Result<(), String> {
        let args: AddArgs =
            serde_json::from_value(args).map_err(|_| "info_recent_add:bad-args".to_string())?;
        recent::add(&self.ctx, args)
    }
}

// ---------------------------------------------------------------------------------------------
// Processes (D-19)
// ---------------------------------------------------------------------------------------------

/// [`ProcSpawn`] over `gamelib_proc`. A helper run is a `SpecProcRunner` spec: argv only, null stdin,
/// no console window on Windows, the request's bound, and `shutdown`'s token as its cancel (the
/// app-wide token ends it too). A detached helper runs the same way on a thread of its own, bounded by
/// [`DETACHED_BOUND`] and holding a registrant while it runs. A game goes through
/// `ProcGameSpawner`, and a thread of its own waits for the leader's exit.
pub struct ProcSpawner {
    shutdown: Shutdown,
}

impl ProcSpawner {
    pub fn new(shutdown: Shutdown) -> ProcSpawner {
        ProcSpawner { shutdown }
    }

    fn spec(&self, req: &SpawnRequest, bound: Duration) -> Option<ProcSpec> {
        let (program, args) = req.argv.split_first()?;
        let mut spec = ProcSpec::new(req.label, program.clone());
        spec.argv = args.to_vec();
        spec.timeout = Some(bound);
        spec.max_buffer = HELPER_MAX_BUFFER;
        spec.hide_window = true;
        spec.cancel = Some(self.shutdown.token());
        Some(spec)
    }
}

fn spawn_failure(reason: &str) -> SpawnOutput {
    SpawnOutput {
        code: None,
        stdout: String::new(),
        stderr: reason.to_string(),
        timed_out: false,
    }
}

/// A helper that did not run: the reason is the spawner's own fixed `steamlaunch:...` word, logged with
/// the helper's label and nothing else (never argv, stdout or stderr: T-90.2-72).
fn did_not_run(req: &SpawnRequest, reason: &str) -> SpawnOutput {
    log::warn!("steamlaunch: helper {} did not run: {reason}", req.label);
    spawn_failure(reason)
}

/// What a detached helper that ended inside [`DETACHED_START_WAIT`] answers. A program that could not be
/// spawned (no code, no signal, not cancelled or timed out) answers the spawner's did-not-run shape; a
/// non-zero exit answers its code and stderr; anything else (a zero exit, a signal, a cancelled or timed
/// out run) answers as started. Never logs argv or stderr (T-90.2-72, T-90.5-14).
fn detached_answer(label: &str, out: gamelib_core::process::SpecOutput) -> SpawnOutput {
    match out.code {
        None if out.signal.is_none() && !out.cancelled && !out.timed_out => {
            log::warn!("steamlaunch: helper {label} did not run: {SPAWN_FAILED}");
            spawn_failure(SPAWN_FAILED)
        }
        Some(code) if code != 0 => {
            log::warn!("steamlaunch: helper {label} exited with code {code}");
            SpawnOutput {
                code: Some(code),
                stdout: String::new(),
                stderr: out.stderr,
                timed_out: false,
            }
        }
        _ => SpawnOutput::default(),
    }
}

impl ProcSpawn for ProcSpawner {
    fn spawn(&self, req: SpawnRequest) -> SpawnOutput {
        if req.class != SpawnClass::Helper {
            return did_not_run(&req, "steamlaunch:game-class-through-spawn");
        }
        match req.wait {
            SpawnWait::Output(bound) => {
                let Some(spec) = self.spec(&req, bound) else {
                    return did_not_run(&req, "steamlaunch:empty-argv");
                };
                match block_on_local(SpecProcRunner.run(spec, None)) {
                    Ok(out) => SpawnOutput {
                        code: out.code,
                        stdout: out.stdout,
                        stderr: out.stderr,
                        timed_out: out.timed_out,
                    },
                    Err(reason) => did_not_run(&req, &reason),
                }
            }
            SpawnWait::Detached => {
                let Some(spec) = self.spec(&req, DETACHED_BOUND) else {
                    return did_not_run(&req, "steamlaunch:empty-argv");
                };
                let registrant = self.shutdown.register("steamlaunch-detached-helper");
                let label = req.label;
                // The thread reports what the spawn came to; the one slot never blocks its send, so a
                // thread whose caller has stopped waiting just ends.
                let (outcome, started_at) = mpsc::sync_channel::<SpawnOutput>(1);
                let started = std::thread::Builder::new()
                    .name("steamlaunch-helper".into())
                    .spawn(move || {
                        let _registrant = registrant;
                        let answer = match block_on_local(SpecProcRunner.run(spec, None)) {
                            Ok(out) => detached_answer(label, out),
                            Err(reason) => {
                                log::warn!("steamlaunch: helper {label} did not run: {reason}");
                                spawn_failure(SPAWN_FAILED)
                            }
                        };
                        let _ = outcome.send(answer);
                    });
                if started.is_err() {
                    return did_not_run(&req, SPAWN_FAILED);
                }
                match started_at.recv_timeout(DETACHED_START_WAIT) {
                    Ok(answer) => answer,
                    Err(mpsc::RecvTimeoutError::Timeout) => SpawnOutput::default(),
                    // The thread ended without answering (it panicked): nothing is known to have started.
                    Err(mpsc::RecvTimeoutError::Disconnected) => did_not_run(&req, SPAWN_FAILED),
                }
            }
        }
    }

    fn spawn_game(&self, game: GameSpawn, on_exit: OnGameExit) -> Result<GameStarted, String> {
        let Some((program, args)) = game.argv.split_first() else {
            return Err("steamlaunch:empty-argv".to_string());
        };
        let cwd = game.cwd.as_ref().map(|p| p.to_string_lossy().into_owned());
        let spec = LaunchGameSpawn {
            program,
            argv: args,
            env: &game.env,
            cwd: cwd.as_deref(),
            capture: &game.capture,
            // The game's own program: a console here is the game's.
            hide_console: false,
        };
        let mut handle = ProcGameSpawner.spawn(&spec).map_err(|e| e.to_string())?;
        let started = GameStarted {
            pid: handle.pid,
            stamp: handle.stamp,
        };
        // The game outlives GameLib (SpawnClass::Game): its waiter holds no registrant, so exit never
        // waits on a game.
        std::thread::Builder::new()
            .name("steamlaunch-game-wait".into())
            .spawn(move || {
                let code = match handle.wait_leader_exit() {
                    Ok(()) => handle.reap_status().ok().and_then(|s| s.code()),
                    Err(_) => None,
                };
                on_exit(GameExit { code });
            })
            .map_err(|_| SPAWN_FAILED.to_string())?;
        Ok(started)
    }
}

/// [`StampedKill`] over `gamelib_proc`: the stamp is `probe::start_time` of a pid that is alive, and `signal` is 90.2-06's
/// `signal_stamped_pid` (90.2-11), which signals exactly one pid and only while it still carries the
/// stamp it was found with. Never a group, never a tree.
///
/// [`Signal::Term`] is SIGTERM on unix. On Windows there is no catchable terminate for an arbitrary
/// process: the polite request is the caller's own `taskkill /PID` helper spawn, so `Term` answers
/// [`TERM_UNSUPPORTED`] there and signals nothing; [`Signal::Kill`] is `TerminateProcess`.
pub struct ProcStampedKill;

/// The `Err` [`ProcStampedKill::signal`] answers for [`Signal::Term`] on Windows.
pub const TERM_UNSUPPORTED: &str = "steamlaunch:term-unsupported";
/// The `Err` [`ProcStampedKill::signal`] answers for pid 0 or 1 (never signalled, never read).
pub const PID_REFUSED: &str = "steamlaunch:pid-refused";

impl StampedKill for ProcStampedKill {
    fn stamp_of(&self, pid: u32) -> Option<u64> {
        // Windows keeps an exited process readable, start time included, for as long as any program holds a handle to
        // it, and Steam holds one to the games it starts. The stamp alone would call such a game running for ever.
        probe::is_alive(pid)
            .then(|| probe::start_time(pid))
            .flatten()
    }

    fn signal(&self, pid: u32, stamp: u64, sig: Signal) -> Result<Signalled, String> {
        let signal = match sig {
            #[cfg(unix)]
            Signal::Term => StampedSignal::Term,
            #[cfg(not(unix))]
            Signal::Term => return Err(TERM_UNSUPPORTED.to_string()),
            Signal::Kill => StampedSignal::Kill,
        };
        match signal_stamped_pid(StampedPid { pid, stamp }, signal) {
            StampedOutcome::Terminated | StampedOutcome::Killed => Ok(Signalled::Sent),
            StampedOutcome::NotOurs => Ok(Signalled::NotOurs),
            StampedOutcome::Gone => Ok(Signalled::Gone),
            StampedOutcome::Refused => Err(PID_REFUSED.to_string()),
        }
    }
}

/// [`ProcFacts`] over the OS: `/proc/<pid>/exe`, `canonicalize`, and the `%SystemRoot%` the shell read
/// at boot (this crate reads no environment of its own).
pub struct HostProcFacts {
    system_root: Option<String>,
}

impl HostProcFacts {
    /// `system_root` is `%SystemRoot%` as the shell read it (`None` off Windows or when unset).
    pub fn new(system_root: Option<String>) -> HostProcFacts {
        HostProcFacts { system_root }
    }
}

impl ProcFacts for HostProcFacts {
    fn read_exe(&self, pid: u32) -> Option<String> {
        fs::read_link(format!("/proc/{pid}/exe"))
            .ok()
            .map(|p| p.to_string_lossy().into_owned())
    }

    fn realpath(&self, path: &str) -> String {
        fs::canonicalize(path)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| path.to_string())
    }

    fn system_root(&self) -> Option<String> {
        self.system_root.clone()
    }
}

/// [`SteamLibraries`] over `gamelib_steaminstall::location::steam_libraries` and the shell's
/// `defaultSteamPath` setting, read on every call so a changed Steam path is seen by the next stop.
pub struct SettingsSteamLibraries {
    default_steam_path: Box<dyn Fn() -> Option<String> + Send + Sync>,
}

impl SettingsSteamLibraries {
    /// `default_steam_path` answers the `defaultSteamPath` setting, `None` when the settings cannot be
    /// read (the libraries then cannot be read either).
    pub fn new(
        default_steam_path: Box<dyn Fn() -> Option<String> + Send + Sync>,
    ) -> SettingsSteamLibraries {
        SettingsSteamLibraries { default_steam_path }
    }
}

/// The `Err` [`SettingsSteamLibraries`] answers when the settings cannot be read.
pub const NO_STEAM_PATH: &str = "steamlaunch:no-steam-path";

impl SteamLibraries for SettingsSteamLibraries {
    fn steam_libraries(&self) -> Result<Vec<String>, String> {
        let path = (self.default_steam_path)().ok_or_else(|| NO_STEAM_PATH.to_string())?;
        Ok(gamelib_steaminstall::location::steam_libraries(&path))
    }
}

/// [`TrackedRuns`] over the launch funnel's tracked-run table (`launch_tracked_kill`, the TS
/// `killTracked`), on the funnel context the shell built. Bounded by the funnel's own kill grace.
pub struct FunnelTrackedRuns {
    funnel: Arc<gamelib_launch::ctx::LaunchCtx>,
}

impl FunnelTrackedRuns {
    pub fn new(funnel: Arc<gamelib_launch::ctx::LaunchCtx>) -> FunnelTrackedRuns {
        FunnelTrackedRuns { funnel }
    }
}

impl TrackedRuns for FunnelTrackedRuns {
    fn kill_tracked(&self, runner: &str, key: &str) -> Result<usize, String> {
        let filter = serde_json::json!({ "runner": runner, "key": key });
        let ended = gamelib_launch::dispatch_sync("launch_tracked_kill", &[filter], &self.funnel)?;
        Ok(ended.as_u64().unwrap_or(0) as usize)
    }
}

// ---------------------------------------------------------------------------------------------
// Stores, settings, time and files
// ---------------------------------------------------------------------------------------------

/// Whether `key` can be one record of a launch store: plain (no dot, which the store reads as a path),
/// not a reserved `__` key, not empty and not long.
fn record_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= MAX_KEY_LEN
        && !key.starts_with("__")
        && !key.contains('.')
        && plain_segment(key)
}

/// [`LaunchStore`] over the shell's `gamelib_store` host, so every change applies with origin Rust and
/// reaches the sidecar's mirror. Both launch stores are TS `CacheStore`s with no lifespan: a write also
/// writes `__timestamp.<key>` and a removal drops it. Settings are read from the documents under
/// `app_folder` (a document that does not exist is not created); the `.bridge` record goes through the
/// steamlib owner's `steam_metadata` sub-key writes (D-17).
pub struct HostLaunchStore {
    host: Arc<StoreHost>,
    user_data: PathBuf,
    app_folder: PathBuf,
}

impl HostLaunchStore {
    pub fn new(host: Arc<StoreHost>, user_data: PathBuf, app_folder: PathBuf) -> HostLaunchStore {
        HostLaunchStore {
            host,
            user_data,
            app_folder,
        }
    }

    fn open(&self, store: LaunchStoreName) -> Option<Arc<Store>> {
        let row = row_for_key(store.table_key())?;
        let name = row.name.as_deref()?;
        let path = self.user_data.join(&row.dir).join(format!("{name}.json"));
        self.host.open_row(row, path).ok()
    }

    fn open_existing_doc(&self, key: &str, path: PathBuf) -> Option<Arc<Store>> {
        if !path.is_file() {
            return None;
        }
        self.host.open_doc(key, path).ok()
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl LaunchStore for HostLaunchStore {
    fn get(&self, store: LaunchStoreName, key: &str) -> Option<Value> {
        if !record_key(key) {
            return None;
        }
        self.open(store)?.get(key).map(|v| v.to_value())
    }

    fn set(&self, store: LaunchStoreName, key: &str, value: Value) -> Result<(), String> {
        if !record_key(key) {
            return Err(BAD_KEY.to_string());
        }
        let doc = self.open(store).ok_or_else(|| STORE_WRITE.to_string())?;
        doc.set(key, Json::from(value))
            .map_err(|_| STORE_WRITE.to_string())?;
        let stamp = Json::Str(js_date_string(now_ms() as i64));
        doc.set(&format!("__timestamp.{key}"), stamp)
            .map_err(|_| STORE_WRITE.to_string())
    }

    fn remove(&self, store: LaunchStoreName, key: &str) -> Result<bool, String> {
        if !record_key(key) {
            return Err(BAD_KEY.to_string());
        }
        let doc = self.open(store).ok_or_else(|| STORE_WRITE.to_string())?;
        let had = doc.remove(key).map_err(|_| STORE_WRITE.to_string())?;
        doc.remove(&format!("__timestamp.{key}"))
            .map_err(|_| STORE_WRITE.to_string())?;
        Ok(had)
    }

    fn remove_if_unchanged(
        &self,
        store: LaunchStoreName,
        key: &str,
        expected: &Value,
    ) -> Result<bool, String> {
        if !record_key(key) {
            return Err(BAD_KEY.to_string());
        }
        let doc = self.open(store).ok_or_else(|| STORE_WRITE.to_string())?;
        let outcome = doc
            .remove_if_unchanged(key, &Json::from(expected.clone()), Origin::Rust)
            .map_err(|_| STORE_WRITE.to_string())?;
        if !matches!(outcome, CasOutcome::Applied(_)) {
            return Ok(false);
        }
        // The stamp goes in a second call, as in `remove`; a writer in the gap loses only its stamp.
        doc.remove(&format!("__timestamp.{key}"))
            .map_err(|_| STORE_WRITE.to_string())?;
        Ok(true)
    }

    fn keys(&self, store: LaunchStoreName) -> Vec<String> {
        let Some(doc) = self.open(store) else {
            return Vec::new();
        };
        doc.snapshot()
            .into_iter()
            .map(|(key, _)| key)
            .filter(|key| key != "__timestamp" && !key.starts_with("__"))
            .collect()
    }

    fn global_settings(&self) -> Option<Value> {
        let doc = self.open_existing_doc("settings/global", self.app_folder.join("config.json"))?;
        doc.get("defaultSettings").map(|v| v.to_value())
    }

    fn game_settings(&self, app_id: &str) -> Option<Value> {
        if !record_key(app_id) {
            return None;
        }
        let path = self
            .app_folder
            .join("GamesConfig")
            .join(format!("{app_id}.json"));
        let doc = self.open_existing_doc(&format!("GamesConfig/{app_id}"), path)?;
        doc.get(app_id).map(|v| v.to_value())
    }

    fn bridge_record(&self, app_id: &str) -> Option<Value> {
        owner()?
            .metadata_entry(app_id)?
            .to_value()
            .get("bridge")
            .cloned()
    }

    fn replace_bridge_record(&self, app_id: &str, record: Option<Value>) -> Result<bool, String> {
        let owner = owner().ok_or_else(|| NOT_READY.to_string())?;
        if owner.metadata_entry(app_id).is_none() {
            return Ok(false);
        }
        match record {
            Some(record) => owner
                .set_metadata_subkey(app_id, "bridge", Json::from(record))
                .map_err(|_| STORE_WRITE.to_string()),
            None => owner
                .remove_metadata_subkey(app_id, "bridge")
                .map(|_| true)
                .map_err(|_| STORE_WRITE.to_string()),
        }
    }

    fn set_metadata_subkey(&self, app_id: &str, key: &str, value: Value) -> Result<bool, String> {
        let owner = owner().ok_or_else(|| NOT_READY.to_string())?;
        if owner.metadata_entry(app_id).is_none() {
            return Ok(false);
        }
        owner
            .set_metadata_subkey(app_id, key, Json::from(value))
            .map_err(|_| STORE_WRITE.to_string())
    }
}

/// [`Clock`] over the wall clock. A sleep waits in [`SLEEP_SLICE`] slices and ends at the first one
/// after `shutdown`'s token is cancelled.
pub struct SystemClock {
    shutdown: Shutdown,
}

impl SystemClock {
    pub fn new(shutdown: Shutdown) -> SystemClock {
        SystemClock { shutdown }
    }
}

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        now_ms()
    }

    fn sleep(&self, duration: Duration) -> bool {
        let token = self.shutdown.token();
        let deadline = Instant::now() + duration;
        loop {
            if token.is_cancelled() {
                return false;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            std::thread::sleep(left.min(SLEEP_SLICE));
        }
    }
}

/// [`Files`] over `std::fs`, every read bounded.
pub struct StdFiles;

fn mtime_ms(meta: &fs::Metadata) -> Option<u64> {
    meta.modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as u64)
}

impl Files for StdFiles {
    fn stat(&self, path: &Path) -> Option<FileStat> {
        let meta = fs::metadata(path).ok()?;
        Some(FileStat {
            is_file: meta.is_file(),
            is_dir: meta.is_dir(),
            len: meta.len(),
            mtime_ms: mtime_ms(&meta),
        })
    }

    fn read(&self, path: &Path, max_len: u64) -> Result<Vec<u8>, String> {
        let file = fs::File::open(path).map_err(|_| "steamlaunch:read".to_string())?;
        let mut out = Vec::new();
        // One byte past the cap tells a file that grew past it from one that fits.
        file.take(max_len.saturating_add(1))
            .read_to_end(&mut out)
            .map_err(|_| "steamlaunch:read".to_string())?;
        if out.len() as u64 > max_len {
            return Err("steamlaunch:too-large".to_string());
        }
        Ok(out)
    }

    fn read_range(&self, path: &Path, offset: u64, len: u64) -> Result<Vec<u8>, String> {
        let mut file = fs::File::open(path).map_err(|_| "steamlaunch:read".to_string())?;
        file.seek(SeekFrom::Start(offset))
            .map_err(|_| "steamlaunch:read".to_string())?;
        let mut out = Vec::new();
        file.take(len)
            .read_to_end(&mut out)
            .map_err(|_| "steamlaunch:read".to_string())?;
        Ok(out)
    }

    fn list_dir(&self, path: &Path, max_entries: usize) -> Result<Vec<String>, String> {
        let mut names = Vec::new();
        for entry in fs::read_dir(path).map_err(|_| "steamlaunch:read".to_string())? {
            let entry = entry.map_err(|_| "steamlaunch:read".to_string())?;
            if names.len() == max_entries {
                return Err("steamlaunch:too-many".to_string());
            }
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
        names.sort();
        Ok(names)
    }
}

// ---------------------------------------------------------------------------------------------
// The bridge arm's probes (97-06)
// ---------------------------------------------------------------------------------------------

/// [`BridgeProbes`] over the narrow direct ports and the `gamelib-steambridge` twins of the TypeScript
/// `buildDirectLaunchBridgeProbes`: `launch_exe::resolve_launch_exe` (the exe), `drm_stamp`
/// (`detect_launch_drm_wrapper`, then `detect_exe_steam_drm`), the in-process import scan and `walk`
/// (`resolve_walk_root`, `find_unreal_layout`, `find_runtime_loaded_steam_api_dlls`). No process runs: every
/// probe is a file read or a PE scan (DRM boundary: nothing in the game's install is written, patched or
/// executed). Failures carry fixed words only, never a path (T-28-04).
///
/// One per verdict, as the TypeScript built them per call: the resolved exe is read once and kept.
pub struct ProdBridgeProbes {
    app_id: String,
    known_fix: Arc<dyn KnownFixDrm>,
    pics: Arc<dyn LaunchPics>,
    network: Arc<dyn NetworkState>,
    bridge: Arc<BridgeCtx>,
    exe: Mutex<Option<Option<PathBuf>>>,
}

impl ProdBridgeProbes {
    pub fn new(
        app_id: &str,
        known_fix: Arc<dyn KnownFixDrm>,
        pics: Arc<dyn LaunchPics>,
        network: Arc<dyn NetworkState>,
        bridge: Arc<BridgeCtx>,
    ) -> ProdBridgeProbes {
        ProdBridgeProbes {
            app_id: app_id.to_string(),
            known_fix,
            pics,
            network,
            bridge,
            exe: Mutex::new(None),
        }
    }

    /// The per-game bridge bottle's name and folder: where the install lives, else the per-game bottle its
    /// install would create. `None` for a non-numeric appId.
    fn bottle(&self) -> Option<(String, PathBuf)> {
        let home = &self.bridge.paths.user_home;
        let name = find_bridge_install_bottle(home, &self.app_id)
            .or_else(|| bridge_bottle_name_for(&self.app_id))?;
        let dir = bottle_dir(home, &name);
        Some((name, dir))
    }
}

/// [`BridgeVerdicts`] over [`ProdBridgeProbes`] built per verdict from the installed bridge head's context
/// (`gamelib_steambridge::head::current`, the one `BridgeCtx` the boot built, 97.3-07). The head is read at the
/// question, not at build time, so the host may be assembled before the head is installed. A question before the
/// head is installed answers `route-unsupported` (nothing can launch then either), with a fixed-word warning.
pub struct ProdBridgeVerdicts {
    known_fix: Arc<dyn KnownFixDrm>,
    pics: Arc<dyn LaunchPics>,
}

impl ProdBridgeVerdicts {
    pub fn new(known_fix: Arc<dyn KnownFixDrm>, pics: Arc<dyn LaunchPics>) -> ProdBridgeVerdicts {
        ProdBridgeVerdicts { known_fix, pics }
    }
}

impl BridgeVerdicts for ProdBridgeVerdicts {
    fn verdict(&self, ctx: &LaunchCtx, install: &BridgeInstall) -> Verdict {
        let Some(head) = gamelib_steambridge::head::current() else {
            log::warn!(
                "direct-launch: the bridge head is not installed; appId {} answers route-unsupported",
                install.app_id
            );
            return Verdict::No(Reason::RouteUnsupported);
        };
        let probes = ProdBridgeProbes::new(
            &install.app_id,
            Arc::clone(&self.known_fix),
            Arc::clone(&self.pics),
            Arc::clone(&ctx.network),
            Arc::new(head.bridge.clone()),
        );
        let now_ms = i64::try_from(ctx.clock.now_ms()).unwrap_or(i64::MAX);
        bridge_direct_launch_verdict(ctx, &probes, install, now_ms)
    }
}

impl BridgeProbes for ProdBridgeProbes {
    fn known_fix_ceg(&self) -> bool {
        known_fix_says_ceg(self.known_fix.as_ref(), &self.app_id)
    }

    fn read_launch_entry(&self, os: &str) -> Option<LaunchEntry> {
        read_launch_entry(self.pics.as_ref(), self.network.offline(), &self.app_id, os)
    }

    fn resolve_bridge_exe(&self) -> Option<PathBuf> {
        let mut held = locked(&self.exe);
        held.get_or_insert_with(|| {
            resolve_launch_exe(&self.bridge, &self.app_id, self.network.offline())
        })
        .clone()
    }

    fn pe_drm(&self, exe: &Path) -> Option<PeDrm> {
        let (_, bottle) = self.bottle()?;
        pe_drm_in(self.bridge.scans.as_ref(), &bottle, exe)
    }

    fn pe_imports(&self, exe: &Path) -> PeImports {
        pe_imports_of(self.bridge.scans.as_ref(), &self.app_id, exe)
    }

    fn pe_steam_api_dlls(&self, exe: &Path) -> usize {
        let Some((name, bottle)) = self.bottle() else {
            return 0;
        };
        let install_root =
            resolve_bridge_game_install_root(&self.bridge.paths.user_home, &name, exe);
        let root = resolve_walk_root(&bottle, exe, install_root.as_deref());
        steam_api_dlls_in(&bottle, &root, exe)
    }
}

// The PE rules the bridge arm and the arms for an installed game (`crate::installed`) share (D-05). `container`
// is the folder the game's layout must stay inside: the bridge bottle, or the install folder.

/// `peDrm`: CEG, else SteamStub, else neither. `None` when nothing was read: cannot tell.
pub(crate) fn pe_drm_in(scans: &dyn PeScans, container: &Path, exe: &Path) -> Option<PeDrm> {
    let launch = detect_launch_drm_wrapper_with(scans, container, exe);
    // `undefined` when nothing was read: cannot tell.
    let wrapper = launch.drm_wrapper?;
    match detect_exe_steam_drm_with(scans, &launch.drm_exe) {
        DrmSignal::Absent => None,
        DrmSignal::Ceg(_) => Some(PeDrm::Ceg),
        DrmSignal::Clean => Some(if wrapper == Wrapper::Steamstub {
            PeDrm::Steamstub
        } else {
            PeDrm::None
        }),
    }
}

/// `peImports`: whether the exe's import closure names the Steam API.
pub(crate) fn pe_imports_of(scans: &dyn PeScans, app_id: &str, exe: &Path) -> PeImports {
    let Ok(reply) = scans.steam_api_imports(exe, app_id) else {
        log::warn!("direct-launch: the Steam API import scan failed for appId {app_id}");
        return PeImports::Error;
    };
    if reply["status"].as_str() == Some("error") {
        return PeImports::Error;
    }
    match reply["arch"].as_str() {
        Some(arch) if arch != "none" => PeImports::SteamApi,
        _ => PeImports::None,
    }
}

/// `peSteamApiDlls`: the `steam_api(64).dll` files under `root`, and under the Unreal Steamworks folder of an
/// Unreal layout beside `exe`.
pub(crate) fn steam_api_dlls_in(container: &Path, root: &Path, exe: &Path) -> usize {
    let unreal = exe
        .parent()
        .and_then(|folder| find_unreal_layout(container, folder));
    let extra: Vec<PathBuf> = unreal
        .and_then(|layout| layout.steamworks_dir)
        .into_iter()
        .collect();
    find_runtime_loaded_steam_api_dlls(root, &extra).len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 99-UAT items 33 and 43: a game that has ended is over even while another program keeps its process readable. This
    /// test holds the child the way Steam holds a game on Windows (std keeps the handle; on unix it stays a zombie).
    #[test]
    fn an_exited_process_that_is_still_held_has_no_stamp() {
        #[cfg(unix)]
        let mut cmd = std::process::Command::new("/bin/sh");
        #[cfg(unix)]
        cmd.args(["-c", "read line"]);
        #[cfg(windows)]
        let mut cmd = std::process::Command::new("cmd");
        #[cfg(windows)]
        cmd.args(["/C", "set /p line="]);
        let mut child = cmd
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("spawn");
        let pid = child.id();
        assert!(
            ProcStampedKill.stamp_of(pid).is_some(),
            "a running process has a stamp"
        );

        // The end of its input ends it. It is not waited for until the check is done.
        drop(child.stdin.take());
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        let mut stamp = ProcStampedKill.stamp_of(pid);
        while stamp.is_some() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
            stamp = ProcStampedKill.stamp_of(pid);
        }
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(stamp, None, "an exited process has no stamp");
    }

    /// D-981-01: a game's entry holds only the keys its user set, so the launch flag it never set reads
    /// as off and the entry comes back as stored.
    #[test]
    fn a_game_entry_holding_one_set_key_reads_as_stored_with_launch_without_steam_off() {
        let home = tempfile::tempdir().expect("a temp dir");
        let games = home.path().join("GamesConfig");
        fs::create_dir_all(&games).expect("make GamesConfig");
        fs::write(
            games.join("480.json"),
            json!({"480": {"showFps": true}, "version": "v0", "explicit": true}).to_string(),
        )
        .expect("write the entry");
        let store = HostLaunchStore::new(
            Arc::new(StoreHost::new()),
            home.path().to_path_buf(),
            home.path().to_path_buf(),
        );

        assert_eq!(store.game_settings("480"), Some(json!({"showFps": true})));
        assert!(!store.launch_without_steam("480"));
    }

    /// A lead this crate took is ended by its minted id and its joiner hears that result; the crate's id
    /// ends it once.
    #[test]
    fn a_lead_is_ended_by_its_minted_id_and_its_joiner_hears_the_result() {
        let table = LaunchFlights::new();
        let flights = Arc::new(FunnelFlights::new(table, Shutdown::new()));
        let Ok(FlightBegin::Lead(lead)) = flights.begin("steam", "900200") else {
            panic!("the first begin leads");
        };
        let Ok(FlightBegin::Join(join)) = flights.begin("steam", "900200") else {
            panic!("the second begin joins");
        };
        let waiter = {
            let flights = flights.clone();
            std::thread::spawn(move || flights.wait(&join))
        };
        assert!(flights.end(&lead, json!(true)));
        assert!(!flights.end(&lead, json!(true)), "a lead ends once");
        assert_eq!(waiter.join().expect("the waiter"), Ok(json!(true)));
        assert!(matches!(
            flights.begin("steam", "900200"),
            Ok(FlightBegin::Lead(_))
        ));
    }

    /// 90.2-11: the stamped signal is `signal_stamped_pid`. Pid 1 is refused before anything is read, and
    /// a live pid whose stamp differs (here this test's own, with a stamp one off) is not ours and is
    /// never signalled.
    #[test]
    fn signal_refuses_pid_one_and_leaves_a_pid_whose_stamp_moved() {
        // `Signalled` has no `Debug` (no port type derives it, T-28-04): compare with `assert!`.
        assert!(ProcStampedKill.signal(1, 0, Signal::Kill) == Err(PID_REFUSED.to_string()));
        let me = std::process::id();
        let stamp = ProcStampedKill
            .stamp_of(me)
            .expect("this process has a start stamp");
        assert!(
            ProcStampedKill.signal(me, stamp.wrapping_add(1), Signal::Kill)
                == Ok(Signalled::NotOurs)
        );
        #[cfg(not(unix))]
        assert!(
            ProcStampedKill.signal(me, stamp, Signal::Term) == Err(TERM_UNSUPPORTED.to_string())
        );
    }

    /// 90.2-11: SIGTERM reaches the one stamped pid (a short-lived child this test owns and reaps).
    #[cfg(unix)]
    #[test]
    fn signal_terms_the_stamped_pid() {
        use std::os::unix::process::ExitStatusExt;
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .expect("spawn sleep");
        let pid = child.id();
        let deadline = Instant::now() + Duration::from_secs(5);
        let stamp = loop {
            if let Some(stamp) = ProcStampedKill.stamp_of(pid) {
                break stamp;
            }
            assert!(Instant::now() < deadline, "no stamp for the child");
            std::thread::sleep(Duration::from_millis(10));
        };
        let sent = ProcStampedKill.signal(pid, stamp, Signal::Term);
        if sent != Ok(Signalled::Sent) {
            let _ = child.kill();
        }
        let status = child.wait().expect("reap the child");
        assert!(sent == Ok(Signalled::Sent), "SIGTERM was not sent");
        assert_eq!(status.signal(), Some(15));
    }

    /// 90.2-07: the running bridged app is the owner's bridge-session set, read through the facade; with
    /// no owner installed it is "cannot say", never 0.
    #[test]
    fn the_running_bridged_app_is_the_owners_session_set_and_not_ready_without_an_owner() {
        use gamelib_core::clock::SystemClock;
        use gamelib_steamlib::owner::{KnownFixReport, OwnerHost};
        use gamelib_steampoll::host::Notification;

        /// An owner host that drops everything: this test reads the set, nothing the owner sends.
        struct Quiet;
        impl OwnerHost for Quiet {
            fn emit_frontend(&self, _channel: &str, _args: Vec<Value>) {}
            fn notify(&self, _n: Notification) {}
            fn send_frame(&self, _channel: &str, _args: Vec<Value>) {}
            fn report_known_fix(&self, _report: KnownFixReport) {}
            fn log(&self, _line: &str) {}
        }

        // The only test in this binary that touches the process-wide facade.
        gamelib_steamlib::dispatch::facade::reset_for_test();
        assert_eq!(
            SteamlibOwner.running_bridged_app_id().err(),
            Some(NOT_READY.to_string())
        );
        let home = tempfile::tempdir().expect("a temp profile");
        let runtime = tokio::runtime::Runtime::new().expect("a runtime");
        let owner = Owner::open_with_shutdown(
            Arc::new(StoreHost::new()),
            &home.path().join("userData"),
            Arc::new(SystemClock),
            Arc::new(Quiet),
            runtime.handle().clone(),
            Shutdown::new(),
        )
        .expect("an owner");
        gamelib_steamlib::dispatch::facade::install_for_test(owner.clone());
        assert_eq!(SteamlibOwner.running_bridged_app_id(), Ok(0));
        owner.bridge_session("300", true);
        owner.bridge_session("200", true);
        assert_eq!(SteamlibOwner.running_bridged_app_id(), Ok(200));
        owner.bridge_session("200", false);
        assert_eq!(SteamlibOwner.running_bridged_app_id(), Ok(300));
        gamelib_steamlib::dispatch::facade::reset_for_test();
    }

    #[test]
    fn a_lead_settles_its_joiner_and_frees_the_key() {
        let shutdown = Shutdown::new();
        let flights = Arc::new(FunnelFlights::new(LaunchFlights::new(), shutdown));
        let Ok(FlightBegin::Lead(lead)) = flights.begin("steam", "900200") else {
            panic!("the first begin leads");
        };
        let Ok(FlightBegin::Join(join)) = flights.begin("steam", "900200") else {
            panic!("the second begin joins");
        };
        let waiter = {
            let flights = flights.clone();
            std::thread::spawn(move || flights.wait(&join))
        };
        assert!(flights.end(&lead, json!({ "launched": true })));
        assert_eq!(
            waiter.join().expect("the waiter"),
            Ok(json!({ "launched": true }))
        );
        assert!(!flights.end(&lead, json!(null)), "a lead settles once");
        assert!(matches!(
            flights.begin("steam", "900200"),
            Ok(FlightBegin::Lead(_))
        ));
    }

    #[test]
    fn an_unknown_join_is_abandoned_and_a_cancelled_wait_is_shutdown() {
        let shutdown = Shutdown::new();
        let flights = FunnelFlights::new(LaunchFlights::new(), shutdown.clone());
        assert_eq!(flights.wait("nope").err(), Some("abandoned".to_string()));
        let _lead = flights.begin("steam", "1").expect("lead");
        let Ok(FlightBegin::Join(join)) = flights.begin("steam", "1") else {
            panic!("a join");
        };
        shutdown.token().cancel();
        assert_eq!(flights.wait(&join).err(), Some("shutdown".to_string()));
    }

    #[test]
    fn a_game_class_request_is_refused_by_spawn() {
        let out = ProcSpawner::new(Shutdown::new()).spawn(SpawnRequest {
            class: SpawnClass::Game,
            label: "test",
            argv: vec!["/bin/echo".into()],
            wait: SpawnWait::Output(Duration::from_secs(1)),
        });
        assert_eq!(out.code, None);
        assert_eq!(out.stderr, "steamlaunch:game-class-through-spawn");
        let out = ProcSpawner::new(Shutdown::new()).spawn(SpawnRequest::helper_output(
            "test",
            Vec::new(),
            Duration::from_secs(1),
        ));
        assert_eq!(out.stderr, "steamlaunch:empty-argv");
    }

    /// 90.2-41 (G-90.2-1-HELPER): the production spawner is called from any thread. Live, the Tauri
    /// blocking pool refused every `Output` helper here with `steamlaunch:nested-runtime`, and the quit
    /// wait read the missing answer as "Steam is still running" for 30 s.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn proc_spawner_runs_a_helper_from_a_blocking_pool_worker() {
        let out = tokio::task::spawn_blocking(|| {
            ProcSpawner::new(Shutdown::new()).spawn(SpawnRequest::helper_output(
                "steamlaunch-test",
                vec!["/bin/sh".into(), "-c".into(), "exit 0".into()],
                Duration::from_secs(10),
            ))
        })
        .await
        .expect("the blocking task ends");
        assert_eq!(out.code, Some(0), "stderr: {}", out.stderr);
        assert!(!out.timed_out);
    }

    #[cfg(unix)]
    #[test]
    fn a_helper_runs_to_completion_with_its_output() {
        let out = ProcSpawner::new(Shutdown::new()).spawn(SpawnRequest::helper_output(
            "steamlaunch-test",
            vec!["/bin/echo".into(), "hello".into()],
            Duration::from_secs(10),
        ));
        assert_eq!(out.code, Some(0));
        assert_eq!(out.stdout.trim(), "hello");
        assert!(!out.timed_out);
    }

    /// 90.5-06 todo 21: a detached helper whose program cannot be spawned answers the spawn-failed shape
    /// inside the start wait, not a default output.
    #[cfg(unix)]
    #[test]
    fn a_detached_helper_that_cannot_spawn_answers_spawn_failed() {
        let shutdown = Shutdown::new();
        let start = Instant::now();
        let out = ProcSpawner::new(shutdown.clone()).spawn(SpawnRequest::helper_detached(
            "steamlaunch-test",
            vec!["/nonexistent/gamelib-steamlaunch-test-helper".into()],
        ));
        assert!(start.elapsed() < DETACHED_START_WAIT);
        assert_eq!(out.code, None);
        assert_eq!(out.stderr, SPAWN_FAILED);
        shutdown.token().cancel();
    }

    /// A detached helper that exits non-zero inside the start wait answers its code; a zero exit answers as
    /// started (no code, empty stderr).
    #[cfg(unix)]
    #[test]
    fn a_detached_helper_that_exits_non_zero_answers_its_code() {
        let shutdown = Shutdown::new();
        let spawner = ProcSpawner::new(shutdown.clone());
        let out = spawner.spawn(SpawnRequest::helper_detached(
            "steamlaunch-test",
            vec!["/bin/sh".into(), "-c".into(), "exit 3".into()],
        ));
        assert_eq!(out.code, Some(3), "stderr: {}", out.stderr);
        let out = spawner.spawn(SpawnRequest::helper_detached(
            "steamlaunch-test",
            vec!["/bin/sh".into(), "-c".into(), "exit 0".into()],
        ));
        assert_eq!(out.code, None);
        assert!(out.stderr.is_empty(), "stderr: {}", out.stderr);
        shutdown.token().cancel();
    }

    /// A detached helper still running at the bound answers as started, after the wait and not much more.
    #[cfg(unix)]
    #[test]
    fn a_detached_helper_still_running_at_the_bound_answers_started() {
        let shutdown = Shutdown::new();
        let start = Instant::now();
        let out = ProcSpawner::new(shutdown.clone()).spawn(SpawnRequest::helper_detached(
            "steamlaunch-test",
            vec!["/bin/sleep".into(), "30".into()],
        ));
        let waited = start.elapsed();
        // Ends the sleep so the test leaves no helper behind.
        shutdown.token().cancel();
        assert_eq!(out.code, None);
        assert!(out.stderr.is_empty(), "stderr: {}", out.stderr);
        assert!(
            waited >= DETACHED_START_WAIT - Duration::from_millis(100),
            "{waited:?}"
        );
        assert!(
            waited < DETACHED_START_WAIT + Duration::from_secs(3),
            "{waited:?}"
        );
    }

    #[test]
    fn a_sleep_ends_early_when_shutdown_is_cancelled() {
        let shutdown = Shutdown::new();
        let clock = SystemClock::new(shutdown.clone());
        assert!(clock.sleep(Duration::from_millis(1)));
        shutdown.token().cancel();
        let start = Instant::now();
        assert!(!clock.sleep(Duration::from_secs(30)));
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn files_reads_are_bounded() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("f.bin");
        fs::write(&path, b"0123456789").expect("write");
        assert_eq!(StdFiles.read(&path, 10).expect("fits"), b"0123456789");
        assert!(StdFiles.read(&path, 9).is_err());
        assert_eq!(StdFiles.read_range(&path, 8, 5).expect("range"), b"89");
        let stat = StdFiles.stat(&path).expect("stat");
        assert!(stat.is_file && stat.len == 10 && stat.mtime_ms.is_some());
        fs::write(dir.path().join("g"), b"").expect("write");
        assert_eq!(
            StdFiles.list_dir(dir.path(), 2).expect("list"),
            vec!["f.bin", "g"]
        );
        assert!(StdFiles.list_dir(dir.path(), 1).is_err());
    }

    #[test]
    fn a_dotted_or_reserved_key_is_never_a_record() {
        assert!(record_key("900200"));
        for bad in ["", "a.b", "__timestamp", "__internal__", &"9".repeat(65)] {
            assert!(!record_key(bad), "{bad}");
        }
    }

    #[test]
    fn an_unknown_auth_trigger_is_refused() {
        assert_eq!(
            SteamsvcAuthTrigger.note("not-a-trigger").err(),
            Some("steamsvc_note_auth_trigger:bad-args".to_string())
        );
    }
}
