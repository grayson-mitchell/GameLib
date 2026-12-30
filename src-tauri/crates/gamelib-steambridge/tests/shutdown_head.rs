//! A quit during a head run ends the run inside the exit budget, sends nothing after the cancel, leaves no registrant held, and
//! refuses the next run (97-11: the exit half of the launch head, T-97-25, SC3, the Rust shutdown convention).
//!
//! The head is dark until 97.3, so what is proven is the mechanism `head::run` carries: it holds a `steambridge-head` registrant
//! on the context's shutdown while a run is in flight, races every await against the shutdown's token, and takes no run once the
//! token is cancelled. The proof is driven the way the shell drives a quit: the run is held at the launch op (the scripted op
//! never answers), `global().drain(Duration::ZERO)` is the cancel (it names what is held at that instant, as
//! `shutdown_session.rs` does), and the run is then expected to end by itself inside `ExitBudget::DEFAULT`'s drain budget as
//! "not started".
//!
//! After the cancel the head must not talk (a frame, toast, dialog, settle or running-flag write after the quit began is a run
//! that ignored it: the session's Pitfall 3), so the scripted ports' sent count, their unconsumed recorded calls, their problem
//! list and the notice log are all held where the cancel left them. A registrant left behind would stall every quit until the
//! deadline and be named as an overrun, so the final drain must hold nothing. A run asked after the quit began calls no port,
//! logs one fixed line and answers "not started".
//!
//! The head spawns nothing itself (every child under it is a `gamelib-wine` or `gamelib-engine` helper), which `run.rs` carries
//! as an acceptance grep, so there is no stand-in process here. A cancelled `global()` token cannot be reset, so this is the
//! only test of the binary (the `shutdown_session.rs` shape).
#![cfg(unix)]

mod common;
mod head_ports;
mod head_rig;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::shutdown::{global, ExitBudget, Shutdown};
use gamelib_steambridge::head::run::{bridge_play_with, run, HeadOptions, HeadOutcome};

const WAIT: Duration = Duration::from_secs(15);

#[test]
fn a_quit_during_a_run_ends_it_inside_the_budget_sending_nothing_and_the_next_run_is_refused() {
    let case = head_rig::case_named(head_rig::TRACER);
    let rig = head_rig::rig(&case, global().clone());
    // The scripted launch op never answers: the run is in flight until something ends it.
    rig.ops
        .switches
        .hang_in_launch
        .store(true, Ordering::SeqCst);
    let ctx = rig.ctx.clone();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the test runtime");

    runtime.block_on(async {
        let first = run(&ctx, &rig.app_id, HeadOptions::default());
        tokio::pin!(first);

        // Drive the run to the launch op: the head's own steps have all been taken by then.
        let started = Instant::now();
        while rig.ops.switches.launch_calls.load(Ordering::SeqCst) == 0 {
            tokio::select! {
                outcome = &mut first => panic!("the run ended before the quit: {outcome:?}"),
                () = tokio::time::sleep(Duration::from_millis(5)) => {}
            }
            assert!(
                started.elapsed() < WAIT,
                "the run never reached the launch op"
            );
        }
        assert_eq!(ctx.in_flight.len(), 1, "the run is in flight");
        let _ = rig.notices.take_logs();
        let sent = rig.scripted.sent_count();
        let recorded_left = rig.scripted.recorded_left();
        let problems = rig.scripted.problems();

        // The quit begins: the token is cancelled, and the run still holds its registrant.
        let held = global().drain(Duration::ZERO);
        assert!(
            held.contains(&"steambridge-head"),
            "the run in flight is named at the quit: {held:?}"
        );

        // The run ends by itself inside the drain budget, as not started.
        let bound = ExitBudget::DEFAULT.drain_budget();
        let began = Instant::now();
        let outcome = tokio::time::timeout(bound, &mut first)
            .await
            .expect("the run did not end inside the exit budget");
        let elapsed = began.elapsed();
        assert_eq!(outcome, HeadOutcome::NotStarted);
        assert!(elapsed < bound, "{elapsed:?}");
        assert!(ctx.in_flight.is_empty(), "the app is released");

        // Nothing is held at the deadline: the head's registrant went with the run.
        let left = global().drain(bound);
        assert!(
            left.is_empty(),
            "still registered at the deadline: {left:?}"
        );
        let still = global().drain(Duration::ZERO);
        assert!(still.is_empty(), "{still:?}");

        // The run did nothing after the cancel: no frame, bus event, toast or dialog, no recorded call taken, no problem
        // found, no log line, and the launch op was reached once.
        assert_eq!(
            rig.scripted.sent_count(),
            sent,
            "something was sent after the quit began"
        );
        assert_eq!(
            rig.scripted.recorded_left(),
            recorded_left,
            "a port was called after the quit began"
        );
        assert_eq!(rig.scripted.problems(), problems);
        assert_eq!(rig.notices.take_logs(), Vec::<(String, String)>::new());
        assert_eq!(rig.ops.switches.launch_calls.load(Ordering::SeqCst), 1);

        // A run asked after the quit began calls no port, sends nothing, logs one fixed line, and answers not started.
        let after = run(&ctx, &rig.app_id, HeadOptions::default()).await;
        assert_eq!(after, HeadOutcome::NotStarted);
        let lines = rig.notices.take_logs();
        assert_eq!(lines.len(), 1, "one log line: {lines:?}");
        assert!(
            lines[0].1.contains("GameLib is quitting"),
            "a fixed line: {lines:?}"
        );
        assert!(!lines[0]
            .1
            .contains(rig.home.path().to_string_lossy().as_ref()));
        assert_eq!(rig.scripted.sent_count(), sent);
        assert_eq!(rig.scripted.recorded_left(), recorded_left);
        assert_eq!(rig.scripted.problems(), problems);
        assert_eq!(rig.ops.switches.launch_calls.load(Ordering::SeqCst), 1);
        assert!(ctx.in_flight.is_empty());
        let end = global().drain(Duration::ZERO);
        assert!(end.is_empty(), "{end:?}");
    });
}

