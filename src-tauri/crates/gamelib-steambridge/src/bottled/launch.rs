//! The bottled Play (96.3-02, STM-04, D-04; the TypeScript is `dispatchToBottledSteam` for the `launch` verb in
//! `bottledSteam.ts`): `steam.exe -silent -applaunch <appId>` in the shared Steam bottle, watched by the 96.2 process
//! monitor.
//!
//! **The order is the TypeScript's, and it is golden (Pitfall 6).** The session is begun and the monitor started, which
//! sends the `launching` frame and registers the phase the launch route reads, **before** the wine command is spawned.
//! A second click on Play therefore finds a live monitor and starts no second `-applaunch` (quick/261024-gvu).
//!
//! **What the wine spawn is.** The command parts are `[<bottle's steam.exe>, -silent, -applaunch, <appId>, <the user's launch arguments>]`, `wait` false
//! (the Play never waits for the game), `proton_verb` `run`, the prefix check skipped (the Steam bottle is not a
//! per-game bottle, so the check would refuse it; the TypeScript passed `skipPrefixCheckIKnowWhatImDoing`), no start
//! folder. The settings are the bottle's own ([`super::facts::settings`]): CrossOver's wine, because the bottle was
//! created by `cxbottle` and only CrossOver's own engine can be dispatched into it.
//!
//! **The wine log (96.4-12, review WR-01).** The launcher's output is kept in `<steam_support_path>/logs/
//! bottled-<appId>.wine.log` ([`bottled_wine_log_path`]): one file per app, emptied at each Play so it holds the latest
//! launch only, created 0600 and capped by the shell's `BoundedWineLog`, the directory 0700. A symlink or a non-regular
//! file at that path, or a directory that cannot be made, means no log for that launch, never a failed Play.
//!
//! **The launcher's exit is watched (96.4-12, review WR-02).** A wine launch that wine refuses (`wine-not-run`) or whose
//! task ends without running (`wine-task-ended`) ends the session record and stops the monitor with its one `done`, so
//! the record does not wait in `[bottle-waiting]` for a game that was never started. An exit code alone never ends the
//! record: `-applaunch` may hand the launch to a running Steam client and exit, and the monitor owns the game's
//! lifetime. The watcher holds no shutdown registrant (the launcher may be the Steam client, running for hours) and ends
//! at once on the shutdown token.
//!
//! **The pre-flight's leftover wineserver is stopped (96.4-17, gap 96.4-10-G1).** The route's CrossOver pre-flight
//! (`wine --demo-status`, run under `CX_BOTTLE=GameLibSteam` with no sync variables) boots the bottle's wineserver, which
//! then idles for a few seconds. The launcher below runs with `WINEMSYNC=1` (the global `enableMsync`), and an msync wine
//! cannot join a server that is not msync: it exits 1 and starts nothing, silently. So, just before the spawn,
//! [`stop_leftover_server`] runs `wineserver -k` for the Steam bottle through `engine_bottle_kill_wineserver` (the
//! precedent is `prepare_left_server_warm` in `gamelib-engine`, `7806116fd`), and **only** when nothing else uses that
//! server: no `steam.exe` is listed (a running Windows Steam would die with it), no other bottled session is live (its
//! Steam may still be starting, with no `steam.exe` to see yet), and the listing could be read at all. Msync stays on. The
//! stop is the bottled route's own; the bridged route and the shared wine builders are untouched.
//!
//! **The launcher is never a kill target (PD-12).** `-silent` makes `steam.exe` come up in the tray when this call is
//! what starts the client, so the wine child may BE the Steam client. The spawn's pid sink therefore records nothing:
//! no pid of a bottled session is ever signalled, by Stop or by the quit ([`crate::session::stop::exit_stop`]).
//!
//! **A bottled session ends when its monitor ends.** The record holds its `steambridge-session` registrant for exactly as
//! long as the game is tracked: the monitor's `on_stopped` (game gone, launcher exited before a match, listing
//! unavailable) ends it. With no monitor (no install path known, or the host is not macOS) nothing would ever end the
//! record, so it ends right after the spawn.
//!
//! **The arms, in the TypeScript's order (96.3-04).** [`dispatch_with`] answers a [`BottledAnswer`] (the TypeScript
//! `{ status: 'done' | 'error', error }`): the appId is checked first, then the bottle's readiness, then the bottle's
//! `steam.exe`; only then does anything start. The raise loop ([`super::raise`], the launched game's `.exe` window) starts
//! before the monitor and the spawn, as the TypeScript fired `raiseBottledGameWindow` before them. With no install path
//! known the Play spawns with no monitor (logged, nothing tracked). A spawn the port refuses stops the monitor (one
//! `done`), ends the record and answers the failure text with the port's word, never a path. [`play_with`] maps `Done` to
//! `Ok(true)` and every other answer to `Ok(false)` with the reason in the log, which is what the route's `status ===
//! 'done'` read.
//!
//! **The appId bound (a delta no recorded case exercises).** The TypeScript's `/^\d+$/` accepted any run of digits, so an
//! appId of twenty digits reached the argv. Steam appIds are 32-bit unsigned numbers, so [`dispatch_with`] also refuses an
//! all-digit appId above `u32::MAX` with the same text a non-numeric one gets (T-96.3-10); the unit test
//! `an_all_digit_app_id_above_u32_max_is_refused_like_a_non_numeric_one` pins it. The appId reaches the argv as the
//! caller's own digits (a leading zero is kept), never through a shell line.
//!
//! **Seam translation, not a delta.** The TypeScript's failure text carried the JavaScript stringification of the thrown
//! error (`Error: wine exploded`); the Rust text carries the port's word (`wine exploded`). The replay reads the recorded
//! text without that `Error: ` prefix.
//!
//! Secret hygiene (T-28-04): a log line names an appId and a word, never a path, a command or a setting.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::process::BoxFuture;
use gamelib_steaminstall::bridge_facts::bottle_dir;
use gamelib_wine::wine_cmd::env::GameSettingsView;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::waiting::WaitingSpec;
use super::{facts, BottledCtx};
use crate::ops::{NOT_READY, SHUTTING_DOWN};
use crate::session::monitor::{
    start_monitor, MonitorEvents, MonitorHandle, MonitorSpec, StopReason,
};
use crate::session::ports::{PidSink, WineExit, WineLaunchSpec, WineSpawnClass};
use crate::session::registry::{Generation, Kind, Phase, Registry};
use crate::session::SessionCtx;

/// Now as Unix milliseconds (the TypeScript's `Date.now()`). A clock before 1970 reads as 0.
pub(super) fn now_unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

/// What ends a bottled session: the monitor's own end (the TypeScript's `onStopped` cleared nothing but the monitor).
struct BottledEvents {
    registry: Arc<Registry>,
    app_id: String,
    generation: Generation,
}

impl MonitorEvents for BottledEvents {
    // No launch deadline exists for a bottled Play (the TypeScript had none), so a first match and an unavailable
    // listing have nothing to stand down.
    fn on_first_match(&self) {}

    fn on_unavailable(&self) {}

    fn on_stopped(&self, _reason: StopReason) {
        // Generation-checked: a newer Play's record is never ended by an older monitor's late end.
        self.registry.end_if_current(&self.app_id, self.generation);
    }
}

/// What the bottled launch answers (the TypeScript `BottledSteamResult`): the wine launcher was spawned, or the reason
/// it was not, in the TypeScript's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BottledAnswer {
    /// `status: 'done'`: the launcher was spawned (the game's own start is the monitor's to report).
    Done,
    /// `status: 'error'`: the text the TypeScript gave.
    Error(String),
}

/// `true` for one or more ASCII digits (the TypeScript `NUMERIC_APP_ID`, `/^\d+$/`, T-17-04) that also fit a `u32`: the
/// bound the module doc names.
fn is_app_id(app_id: &str) -> bool {
    !app_id.is_empty()
        && app_id.bytes().all(|b| b.is_ascii_digit())
        && app_id.parse::<u32>().is_ok()
}

/// The refusal text of an appId that is not a Steam appId.
fn invalid_app_id(app_id: &str) -> String {
    format!("Invalid appId: \"{app_id}\"")
}

/// The refusal text of a bottle that is not ready.
const BOTTLE_NOT_READY: &str = "Steam bottle is not ready yet";

/// The failure text of a launch that could not be dispatched, with `word` the reason's fixed word.
fn dispatch_failed(word: &str) -> String {
    format!("Failed to dispatch launch to bottled Steam: {word}")
}

