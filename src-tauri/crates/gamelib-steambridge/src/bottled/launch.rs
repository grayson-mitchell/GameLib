//! The bottled Play (96.3-02, STM-04, D-04; the TypeScript is `dispatchToBottledSteam` for the `launch` verb in
//! `bottledSteam.ts`): `steam.exe -silent -applaunch <appId>` in the shared Steam bottle, watched by the 96.2 process
//! monitor.
//!
//! **The order is the TypeScript's, and it is golden (Pitfall 6).** The session is begun and the monitor started, which
//! sends the `launching` frame and registers the phase the launch route reads, **before** the wine command is spawned.
//! A second click on Play therefore finds a live monitor and starts no second `-applaunch` (quick/261024-gvu).
//!
//! **What the wine spawn is.** The command parts are `[<bottle's steam.exe>, -silent, -applaunch, <appId>]`, `wait` false
//! (the Play never waits for the game), `proton_verb` `run`, the prefix check skipped (the Steam bottle is not a
//! per-game bottle, so the check would refuse it; the TypeScript passed `skipPrefixCheckIKnowWhatImDoing`), no start
//! folder and no wine log. The settings are the bottle's own ([`super::facts::settings`]): CrossOver's wine, because the
//! bottle was created by `cxbottle` and only CrossOver's own engine can be dispatched into it.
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
//! **What 96.3-02 leaves to 96.3-04.** This is the happy path: the typed refusals and failure texts, the window raise loop
//! (the `osascript` raise and the `app.hide()` fallback) and the golden for every other recorded case. A Play that cannot
//! start answers `Ok(false)` here (a typed answer, never a panic), with its fixed reason in the log.
//!
//! Secret hygiene (T-28-04): a log line names an appId and a word, never a path, a command or a setting.

use std::path::PathBuf;
use std::sync::Arc;

use gamelib_steaminstall::bridge_facts::bottle_dir;
use gamelib_wine::wine_cmd::env::GameSettingsView;

use super::{facts, BottledCtx};
use crate::ops::{NOT_READY, SHUTTING_DOWN};
use crate::session::monitor::{start_monitor, MonitorEvents, MonitorSpec, StopReason};
use crate::session::ports::{PidSink, WineLaunchSpec};
use crate::session::registry::{Generation, Registry};
use crate::session::SessionCtx;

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

/// `true` for one or more ASCII digits (the TypeScript `NUMERIC_APP_ID`, `/^\d+$/`, T-17-04).
fn is_numeric(app_id: &str) -> bool {
    !app_id.is_empty() && app_id.bytes().all(|b| b.is_ascii_digit())
}

/// The bottled Play over the installed contexts: `Err` carries `steambridge:not-ready` before the shell installed
/// either context and `steambridge:shutting-down` once the quit began; otherwise [`play_with`].
pub fn play(app_id: &str) -> Result<bool, String> {
    let (Some(session), Some(bottled)) = (crate::session::current(), super::current()) else {
        return Err(NOT_READY.to_string());
    };
    play_with(&session, &bottled, app_id)
}

