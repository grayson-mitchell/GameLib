//! Stop for Steam-launched games (90.2-11): the port of `stopSteamLaunchedGame.ts` and of the non-bridge
//! half of `SteamGame.stop()`.
//!
//! [`stop_steam_launched`] finds the game's pids by executable path under its install folder
//! ([`procscan::pids_running_from_folder`]), asks each to close, waits a bounded grace on the ctx's
//! [`Clock`](crate::ports::Clock), then force-ends only the survivors a fresh scan still finds with the
//! stamp they were first found with. posix: SIGTERM, then SIGKILL. win32: `taskkill /PID <pid>` (no `/F`,
//! no `/T`) through a `Helper` spawn, then `TerminateProcess`. Every signal goes through
//! [`StampedKill::signal`](crate::ports::StampedKill::signal), one pid against its start stamp: Steam is
//! never signalled (its helpers are excluded by the scan), no process group is ever signalled, and a pid
//! whose stamp moved is left alone (Pitfall 2, T-90.2-20). Steam notices the exit itself and runs cloud
//! sync and playtime.
//!
//! A launcher the game's own files declare (Paradox's, which runs outside the install folder) is part of the game
//! (quick 261231-j1q): the scan takes its processes too, but only those that started at or after the launch the
//! cancelled watch followed ([`watch::WatchCancel::launch_stamp`]). A launcher that was open before is left alone.
//!
//! The 90.2-06 caller contract for Windows (the polite close before `TerminateProcess`) holds here per pid:
//! the `taskkill` request is sent first, the grace runs on the ctx's clock, and only then does a rescanned
//! survivor get [`Signal::Kill`].
//!
//! [`stop_native`] is the non-bridge cascade of `SteamGame.stop()` in the TS order, split where the TS
//! puts the bridge half (96): [`StopPhase::BeforeBridge`] (a native install in flight, a delegated install,
//! a tracked `steam-direct` run, which is any game GameLib started without Steam) and [`StopPhase::AfterBridge`] (the launch watch, the stop above, the
//! `done` frame). The router calls the bridge half between the two (90.2-24).
//!
//! What the stop reads that `ports.rs` has no port for is a narrow trait here ([`SteamLibraries`],
//! [`TrackedRuns`]) or in `procscan` ([`ProcFacts`]), bundled with the per-boot [`WatchRegistry`] in a
//! [`StopHost`] the shell builds once (90.2-20), as `enrich`'s `Enricher` is.
//!
//! Recorded TS behaviour kept for 90.2-27 (D-18): the folder is joined with `/` whatever the platform
//! (`C:\Steam/steamapps/...`, the TS `path.join` on a posix host), which every Windows path API and the
//! separator-agnostic scan accept.
//!
//! Three deliberate divergences, all recorded in `stop/deltas.json`. A survivor the force step cannot reach
//! (its SIGKILL or `TerminateProcess` refused) ends the stop as `failed`, where the TS answered `stopped`
//! and sent `done` (quick 261205-u22). A termed pid still alive with its stamp at the grace end, which the
//! rescan does not list, ends the stop as `failed`, where the TS trusted the rescan, answered `stopped` and
//! sent `done` (quick 261205-dj5). A stop whose every pid refused SIGTERM, with the refused pids still alive
//! with their stamps, answers `not-permitted`, where the TS answered `no-process` (quick 261220-kck). The
//! stamp re-read is what tells an OS refusal from a pid recycled between the scan and the signal, because
//! `gamelib_proc`'s stamped signal answers `NotOurs` for both.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use crate::direct::{self, NoticeSeq, STEAM_REQUEST_NOTICE};
use crate::ports::{LaunchCtx, Signal, Signalled, SpawnRequest};
use crate::procscan::{self, ProcFacts, StampedPid};
use crate::watch::{self, WatchRegistry};