/// The bottled Play over the installed contexts: `Err` carries `steambridge:not-ready` before the shell installed
/// either context and `steambridge:shutting-down` once the quit began; otherwise [`play_with`].
pub fn play(app_id: &str, user_args: &[String]) -> Result<bool, String> {
    let (Some(session), Some(bottled)) = (crate::session::current(), super::current()) else {
        return Err(NOT_READY.to_string());
    };
    play_with(&session, &bottled, app_id, user_args)
}

/// The bottled Play over the contexts it is handed: `Ok(true)` when the wine launcher was spawned ([`BottledAnswer::Done`]),
/// `Ok(false)` for every other answer (the reason is in the log), `Err` only for the shutting-down answer.
pub fn play_with(
    session: &Arc<SessionCtx>,
    bottled: &BottledCtx,
    app_id: &str,
    user_args: &[String],
) -> Result<bool, String> {
    if session.shutdown.token().is_cancelled() || bottled.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    match dispatch_with(session, bottled, app_id, user_args) {
        BottledAnswer::Done => Ok(true),
        BottledAnswer::Error(text) => {
            log::warn!("Steam bottled: launch: not started ({text})");
            Ok(false)
        }
    }
}

/// The bottled launch over the contexts it is handed, in the TypeScript's order (see the module doc).
pub fn dispatch_with(
    session: &Arc<SessionCtx>,
    bottled: &BottledCtx,
    app_id: &str,
    user_args: &[String],
) -> BottledAnswer {
    if !is_app_id(app_id) {
        log::warn!("Steam bottled: launch: rejected an appId that is not a Steam appId, nothing dispatched");
        return BottledAnswer::Error(invalid_app_id(app_id));
    }
    let bottle_name = facts::steam_bottle_name(&*bottled.config);
    if !facts::is_ready(&bottled.user_home, &bottle_name) {
        log::info!(
            "Steam bottled: launch {app_id}: the Steam bottle is not ready, nothing dispatched"
        );
        return BottledAnswer::Error(BOTTLE_NOT_READY.to_string());
    }
    let Some(steam_exe) = facts::steam_exe_path(&bottled.user_home, &bottle_name) else {
        log::info!("Steam bottled: launch {app_id}: the Steam bottle has no usable steam.exe, nothing dispatched");
        return BottledAnswer::Error(BOTTLE_NOT_READY.to_string());
    };

    let composed = facts::settings(&*bottled.global, &*bottled.config, &*bottled.crossover);
    let wineserver = facts::wineserver_target(&composed.settings);
    if let Some(wine) = composed.corrected_wine {
        // The TypeScript getter persisted this on read; the Play is where it is written now.
        if bottled.config.set("wineVersion", wine).is_err() {
            log::warn!("Steam bottled: launch {app_id}: the corrected engine could not be stored");
        }
    }
    let Ok(settings) = serde_json::from_value::<GameSettingsView>(composed.settings) else {
        log::warn!("Steam bottled: launch {app_id}: the Steam bottle's settings are not usable, nothing dispatched");
        return BottledAnswer::Error(dispatch_failed("bottle-settings-unusable"));
    };

    // The window raise starts before the monitor and the spawn, as the TypeScript fired it (fire and forget).
    // It returns the loop's own cancel: every failure arm below ends the loop so nothing is raised for a launch that did
    // not happen (96.3 review WR-02). The record begins first, because the loop's late rounds, which may raise a Steam
    // window, run only while this Play still waits for its game (quick 261229-v7o).
    let generation = session
        .registry
        .begin_bottled(&session.shutdown, app_id, &bottle_name)
        .generation;
    let still_waiting = {
        let registry = session.registry.clone();
        let app_id = app_id.to_string();
        move || {
            registry.is_current(&app_id, generation)
                && registry.phase(&app_id) != Some(Phase::Running)
        }
    };
    let raise = super::raise::raise_loop(
        session,
        bottled,
        "launch",
        super::raise::GAME_WINDOW_SCRIPT,
        super::raise::Late {
            script: super::raise::GAME_OR_STEAM_WINDOW_SCRIPT,
            wanted: Box::new(still_waiting),
        },
    );

    // The monitor comes before the spawn: its `launching` frame and phase precede it (Pitfall 6).
    let monitor = match bottled.library.install_path(app_id) {
        Some(install_path) if !install_path.is_empty() => {
            let started = start_monitor(
                session,
                MonitorSpec {
                    app_id: app_id.to_string(),
                    generation,
                    install_path: PathBuf::from(install_path),
                    bottle_dir: bottle_dir(&bottled.user_home, &bottle_name),
                    server_watch: None,
                    poll_interval_ms: None,
                    // The waiting-for-Steam state is the bottled monitor's alone (96.3-06): the launch's own start is
                    // the cutoff the Steam logs are read against, in the zone the Steam client wrote them in.
                    waiting: Some(WaitingSpec {
                        launch_started_ms: now_unix_ms(),
                        zone: bottled.zone.clone(),
                    }),
                },
                Arc::new(BottledEvents {
                    registry: session.registry.clone(),
                    app_id: app_id.to_string(),
                    generation,
                }),
            );
            if let Some(handle) = &started {
                session
                    .registry
                    .attach_monitor(app_id, generation, handle.clone());
            } else {
                log::warn!("Steam bottled: launch {app_id}: no process monitor started");
            }
            started
        }
        _ => {
            log::warn!(
                "Steam bottled: launch {app_id}: no install path known, no process monitor started"
            );
            None
        }
    };

    // A Stop or a newer Play may have taken the record while the monitor started: spawn nothing for an ended session.
    if !session.registry.is_current(app_id, generation) {
        log::info!("Steam bottled: launch {app_id}: the session ended before the launcher was spawned; not spawning it");
        if let Some(handle) = monitor {
            handle.cancel();
        }
        raise.cancel();
        return BottledAnswer::Error(dispatch_failed("session-ended"));
    }

    // The launcher's output is kept in the bounded per-app wine log (WR-01), so the next failed Play leaves a trace.
    let wine_log = prepare_wine_log(&bottled.steam_support_path, app_id);
    if wine_log.is_some() {
        log::info!(
            "Steam bottled: launch {app_id}: the launcher's output is kept in the bottled wine log"
        );
    }
    // 96.4-10-G1: the pre-flight's non-msync wineserver must be gone before the msync launcher starts.
    stop_leftover_server(session, bottled, app_id, &bottle_name, wineserver);

    let record_nothing: PidSink = Arc::new(|_pid| {});
    let spec = WineLaunchSpec {
        app_id: app_id.to_string(),
        generation,
        settings,
        // `steam.exe` hands everything after the appId to the game.
        command_parts: [
            steam_exe.to_string_lossy().into_owned(),
            "-silent".to_string(),
            "-applaunch".to_string(),
            app_id.to_string(),
        ]
        .into_iter()
        .chain(user_args.iter().cloned())
        .collect(),
        start_folder: String::new(),
        wait: false,
        proton_verb: "run",
        skip_prefix_check: true,
        wine_log,
        forward_shim_trace: false,
        pid_sink: record_nothing,
        crash_sink: Arc::new(|| {}),
        // PD-02, decided 2026-12-12 (96.4-02): keep `Game`. This is an operator preference, not TypeScript parity: the
        // expectation is that of every other launcher, where a game outlives the launcher that started it (restart
        // Steam and the game does not stop), so a bottled game started from GameLib survives a GameLib quit. The OD-D
        // quit observation of the TS build at `dbd87be4ff` (96.4-UAT item 1) was blocked (that build never started
        // bottled Steam, so no survivor set was seen), and the TS code default there was Helper (`runnerAdapter.ts:264`),
        // so keeping Game is a deliberate behaviour choice that departs from it. `Game` gets its own session and is
        // never in the `ChildSet`, so `gamelib-proc` does not end the launcher, `steam.exe` or the game at exit. The
        // exit drain signals only bridged records (`session/stop.rs`), so it does not end them either (RESEARCH
        // Pitfall 8); 96.4-UAT item 16 is the live check that a quit leaves the bottled game running. The bridged
        // launcher stays `Helper` (D-07).
        spawn_class: WineSpawnClass::Game,
    };
    match session.wine.spawn(spec) {
        Ok(child) => {
            // The call never waits on the launcher: the monitor owns the game's lifetime, and `steam.exe` may outlive
            // the call. Only a launch wine refused ends the record (WR-02); a code alone is logged.
            watch_launcher_exit(
                session,
                app_id,
                generation,
                monitor.clone(),
                raise.clone(),
                child.exit,
            );
            if monitor.is_none() {
                // Nothing would ever end the record, and an unwatched game is not a session GameLib tracks.
                session.registry.end_if_current(app_id, generation);
            }
            log::info!("Steam bottled: launch {app_id}: the Steam launcher is started");
            BottledAnswer::Done
        }
        Err(word) => {
            log::warn!(
                "Steam bottled: launch {app_id}: the wine launcher could not be started ({word})"
            );
            // `stopBottleProcessMonitor`: a failed dispatch must not leave `launching` held.
            if let Some(handle) = monitor {
                handle.stop();
            }
            session.registry.end_if_current(app_id, generation);
            raise.cancel();
            BottledAnswer::Error(dispatch_failed(&word))
        }
    }
}

