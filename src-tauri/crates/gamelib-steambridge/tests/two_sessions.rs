//! Two bridged games at once, with no lock between them (96.2-13: D-51-01, D-51-03, STM-04 SC3).
//!
//! No golden records two sessions at once (the `two-games-at-once` tag is held by `helper_ready`, which proves it for the
//! helper's own readiness, not for the session), so this is the session's own proof, over stand-in ports the test
//! steers (`session_rig`): a helper ensure that blocks until released, a lister whose text the test sets, a deadline
//! whose armed effect the test fires, on a paused clock.
//!
//! What each test pins, and what would be wrong without it:
//!
//! - two sessions hold their own record, generation, monitor, deadline and helper ensure: a registry that kept one slot
//!   would end the first launch when the second began;
//! - a launch held inside its helper ensure (up to 60 s waiting for Steam) never delays another app's launch: a lock
//!   shared across sessions would make the second Play wait for the first;
//! - stopping one app, or letting one app's deadline fire, leaves the other app's record, monitor, deadline and helper
//!   running and calls no port for it;
//! - `206060` and `2060600` never cross: an appId that is a prefix of another's must not match its bottle's processes,
//!   be stopped by its Stop or be touched by its deadline.
//!
//! - a bridged session and a bottled one (96.3-02, PD-01) are two records of two kinds: the quit dialog's answer and the
//!   quit's targets are the bridged one's alone, and ending either never calls a port for, or ends the monitor of, the
//!   other.
//!
//! The two launches are two tasks on one runtime, so what they prove is the absence of a lock or a shared slot, which is
//! what D-51-01 and D-51-03 ask (no thread is needed to hold a lock against).
#![cfg(unix)]

mod bottled_ports;
mod session_rig;

use std::sync::Arc;
use std::time::Duration;

use bottled_ports::{Global, Library, NoCrossover, Row};
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::bottled::launch::play_with;
use gamelib_steambridge::bottled::BottledCtx;
use gamelib_steambridge::session::launch::{launch, LaunchAnswer};
use gamelib_steambridge::session::monitor::{
    monitor_phase, stop_all_monitors, stop_monitor, POLL_INTERVAL_MS,
};
use gamelib_steambridge::session::registry::{Kind, Phase};
use gamelib_steambridge::session::stop::stop_session;
use gamelib_steambridge::session::SessionCtx;
use gamelib_steaminstall::bridge_facts::bottle_dir;
use serde_json::json;
use session_rig::{launch_input, make_game, Launcher, Rig};
use std::ffi::OsString;
use std::path::PathBuf;

const FIRST: &str = "206060";
const SECOND: &str = "1284190";
const LONG: &str = "2060600";

/// A rig and a context over a fixture home with a game folder for each of `apps`.
struct World {
    rig: Arc<Rig>,
    ctx: Arc<SessionCtx>,
    _home: tempfile::TempDir,
    games: Vec<(String, PathBuf, PathBuf)>,
}

fn world(apps: &[&str]) -> World {
    let home = tempfile::tempdir().expect("temp dir");
    let shutdown = Shutdown::new();
    let rig = Rig::new(shutdown.clone(), Launcher::Pending);
    let ctx = Arc::new(rig.ctx(
        shutdown,
        home.path(),
        Some(tokio::runtime::Handle::current()),
    ));
    let games = apps
        .iter()
        .map(|app| {
            let (root, exe) = make_game(home.path(), app);
            (app.to_string(), root, exe)
        })
        .collect();
    World {
        rig,
        ctx,
        _home: home,
        games,
    }
}

impl World {
    fn input(&self, app: &str) -> gamelib_steambridge::session::launch::LaunchInput {
        let (_, root, exe) = self
            .games
            .iter()
            .find(|(a, _, _)| a == app)
            .expect("a fixture game");
        launch_input(app, exe, root)
    }

    fn exe(&self, app: &str) -> OsString {
        self.games
            .iter()
            .find(|(a, _, _)| a == app)
            .expect("a fixture game")
            .2
            .clone()
            .into_os_string()
    }

    async fn launch(&self, app: &str) -> LaunchAnswer {
        launch(&self.ctx, self.input(app)).await
    }

    /// The calls made since `mark`.
    fn calls_since(&self, mark: usize) -> Vec<String> {
        self.rig.calls().split_off(mark)
    }
}

/// Lets the session tasks run.
async fn settle() {
    for _ in 0..64 {
        tokio::task::yield_now().await;
    }
}