/// The grace between the close request and the force step (`graceMs`).
pub const GRACE: Duration = Duration::from_millis(5_000);
/// The grace a quit gives a Steam game (98.5-32): shorter than [`GRACE`] so a stop fits the quit's bound
/// (`QUIT_STOP_BOUND`, 4 s) beside the scan and the force step, and long enough for a game to take a close request.
pub const QUIT_GRACE: Duration = Duration::from_millis(2_000);
/// How often the grace looks at the termed pids (`pollMs`).
pub const POLL: Duration = Duration::from_millis(250);
/// The `taskkill /PID` bound.
pub const TASKKILL_TIMEOUT: Duration = Duration::from_millis(5_000);
/// The tracked-run name of a game GameLib started without Steam (`STEAM_DIRECT_TRACK_RUNNER`).
pub const STEAM_DIRECT_TRACK_RUNNER: &str = "steam-direct";
/// The status frame both the frontend and the app-runtime bus get (D-15).
pub const GAME_STATUS_UPDATE: &str = "gameStatusUpdate";
/// The closed notice kind of a not-permitted stop; the renderer maps it to `steam.stop.notPermitted`.
pub const NOTICE_NOT_PERMITTED: &str = "stop-not-permitted";

/// The Steam library roots (`getSteamLibraries`). An `Err` is "the libraries cannot be read", which
/// the stop answers as no folder.
pub trait SteamLibraries: Send + Sync + 'static {
    fn steam_libraries(&self) -> Result<Vec<String>, String>;
}

/// The launch funnel's tracked-run table (`runner.killTracked`): ends the runs of `runner` keyed `key`
/// and answers how many it ended. Never a raw kill.
pub trait TrackedRuns: Send + Sync + 'static {
    fn kill_tracked(&self, runner: &str, key: &str) -> Result<usize, String>;
}

/// What a stop reads beyond the [`LaunchCtx`]. Build one per boot; the watch registry is shared with the
/// launch watch (90.2-10). The notice seq [`stop_native`] takes is not a field here on purpose: it is the
/// direct host's, handed in by the caller.
#[derive(Clone)]
pub struct StopHost {
    pub libraries: Arc<dyn SteamLibraries>,
    pub procs: Arc<dyn ProcFacts>,
    pub tracked: Arc<dyn TrackedRuns>,
    pub watches: Arc<WatchRegistry>,
}

/// How [`stop_steam_launched`] ended (`StopSteamLaunchedOutcome`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StopOutcome {
    /// No install folder: no library holds the app, or its libraries cannot be read.
    NoFolder,
    /// Nothing under the folder took the close request.
    NoProcess { folder: String },
    /// Every pid the scan found refused the close request (posix EPERM), and those listed are still alive
    /// with their start stamps: the game is running and GameLib may not stop it.
    NotPermitted { folder: String, pids: Vec<u32> },
    /// The termed pids, and those force-ended after the grace.
    Stopped {
        folder: String,
        termed: Vec<u32>,
        killed: Vec<u32>,
    },
    /// The process listing failed (or the folder could not be matched safely), the force step could not
    /// reach a survivor (its SIGKILL or `TerminateProcess` was refused), or a termed pid outlived the grace
    /// with its stamp but the rescan did not list it: the game may still be running.
    Failed { error: String },
}

impl StopOutcome {
    /// The outcome's fixed word (`stopped`, `no-process`, ...): what a log line may carry of it.
    pub fn kind(&self) -> &'static str {
        match self {
            StopOutcome::NoFolder => "no-folder",
            StopOutcome::NoProcess { .. } => "no-process",
            StopOutcome::NotPermitted { .. } => "not-permitted",
            StopOutcome::Stopped { .. } => "stopped",
            StopOutcome::Failed { .. } => "failed",
        }
    }

    /// The TS outcome object (`{ kind, ... }`).
    pub fn to_json(&self) -> Value {
        match self {
            StopOutcome::NoFolder => json!({ "kind": "no-folder" }),
            StopOutcome::NoProcess { folder } => json!({ "kind": "no-process", "folder": folder }),
            StopOutcome::NotPermitted { folder, pids } => {
                json!({ "kind": "not-permitted", "folder": folder, "pids": pids })
            }
            StopOutcome::Stopped {
                folder,
                termed,
                killed,
            } => json!({ "kind": "stopped", "folder": folder, "termed": termed, "killed": killed }),
            StopOutcome::Failed { error } => json!({ "kind": "failed", "error": error }),
        }
    }
}

/// The level of one [`StopRun`] log line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Warn,
}