/// The registrant a leftover-server stop holds while its listing and kill are in flight.
const LEFTOVER_REGISTRANT: &str = "steambridge-bottled-leftover";
/// How long the Steam-client listing may take before the stop gives up on it and leaves the server alone.
const LISTING_BOUND: Duration = Duration::from_millis(2_000);
/// The `wineserver -k` bound handed to the engine. It is `-k` on a server that is idling, so it ends at once; the bound
/// only keeps a stuck one inside the exit budget.
const KILL_BOUND_MS: u64 = 3_000;
/// How long the Play waits for the stop in all: both bounds and a margin.
const STOP_WAIT: Duration = Duration::from_millis(2_000 + KILL_BOUND_MS + 1_000);

/// What one leftover-server stop did (a word in the log, never a path).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Leftover {
    /// `wineserver -k` ran to its end.
    Stopped,
    /// The engine refused the kill or it did not end.
    KillFailed,
    /// Windows Steam is running: its server is in use.
    SteamRunning,
    /// The process listing could not be read, so nothing proves the server is idle.
    ListingUnavailable,
    /// The quit began.
    ShuttingDown,
}

/// `true` while a bottled session other than `app_id`'s is live. A bottled session that has a monitor is in the monitor
/// map under its appId; the map also holds bridged sessions, which run in their own per-game bottles, so only the ones
/// the registry knows as bottled count.
pub(super) fn other_bottled_session_live(session: &SessionCtx, app_id: &str) -> bool {
    let ids: Vec<String> = session
        .monitors
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .keys()
        .filter(|id| id.as_str() != app_id)
        .cloned()
        .collect();
    ids.iter()
        .any(|id| session.registry.kind_of(id) == Some(Kind::Bottled))
}

/// Stops the Steam bottle's leftover wineserver before the launcher spawns (96.4-17, gap 96.4-10-G1; see the module doc).
/// Never fails the Play: every outcome other than a stop is a log line and the launcher spawns as before. The listing and
/// the engine op run on a plain OS thread of their own (the engine's string ops answer `wrong-thread` on a runtime thread,
/// `crate::session::runtime`), holding a shutdown registrant, and the Play waits for them at most [`STOP_WAIT`].
fn stop_leftover_server(
    session: &Arc<SessionCtx>,
    bottled: &BottledCtx,
    app_id: &str,
    bottle_name: &str,
    target: Option<facts::WineserverTarget>,
) {
    let Some(target) = target else {
        log::info!("Steam bottled: launch {app_id}: no CrossOver wineserver to name, none stopped");
        return;
    };
    // The kill ends everything in its bottle, and the target's name is a key of its own in the row: only the bottle this
    // Play proved ready is ever stopped (96.4 review WR-03).
    if target.bottle != bottle_name {
        log::warn!("Steam bottled: launch {app_id}: the wineserver target is not the Steam bottle of this Play, none stopped");
        return;
    }
    if other_bottled_session_live(session, app_id) {
        log::info!("Steam bottled: launch {app_id}: another bottled session is live, the bottle's wineserver is left alone");
        return;
    }
    let token = session.shutdown.token();
    if token.is_cancelled() {
        return;
    }
    let registrant = bottled.shutdown.register(LEFTOVER_REGISTRANT);
    let lister = session.lister.clone();
    let engine = session.engine.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let started = std::thread::Builder::new()
        .name("steambridge-bottled-leftover".into())
        .spawn(move || {
            let held = registrant;
            let ran = (|| {
                let runtime = crate::session::runtime::runtime().ok()?;
                // A quit during the listing ends it: stopping the server for a Play that is ending is worth no wait
                // (96.4 review WR-04). The kill after it is a blocking op, bounded inside the exit budget.
                let listing = runtime.block_on(async {
                    tokio::select! {
                        biased;
                        () = token.cancelled() => None,
                        listing = tokio::time::timeout(LISTING_BOUND, lister.list()) => Some(listing),
                    }
                });
                let Some(listing) = listing else {
                    return Some(Leftover::ShuttingDown);
                };
                let Ok(Ok(listing)) = listing else {
                    return Some(Leftover::ListingUnavailable);
                };
                if facts::lists_steam_client(&listing) {
                    return Some(Leftover::SteamRunning);
                }
                if token.is_cancelled() {
                    return Some(Leftover::ShuttingDown);
                }
                let args = json!({
                    "bottleName": target.bottle,
                    "wineserverBin": target.bin,
                    "extraEnv": { "CX_ROOT": target.cx_root },
                    "timeoutMs": KILL_BOUND_MS,
                });
                Some(match engine.op("engine_bottle_kill_wineserver", args) {
                    Ok(Value::Bool(true)) => Leftover::Stopped,
                    _ => Leftover::KillFailed,
                })
            })();
            drop(held);
            let _ = tx.send(ran);
        });
    if started.is_err() {
        log::warn!("Steam bottled: launch {app_id}: the leftover wineserver stop could not start, the launcher spawns anyway");
        return;
    }
    match rx.recv_timeout(STOP_WAIT) {
        Ok(Some(Leftover::Stopped)) => log::info!(
            "Steam bottled: launch {app_id}: stopped the pre-flight's leftover wineserver before the launcher"
        ),
        Ok(Some(Leftover::SteamRunning)) => log::info!(
            "Steam bottled: launch {app_id}: Windows Steam is running, the bottle's wineserver is left alone"
        ),
        Ok(Some(Leftover::ListingUnavailable)) => log::warn!(
            "Steam bottled: launch {app_id}: the process listing was unavailable, the bottle's wineserver is left alone"
        ),
        Ok(Some(Leftover::KillFailed)) => log::warn!(
            "Steam bottled: launch {app_id}: the leftover wineserver was not stopped, the launcher spawns anyway"
        ),
        Ok(Some(Leftover::ShuttingDown)) => {}
        Ok(None) | Err(_) => log::warn!(
            "Steam bottled: launch {app_id}: the leftover wineserver stop did not finish, the launcher spawns anyway"
        ),
    }
}

/// The bottled wine log of an app: `<steam_support_path>/logs/bottled-<appId>.wine.log`. `None` for an empty or relative
/// support path (a context nobody filled) or an appId that is not one to ten ASCII digits. Built from the appId's digits
/// only, so the name cannot step out of the directory.
pub(crate) fn bottled_wine_log_path(steam_support_path: &Path, app_id: &str) -> Option<PathBuf> {
    let digits = (1..=10).contains(&app_id.len()) && app_id.bytes().all(|b| b.is_ascii_digit());
    if !digits || !steam_support_path.has_root() {
        return None;
    }
    Some(
        steam_support_path
            .join("logs")
            .join(format!("bottled-{app_id}.wine.log")),
    )
}

/// Makes the bottled wine log ready for one Play and answers the path to pass the spawn, or `None` for no log this
/// launch (T-96.4-32). The `logs` directory is created 0700 when missing and never followed when it is a symlink; an
/// existing regular file is emptied so the log holds the latest launch only; a symlink or any other non-regular file is
/// left untouched. A failure at any step is `None`, never a failed Play. The log lines name the appId only (T-28-04).
fn prepare_wine_log(steam_support_path: &Path, app_id: &str) -> Option<String> {
    let path = bottled_wine_log_path(steam_support_path, app_id)?;
    let dir = path.parent()?;
    match std::fs::symlink_metadata(dir) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => {
            log::warn!("Steam bottled: launch {app_id}: the bottled log directory is not a directory; no wine log for this launch");
            return None;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut builder = std::fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            if builder.create(dir).is_err() {
                log::warn!("Steam bottled: launch {app_id}: the bottled log directory could not be made; no wine log for this launch");
                return None;
            }
        }
        Err(_) => return None,
    }
    match std::fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_file() => {
            let emptied = std::fs::OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(&path)
                .is_ok();
            if !emptied {
                log::warn!("Steam bottled: launch {app_id}: the last bottled wine log could not be emptied; no wine log for this launch");
                return None;
            }
        }
        Ok(_) => {
            log::warn!("Steam bottled: launch {app_id}: the bottled wine log is not a regular file; no wine log for this launch");
            return None;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return None,
    }
    Some(path.to_string_lossy().into_owned())
}

