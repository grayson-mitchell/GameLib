//! A quit during a bridged run ends the launcher, the wineserver and the game inside the exit budget, spawning nothing,
//! and leaves nothing held (96.2-13: D-07's exit half for the session, STM-04 SC3, T-96.2-28/29/30, the Rust shutdown
//! convention).
//!
//! The exit drain runs after `global()`'s token is already cancelled, so it must not start anything: `gamelib-proc`
//! starts no run once the token is cancelled (RESEARCH Pitfall 1), so a drain that spawned a `wineserver -k` would
//! silently do nothing and the game would outlive GameLib. The proof is that every stand-in process is gone, probed from
//! outside, with the recording ports having seen no spawn request after the cancel. It must also not talk: a frame, a
//! dialog, a settle or a failure mark after the quit began is a session that ignored the quit (Pitfall 3), so the ordered
//! call log is asserted empty from the cancel on. A `steambridge-session` registrant left behind would stall every quit
//! until the deadline and be named as an overrun, so `drain(Duration::ZERO)` must hold nothing at the end. And an op sent
//! after the quit began answers `steambridge:shutting-down` and does nothing.
//!
//! Driven the way the shell drives it: the real `ops::dispatch` over `global()` launches the session, and the stand-in
//! launcher is started as a `gamelib-proc` helper run that reports its pid to the spec's `pid_sink`, the way the
//! production wine launch does (the wineserver and the game are two more stand-ins recorded on the session as stamped
//! pids, as the server watch and the monitor record theirs). A cancelled `global()` token cannot be reset, so this is the
//! only test of this binary (the `shutdown_helper.rs` and `shutdown_bottle.rs` shape). The CrossOver behaviour of a real
//! game is observed live at 96.4's gate (Q8, A2); this proves the mechanism.
#![cfg(unix)]

mod install_ports;
mod session_rig;

use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_proc::kill_tree::StampedPid;
use gamelib_steambridge::ops;
use gamelib_steambridge::session::launch::{decode_launch_input, launch};
use gamelib_steambridge::session::registry::{PidKind, SessionPid};
use gamelib_steambridge::session::stop::exit_stop;
use install_ports::bridge_ctx;
use serde_json::{json, Value};
use session_rig::{launch_json, make_game, wait_for, Launcher, Rig};

const APP: &str = "206060";
const WAIT: Duration = Duration::from_secs(15);

/// A stand-in process of the game's tree: a child that sleeps, with the stamp its start time gives it.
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
fn a_quit_during_a_run_ends_the_launcher_the_wineserver_and_the_game_inside_the_budget_spawning_nothing(
) {
    let home = tempfile::tempdir().expect("temp dir");
    let (root, exe) = make_game(home.path(), APP);
    let rig = Rig::new(global().clone(), Launcher::RealSleep);
    let ctx = Arc::new(rig.ctx(global().clone(), home.path(), None));
    gamelib_steambridge::session::install_for_test(ctx.clone());
    let bridge = bridge_ctx(global().clone());

    // A bridged game is launched through the in-process session launch (the wire op is retired, 97.3-17): the wine launcher
    // is a real helper child.
    let input = decode_launch_input(&[launch_json(APP, &exe, &root)]).expect("the input decodes");
    let (tx, rx) = std::sync::mpsc::channel();
    let task_ctx = ctx.clone();
    ctx.tasks().expect("the session runtime").spawn(async move {
        let _ = tx.send(launch(&task_ctx, input).await);
    });
    let launched = rx.recv().expect("the launch answers");
    let answer = json!({ "started": launched.started });
    assert_eq!(answer["started"], json!(true), "{answer}");
    let generation = ctx.registry.generation_of(APP).expect("a live session");

    // The wineserver and the game, recorded on the session as the server watch and the monitor record theirs.
    let mut wineserver = stand_in();
    let mut game = stand_in();
    for (kind, process) in [(PidKind::WineServer, &wineserver), (PidKind::Game, &game)] {
        assert!(ctx.registry.record_pid(
            APP,
            generation,
            SessionPid {
                kind,
                pid: process.stamped
            }
        ));
    }
    // The launcher's pid arrives through the spec's sink once its child has started; wait for the three.
    wait_for("the launcher's pid to be recorded", WAIT, || {
        ctx.registry.exit_targets().len() == 3
    });
    let launcher = ctx
        .registry
        .exit_targets()
        .into_iter()
        .find(|p| *p != wineserver.stamped && *p != game.stamped)
        .expect("the launcher is the third recorded pid");
    for pid in [launcher, wineserver.stamped, game.stamped] {
        assert!(gamelib_proc::probe::is_alive(pid.pid), "{} runs", pid.pid);
    }
    assert_eq!(rig.spawned(), vec![APP.to_string()]);
    let calls_before_quit = rig.calls();

    // The exit path begins: the token is cancelled. The session still holds its registrant, and the drain below owns
    // what is left.
    let held = global().drain(Duration::ZERO);
    assert!(
        held.contains(&"steambridge-session"),
        "the live session is named at the quit: {held:?}"
    );

    // The exit stop runs inside the drain budget, ends all three, and answers that nothing overran.
    let bound = ExitBudget::DEFAULT.drain_budget();
    let began = Instant::now();
    let overran = exit_stop(&ctx, bound);
    let elapsed = began.elapsed();
    assert!(!overran, "the exit stop overran its bound: {elapsed:?}");
    assert!(elapsed < bound, "{elapsed:?}");
    // Gone when the stop returned (a zombie is not alive to the probe, so no reaping is needed first): a stand-in still
    // running here was not ended by the stop, whatever ends it later.
    for pid in [launcher, wineserver.stamped, game.stamped] {
        wait_for("a stand-in to be gone", Duration::from_secs(1), || {
            !gamelib_proc::probe::is_alive(pid.pid)
        });
    }
    for process in [&mut wineserver, &mut game] {
        process.child.wait().expect("the stand-in ended");
    }

    // Nothing stays registered: the session's own registrant went with its record, and the launcher's run ended with it.
    let left = global().drain(bound);
    assert!(
        left.is_empty(),
        "work was still registered at the exit deadline: {left:?}"
    );
    let still = global().drain(Duration::ZERO);
    assert!(still.is_empty(), "{still:?}");
    assert!(!ctx.registry.has_live(), "no session record is left");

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

    // An op sent after the quit began answers the shutdown word and does nothing.
    let phase: Result<Value, String> = ops::dispatch(
        "steambridge_session_phase",
        Some(&bridge),
        &[json!({ "appId": APP })],
    );
    assert_eq!(phase, Err("steambridge:shutting-down".to_string()));
    assert_eq!(rig.calls(), calls_before_quit);

    // With no session left the exit stop is a no-op that holds nothing.
    assert!(!exit_stop(&ctx, bound));
    gamelib_steambridge::session::reset_for_test();
}