/// One stop: its outcome and what it logged (each line also goes to the `log` facade, prefixed
/// `SteamGame.stop: `).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StopRun {
    pub outcome: StopOutcome,
    pub log: Vec<(LogLevel, String)>,
}

struct Logger(Vec<(LogLevel, String)>);

impl Logger {
    fn info(&mut self, line: String) {
        log::info!("SteamGame.stop: {line}");
        self.0.push((LogLevel::Info, line));
    }

    fn warn(&mut self, line: String) {
        log::warn!("SteamGame.stop: {line}");
        self.0.push((LogLevel::Warn, line));
    }
}

/// `path.join` as the TS ran it: `/` between the parts.
fn join(base: &str, parts: &[&str]) -> String {
    let mut out = base.trim_end_matches('/').to_string();
    for part in parts {
        out.push('/');
        out.push_str(part);
    }
    out
}

/// JavaScript's `String.prototype.trim` emptiness.
fn blank(text: &str) -> bool {
    text.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
        .is_empty()
}

/// `resolveSteamLaunchedInstallFolder`: the first library whose ACF names a safe installdir for the app.
/// Shared with the launch watch (90.2-10) and the Proton runtime lookup (quick 261229-vij).
pub(crate) fn resolve_install_folder(
    ctx: &LaunchCtx,
    libraries: &dyn SteamLibraries,
    app_id: &str,
) -> Option<String> {
    if app_id.is_empty() || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let libraries = libraries.steam_libraries().ok()?;
    for library in libraries {
        let steamapps = join(&library, &["steamapps"]);
        let reply = ctx
            .install
            .read_acf_installdir(json!({ "steamappsDir": steamapps, "appId": app_id }));
        let Some(raw) = reply.ok().and_then(|r| r.as_str().map(str::to_string)) else {
            continue;
        };
        if blank(&raw) {
            continue;
        }
        let Ok(installdir) = gamelib_steaminstall::location::sanitize_installdir(
            Some(&raw),
            app_id,
            std::path::Path::new(&steamapps),
        ) else {
            continue;
        };
        return Some(join(&steamapps, &["common", &installdir]));
    }
    None
}

/// The win32 close request's answer.
enum Close {
    Sent,
    Gone,
    Unconfirmed,
}

/// `requestWindowsClose`: `taskkill /PID <pid>` without `/F` or `/T` (the WM_CLOSE analog of SIGTERM).
/// Exit 128 is "no such pid"; anything else that is not a clean 0 (a windowless console's exit 1, access
/// denied, a timeout, a spawn failure) is unconfirmed and still reaches the force step.
fn request_windows_close(ctx: &LaunchCtx, host: &StopHost, pid: u32) -> Close {
    let root = host.procs.system_root();
    let argv = vec![
        procscan::windows_system32_path(root.as_deref(), &["taskkill.exe"]),
        "/PID".to_string(),
        pid.to_string(),
    ];
    let out = ctx.spawner.spawn(SpawnRequest::helper_output(
        "steamlaunch-taskkill",
        argv,
        TASKKILL_TIMEOUT,
    ));
    match (out.timed_out, out.code) {
        (false, Some(0)) => Close::Sent,
        (false, Some(128)) => Close::Gone,
        _ => Close::Unconfirmed,
    }
}

/// Why a stamped signal did not land, for the log line.
fn signal_failure(result: &Result<Signalled, String>) -> Option<String> {
    match result {
        Ok(Signalled::Sent) | Ok(Signalled::Gone) => None,
        Ok(Signalled::NotOurs) => Some("not ours (refused, or a reused pid)".to_string()),
        Err(e) => Some(e.clone()),
    }
}

/// `true` while `target` is alive with the stamp it was found with (the TS signal-0 probe).
fn alive(ctx: &LaunchCtx, target: &StampedPid) -> bool {
    ctx.kill.stamp_of(target.pid) == Some(target.stamp)
}