/// Watches the launcher's exit on the session runtime (96.4-12, review WR-02). A refused launch (an exit with an error
/// word) stops the monitor, which sends its one `done`, and ends the record; any other exit is logged and changes
/// nothing, because `-applaunch` may hand off to a running Steam and exit while the game starts. It holds no
/// `Registrant` (the launcher may be the Steam client, running for hours, and would stall every quit) and returns at once
/// on the shutdown token. The record's end is generation-checked, so a newer Play's record is never ended by it. A
/// refused launch also cancels the Play's raise loop (`raise`), so nothing is raised for a launcher that did not run
/// (96.3 review WR-02).
fn watch_launcher_exit(
    session: &Arc<SessionCtx>,
    app_id: &str,
    generation: Generation,
    monitor: Option<MonitorHandle>,
    raise: CancellationToken,
    exit: BoxFuture<WineExit>,
) {
    let registry = session.registry.clone();
    let token = session.shutdown.token();
    let id = app_id.to_string();
    let watch = async move {
        let ended = tokio::select! {
            () = token.cancelled() => return,
            ended = exit => ended,
        };
        match (ended.error, ended.code) {
            (Some(word), _) => {
                log::warn!("Steam bottled: launch {id}: the wine launcher did not run ({word})");
                if let Some(handle) = monitor {
                    handle.stop();
                }
                registry.end_if_current(&id, generation);
                raise.cancel();
            }
            (None, Some(0)) => {
                log::info!("Steam bottled: launch {id}: the wine launcher exited with code 0");
            }
            (None, Some(code)) => {
                log::warn!("Steam bottled: launch {id}: the wine launcher exited with code {code}");
            }
            (None, None) => {
                log::info!(
                    "Steam bottled: launch {id}: the wine launcher ended without an exit code"
                );
            }
        }
    };
    if crate::session::runtime::spawn_joined(watch).is_err() {
        log::warn!(
            "Steam bottled: launch {app_id}: the session runtime is unavailable, the launcher's exit is not watched"
        );
    }
}

/// The engine dialog's `[engine-notice]` tag of the CrossOver-required dialog (the TypeScript `crossover-required-${kind}`
/// with kind `bottled`).
pub const CROSSOVER_REQUIRED_KIND: &str = "crossover-required-bottled";
/// The body copy: "This game runs through Windows Steam, which needs CrossOver ({{reason}}). ...".
pub const CROSSOVER_REQUIRED_BODY_KEY: &str = "gamelib:steam.engine.crossoverRequired.bottled";
/// Its inline English default (the TypeScript's).
pub const CROSSOVER_REQUIRED_BODY_DEFAULT: &str = "This game runs through Windows Steam, which needs CrossOver ({{reason}}). Install or renew CrossOver, then try again.";
/// The reason copy of an expired CrossOver trial and its default.
pub const REASON_EXPIRED_KEY: &str = "gamelib:steam.engine.reason.cxExpired";
pub const REASON_EXPIRED_DEFAULT: &str = "CrossOver trial expired";
/// The reason copy of a CrossOver that is not working and its default.
pub const REASON_BROKEN_KEY: &str = "gamelib:steam.engine.reason.cxBroken";
pub const REASON_BROKEN_DEFAULT: &str = "CrossOver isn't working";
/// The reason copy of a CrossOver that is not found (and of any other pre-flight kind) and its default.
pub const REASON_MISSING_KEY: &str = "gamelib:steam.engine.reason.cxMissing";
pub const REASON_MISSING_DEFAULT: &str = "CrossOver not found";

/// The reason copy key of a pre-flight kind word: `expired` and `broken` have their own, any other kind is the
/// missing-CrossOver one (the TypeScript's ternary).
fn reason_key(kind: &str) -> &'static str {
    match kind {
        "expired" => REASON_EXPIRED_KEY,
        "broken" => REASON_BROKEN_KEY,
        _ => REASON_MISSING_KEY,
    }
}

/// The pre-flight kind word a log line may carry: one of the closed set, else `unknown` (T-28-04: nothing from the
/// pre-flight object beyond a word of the set reaches a log).
fn kind_word(kind: Option<&str>) -> &'static str {
    match kind {
        Some("healthy") => "healthy",
        Some("expired") => "expired",
        Some("broken") => "broken",
        Some("missing") => "missing",
        _ => "unknown",
    }
}

/// The CrossOver-required dialog of a bottled Play (96.3-03; the TypeScript `notifyCrossoverRequired(steamGame,
/// 'bottled', pre)`), over the installed session context. Shown on every blocked attempt: the user pressed Play and
/// nothing else would tell them why it did nothing. Nothing is shown before the shell installed the session context.
pub fn notify_crossover_required(app_id: &str, preflight: &Value) {
    match crate::session::current() {
        Some(session) => notify_crossover_required_with(&session, app_id, preflight),
        None => log::warn!(
            "Steam bottled: launch {app_id}: CrossOver is required but the session context is not installed; no dialog"
        ),
    }
}