/// 97.3-06 (T-97.3-14): a quit while a plain thread waits in `bridge_play_with` ends that wait inside the exit budget with the
/// head's cancelled outcome, and nothing is sent, logged or recorded after the cancel. Over its own `Shutdown`, so it does not
/// touch the one-way `global()` token the test above spends.
#[test]
fn bridge_play_ends_on_quit_with_nothing_after() {
    let case = head_rig::case_named(head_rig::TRACER);
    let shutdown = Shutdown::new();
    let rig = head_rig::rig(&case, shutdown.clone());
    rig.ops
        .switches
        .hang_in_launch
        .store(true, Ordering::SeqCst);
    let (ctx, app_id) = (rig.ctx.clone(), rig.app_id.clone());
    let waiter =
        std::thread::spawn(move || bridge_play_with(&ctx, &app_id, HeadOptions::default()));

    let started = Instant::now();
    while rig.ops.switches.launch_calls.load(Ordering::SeqCst) == 0 {
        assert!(!waiter.is_finished(), "the play ended before the quit");
        assert!(
            started.elapsed() < WAIT,
            "the run never reached the launch op"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = rig.notices.take_logs();
    let sent = rig.scripted.sent_count();
    let recorded_left = rig.scripted.recorded_left();
    let problems = rig.scripted.problems();

    // Read before the quit: the run is on its own thread, so once `drain` cancels, it may end and let go of its name before
    // `drain` reads the names.
    let held = shutdown.held();
    assert!(
        held.contains(&"steambridge-head"),
        "the run in flight is named: {held:?}"
    );
    let _ = shutdown.drain(Duration::ZERO);
    let bound = ExitBudget::DEFAULT.drain_budget();
    let began = Instant::now();
    while !waiter.is_finished() {
        assert!(
            began.elapsed() < bound,
            "the play did not end inside the exit budget"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        waiter.join().expect("the waiter did not panic"),
        Ok(HeadOutcome::NotStarted)
    );
    assert!(rig.ctx.in_flight.is_empty(), "the app is released");
    assert!(
        shutdown.drain(bound).is_empty(),
        "a registrant was left behind"
    );

    assert_eq!(
        rig.scripted.sent_count(),
        sent,
        "something was sent after the quit began"
    );
    assert_eq!(rig.scripted.recorded_left(), recorded_left);
    assert_eq!(rig.scripted.problems(), problems);
    assert_eq!(rig.notices.take_logs(), Vec::<(String, String)>::new());
    assert_eq!(rig.ops.switches.launch_calls.load(Ordering::SeqCst), 1);
}

/// 97 WR-04: the running flag a run ends on is written while the app is still held, so it cannot land on top of the flag a
/// back-to-back Play sets.
#[test]
fn a_run_writes_its_last_running_flag_before_it_releases_the_app() {
    let case = head_rig::case_named(head_rig::TRACER);
    let rig = head_rig::rig(&case, Shutdown::new());
    let writes = Arc::new(Mutex::new(Vec::new()));
    let (seen, ctx) = (writes.clone(), Arc::downgrade(&rig.ctx));
    let app = rig.app_id.clone();
    *rig.ops.switches.on_set_running.lock().unwrap() = Some(Box::new(move |running| {
        let held = ctx.upgrade().is_some_and(|c| c.in_flight.contains(&app));
        seen.lock().unwrap().push((running, held));
    }));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the test runtime");
    runtime.block_on(run(&rig.ctx, &rig.app_id, HeadOptions::default()));
    assert_eq!(*writes.lock().unwrap(), vec![(true, true), (false, true)]);
    assert!(rig.ctx.in_flight.is_empty(), "the app is released");
}