/// Moves the paused clock on by `ms` and lets what became due run.
async fn tick(ms: u64) {
    tokio::time::advance(Duration::from_millis(ms)).await;
    settle().await;
}

#[tokio::test(start_paused = true)]
async fn two_games_hold_their_own_session_monitor_deadline_and_helper_ensure() {
    let w = world(&[FIRST, SECOND]);
    let (a, b) = tokio::join!(w.launch(FIRST), w.launch(SECOND));
    assert!(a.started && b.started, "both launches started a game");
    let (ga, gb) = (
        a.generation.expect("a session"),
        b.generation.expect("a session"),
    );
    assert_ne!(ga, gb, "each session has its own generation");

    assert_eq!(w.ctx.registry.live_app_ids(), vec![SECOND, FIRST]);
    assert!(w.ctx.registry.is_current(FIRST, ga));
    assert!(w.ctx.registry.is_current(SECOND, gb));
    for app in [FIRST, SECOND] {
        assert_eq!(
            w.ctx.registry.phase(app),
            Some(Phase::Starting),
            "{app} is starting"
        );
        assert_eq!(
            monitor_phase(&w.ctx, app),
            Some(Phase::Starting),
            "{app} has its own monitor"
        );
        assert!(
            w.rig.deadline_armed(app),
            "{app} has its own deadline armed"
        );
        assert_eq!(
            w.rig.calls_starting(&format!("ensure {app}")).len(),
            1,
            "{app} ensured its own helper once"
        );
        assert!(
            w.ctx.registry.launch_bottle(app).is_some(),
            "{app} holds its own launch record"
        );
    }
    assert_eq!(w.rig.spawned().len(), 2, "each game's launcher was started");
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn a_launch_held_inside_its_helper_ensure_never_delays_the_other_apps_launch() {
    let w = world(&[FIRST, SECOND]);
    let hold = w.rig.hold_ensure(FIRST);
    let held = {
        let (ctx, input) = (w.ctx.clone(), w.input(FIRST));
        tokio::spawn(async move { launch(&ctx, input).await })
    };
    for _ in 0..200 {
        if hold.entered.load(std::sync::atomic::Ordering::SeqCst) {
            break;
        }
        tokio::task::yield_now().await;
    }
    assert!(
        hold.entered.load(std::sync::atomic::Ordering::SeqCst),
        "the first launch is inside its helper ensure"
    );

    // The second app's whole launch runs and answers while the first is still held.
    let other = w.launch(SECOND).await;
    assert!(
        other.started,
        "the second launch never waited for the first"
    );
    assert!(!held.is_finished(), "the first launch is still held");
    assert_eq!(
        w.ctx.registry.live_app_ids(),
        vec![SECOND, FIRST],
        "both records exist while the first is held"
    );
    assert_eq!(
        monitor_phase(&w.ctx, SECOND),
        Some(Phase::Starting),
        "the second app's monitor runs"
    );
    assert!(
        w.rig.spawned() == vec![SECOND.to_string()],
        "only the second app's launcher was started so far"
    );

    hold.release();
    let first = held.await.expect("the first launch task");
    assert!(first.started, "the first launch goes on once released");
    assert_eq!(w.rig.spawned().len(), 2);
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn stopping_one_game_leaves_the_other_running_with_its_monitor_deadline_and_helper() {
    let w = world(&[FIRST, SECOND]);
    let (a, b) = tokio::join!(w.launch(FIRST), w.launch(SECOND));
    assert!(a.started && b.started);
    let mark = w.rig.calls().len();

    assert!(stop_session(&w.ctx, FIRST).await.stopped);
    settle().await;

    let since = w.calls_since(mark);
    assert!(
        since.iter().any(|c| c.starts_with("bottle-stop 206060")),
        "{since:?}"
    );
    assert!(
        since.iter().all(|c| !c.contains(SECOND)),
        "a Stop of one app called a port for the other: {since:?}"
    );
    assert_eq!(w.ctx.registry.live_app_ids(), vec![SECOND]);
    assert!(w.ctx.registry.is_current(SECOND, b.generation.unwrap()));
    assert_eq!(
        monitor_phase(&w.ctx, SECOND),
        Some(Phase::Starting),
        "the other app's monitor still runs"
    );
    assert!(
        w.rig.deadline_armed(SECOND),
        "the other app's deadline is still armed"
    );
    assert!(
        w.ctx.registry.launch_bottle(SECOND).is_some(),
        "the other app still holds its launch record (and its helper)"
    );
    assert_eq!(monitor_phase(&w.ctx, FIRST), None);
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn one_games_deadline_firing_leaves_the_other_game_untouched() {
    let w = world(&[FIRST, SECOND]);
    let (a, b) = tokio::join!(w.launch(FIRST), w.launch(SECOND));
    assert!(a.started && b.started);
    let mark = w.rig.calls().len();

    assert!(
        w.rig.fire_deadline(SECOND),
        "the second app's deadline fires"
    );
    settle().await;

    let since = w.calls_since(mark);
    assert!(
        since.iter().any(|c| c.starts_with("kill 1284190")),
        "the fired deadline killed its own bottle: {since:?}"
    );
    assert!(
        since.iter().any(|c| c.starts_with("dialog 1284190")),
        "{since:?}"
    );
    assert!(
        since.iter().all(|c| !c.contains(FIRST)),
        "the fired deadline called a port for the other app: {since:?}"
    );
    assert_eq!(w.ctx.registry.live_app_ids(), vec![FIRST]);
    assert!(w.ctx.registry.is_current(FIRST, a.generation.unwrap()));
    assert_eq!(monitor_phase(&w.ctx, FIRST), Some(Phase::Starting));
    assert!(
        w.rig.deadline_armed(FIRST),
        "the running game's own deadline is still armed"
    );
    assert_eq!(monitor_phase(&w.ctx, SECOND), None);
    stop_all_monitors(&w.ctx);
}

/// A `ps` line for a process of `app`'s game, in the host form a plain Wine engine prints (the install folder, then the
/// exe), at `pid`.
fn ps_line(w: &World, app: &str, pid: u32) -> String {
    format!("{pid} {} -windowed\n", w.exe(app).to_string_lossy())
}

#[tokio::test(start_paused = true)]
async fn an_appid_that_is_a_prefix_of_another_never_crosses_with_it() {
    // Each direction on its own fresh world: only the longer app's game runs, then only the shorter app's.
    for (running, idle) in [(LONG, FIRST), (FIRST, LONG)] {
        let w = world(&[FIRST, LONG]);
        let (a, b) = tokio::join!(w.launch(FIRST), w.launch(LONG));
        assert!(a.started && b.started);
        // Both monitors have begun their first wait before the clock moves.
        settle().await;
        w.rig.set_listing(&ps_line(&w, running, 4242));
        tick(POLL_INTERVAL_MS + 10).await;

        assert_eq!(
            monitor_phase(&w.ctx, running),
            Some(Phase::Running),
            "{running}'s monitor matches its own game's process"
        );
        assert_eq!(
            monitor_phase(&w.ctx, idle),
            Some(Phase::Starting),
            "{idle}'s monitor never matches {running}'s bottle's process"
        );

        // A Stop of the idle app touches nothing of the running one, whichever app is the longer id.
        let mark = w.rig.calls().len();
        assert!(stop_session(&w.ctx, idle).await.stopped);
        settle().await;
        let since = w.calls_since(mark);
        assert!(
            since
                .iter()
                .all(|c| !c.split_whitespace().any(|word| word == running)),
            "a Stop of {idle} called a port for {running}: {since:?}"
        );
        assert_eq!(w.ctx.registry.live_app_ids(), vec![running]);
        assert_eq!(monitor_phase(&w.ctx, running), Some(Phase::Running));
        stop_all_monitors(&w.ctx);
    }
}

/// The bottled app of the two-kinds tests: a CEG title, played through the shared Steam bottle.
const BOTTLED: &str = "200510";

/// A bottled context over `w`'s home: a ready `GameLibSteam` bottle and an install path inside its `drive_c`.
fn bottled_over(w: &World) -> BottledCtx {
    let bottle = bottle_dir(w._home.path(), "GameLibSteam");
    let steam = bottle.join("drive_c/Program Files (x86)/Steam");
    let game = steam.join("steamapps/common/Launch Fixture Game");
    std::fs::create_dir_all(&game).expect("the bottled game folder");
    std::fs::write(bottle.join("cxbottle.conf"), "[Bottle]\n").expect("cxbottle.conf");
    std::fs::write(steam.join("steam.exe"), "MZ").expect("steam.exe");
    BottledCtx::new(w.ctx.shutdown.clone(), w._home.path().to_path_buf())
        .with_config(Row::new([(
            "wineVersion".to_string(),
            json!({ "bin": "/cx/bin/wine", "name": "CrossOver", "type": "crossover" }),
        )]))
        .with_library(Arc::new(Library(Some(game.to_string_lossy().into_owned()))))
        .with_global(Arc::new(Global(json!({ "winePrefix": "/prefix" }))))
        .with_crossover(Arc::new(NoCrossover))
}

#[tokio::test(start_paused = true)]
async fn a_bridged_and_a_bottled_session_are_two_records_each_treated_by_its_own_kind() {
    let w = world(&[FIRST]);
    let bottled = bottled_over(&w);
    let a = w.launch(FIRST).await;
    assert!(a.started);
    assert_eq!(play_with(&w.ctx, &bottled, BOTTLED), Ok(true));
    settle().await;

    let registry = &w.ctx.registry;
    assert_eq!(registry.kind_of(FIRST), Some(Kind::Bridged));
    assert_eq!(registry.kind_of(BOTTLED), Some(Kind::Bottled));
    assert_eq!(
        registry.live_app_ids(),
        vec![FIRST],
        "the bottled session is not a bridged one"
    );
    assert!(
        registry.exit_targets().is_empty() && registry.has_live(),
        "the bridged session holds the quit dialog's answer alone"
    );
    for app in [FIRST, BOTTLED] {
        assert_eq!(
            registry.phase(app),
            Some(Phase::Starting),
            "{app}: phase answers for both kinds"
        );
        assert_eq!(monitor_phase(&w.ctx, app), Some(Phase::Starting), "{app}");
    }
    assert_eq!(
        w.rig.spawned(),
        vec![FIRST.to_string(), BOTTLED.to_string()],
        "each kind started its own launcher"
    );
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn ending_the_bottled_session_never_touches_the_bridged_one() {
    let w = world(&[FIRST]);
    let bottled = bottled_over(&w);
    let a = w.launch(FIRST).await;
    assert_eq!(play_with(&w.ctx, &bottled, BOTTLED), Ok(true));
    settle().await;
    let mark = w.rig.calls().len();

    // The bottled game ends: its monitor stops and its record goes, as its own monitor's end does.
    stop_monitor(&w.ctx, BOTTLED);
    assert!(w.ctx.registry.take(BOTTLED).is_some());
    settle().await;

    let since = w.calls_since(mark);
    assert!(
        since
            .iter()
            .all(|c| !c.split_whitespace().any(|word| word == FIRST)),
        "ending the bottled session called a port for the bridged one: {since:?}"
    );
    assert_eq!(w.ctx.registry.live_app_ids(), vec![FIRST]);
    assert!(w.ctx.registry.is_current(FIRST, a.generation.unwrap()));
    assert_eq!(monitor_phase(&w.ctx, FIRST), Some(Phase::Starting));
    assert!(w.rig.deadline_armed(FIRST), "the bridged deadline is armed");
    assert!(w.ctx.registry.launch_bottle(FIRST).is_some());
    assert_eq!(w.ctx.registry.kind_of(BOTTLED), None);
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn stopping_the_bridged_session_never_touches_the_bottled_one() {
    let w = world(&[FIRST]);
    let bottled = bottled_over(&w);
    let a = w.launch(FIRST).await;
    assert!(a.started);
    assert_eq!(play_with(&w.ctx, &bottled, BOTTLED), Ok(true));
    settle().await;
    let mark = w.rig.calls().len();

    assert!(stop_session(&w.ctx, FIRST).await.stopped);
    settle().await;

    let since = w.calls_since(mark);
    assert!(
        since.iter().any(|c| c.starts_with("bottle-stop 206060")),
        "the bridged session's own bottle was stopped: {since:?}"
    );
    assert!(
        since
            .iter()
            .all(|c| !c.split_whitespace().any(|word| word == BOTTLED)),
        "the bridged Stop called a port for the bottled session: {since:?}"
    );
    assert!(w.ctx.registry.live_app_ids().is_empty());
    assert_eq!(w.ctx.registry.kind_of(BOTTLED), Some(Kind::Bottled));
    assert_eq!(
        w.ctx.registry.phase(BOTTLED),
        Some(Phase::Starting),
        "the bottled session's record is untouched"
    );
    assert_eq!(monitor_phase(&w.ctx, BOTTLED), Some(Phase::Starting));
    stop_all_monitors(&w.ctx);
}
