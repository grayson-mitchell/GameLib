//! A quit with a live bottled Steam session ends the session's record and its monitor, signals nothing the session
//! recorded and leaves nothing held, inside the exit budget (96.3-02: OD-D parity under RESEARCH A1, T-96.3-03,
//! T-96.3-04, the Rust shutdown convention).
//!
//! A bottled Play runs the Windows Steam client in the shared `GameLibSteam` bottle, and the game beside it. GameLib's quit
//! does not end them (the TypeScript bottled monitor never did; D-07's quit-stops-the-game is the bridged kind's), so the
//! proof is the opposite of `shutdown_session.rs`'s: the stand-in game recorded on the session as a stamped
//! [`PidKind::Game`] pid is still alive after the exit stop, probed from outside, and cleaned up by the test. The record
//! must still end, because it holds a `steambridge-session` registrant and one left behind would stall every quit until
//! the deadline and be named as an overrun: `drain(Duration::ZERO)` must hold nothing at the end. The exit stop must not
//! talk or spawn either (a frame, a dialog or a spawn after the quit began is a session that ignored the quit, Pitfall
//! 3): the ordered call log is asserted empty from the cancel on. And a Play sent after the quit began answers
//! `steambridge:shutting-down` and starts nothing.
//!
//! The Play runs through `bottled::launch::play` over the installed contexts, with the wine launcher a spy that records
//! the spawn and reports a pid to the spec's sink (which records nothing: the launcher may BE the Steam client, PD-12).
//! A cancelled `global()` token cannot be reset, so this is the only test of this binary (the `shutdown_session.rs` shape).
//! The live observation (a real bottled game surviving a real quit) is 96.4's gate item (ROADMAP 96.4 SC3); this proves the
//! mechanism.
#![cfg(unix)]

mod bottled_ports;
mod session_rig;

use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use bottled_ports::{Global, Library, NoCrossover, Row};
use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_proc::kill_tree::StampedPid;
use gamelib_steambridge::bottled::launch::play;
use gamelib_steambridge::bottled::BottledCtx;
use gamelib_steambridge::session::registry::{Kind, PidKind, SessionPid};
use gamelib_steambridge::session::stop::exit_stop;
use gamelib_steaminstall::bridge_facts::bottle_dir;
use serde_json::json;
use session_rig::{wait_for, Launcher, Rig};

const APP: &str = "200510";
const WAIT: Duration = Duration::from_secs(15);

/// A stand-in for the bottled game: a child that sleeps, with the stamp its start time gives it.
struct StandIn {
    child: Child,
    stamped: StampedPid,
}

fn stand_in() -> StandIn {
    let child = Command::new("/bin/sleep")
        .arg("60")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("a stand-in process");
    let pid = child.id();
    wait_for("the stand-in's start stamp", WAIT, || {
        gamelib_proc::probe::start_time(pid).is_some()
    });
    let stamp = gamelib_proc::probe::start_time(pid).expect("a stamp");
    StandIn {
        child,
        stamped: StampedPid { pid, stamp },
    }
}