/// One grace round: probes `termed` in order and answers `true` at the first live pid, adding each pid
/// that answers dead to `gone`. It is `Iterator::any` with a side effect, so the probe count and order are
/// the TS's: every round still re-probes pids already gone (how `stop--posix-one-survivor-killed` reaches
/// its 38 probes); `gone` only tells the force step which pids the grace saw exit.
fn probe_round(ctx: &LaunchCtx, termed: &[StampedPid], gone: &mut HashSet<u32>) -> bool {
    termed.iter().any(|t| {
        let live = alive(ctx, t);
        if !live {
            gone.insert(t.pid);
        }
        live
    })
}

/// `stopSteamLaunchedGame`: stops the app's processes under its install folder (see the module doc).
/// Holds a shutdown registrant for its whole run; a shutdown during the grace ends the wait and skips the
/// force step (the game is the user's and may outlive GameLib).
///
/// `launch_stamp` is the earliest start stamp known of the launch: a declared launcher's processes from then on are
/// stopped with the game. `None` stops the install folder only.
pub fn stop_steam_launched(
    ctx: &LaunchCtx,
    host: &StopHost,
    app_id: &str,
    launch_stamp: Option<u64>,
) -> StopRun {
    stop_with_grace(ctx, host, app_id, GRACE, launch_stamp)
}

/// What a quit does to a Steam game GameLib followed (98.5-32): the launch watch is cancelled (so nothing sends
/// `playing` or `done` while the window goes away), then the same stop as [`stop_steam_launched`] with
/// [`QUIT_GRACE`]. It is the after-bridge part of a Steam Stop and nothing else: the first half of the cascade
/// ([`StopPhase::BeforeBridge`]) cancels depot installs and a download a quit ends is recorded as interrupted and
/// resumes (D-01), so it is not run here. No `done` frame and no notice are sent. Steam itself is never signalled
/// (the scan leaves its helpers out) and a game already gone is `NoProcess`, not a failure.
pub fn stop_for_quit(ctx: &LaunchCtx, host: &StopHost, app_id: &str) -> StopRun {
    let watch = watch::cancel_watch_for_quit(&host.watches, app_id);
    stop_with_grace(ctx, host, app_id, QUIT_GRACE, watch.launch_stamp)
}

fn stop_with_grace(
    ctx: &LaunchCtx,
    host: &StopHost,
    app_id: &str,
    grace: Duration,
    launch_stamp: Option<u64>,
) -> StopRun {
    let _registrant = ctx.register("steamlaunch-stop");
    let mut log = Logger(Vec::new());
    let outcome = stop_inner(ctx, host, app_id, grace, launch_stamp, &mut log);
    StopRun {
        outcome,
        log: log.0,
    }
}