/// [`notify_crossover_required`] over a session context it is handed: one dialog of kind
/// [`CROSSOVER_REQUIRED_KIND`] titled with the game's title, its body the bottled copy with `reason` the rendered reason
/// of the pre-flight's kind. The log line names the appId and the kind word only.
pub fn notify_crossover_required_with(session: &SessionCtx, app_id: &str, preflight: &Value) {
    let kind = preflight.get("kind").and_then(Value::as_str);
    log::warn!(
        "Steam bottled: launch {app_id}: needs CrossOver but pre-flight is {}; not launching (no built-in engine, no fallback)",
        kind_word(kind)
    );
    session.dialogs.show_titled(
        app_id,
        CROSSOVER_REQUIRED_KIND,
        &session.library.title(app_id),
        CROSSOVER_REQUIRED_BODY_KEY,
        reason_key(kind.unwrap_or_default()),
        &serde_json::Map::new(),
    );
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use gamelib_core::process::BoxFuture;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_steaminstall::ports::Frontend;
    use serde_json::{json, Value};

    use super::*;
    use crate::bottled::{
        BottleConfig, BottledLibrary, CrossoverLocator, GlobalSettings, ScriptRaiser,
    };
    use crate::ports::BridgeEngine;
    use crate::session::ports::{
        ProcessLister, SessionDialogs, SessionLibrary, WineChild, WineExit, WineLaunch,
    };
    use crate::session::registry::{Kind, Phase};

    /// One titled dialog: the appId, the kind, the title, the body key and the reason key.
    type Titled = (String, String, String, String, String);

    /// One ordered log of the frames and the spawns, so "the `launching` frame precedes the spawn" is one assertion.
    #[derive(Default)]
    struct Log {
        events: Mutex<Vec<String>>,
        spawn: Mutex<Option<WineSpec>>,
        refuse: Mutex<bool>,
        listing: Mutex<String>,
        /// The process listing fails (`ps` and the `pgrep` fallback both).
        listing_fails: Mutex<bool>,
        /// The process listing never answers.
        listing_hangs: Mutex<bool>,
        /// Every engine op the Play asked, with how many events were noted when it was asked: `(events so far, op, args)`.
        engine_calls: Mutex<Vec<(usize, String, Value)>>,
        /// The engine refuses every op.
        engine_refuses: Mutex<bool>,
        /// Every titled dialog: `(appId, kind, title, bodyKey, reasonKey)`.
        titled: Mutex<Vec<Titled>>,
        /// How the next spawned child ends: `None` is a child whose exit never resolves.
        exit_script: Mutex<Option<WineExit>>,
        /// Held by every pending exit future, so its strong count says whether the watcher's task has ended.
        pending_guard: Arc<()>,
    }

    struct WineSpec {
        class: WineSpawnClass,
        parts: Vec<String>,
        wait: bool,
        verb: &'static str,
        skip: bool,
        folder: String,
        has_log: bool,
        log_path: Option<String>,
    }

    impl Log {
        fn note(&self, what: impl Into<String>) {
            self.events.lock().unwrap().push(what.into());
        }
        fn events(&self) -> Vec<String> {
            self.events.lock().unwrap().clone()
        }
    }

    impl Frontend for Log {
        fn emit(&self, _channel: &str, payload: Value) {
            let status = payload[0]["status"].as_str().unwrap_or("?").to_string();
            self.note(format!("frame {status}"));
        }
        fn bus(&self, _event: &str, _payload: Value) {}
    }

    impl SessionDialogs for Log {
        fn show(&self, _: &str, _: &str, _: &str, _: &str, _: &serde_json::Map<String, Value>) {}

        fn show_titled(
            &self,
            app_id: &str,
            kind: &str,
            title: &str,
            body_key: &str,
            reason_key: &str,
            _params: &serde_json::Map<String, Value>,
        ) {
            self.titled.lock().unwrap().push((
                app_id.to_string(),
                kind.to_string(),
                title.to_string(),
                body_key.to_string(),
                reason_key.to_string(),
            ));
        }
    }

    impl SessionLibrary for Log {
        fn mark_failed(&self, _app_id: &str) -> BoxFuture<()> {
            Box::pin(async {})
        }
        fn set_running(&self, _app_id: &str, _running: bool) {}
        fn title(&self, _app_id: &str) -> String {
            "Fixture Title".to_string()
        }
        fn selection_label(&self, _app_id: &str) -> Option<String> {
            None
        }
        fn clear_selection(&self, _app_id: &str) -> BoxFuture<()> {
            Box::pin(async {})
        }
    }

    impl ProcessLister for Log {
        fn list(&self) -> BoxFuture<Result<String, &'static str>> {
            let text = self.listing.lock().unwrap().clone();
            let fails = *self.listing_fails.lock().unwrap();
            let hangs = *self.listing_hangs.lock().unwrap();
            Box::pin(async move {
                if hangs {
                    std::future::pending::<()>().await;
                }
                if fails {
                    Err("listing-unavailable")
                } else {
                    Ok(text)
                }
            })
        }
    }

    impl BridgeEngine for Log {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            let seen = self.events.lock().unwrap().len();
            self.engine_calls
                .lock()
                .unwrap()
                .push((seen, op.to_string(), args));
            if *self.engine_refuses.lock().unwrap() {
                return Err("scripted-refused".to_string());
            }
            Ok(json!(true))
        }
    }

    impl WineLaunch for Log {
        fn spawn(&self, spec: WineLaunchSpec) -> Result<WineChild, String> {
            self.note("spawn");
            if *self.refuse.lock().unwrap() {
                return Err("scripted-refused".to_string());
            }
            (spec.pid_sink)(gamelib_proc::kill_tree::StampedPid {
                pid: 4242,
                stamp: 7,
            });
            *self.spawn.lock().unwrap() = Some(WineSpec {
                class: spec.spawn_class,
                parts: spec.command_parts.clone(),
                wait: spec.wait,
                verb: spec.proton_verb,
                skip: spec.skip_prefix_check,
                folder: spec.start_folder.clone(),
                has_log: spec.wine_log.is_some() || spec.forward_shim_trace,
                log_path: spec.wine_log.clone(),
            });
            let scripted = self.exit_script.lock().unwrap().clone();
            let exit: BoxFuture<WineExit> = match scripted {
                Some(ended) => Box::pin(async move { ended }),
                None => {
                    let hold = self.pending_guard.clone();
                    Box::pin(async move {
                        let _hold = hold;
                        std::future::pending::<WineExit>().await
                    })
                }
            };
            Ok(WineChild { exit })
        }
    }

    struct Row;

    impl BottleConfig for Row {
        fn get(&self, key: &str) -> Option<Value> {
            match key {
                "wineVersion" => {
                    Some(json!({ "bin": "/cx/wine", "name": "CX", "type": "crossover" }))
                }
                _ => None,
            }
        }
        fn set(&self, _key: &str, _value: Value) -> Result<(), String> {
            Ok(())
        }
    }

    struct Library(Option<String>);

    impl BottledLibrary for Library {
        fn install_path(&self, _app_id: &str) -> Option<String> {
            self.0.clone()
        }
    }

    struct Global;

    impl GlobalSettings for Global {
        fn settings(&self) -> Value {
            json!({ "winePrefix": "/prefix" })
        }
    }

    struct NoCx;

    impl CrossoverLocator for NoCx {
        fn wine(&self, _hints: &[String]) -> Option<Value> {
            None
        }
    }

    struct World {
        home: tempfile::TempDir,
        log: Arc<Log>,
        session: Arc<SessionCtx>,
        bottled: BottledCtx,
    }

    fn world(install_path: Option<&str>, ready: bool) -> World {
        build_world(install_path, ready, false)
    }

    /// [`world`] with the support directory filled in (`<home>/steam_store`), as the shell's boot fills it.
    fn world_with_support(install_path: Option<&str>, ready: bool) -> World {
        build_world(install_path, ready, true)
    }

    fn build_world(install_path: Option<&str>, ready: bool, with_support: bool) -> World {
        let home = tempfile::tempdir().unwrap();
        let bottle = bottle_dir(home.path(), "GameLibSteam");
        if ready {
            std::fs::create_dir_all(bottle.join("drive_c/Program Files (x86)/Steam")).unwrap();
            std::fs::write(bottle.join("cxbottle.conf"), "[Bottle]\n").unwrap();
            std::fs::write(
                bottle.join("drive_c/Program Files (x86)/Steam/steam.exe"),
                "MZ",
            )
            .unwrap();
        }
        let log = Arc::new(Log::default());
        let shutdown = Shutdown::new();
        let session = Arc::new(
            SessionCtx::new(shutdown.clone())
                .with_platform("darwin")
                .with_frontend(log.clone())
                .with_lister(log.clone())
                .with_wine(log.clone())
                .with_engine(log.clone())
                .with_dialogs(log.clone())
                .with_library(log.clone())
                .with_user_home(home.path().to_path_buf())
                .with_task_handle(tokio::runtime::Handle::current()),
        );
        let installed = install_path.map(|p| {
            format!(
                "{}/{p}",
                bottle
                    .join("drive_c/Program Files (x86)/Steam/steamapps/common")
                    .display()
            )
        });
        let mut bottled = BottledCtx::new(shutdown, home.path().to_path_buf())
            .with_config(Arc::new(Row))
            .with_library(Arc::new(Library(installed)))
            .with_global(Arc::new(Global))
            .with_crossover(Arc::new(NoCx));
        if with_support {
            bottled = bottled.with_steam_support_path(home.path().join("steam_store"));
        }
        World {
            home,
            log,
            session,
            bottled,
        }
    }

    async fn settle() {
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
    }

    /// The registrants still held, less the raise loop's own (it runs ~18 s on its own clock and ends on the cancel
    /// this drain makes). A held `steambridge-session` is a leaked session record.
    fn held_but_the_raise(w: &World) -> Vec<&'static str> {
        w.session
            .shutdown
            .drain(Duration::ZERO)
            .into_iter()
            .filter(|name| *name != crate::bottled::raise::REGISTRANT_NAME)
            .collect()
    }

    #[tokio::test(start_paused = true)]
    async fn a_ready_bottle_begins_the_session_and_the_monitor_before_it_spawns_steam_exe() {
        let w = world(Some("Fixture Game"), true);
        // The user's launch arguments follow the appId, which is where `steam.exe` reads the game's own.
        let user_args = ["-name".to_string(), "two words".to_string()];
        assert_eq!(
            play_with(&w.session, &w.bottled, "200510", &user_args),
            Ok(true)
        );
        settle().await;

        assert_eq!(w.log.events(), vec!["frame launching", "spawn"]);
        let spec = w.log.spawn.lock().unwrap().take().expect("one spawn");
        // Joined segment by segment, as `steam_exe_path` joins it: the comparison is of the argv's text.
        let exe = ["drive_c", "Program Files (x86)", "Steam", "steam.exe"]
            .iter()
            .fold(bottle_dir(w.home.path(), "GameLibSteam"), |dir, part| {
                dir.join(part)
            });
        assert_eq!(
            spec.parts,
            vec![
                exe.to_string_lossy().into_owned(),
                "-silent".to_string(),
                "-applaunch".to_string(),
                "200510".to_string(),
                "-name".to_string(),
                "two words".to_string()
            ]
        );
        assert!(!spec.wait);
        assert_eq!(spec.verb, "run");
        assert!(spec.skip);
        assert_eq!(spec.folder, "");
        assert!(!spec.has_log);

        let registry = &w.session.registry;
        assert_eq!(registry.kind_of("200510"), Some(Kind::Bottled));
        assert_eq!(registry.phase("200510"), Some(Phase::Starting));
        assert!(
            registry.take("200510").expect("the record").pids.is_empty(),
            "the spawn reported a pid to its sink and none was recorded (PD-12)"
        );
    }

    /// PD-02 (decided 2026-12-12 by operator preference, 96.4-02): the bottled launcher is a Game spawn, so a bottled
    /// game outlives a GameLib quit as a game does under any other launcher. The bridged launcher stays Helper (D-07).
    /// A flip to Helper is the one value at the bottled call site and this assertion.
    #[tokio::test(start_paused = true)]
    async fn the_launcher_is_a_game_spawn() {
        let w = world(Some("Fixture Game"), true);
        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
        settle().await;
        let spec = w.log.spawn.lock().unwrap().take().expect("one spawn");
        assert_eq!(spec.class, WineSpawnClass::Game);
    }

    /// The kills the Play asked of the engine, as `(events noted before it, args)`.
    fn kills(w: &World) -> Vec<(usize, Value)> {
        w.log
            .engine_calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, op, _)| op == "engine_bottle_kill_wineserver")
            .map(|(seen, _, args)| (*seen, args.clone()))
            .collect()
    }

    /// 96.4-10-G1 (proven 2026-12-13): the route's pre-flight `wine --demo-status` boots the bottle's wineserver without the
    /// sync variables and it idles for a few seconds; the launcher then runs with `WINEMSYNC=1` and cannot join it, so it
    /// exits 1 and starts nothing. With no Windows Steam and no other bottled session in the bottle, the Play stops that
    /// server after the `launching` frame and before it spawns the launcher.
    #[tokio::test(start_paused = true)]
    async fn the_bottled_launch_stops_the_pre_flights_leftover_wineserver_before_it_spawns_the_launcher(
    ) {
        let w = world(Some("Fixture Game"), true);
        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
        settle().await;

        let asked = kills(&w);
        assert_eq!(asked.len(), 1, "one kill: {asked:?}");
        assert_eq!(
            asked[0].0, 1,
            "asked after the `launching` frame and before the spawn"
        );
        assert_eq!(w.log.events(), vec!["frame launching", "spawn"]);
        let args = &asked[0].1;
        assert_eq!(args["bottleName"], json!("GameLibSteam"));
        assert_eq!(args["wineserverBin"], json!("/cx/wineserver"));
        assert_eq!(args["extraEnv"], json!({ "CX_ROOT": "/" }));
        assert!(args["timeoutMs"]
            .as_u64()
            .is_some_and(|ms| ms > 0 && ms <= 5_000));
        assert_eq!(
            held_but_the_raise(&w),
            vec!["steambridge-session"],
            "the kill's own registrant is released"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn the_bottled_launch_leaves_the_wineserver_alone_while_windows_steam_runs_in_the_bottle()
    {
        let w = world(Some("Fixture Game"), true);
        *w.log.listing.lock().unwrap() = [
            "  101 /usr/sbin/cfprefsd agent",
            "  202 C:\\Program Files (x86)\\Steam\\steam.exe -silent",
        ]
        .join("\n");
        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
        settle().await;

        assert!(kills(&w).is_empty(), "{:?}", kills(&w));
        assert_eq!(w.log.events(), vec!["frame launching", "spawn"]);
    }

    #[tokio::test(start_paused = true)]
    async fn the_bottled_launch_leaves_the_wineserver_alone_while_another_bottled_session_is_live()
    {
        let w = world(Some("Fixture Game"), true);
        // The first Play stops the server (nothing else is live); its session stays live (monitor attached).
        assert_eq!(play_with(&w.session, &w.bottled, "999999", &[]), Ok(true));
        settle().await;
        assert_eq!(kills(&w).len(), 1);

        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
        settle().await;

        assert_eq!(
            kills(&w).len(),
            1,
            "the second Play asked no kill: {:?}",
            kills(&w)
        );
        assert_eq!(w.session.registry.kind_of("999999"), Some(Kind::Bottled));
    }

    #[tokio::test(start_paused = true)]
    async fn the_bottled_launch_leaves_the_wineserver_alone_when_it_cannot_tell_whether_steam_runs()
    {
        let w = world(Some("Fixture Game"), true);
        *w.log.listing_fails.lock().unwrap() = true;
        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
        settle().await;

        assert!(kills(&w).is_empty(), "{:?}", kills(&w));
        assert_eq!(w.log.events(), vec!["frame launching", "spawn"]);
    }

    /// 96.4 review WR-03: the kill ends everything in its bottle, so a row whose `wineCrossoverBottle` is not the bottle this
    /// Play proved ready stops nothing.
    #[tokio::test(start_paused = true)]
    async fn the_bottled_launch_never_stops_the_wineserver_of_another_bottle() {
        struct OtherBottle;
        impl BottleConfig for OtherBottle {
            fn get(&self, key: &str) -> Option<Value> {
                match key {
                    "bottleName" => Some(json!("GameLibSteam")),
                    "wineCrossoverBottle" => Some(json!("Mine")),
                    _ => Row.get(key),
                }
            }
            fn set(&self, key: &str, value: Value) -> Result<(), String> {
                Row.set(key, value)
            }
        }
        let mut w = world(Some("Fixture Game"), true);
        w.bottled = w.bottled.with_config(Arc::new(OtherBottle));
        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
        settle().await;

        assert!(kills(&w).is_empty(), "{:?}", kills(&w));
        assert_eq!(w.log.events(), vec!["frame launching", "spawn"]);
    }

    /// 96.4 review WR-04: a quit during the listing ends it, so the exit does not wait out its bound.
    #[tokio::test]
    async fn a_quit_during_the_listing_ends_the_leftover_stop_at_once() {
        let w = world(Some("Fixture Game"), true);
        *w.log.listing_hangs.lock().unwrap() = true;
        let shutdown = w.session.shutdown.clone();
        let quit = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            shutdown.drain(Duration::ZERO);
        });
        let began = std::time::Instant::now();
        let _ = play_with(&w.session, &w.bottled, "200510", &[]);
        quit.join().unwrap();
        assert!(
            began.elapsed() < LISTING_BOUND / 2,
            "waited {:?}",
            began.elapsed()
        );
        assert!(kills(&w).is_empty(), "{:?}", kills(&w));
    }

    #[tokio::test(start_paused = true)]
    async fn the_bottled_launch_still_spawns_the_launcher_when_the_engine_refuses_the_kill() {
        let w = world(Some("Fixture Game"), true);
        *w.log.engine_refuses.lock().unwrap() = true;
        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
        settle().await;

        assert_eq!(kills(&w).len(), 1);
        assert_eq!(w.log.events(), vec!["frame launching", "spawn"]);
    }

    fn support_logs(w: &World) -> std::path::PathBuf {
        w.home.path().join("steam_store").join("logs")
    }

    #[test]
    fn the_wine_log_path_needs_an_absolute_support_dir_and_a_digit_app_id() {
        let support = std::path::Path::new("/support");
        assert_eq!(
            bottled_wine_log_path(support, "200510"),
            Some(PathBuf::from("/support/logs/bottled-200510.wine.log"))
        );
        assert_eq!(
            bottled_wine_log_path(std::path::Path::new(""), "200510"),
            None
        );
        assert_eq!(
            bottled_wine_log_path(std::path::Path::new("rel"), "200510"),
            None
        );
        for bad in ["", "abc", "../1", "20 0", "12345678901"] {
            assert_eq!(bottled_wine_log_path(support, bad), None, "{bad:?}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_bottled_play_passes_its_wine_log_path_and_empties_the_last_launchs_log() {
        let w = world_with_support(Some("Fixture Game"), true);
        let logs = support_logs(&w);
        std::fs::create_dir_all(&logs).unwrap();
        let file = logs.join("bottled-200510.wine.log");
        std::fs::write(&file, "the last launch's output").unwrap();

        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
        settle().await;

        let spec = w.log.spawn.lock().unwrap().take().expect("one spawn");
        assert_eq!(
            spec.log_path.as_deref(),
            Some(file.to_string_lossy().as_ref()),
            "the spec names the per-app bottled log"
        );
        assert_eq!(
            std::fs::metadata(&file).unwrap().len(),
            0,
            "the log holds the latest launch only"
        );

        // A support directory with no `logs` yet gets one (0700 on unix).
        let fresh = world_with_support(Some("Fixture Game"), true);
        assert_eq!(
            play_with(&fresh.session, &fresh.bottled, "200510", &[]),
            Ok(true)
        );
        settle().await;
        assert!(support_logs(&fresh).is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(support_logs(&fresh))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        let _ = held_but_the_raise(&w);
        let _ = held_but_the_raise(&fresh);
    }

    #[tokio::test(start_paused = true)]
    async fn with_no_support_dir_the_play_runs_without_a_wine_log() {
        let w = world(Some("Fixture Game"), true);
        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
        settle().await;
        let spec = w.log.spawn.lock().unwrap().take().expect("one spawn");
        assert_eq!(spec.log_path, None);
        let _ = held_but_the_raise(&w);
    }

    #[cfg(unix)]
    #[tokio::test(start_paused = true)]
    async fn a_symlinked_wine_log_is_not_followed_and_the_play_runs_without_a_log() {
        let w = world_with_support(Some("Fixture Game"), true);
        let logs = support_logs(&w);
        std::fs::create_dir_all(&logs).unwrap();
        let elsewhere = w.home.path().join("not-a-log.txt");
        std::fs::write(&elsewhere, "keep me").unwrap();
        std::os::unix::fs::symlink(&elsewhere, logs.join("bottled-200510.wine.log")).unwrap();

        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
        settle().await;

        let spec = w.log.spawn.lock().unwrap().take().expect("one spawn");
        assert_eq!(spec.log_path, None, "no log for this launch");
        assert_eq!(
            std::fs::read_to_string(&elsewhere).unwrap(),
            "keep me",
            "the symlink's target is untouched"
        );
        let _ = held_but_the_raise(&w);
    }

    #[tokio::test(start_paused = true)]
    async fn a_refused_wine_launch_ends_the_record_and_sends_one_done() {
        for word in ["wine-not-run", "wine-task-ended"] {
            let w = world(Some("Fixture Game"), true);
            *w.log.exit_script.lock().unwrap() = Some(WineExit {
                code: None,
                error: Some(word.to_string()),
            });
            assert_eq!(
                dispatch_with(&w.session, &w.bottled, "200510", &[]),
                BottledAnswer::Done
            );
            settle().await;

            assert_eq!(w.session.registry.phase("200510"), None, "{word}");
            let dones = w.log.events().iter().filter(|e| *e == "frame done").count();
            assert_eq!(dones, 1, "{word}: exactly one terminal done");
            assert!(held_but_the_raise(&w).is_empty(), "{word}");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_non_zero_launcher_exit_is_logged_and_keeps_the_record() {
        for code in [Some(1), Some(0), None] {
            let w = world(Some("Fixture Game"), true);
            *w.log.exit_script.lock().unwrap() = Some(WineExit { code, error: None });
            assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
            settle().await;

            assert_eq!(
                w.session.registry.phase("200510"),
                Some(Phase::Starting),
                "{code:?}: a hand-off to a running Steam may exit and the record stays"
            );
            assert!(
                !w.log.events().contains(&"frame done".to_string()),
                "{code:?}"
            );
            let _ = held_but_the_raise(&w);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_exit_watcher_ends_on_the_shutdown_token() {
        let w = world(Some("Fixture Game"), true);
        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
        settle().await;
        assert_eq!(
            Arc::strong_count(&w.log.pending_guard),
            2,
            "the watcher holds the pending exit"
        );

        w.session.shutdown.token().cancel();
        settle().await;
        assert_eq!(
            Arc::strong_count(&w.log.pending_guard),
            1,
            "the watcher's task ended on the token"
        );
        let _ = held_but_the_raise(&w);
    }

    /// The CrossOver-required dialog: kind `crossover-required-bottled`, the game's title, the bottled body, and the
    /// reason copy of the pre-flight's kind (`expired`, `broken`, anything else is the missing one).
    #[tokio::test(start_paused = true)]
    async fn crossover_required_shows_one_titled_dialog_with_the_reason_of_the_preflight_kind() {
        for (kind, reason) in [
            ("expired", REASON_EXPIRED_KEY),
            ("broken", REASON_BROKEN_KEY),
            ("missing", REASON_MISSING_KEY),
            ("something-else", REASON_MISSING_KEY),
        ] {
            let w = world(Some("Fixture Game"), true);
            notify_crossover_required_with(&w.session, "200510", &json!({ "kind": kind }));
            assert_eq!(
                *w.log.titled.lock().unwrap(),
                vec![(
                    "200510".to_string(),
                    "crossover-required-bottled".to_string(),
                    "Fixture Title".to_string(),
                    "gamelib:steam.engine.crossoverRequired.bottled".to_string(),
                    reason.to_string(),
                )],
                "{kind}"
            );
            assert!(
                w.log.events().is_empty(),
                "a blocked attempt spawns and sends nothing"
            );
        }
    }

    #[test]
    fn the_preflight_kind_word_in_a_log_line_is_from_the_closed_set() {
        for word in ["healthy", "expired", "broken", "missing"] {
            assert_eq!(kind_word(Some(word)), word);
        }
        assert_eq!(kind_word(Some("/Users/x/secret")), "unknown");
        assert_eq!(kind_word(None), "unknown");
    }

    #[tokio::test(start_paused = true)]
    async fn the_record_ends_with_the_games_exit_and_holds_no_registrant_after() {
        let w = world(Some("Fixture Game"), true);
        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
        settle().await;
        // `Shutdown::drain` cancels the token, so the held registrant is only checked once the game is gone.
        assert_eq!(w.session.registry.phase("200510"), Some(Phase::Starting));

        // The game shows up, then is gone.
        *w.log.listing.lock().unwrap() =
            "100 C:\\Program Files (x86)\\Steam\\steamapps\\common\\Fixture Game\\Game.exe\n"
                .to_string();
        tokio::time::advance(Duration::from_millis(1500)).await;
        settle().await;
        assert_eq!(w.session.registry.phase("200510"), Some(Phase::Running));
        *w.log.listing.lock().unwrap() = "1 /sbin/launchd\n".to_string();
        tokio::time::advance(Duration::from_millis(1500)).await;
        settle().await;

        assert_eq!(w.session.registry.phase("200510"), None);
        assert!(held_but_the_raise(&w).is_empty());
        assert!(w.log.events().contains(&"frame done".to_string()));
    }

    #[tokio::test(start_paused = true)]
    async fn with_no_install_path_it_spawns_without_a_monitor_and_keeps_no_session() {
        let w = world(None, true);
        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
        assert_eq!(
            w.log.events(),
            vec!["spawn"],
            "no monitor, so no launching frame"
        );
        assert_eq!(w.session.registry.phase("200510"), None);
        assert!(held_but_the_raise(&w).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_launcher_that_cannot_start_stops_the_monitor_answers_the_failure_and_leaves_nothing()
    {
        let w = world(Some("Fixture Game"), true);
        *w.log.refuse.lock().unwrap() = true;
        assert_eq!(
            dispatch_with(&w.session, &w.bottled, "200510", &[]),
            BottledAnswer::Error(
                "Failed to dispatch launch to bottled Steam: scripted-refused".to_string()
            )
        );
        settle().await;
        assert_eq!(
            w.log.events(),
            vec!["frame launching", "spawn", "frame done"],
            "a failed dispatch must not leave launching held, and sends one done"
        );
        assert_eq!(w.session.registry.phase("200510"), None);
        assert!(held_but_the_raise(&w).is_empty());

        let again = world(Some("Fixture Game"), true);
        *again.log.refuse.lock().unwrap() = true;
        assert_eq!(
            play_with(&again.session, &again.bottled, "200510", &[]),
            Ok(false)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_launcher_that_cannot_start_with_no_monitor_sends_no_done_and_leaves_no_record() {
        let w = world(None, true);
        *w.log.refuse.lock().unwrap() = true;
        assert!(matches!(
            dispatch_with(&w.session, &w.bottled, "200510", &[]),
            BottledAnswer::Error(_)
        ));
        settle().await;
        assert_eq!(
            w.log.events(),
            vec!["spawn"],
            "no monitor, so no frame at all"
        );
        assert_eq!(w.session.registry.phase("200510"), None);
        assert!(held_but_the_raise(&w).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_play_that_cannot_start_answers_the_typescript_words_and_spawns_nothing() {
        let w = world(Some("Fixture Game"), false);
        assert_eq!(
            dispatch_with(&w.session, &w.bottled, "200510", &[]),
            BottledAnswer::Error("Steam bottle is not ready yet".to_string()),
            "bottle not ready"
        );
        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(false));
        let ready = world(Some("Fixture Game"), true);
        for bad in ["", "abc", "20 0", "../1", "-1", "+5", "\u{0665}"] {
            assert_eq!(
                dispatch_with(&ready.session, &ready.bottled, bad, &[]),
                BottledAnswer::Error(format!("Invalid appId: \"{bad}\"")),
                "{bad:?}"
            );
            assert_eq!(
                play_with(&ready.session, &ready.bottled, bad, &[]),
                Ok(false),
                "{bad:?}"
            );
        }
        assert!(w.log.events().is_empty());
        assert!(ready.log.events().is_empty());
        assert!(ready.session.registry.live_app_ids().is_empty());
        assert!(
            ready.session.shutdown.drain(Duration::ZERO).is_empty(),
            "nothing was started, not even the raise loop"
        );
        assert!(w.session.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[test]
    fn an_all_digit_app_id_above_u32_max_is_refused_like_a_non_numeric_one() {
        // The delta of the module doc: the TypeScript's `/^\d+$/` let any run of digits through.
        assert!(is_app_id("4294967295"), "u32::MAX is an appId");
        assert!(is_app_id("200510"));
        assert!(is_app_id("007"), "a leading zero is still digits that fit");
        for too_big in [
            "4294967296",
            "99999999999",
            "123456789012345678901234567890",
        ] {
            assert!(!is_app_id(too_big), "{too_big}");
            assert_eq!(
                invalid_app_id(too_big),
                format!("Invalid appId: \"{too_big}\"")
            );
        }
        assert!(!is_app_id("abc") && !is_app_id(""));
    }

    #[tokio::test(start_paused = true)]
    async fn an_app_id_above_u32_max_dispatches_nothing_and_sends_no_frame() {
        let w = world(Some("Fixture Game"), true);
        assert_eq!(
            dispatch_with(&w.session, &w.bottled, "99999999999", &[]),
            BottledAnswer::Error("Invalid appId: \"99999999999\"".to_string())
        );
        settle().await;
        assert!(w.log.events().is_empty(), "nothing spawned, no frame sent");
        assert!(w.session.registry.live_app_ids().is_empty());
        assert!(w.session.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn play_answers_true_only_for_done() {
        let w = world(Some("Fixture Game"), true);
        assert_eq!(
            dispatch_with(&w.session, &w.bottled, "200510", &[]),
            BottledAnswer::Done
        );
        let w2 = world(Some("Fixture Game"), true);
        assert_eq!(play_with(&w2.session, &w2.bottled, "200510", &[]), Ok(true));
        let refused = world(Some("Fixture Game"), true);
        *refused.log.refuse.lock().unwrap() = true;
        assert_eq!(
            play_with(&refused.session, &refused.bottled, "200510", &[]),
            Ok(false)
        );
        let _ = held_but_the_raise(&w);
        let _ = held_but_the_raise(&w2);
    }

    #[tokio::test(start_paused = true)]
    async fn the_play_starts_the_raise_loop_before_the_monitor_and_the_spawn() {
        let w = world(Some("Fixture Game"), true);
        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
        // The loop holds its registrant from the Play on: taken before the monitor and the spawn.
        let held = w.session.shutdown.drain(Duration::ZERO);
        assert!(
            held.contains(&crate::bottled::raise::REGISTRANT_NAME),
            "{held:?}"
        );
    }

    /// A raiser that finds no window (`none`) and counts its script runs, so a cancelled raise loop is a
    /// number: no run after the failed Play (96.3 review WR-02).
    #[derive(Default)]
    struct CountingRaiser {
        runs: Mutex<u32>,
    }

    impl ScriptRaiser for CountingRaiser {
        fn run(&self, _script: &str) -> BoxFuture<Result<String, String>> {
            *self.runs.lock().unwrap() += 1;
            Box::pin(async { Ok("none".to_string()) })
        }
    }

    /// [`world`] whose bottled context holds a [`CountingRaiser`].
    fn world_counting(install_path: Option<&str>) -> (World, Arc<CountingRaiser>) {
        let mut w = world(install_path, true);
        let raiser = Arc::new(CountingRaiser::default());
        w.bottled = w.bottled.with_script_raiser(raiser.clone());
        (w, raiser)
    }

    /// A library that begins a newer bottled record for the same app from inside `install_path`, so the Play that asked
    /// is no longer current when it checks (the supersede arm).
    struct Superseder {
        session: Arc<SessionCtx>,
    }

    impl BottledLibrary for Superseder {
        fn install_path(&self, app_id: &str) -> Option<String> {
            self.session
                .registry
                .begin_bottled(&self.session.shutdown, app_id, "GameLibSteam");
            None
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_refused_spawn_cancels_the_raise_loop() {
        let (w, raiser) = world_counting(Some("Fixture Game"));
        *w.log.refuse.lock().unwrap() = true;
        assert!(matches!(
            dispatch_with(&w.session, &w.bottled, "200510", &[]),
            BottledAnswer::Error(_)
        ));
        settle().await;
        tokio::time::sleep(Duration::from_secs(60)).await;
        settle().await;
        assert_eq!(*raiser.runs.lock().unwrap(), 0, "no script run");
        assert!(held_but_the_raise(&w).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_play_superseded_before_the_spawn_cancels_its_raise_loop() {
        let (mut w, raiser) = world_counting(Some("Fixture Game"));
        w.bottled = w.bottled.with_library(Arc::new(Superseder {
            session: w.session.clone(),
        }));
        assert_eq!(
            dispatch_with(&w.session, &w.bottled, "200510", &[]),
            BottledAnswer::Error(
                "Failed to dispatch launch to bottled Steam: session-ended".to_string()
            )
        );
        settle().await;
        tokio::time::sleep(Duration::from_secs(60)).await;
        settle().await;
        assert_eq!(*raiser.runs.lock().unwrap(), 0, "no script run");
        let _ = held_but_the_raise(&w);
    }

    #[tokio::test(start_paused = true)]
    async fn a_launcher_that_did_not_run_cancels_its_raise_loop() {
        let (w, raiser) = world_counting(Some("Fixture Game"));
        *w.log.exit_script.lock().unwrap() = Some(WineExit {
            code: None,
            error: Some("wine-not-run".to_string()),
        });
        assert_eq!(
            dispatch_with(&w.session, &w.bottled, "200510", &[]),
            BottledAnswer::Done
        );
        settle().await;
        assert_eq!(w.session.registry.phase("200510"), None, "the record ended");
        tokio::time::sleep(Duration::from_secs(60)).await;
        settle().await;
        assert_eq!(*raiser.runs.lock().unwrap(), 0, "no script run");
        assert!(held_but_the_raise(&w).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_waiting_play_keeps_looking_past_the_first_rounds_until_its_record_ends() {
        let (w, raiser) = world_counting(Some("Fixture Game"));
        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
        settle().await;
        for _ in 0..20 {
            tokio::time::advance(Duration::from_millis(1_500)).await;
            settle().await;
        }
        let runs = *raiser.runs.lock().unwrap();
        assert!(runs > crate::bottled::raise::FIRST_ROUNDS, "{runs}");
        let generation = w
            .session
            .registry
            .generation_of("200510")
            .expect("the Play still waits");
        w.session.registry.end_if_current("200510", generation);
        tokio::time::sleep(Duration::from_secs(60)).await;
        settle().await;
        assert_eq!(*raiser.runs.lock().unwrap(), runs, "no run once it ended");
        let _ = held_but_the_raise(&w);
    }

    #[tokio::test(start_paused = true)]
    async fn a_play_whose_game_runs_makes_no_late_run() {
        let (w, raiser) = world_counting(Some("Fixture Game"));
        assert_eq!(play_with(&w.session, &w.bottled, "200510", &[]), Ok(true));
        let generation = w
            .session
            .registry
            .generation_of("200510")
            .expect("the Play holds a record");
        w.session
            .registry
            .set_phase("200510", generation, Phase::Running);
        settle().await;
        for _ in 0..20 {
            tokio::time::advance(Duration::from_millis(1_500)).await;
            settle().await;
        }
        assert_eq!(
            *raiser.runs.lock().unwrap(),
            crate::bottled::raise::FIRST_ROUNDS
        );
        let _ = held_but_the_raise(&w);
    }

    #[tokio::test(start_paused = true)]
    async fn once_the_quit_began_a_play_starts_nothing() {
        let w = world(Some("Fixture Game"), true);
        w.session.shutdown.token().cancel();
        assert_eq!(
            play_with(&w.session, &w.bottled, "200510", &[]),
            Err(SHUTTING_DOWN.to_string())
        );
        assert!(w.log.events().is_empty());
        assert_eq!(w.session.registry.phase("200510"), None);
    }

    #[test]
    fn before_the_boot_installed_either_context_play_answers_not_ready() {
        let _session_turn = crate::session::slot_turn();
        let _bottled_turn = crate::bottled::slot_turn();
        crate::session::reset_for_test();
        crate::bottled::reset_for_test();
        assert_eq!(play("200510", &[]), Err(NOT_READY.to_string()));
        crate::session::install_for_test(Arc::new(SessionCtx::new(Shutdown::new())));
        assert_eq!(
            play("200510", &[]),
            Err(NOT_READY.to_string()),
            "only one is installed"
        );
        crate::session::reset_for_test();
    }
}