#[test]
fn a_quit_with_a_live_bottled_session_ends_its_record_signals_nothing_and_holds_nothing() {
    let home = tempfile::tempdir().expect("temp dir");
    let bottle = bottle_dir(home.path(), "GameLibSteam");
    let steam = bottle.join("drive_c/Program Files (x86)/Steam");
    let game_dir = steam.join("steamapps/common/Launch Fixture Game");
    std::fs::create_dir_all(&game_dir).expect("the bottled game folder");
    std::fs::write(bottle.join("cxbottle.conf"), "[Bottle]\n").expect("cxbottle.conf");
    std::fs::write(steam.join("steam.exe"), "MZ").expect("steam.exe");

    let rig = Rig::new(global().clone(), Launcher::Pending);
    let ctx = Arc::new(rig.ctx(global().clone(), home.path(), None));
    gamelib_steambridge::session::install_for_test(ctx.clone());
    gamelib_steambridge::bottled::install_for_test(Arc::new(
        BottledCtx::new(global().clone(), home.path().to_path_buf())
            .with_config(Row::new([(
                "wineVersion".to_string(),
                json!({ "bin": "/cx/bin/wine", "name": "CrossOver", "type": "crossover" }),
            )]))
            .with_library(Arc::new(Library(Some(
                game_dir.to_string_lossy().into_owned(),
            ))))
            .with_global(Arc::new(Global(json!({ "winePrefix": "/prefix" }))))
            .with_crossover(Arc::new(NoCrossover)),
    ));

    // A bottled game is played through the real Play: a bottled session with a monitor, and the spy saw one spawn.
    assert_eq!(play(APP, &[]), Ok(true));
    assert_eq!(rig.spawned(), vec![APP.to_string()]);
    assert_eq!(ctx.registry.kind_of(APP), Some(Kind::Bottled));
    let generation = ctx.registry.generation_of(APP).expect("a live session");

    // The game, recorded on the session as the monitor records its matched pids.
    let mut game = stand_in();
    assert!(ctx.registry.record_pid(
        APP,
        generation,
        SessionPid {
            kind: PidKind::Game,
            pid: game.stamped
        }
    ));
    assert!(gamelib_proc::probe::is_alive(game.stamped.pid));
    let calls_before_quit = rig.calls();

    // The exit path begins: the token is cancelled. The session still holds its registrant, and the drain below owns
    // what is left.
    let held = global().drain(Duration::ZERO);
    assert!(
        held.contains(&"steambridge-session"),
        "the live bottled session is named at the quit: {held:?}"
    );

    // The exit stop runs inside the drain budget, ends the record and answers that nothing overran.
    let bound = ExitBudget::DEFAULT.drain_budget();
    let began = Instant::now();
    let overran = exit_stop(&ctx, bound);
    let elapsed = began.elapsed();
    assert!(!overran, "the exit stop overran its bound: {elapsed:?}");
    assert!(elapsed < bound, "{elapsed:?}");

    // OD-D: the bottled game was not signalled. Probed from outside after the stop returned; then cleaned up here.
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        gamelib_proc::probe::is_alive(game.stamped.pid),
        "the quit ended a bottled game"
    );
    game.child
        .kill()
        .expect("the stand-in is ended by the test");
    game.child.wait().expect("the stand-in is reaped");

    // Nothing stays registered: the session's own registrant went with its record.
    let left = global().drain(bound);
    assert!(
        left.is_empty(),
        "work was still registered at the exit deadline: {left:?}"
    );
    let still = global().drain(Duration::ZERO);
    assert!(still.is_empty(), "{still:?}");
    assert_eq!(ctx.registry.phase(APP), None, "no session record is left");

    // The session did nothing after the quit began: no frame, dialog, settle, failure mark, engine op or spawn.
    assert_eq!(
        rig.calls_after_quit(),
        Vec::<String>::new(),
        "something ran after the quit began"
    );
    assert_eq!(
        rig.calls(),
        calls_before_quit,
        "nothing was called by the exit stop"
    );
    assert_eq!(
        rig.spawned(),
        vec![APP.to_string()],
        "the exit stop spawned nothing"
    );

    // A Play sent after the quit began answers the shutdown word and starts nothing.
    assert_eq!(
        play(APP, &[]),
        Err("steambridge:shutting-down".to_string()),
        "a Play after the quit"
    );
    assert_eq!(rig.calls(), calls_before_quit);
    assert_eq!(rig.spawned(), vec![APP.to_string()]);
    assert_eq!(ctx.registry.phase(APP), None);

    // With no session left the exit stop is a no-op that holds nothing.
    assert!(!exit_stop(&ctx, bound));
    gamelib_steambridge::bottled::reset_for_test();
    gamelib_steambridge::session::reset_for_test();
}