fn stop_inner(
    ctx: &LaunchCtx,
    host: &StopHost,
    app_id: &str,
    grace: Duration,
    launch_stamp: Option<u64>,
    log: &mut Logger,
) -> StopOutcome {
    let Some(folder) = resolve_install_folder(ctx, host.libraries.as_ref(), app_id) else {
        return StopOutcome::NoFolder;
    };
    let launcher =
        launch_stamp.and_then(|after| Some((direct::declared_launcher(ctx, &folder)?, after)));
    let scan_root = |root: &str| procscan::pids_running_from_folder(ctx, host.procs.as_ref(), root);
    let scan = || {
        let mut pids = scan_root(&folder)?;
        if let Some((launcher, after)) = &launcher {
            let opened = scan_root(&launcher.root)?;
            pids.extend(opened.into_iter().filter(|pid| pid.stamp >= *after));
        }
        Ok::<_, String>(pids)
    };
    let pids = match scan() {
        Ok(pids) => pids,
        Err(error) => return StopOutcome::Failed { error },
    };
    if pids.is_empty() {
        return StopOutcome::NoProcess { folder };
    }

    let win = ctx.platform == "win32";
    let mut termed: Vec<StampedPid> = Vec::new();
    let mut refused: Vec<StampedPid> = Vec::new();
    for target in pids {
        if win {
            match request_windows_close(ctx, host, target.pid) {
                Close::Gone => continue,
                Close::Sent => {}
                Close::Unconfirmed => log.info(format!(
                    "close request for pid {} unconfirmed: force-ended if it outlives the grace",
                    target.pid
                )),
            }
            termed.push(target);
            continue;
        }
        let result = ctx.kill.signal(target.pid, target.stamp, Signal::Term);
        if result == Ok(Signalled::Sent) {
            termed.push(target);
        } else if let Some(why) = signal_failure(&result) {
            log.warn(format!("SIGTERM pid {} failed: {why}", target.pid));
            if result == Ok(Signalled::NotOurs) {
                refused.push(target);
            }
        }
    }
    if termed.is_empty() {
        // `NotOurs` is a refusal or a recycled pid: only a pid still alive with its stamp was refused.
        let pids: Vec<u32> = refused
            .iter()
            .filter(|t| alive(ctx, t))
            .map(|t| t.pid)
            .collect();
        return if pids.is_empty() {
            StopOutcome::NoProcess { folder }
        } else {
            StopOutcome::NotPermitted { folder, pids }
        };
    }
    let termed_pids: Vec<u32> = termed.iter().map(|t| t.pid).collect();
    let listed = list(&termed_pids);
    // The launcher goes by its name; its root is never logged.
    let and_launcher = launcher
        .as_ref()
        .map(|(launcher, _)| format!(" and of its {}", launcher.name))
        .unwrap_or_default();
    log.info(if win {
        format!(
            "stopping Steam-launched appId {app_id}: asked pids [{listed}] to close under {folder}{and_launcher}"
        )
    } else {
        format!("stopping Steam-launched appId {app_id}: SIGTERM pids [{listed}] under {folder}{and_launcher}")
    });

    let mut gone = HashSet::new();
    let start = ctx.clock.now_ms();
    let grace = grace.as_millis() as u64;
    let mut survived = probe_round(ctx, &termed, &mut gone);
    while survived && ctx.clock.now_ms().saturating_sub(start) < grace {
        if !ctx.clock.sleep(POLL) {
            // Exit has begun: stop waiting and leave the game be.
            return StopOutcome::Stopped {
                folder,
                termed: termed_pids,
                killed: Vec::new(),
            };
        }
        survived = probe_round(ctx, &termed, &mut gone);
    }
    if !survived {
        return StopOutcome::Stopped {
            folder,
            termed: termed_pids,
            killed: Vec::new(),
        };
    }

    let rescan = match scan() {
        Ok(pids) => pids,
        Err(error) => return StopOutcome::Failed { error },
    };
    let mut killed = Vec::new();
    let mut unreached = Vec::new();
    let mut missed = Vec::new();
    for target in &termed {
        if !rescan.contains(target) {
            // Never signalled: only a pid a fresh scan still finds under the folder is force-ended. A pid
            // the grace saw exit is not probed again; one still alive with its stamp is reported.
            if !gone.contains(&target.pid) && alive(ctx, target) {
                missed.push(target.pid);
            }
            continue;
        }
        let result = ctx.kill.signal(target.pid, target.stamp, Signal::Kill);
        if result == Ok(Signalled::Sent) {
            killed.push(target.pid);
        } else if let Some(why) = signal_failure(&result) {
            log.warn(format!("SIGKILL pid {} failed: {why}", target.pid));
            unreached.push(target.pid);
        }
    }
    if !killed.is_empty() {
        let listed = list(&killed);
        log.info(if win {
            format!("Steam-launched appId {app_id} ignored the close request: force-ended pids [{listed}]")
        } else {
            format!("Steam-launched appId {app_id} ignored SIGTERM: SIGKILL pids [{listed}]")
        });
    }
    let mut errors = Vec::new();
    if !unreached.is_empty() {
        // The rescan has just matched each of these pids with its own stamp, so a `NotOurs` here is the OS
        // refusing the signal (EPERM, access denied) or a recycle inside the stamp's resolution, which the
        // port cannot tell apart. Either way the stop cannot claim the game ended (quick 261205-u22).
        let listed = list(&unreached);
        errors.push(if win {
            format!("could not force-end pids [{listed}]")
        } else {
            format!("SIGKILL could not reach pids [{listed}]")
        });
    }
    if !missed.is_empty() {
        // The stamp read is the same check as the grace's, so a recycled pid or one that just exited is not
        // reported (quick 261205-dj5).
        errors.push(format!(
            "pids [{}] still running after the grace, missing from the rescan",
            list(&missed)
        ));
    }
    if !errors.is_empty() {
        return StopOutcome::Failed {
            error: errors.join("; "),
        };
    }
    StopOutcome::Stopped {
        folder,
        termed: termed_pids,
        killed,
    }
}