/// The bottled Play over the contexts it is handed: `Ok(true)` when the wine launcher was spawned, `Ok(false)` when the
/// Play did not start (the reason is in the log), `Err` only for the not-ready and shutting-down answers.
pub fn play_with(
    session: &Arc<SessionCtx>,
    bottled: &BottledCtx,
    app_id: &str,
) -> Result<bool, String> {
    if session.shutdown.token().is_cancelled() || bottled.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    // 96.3-04 shapes the refusals and their texts; these are the guards a spawn must not be reached without.
    if !is_numeric(app_id) {
        log::warn!("Steam bottled: launch: rejected a non-numeric appId, nothing dispatched");
        return Ok(false);
    }
    let bottle_name = facts::steam_bottle_name(&*bottled.config);
    if !facts::is_ready(&bottled.user_home, &bottle_name) {
        log::info!(
            "Steam bottled: launch {app_id}: the Steam bottle is not ready, nothing dispatched"
        );
        return Ok(false);
    }
    let Some(steam_exe) = facts::steam_exe_path(&bottled.user_home, &bottle_name) else {
        return Ok(false);
    };

    let composed = facts::settings(&*bottled.global, &*bottled.config, &*bottled.crossover);
    if let Some(wine) = composed.corrected_wine {
        // The TypeScript getter persisted this on read; the Play is where it is written now.
        if bottled.config.set("wineVersion", wine).is_err() {
            log::warn!("Steam bottled: launch {app_id}: the corrected engine could not be stored");
        }
    }
    let Ok(settings) = serde_json::from_value::<GameSettingsView>(composed.settings) else {
        log::warn!("Steam bottled: launch {app_id}: the Steam bottle's settings are not usable, nothing dispatched");
        return Ok(false);
    };

    // The session and its monitor come first: the monitor's `launching` frame and phase precede the spawn (Pitfall 6).
    let generation = session
        .registry
        .begin_bottled(&session.shutdown, app_id, &bottle_name)
        .generation;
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
        return Ok(false);
    }

    let record_nothing: PidSink = Arc::new(|_pid| {});
    let spec = WineLaunchSpec {
        app_id: app_id.to_string(),
        generation,
        settings,
        command_parts: vec![
            steam_exe.to_string_lossy().into_owned(),
            "-silent".to_string(),
            "-applaunch".to_string(),
            app_id.to_string(),
        ],
        start_folder: String::new(),
        wait: false,
        proton_verb: "run",
        skip_prefix_check: true,
        wine_log: None,
        forward_shim_trace: false,
        pid_sink: record_nothing,
    };
    match session.wine.spawn(spec) {
        Ok(child) => {
            // Nothing waits on the launcher: the monitor owns the game's lifetime, and `steam.exe` may outlive the call.
            drop(child);
            if monitor.is_none() {
                // Nothing would ever end the record, and an unwatched game is not a session GameLib tracks.
                session.registry.end_if_current(app_id, generation);
            }
            log::info!("Steam bottled: launch {app_id}: the Steam launcher is started");
            Ok(true)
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
            Ok(false)
        }
    }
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
    use crate::bottled::{BottleConfig, BottledLibrary, CrossoverLocator, GlobalSettings};
    use crate::session::ports::{ProcessLister, WineChild, WineExit, WineLaunch};
    use crate::session::registry::{Kind, Phase};

    /// One ordered log of the frames and the spawns, so "the `launching` frame precedes the spawn" is one assertion.
    #[derive(Default)]
    struct Log {
        events: Mutex<Vec<String>>,
        spawn: Mutex<Option<WineSpec>>,
        refuse: Mutex<bool>,
        listing: Mutex<String>,
    }

    struct WineSpec {
        parts: Vec<String>,
        wait: bool,
        verb: &'static str,
        skip: bool,
        folder: String,
        has_log: bool,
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

    impl ProcessLister for Log {
        fn list(&self) -> BoxFuture<Result<String, &'static str>> {
            let text = self.listing.lock().unwrap().clone();
            Box::pin(async move { Ok(text) })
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
                parts: spec.command_parts.clone(),
                wait: spec.wait,
                verb: spec.proton_verb,
                skip: spec.skip_prefix_check,
                folder: spec.start_folder.clone(),
                has_log: spec.wine_log.is_some() || spec.forward_shim_trace,
            });
            let exit: BoxFuture<WineExit> = Box::pin(std::future::pending());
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
        let bottled = BottledCtx::new(shutdown, home.path().to_path_buf())
            .with_config(Arc::new(Row))
            .with_library(Arc::new(Library(installed)))
            .with_global(Arc::new(Global))
            .with_crossover(Arc::new(NoCx));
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

    #[tokio::test(start_paused = true)]
    async fn a_ready_bottle_begins_the_session_and_the_monitor_before_it_spawns_steam_exe() {
        let w = world(Some("Fixture Game"), true);
        assert_eq!(play_with(&w.session, &w.bottled, "200510"), Ok(true));
        settle().await;

        assert_eq!(w.log.events(), vec!["frame launching", "spawn"]);
        let spec = w.log.spawn.lock().unwrap().take().expect("one spawn");
        let exe = bottle_dir(w.home.path(), "GameLibSteam")
            .join("drive_c/Program Files (x86)/Steam/steam.exe");
        assert_eq!(
            spec.parts,
            vec![
                exe.to_string_lossy().into_owned(),
                "-silent".to_string(),
                "-applaunch".to_string(),
                "200510".to_string()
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

    #[tokio::test(start_paused = true)]
    async fn the_record_ends_with_the_games_exit_and_holds_no_registrant_after() {
        let w = world(Some("Fixture Game"), true);
        assert_eq!(play_with(&w.session, &w.bottled, "200510"), Ok(true));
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
        assert!(w.session.shutdown.drain(Duration::ZERO).is_empty());
        assert!(w.log.events().contains(&"frame done".to_string()));
    }

    #[tokio::test(start_paused = true)]
    async fn with_no_install_path_it_spawns_without_a_monitor_and_keeps_no_session() {
        let w = world(None, true);
        assert_eq!(play_with(&w.session, &w.bottled, "200510"), Ok(true));
        assert_eq!(
            w.log.events(),
            vec!["spawn"],
            "no monitor, so no launching frame"
        );
        assert_eq!(w.session.registry.phase("200510"), None);
        assert!(w.session.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_launcher_that_cannot_start_stops_the_monitor_and_leaves_nothing() {
        let w = world(Some("Fixture Game"), true);
        *w.log.refuse.lock().unwrap() = true;
        assert_eq!(play_with(&w.session, &w.bottled, "200510"), Ok(false));
        settle().await;
        assert_eq!(
            w.log.events(),
            vec!["frame launching", "spawn", "frame done"],
            "a failed dispatch must not leave launching held"
        );
        assert_eq!(w.session.registry.phase("200510"), None);
        assert!(w.session.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn a_play_that_cannot_start_answers_false_and_spawns_nothing() {
        let w = world(Some("Fixture Game"), false);
        assert_eq!(
            play_with(&w.session, &w.bottled, "200510"),
            Ok(false),
            "bottle not ready"
        );
        let ready = world(Some("Fixture Game"), true);
        for bad in ["", "abc", "20 0", "../1", "-1"] {
            assert_eq!(
                play_with(&ready.session, &ready.bottled, bad),
                Ok(false),
                "{bad:?}"
            );
        }
        assert!(w.log.events().is_empty());
        assert!(ready.log.events().is_empty());
        assert!(ready.session.registry.live_app_ids().is_empty());
        assert!(ready.session.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn once_the_quit_began_a_play_starts_nothing() {
        let w = world(Some("Fixture Game"), true);
        w.session.shutdown.token().cancel();
        assert_eq!(
            play_with(&w.session, &w.bottled, "200510"),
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
        assert_eq!(play("200510"), Err(NOT_READY.to_string()));
        crate::session::install_for_test(Arc::new(SessionCtx::new(Shutdown::new())));
        assert_eq!(
            play("200510"),
            Err(NOT_READY.to_string()),
            "only one is installed"
        );
        crate::session::reset_for_test();
    }
}