fn list(pids: &[u32]) -> String {
    pids.iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// `sendGameStatusUpdate(..., status: 'done')` for a Steam app: the frame to the frontend and the event
/// to the app-runtime bus (D-15 name and payload).
pub fn send_done(ctx: &LaunchCtx, app_id: &str) {
    let payload = json!({ "appName": app_id, "runner": "steam", "status": "done" });
    ctx.frontend
        .emit(GAME_STATUS_UPDATE, Value::Array(vec![payload.clone()]));
    ctx.frontend.bus(GAME_STATUS_UPDATE, payload);
}

// ---------------------------------------------------------------------------------------------
// The non-bridge cascade of `SteamGame.stop()`
// ---------------------------------------------------------------------------------------------

/// Which half of the non-bridge cascade [`stop_native`] runs. The TS runs the bridge half (96: the
/// per-game bottle, the bridge helper, the bottle monitor phase) between the two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopPhase {
    /// A native install in flight, a delegated install, a tracked `steam-direct` run (a game started without
    /// Steam, on any system).
    BeforeBridge,
    /// The launch watch, [`stop_steam_launched`] and the `done` frame.
    AfterBridge,
}

impl StopPhase {
    /// The wire name (`before-bridge`, `after-bridge`).
    pub fn parse(text: &str) -> Option<StopPhase> {
        match text {
            "before-bridge" => Some(StopPhase::BeforeBridge),
            "after-bridge" => Some(StopPhase::AfterBridge),
            _ => None,
        }
    }
}

/// What stopped the app in [`StopPhase::BeforeBridge`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoppedBy {
    /// A native depot install in flight was aborted (`steaminstall_cancel`).
    InstallAborted,
    /// GameLib's wait for a Steam-owned install was cancelled.
    DelegatedCancelled,
    /// A game launched without Steam (a tracked `steam-direct` run) was ended.
    DirectKilled,
}

impl StoppedBy {
    pub fn as_str(self) -> &'static str {
        match self {
            StoppedBy::InstallAborted => "install-aborted",
            StoppedBy::DelegatedCancelled => "delegated-cancelled",
            StoppedBy::DirectKilled => "direct-killed",
        }
    }
}

/// What one [`stop_native`] phase did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhaseResult {
    /// [`StopPhase::BeforeBridge`]: the app is stopped; the bridge half and the after phase must not run.
    Stopped(StoppedBy),
    /// [`StopPhase::BeforeBridge`]: nothing stopped; run the bridge half, then the after phase.
    Continue,
    /// [`StopPhase::AfterBridge`]: what the stop found, and whether the `done` frame was sent.
    Finished { run: StopRun, done_sent: bool },
}

impl PhaseResult {
    /// The wire answer: `{stopped: <by>}`, `{stopped: null}` or `{outcome, doneSent}`.
    pub fn to_json(&self) -> Value {
        match self {
            PhaseResult::Stopped(by) => json!({ "stopped": by.as_str() }),
            PhaseResult::Continue => json!({ "stopped": null }),
            PhaseResult::Finished { run, done_sent } => {
                json!({ "outcome": run.outcome.to_json(), "doneSent": done_sent })
            }
        }
    }
}

/// JavaScript truthiness of a reply (`if (cancelledDelegated)`).
fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0 && !n.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// The non-bridge half of `SteamGame.stop()`, one phase at a time, in the TS order (see
/// [`StopPhase`]). The router (90.2-24) calls [`StopPhase::BeforeBridge`], returns if it stopped, runs
/// the bridge half, returns if that stopped, then calls [`StopPhase::AfterBridge`].
///
/// `notices` is the direct host's notice seq (the one adoption shares). Only the after phase reads it, for
/// the not-permitted notice.
pub fn stop_native(
    ctx: &LaunchCtx,
    host: &StopHost,
    notices: &NoticeSeq,
    app_id: &str,
    phase: StopPhase,
) -> PhaseResult {
    match phase {
        StopPhase::BeforeBridge => before_bridge(ctx, host, app_id),
        StopPhase::AfterBridge => after_bridge(ctx, host, notices, app_id),
    }
}

fn before_bridge(ctx: &LaunchCtx, host: &StopHost, app_id: &str) -> PhaseResult {
    // A native depot install in flight: the install crate marks the run aborted with the owner and
    // cancels its depot job. Nothing else runs.
    match ctx.install.cancel(json!({ "appId": app_id })) {
        Ok(reply) if truthy(&reply) => {
            log::info!("SteamGame: aborting in-flight native depot download for appId {app_id}");
            return PhaseResult::Stopped(StoppedBy::InstallAborted);
        }
        Ok(_) => {}
        Err(e) => log::warn!(
            "SteamGame.stop: native install cancel failed for appId {app_id}, continuing: {e}"
        ),
    }

    // The delegated-install cancel: stops GameLib's wait for a Steam-owned install. A rejected cancel
    // falls through, so a running game can still be stopped (80-REVIEW C-WR-01).
    match ctx.poll.op(
        "steampoll_install_cancel_delegated",
        json!({ "appId": app_id }),
    ) {
        Ok(reply) if truthy(&reply) => return PhaseResult::Stopped(StoppedBy::DelegatedCancelled),
        Ok(_) => {}
        Err(e) => log::warn!(
            "SteamGame.stop: delegated-install cancel failed for appId {app_id}, continuing: {e}"
        ),
    }

    // A Mac-native game launched without Steam is GameLib's tracked child: Stop ends it directly.
    match host.tracked.kill_tracked(STEAM_DIRECT_TRACK_RUNNER, app_id) {
        Ok(ended) if ended > 0 => {
            log::info!("SteamGame.stop: stopping directly-launched appId {app_id}");
            return PhaseResult::Stopped(StoppedBy::DirectKilled);
        }
        Ok(_) => {}
        Err(e) => log::warn!(
            "SteamGame.stop: tracked steam-direct kill failed for appId {app_id}, continuing: {e}"
        ),
    }
    PhaseResult::Continue
}

/// The in-app notice that the game is still running, with the library title. Never fails the stop.
fn push_not_permitted(ctx: &LaunchCtx, notices: &NoticeSeq, app_id: &str) {
    let title = ctx
        .owner
        .entry(app_id)
        .and_then(|e| e.get("title")?.as_str().map(str::to_string))
        .unwrap_or_default();
    let seq = notices.next(ctx, app_id);
    ctx.frontend.emit(
        STEAM_REQUEST_NOTICE,
        json!([{ "appId": app_id, "title": title, "kind": NOTICE_NOT_PERMITTED, "seq": seq }]),
    );
    log::info!("{NOTICE_NOT_PERMITTED} notice pushed for appId {app_id} (surface=in-app)");
}

fn after_bridge(
    ctx: &LaunchCtx,
    host: &StopHost,
    notices: &NoticeSeq,
    app_id: &str,
) -> PhaseResult {
    // Cancel the launch watch first, so exactly one `done` reaches the frontend whatever the outcome.
    let watch = watch::cancel_watch(&host.watches, app_id);
    let run = stop_steam_launched(ctx, host, app_id, watch.launch_stamp);
    if matches!(run.outcome, StopOutcome::Stopped { .. }) {
        send_done(ctx, app_id);
        return PhaseResult::Finished {
            run,
            done_sent: true,
        };
    }
    let kind = run.outcome.to_json()["kind"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    if watch.shown {
        log::info!("SteamGame.stop: ending Playing state for appId {app_id} ({kind})");
        send_done(ctx, app_id);
    }
    if matches!(run.outcome, StopOutcome::NotPermitted { .. }) {
        push_not_permitted(ctx, notices, app_id);
    }
    let detail = match &run.outcome {
        StopOutcome::Failed { error } => format!("{kind}: {error}"),
        StopOutcome::NotPermitted { pids, .. } => {
            format!("{kind}: pids [{}] refused SIGTERM", list(pids))
        }
        _ => kind,
    };
    log::warn!("SteamGame.stop: Steam owns process lifecycle for appId {app_id}; no-op ({detail})");
    PhaseResult::Finished {
        run,
        done_sent: watch.shown,
    }
}
