//! The session reactions on the session rig (97.2-08, SC2): the Rust reactions run from the session effects for an in-process
//! launch (a [`ReactionPlan`] on the input), over stand-in ports the test steers (`session_rig`) on a paused clock, and every
//! effect they make is one line `<ms> <effect>` of a recorder.
//!
//! What each test pins, and what would be wrong without it:
//!
//! - **Pitfall 1, the late settle.** The CrossOver wrapper can exit a moment after the game's stop has ended the session
//!   record. A settle that reached only the record's `Copy` notes was dropped by `on_wine_exit`'s superseded-or-ended guard,
//!   so the 3 s grace decided with no wrapper code and a clean exit was reported as abnormal.
//!   `a_late_wrapper_settle_inside_the_grace_is_honoured` fails against that guard and
//!   `a_wrapper_settle_after_the_grace_changes_nothing` pins that the grace is final.
//! - **A superseded session's late settle** reaches only the reactions of its own generation, and no record effect of either
//!   session runs for it.
//! - **The DRM relog** happens once, at the stop with a monitor and at the settle with none.
//! - **The attach watch** starts once, at the first match with a monitor and at the spawn with none; a DRM clone waits longer.
//! - **The table is bounded (97.2 WR-01).** A Stop and the launch deadline each leave no entry behind.
//! - **Pitfall 3, the wire.** A launch with no plan keeps sending the `steamBridgeSessionEvent` frames and runs no reaction;
//!   one with a plan sends no frame.
//! - **A window on screen (quick 261224-e7i).** A game that the monitor matched and the raiser raised is not reported as a
//!   failed start when the player closes it quickly; one that never showed a window still is.
#![cfg(unix)]

mod session_rig;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::session::effects::SessionEvents;
use gamelib_steambridge::session::launch::{launch, LaunchAnswer, LaunchInput};
use gamelib_steambridge::session::monitor::{
    stop_all_monitors, MonitorEvents, StopReason, POLL_INTERVAL_MS,
};
use gamelib_steambridge::session::ports::{RaiseTarget, RaisedSink, WindowRaiser};
use gamelib_steambridge::session::reactions::ReactionPlan;
use gamelib_steambridge::session::registry::Generation;
use gamelib_steambridge::session::stop::stop_session;
use gamelib_steambridge::session::SessionCtx;
use session_rig::{launch_input_with, make_game, Launcher, RecordingEffects, Rig};

const APP: &str = "206060";

/// The attach watch's two timeouts (`OVERLAY_ATTACH_TIMEOUT_MS`, `OVERLAY_ATTACH_DRM_TIMEOUT_MS`).
const WATCH: &str = "watch 10000";
const WATCH_DRM: &str = "watch 30000";

struct World {
    rig: Arc<Rig>,
    effects: Arc<RecordingEffects>,
    ctx: Arc<SessionCtx>,
    root: PathBuf,
    exe: PathBuf,
    _home: tempfile::TempDir,
}

/// A rig whose wine launcher ends only when the test says so, over a fixture game folder, with the recording effects as the
/// context's reaction effects. Built inside the test's runtime. Its raiser is the context's own, which never reports a
/// window.
fn world() -> World {
    world_over(|ctx| ctx)
}

/// A raiser that finds the game's window at once.
struct HitRaiser;

impl WindowRaiser for HitRaiser {
    fn raise(&self, _app_id: &str, _target: &RaiseTarget, raised: RaisedSink) {
        raised();
    }
}

/// [`world`] with a raiser that reports a window for every game the monitor matches.
fn raising_world() -> World {
    world_over(|ctx| ctx.with_raiser(Arc::new(HitRaiser)))
}

fn world_over(ports: impl FnOnce(SessionCtx) -> SessionCtx) -> World {
    let home = tempfile::tempdir().expect("temp dir");
    let shutdown = Shutdown::new();
    let rig = Rig::new(shutdown.clone(), Launcher::Steered);
    let effects = RecordingEffects::new();
    let ctx = rig
        .ctx(
            shutdown,
            home.path(),
            Some(tokio::runtime::Handle::current()),
        )
        .with_reaction_effects(effects.clone());
    let ctx = Arc::new(ports(ctx));
    let (root, exe) = make_game(home.path(), APP);
    World {
        rig,
        effects,
        ctx,
        root,
        exe,
        _home: home,
    }
}

impl World {
    fn input(
        &self,
        arms: (bool, bool, bool),
        monitored: bool,
        plan: Option<ReactionPlan>,
    ) -> LaunchInput {
        launch_input_with(APP, &self.exe, &self.root, arms, monitored, plan)
    }

    /// A launch that started: its generation.
    async fn started(&self, input: LaunchInput) -> Generation {
        let answer: LaunchAnswer = launch(&self.ctx, input).await;
        assert!(answer.started, "the launch started a game");
        answer.generation.expect("a session")
    }

    fn events(&self, generation: Generation) -> Arc<SessionEvents> {
        SessionEvents::new(self.ctx.clone(), APP, generation)
    }
}

fn overlay_plan() -> ReactionPlan {
    ReactionPlan {
        drm_trace: None,
        overlay: true,
        without_steam: false,
        launch_started_ms: 0,
    }
}

fn drm_plan(trace: &str, overlay: bool) -> ReactionPlan {
    ReactionPlan {
        drm_trace: Some(PathBuf::from(trace)),
        overlay,
        without_steam: false,
        launch_started_ms: 0,
    }
}

/// Moves the paused clock on by `ms` in steps of 100 ms, letting what became due run at each, so a timer that fires inside
/// the span reads its own due time off the clock and not the span's end.
async fn tick(rig: &Rig, ms: u64) {
    for _ in 0..ms / 100 {
        tokio::time::advance(Duration::from_millis(100)).await;
        rig.settle().await;
    }
}

/// `true` while nothing of the session's ports was called after `mark` calls.
fn no_port_called_since(w: &World, mark: usize) -> bool {
    w.rig.calls().len() == mark
}

#[tokio::test(start_paused = true)]
async fn a_late_wrapper_settle_inside_the_grace_is_honoured() {
    let w = world();
    let generation = w
        .started(w.input((false, false, true), true, Some(overlay_plan())))
        .await;
    w.effects.zero();
    let events = w.events(generation);

    tick(&w.rig, 1000).await;
    events.on_first_match();
    tick(&w.rig, 3000).await;
    // The monitor's stop at t = 4 s ends the session record; the wrapper has not exited.
    events.on_stopped(StopReason::GameGone);
    w.rig.settle().await;
    assert!(
        !w.ctx.registry.is_current(APP, generation),
        "the stop ended the record"
    );
    let mark = w.rig.calls().len();

    // The wrapper exits cleanly at t + 2 s, inside the 3 s grace: the settle reaches the reactions although the record is
    // gone, and a clean exit is no abnormal exit. (Before the fix the settle was dropped, the grace decided at t + 3 s with
    // no code, and the notice went out.)
    tick(&w.rig, 2000).await;
    assert!(w.rig.settle_wrapper(APP, 0, Some(0)));
    w.rig.settle().await;
    tick(&w.rig, 6000).await;

    assert_eq!(w.effects.lines(), vec![format!("1000 {WATCH}")]);
    assert!(
        no_port_called_since(&w, mark),
        "the late settle ran a record effect: {:?}",
        w.rig.calls().split_off(mark)
    );
    assert!(w.ctx.registry.live_app_ids().is_empty());
    assert!(
        w.ctx.shutdown.drain(Duration::ZERO).is_empty(),
        "the grace timer let go of its name"
    );
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn a_wrapper_settle_after_the_grace_changes_nothing() {
    let w = world();
    let generation = w
        .started(w.input((false, false, true), true, Some(overlay_plan())))
        .await;
    w.effects.zero();
    let events = w.events(generation);

    tick(&w.rig, 1000).await;
    events.on_first_match();
    tick(&w.rig, 3000).await;
    events.on_stopped(StopReason::GameGone);
    w.rig.settle().await;

    // No settle inside the grace: at t + 3 s (7 s) the grace decides on the game's lifetime alone (3 s, no code), which is
    // abnormal, and reports it once.
    tick(&w.rig, 3000).await;
    assert_eq!(
        w.effects.lines(),
        vec![format!("1000 {WATCH}"), "7000 exit".to_string()]
    );
    let mark = w.rig.calls().len();

    // The wrapper exits at t + 4 s with a clean code: too late, the decision is made and nothing is reported again.
    tick(&w.rig, 1000).await;
    assert!(w.rig.settle_wrapper(APP, 0, Some(0)));
    w.rig.settle().await;
    tick(&w.rig, 5000).await;

    assert_eq!(
        w.effects.lines(),
        vec![format!("1000 {WATCH}"), "7000 exit".to_string()]
    );
    assert!(no_port_called_since(&w, mark));
    assert!(w.ctx.shutdown.drain(Duration::ZERO).is_empty());
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn a_superseded_sessions_late_settle_reaches_only_its_own_reactions() {
    let w = world();
    // Two unmonitored DRM launches of one app, told apart by their trace files.
    let first = w
        .started(w.input(
            (false, true, false),
            false,
            Some(drm_plan("/t/first", false)),
        ))
        .await;
    let second = w
        .started(w.input(
            (false, true, false),
            false,
            Some(drm_plan("/t/second", false)),
        ))
        .await;
    assert_ne!(first, second);
    assert!(w.ctx.registry.is_current(APP, second));
    assert!(!w.ctx.registry.is_current(APP, first));
    assert_eq!(w.effects.names(), Vec::<String>::new());
    let mark = w.rig.calls().len();

    // The first session's wrapper exits late, after the second launch superseded it.
    assert!(w.rig.settle_wrapper(APP, 0, Some(0)));
    w.rig.settle().await;

    assert_eq!(
        w.effects.names(),
        vec!["relog /t/first".to_string()],
        "only the first session's reactions saw its settle"
    );
    assert!(
        no_port_called_since(&w, mark),
        "a record effect ran for the superseded settle: {:?}",
        w.rig.calls().split_off(mark)
    );
    assert!(w.ctx.registry.is_current(APP, second));
    assert!(w.ctx.registry.launch_bottle(APP).is_some());
    assert!(
        w.ctx
            .registry
            .notes_of(APP, second)
            .expect("the second session's notes")
            .wrapper
            .is_none(),
        "the second session never heard of the first's wrapper"
    );

    // The second session's own wrapper settles into its own reactions.
    assert!(w.rig.settle_wrapper(APP, 1, Some(0)));
    w.rig.settle().await;
    assert_eq!(
        w.effects.names(),
        vec!["relog /t/first".to_string(), "relog /t/second".to_string()]
    );
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn a_drm_trace_is_relogged_once_at_the_stop_with_a_monitor() {
    let w = world();
    let generation = w
        .started(w.input(
            (false, true, false),
            true,
            Some(drm_plan("/t/trace", false)),
        ))
        .await;
    w.effects.zero();
    let events = w.events(generation);

    tick(&w.rig, 1000).await;
    events.on_first_match();
    tick(&w.rig, 2000).await;
    events.on_stopped(StopReason::GameGone);
    w.rig.settle().await;
    assert_eq!(w.effects.lines(), vec!["3000 relog /t/trace".to_string()]);

    // The wrapper's later exit relogs nothing a second time.
    tick(&w.rig, 1000).await;
    assert!(w.rig.settle_wrapper(APP, 0, Some(0)));
    w.rig.settle().await;
    tick(&w.rig, 1000).await;
    assert_eq!(w.effects.lines(), vec!["3000 relog /t/trace".to_string()]);
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn an_unmonitored_drm_session_relogs_once_at_the_settle() {
    let w = world();
    w.started(w.input(
        (false, true, false),
        false,
        Some(drm_plan("/t/trace", false)),
    ))
    .await;
    w.effects.zero();

    tick(&w.rig, 2000).await;
    assert!(w.effects.lines().is_empty(), "nothing before the settle");
    assert!(w.rig.settle_wrapper(APP, 0, Some(0)));
    w.rig.settle().await;
    tick(&w.rig, 1000).await;

    assert_eq!(w.effects.lines(), vec!["2000 relog /t/trace".to_string()]);
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn the_attach_watch_starts_once_at_the_first_match_with_a_monitor() {
    let w = world();
    let generation = w
        .started(w.input((false, false, true), true, Some(overlay_plan())))
        .await;
    w.effects.zero();
    let events = w.events(generation);

    tick(&w.rig, 1000).await;
    assert!(
        w.effects.lines().is_empty(),
        "a monitored launch waits for the first match"
    );
    events.on_first_match();
    w.rig.settle().await;
    // A second sighting is no first match.
    events.on_first_match();
    w.rig.settle().await;

    assert_eq!(w.effects.lines(), vec![format!("1000 {WATCH}")]);
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn the_attach_watch_starts_at_the_spawn_for_an_unmonitored_launch() {
    let w = world();
    w.started(w.input((false, false, true), false, Some(overlay_plan())))
        .await;
    assert_eq!(w.effects.names(), vec![WATCH.to_string()]);
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn a_drm_launch_with_the_overlay_waits_longer_for_the_attach() {
    let w = world();
    let generation = w
        .started(w.input((false, true, true), true, Some(drm_plan("/t/trace", true))))
        .await;
    w.events(generation).on_first_match();
    w.rig.settle().await;
    assert_eq!(w.effects.names(), vec![WATCH_DRM.to_string()]);
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn a_launch_with_no_plan_runs_the_default_plan_which_reacts_to_nothing() {
    let w = world();
    let generation = w.started(w.input((false, false, true), true, None)).await;
    let events = w.events(generation);
    events.on_first_match();
    tick(&w.rig, 1000).await;
    events.on_stopped(StopReason::GameGone);
    w.rig.settle().await;

    assert!(
        w.rig.calls_starting("sidecar").is_empty(),
        "no frame: {:?}",
        w.rig.calls_starting("sidecar")
    );
    assert!(w.effects.lines().is_empty(), "no reaction ran");
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn a_launch_with_a_plan_sends_no_frame() {
    let w = world();
    let generation = w
        .started(w.input((false, false, true), true, Some(overlay_plan())))
        .await;
    let events = w.events(generation);
    events.on_first_match();
    tick(&w.rig, 1000).await;
    events.on_stopped(StopReason::GameGone);
    w.rig.settle().await;

    assert!(
        w.rig.calls_starting("sidecar").is_empty(),
        "an in-process session told the sidecar something: {:?}",
        w.rig.calls_starting("sidecar")
    );
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn a_stopped_session_leaves_no_reactions_entry() {
    let w = world();
    w.started(w.input((false, false, true), true, Some(overlay_plan())))
        .await;
    assert_eq!(w.ctx.reactions.len(), 1, "the launch holds its reactions");
    assert!(stop_session(&w.ctx, APP).await.stopped);
    w.rig.settle().await;
    assert_eq!(w.ctx.reactions.len(), 0, "a Stop left its entry behind");
    stop_all_monitors(&w.ctx);
}

/// 97.3 review WR-02: with no monitor, the wrapper's settle is the only event that relogs a DRM trace, and after a Stop that
/// settle is what the Stop's own kill produces. The entry outlives the Stop until then, and not beyond it: with the overlay
/// arm too, which never decides without a stop reaction.
#[tokio::test(start_paused = true)]
async fn a_stopped_unmonitored_drm_session_relogs_at_the_wrappers_settle() {
    for overlay in [false, true] {
        let w = world();
        w.started(w.input(
            (false, true, overlay),
            false,
            Some(drm_plan("/t/trace", overlay)),
        ))
        .await;
        assert!(stop_session(&w.ctx, APP).await.stopped);
        w.rig.settle().await;
        assert_eq!(
            w.ctx.reactions.len(),
            1,
            "overlay {overlay}: the Stop dropped an entry that still owes its relog"
        );
        let relogs = |w: &World| {
            let names = w.effects.names();
            names.iter().filter(|n| n.starts_with("relog")).count()
        };
        assert_eq!(
            relogs(&w),
            0,
            "overlay {overlay}: nothing before the settle"
        );

        assert!(w.rig.settle_wrapper(APP, 0, None));
        w.rig.settle().await;
        tick(&w.rig, 1000).await;

        assert_eq!(relogs(&w), 1, "overlay {overlay}: the settle relogs once");
        assert_eq!(
            w.ctx.reactions.len(),
            0,
            "overlay {overlay}: the settled session left its entry behind"
        );
        stop_all_monitors(&w.ctx);
    }
}

#[tokio::test(start_paused = true)]
async fn a_deadline_session_leaves_no_reactions_entry() {
    let w = world();
    w.started(w.input((false, false, true), true, Some(overlay_plan())))
        .await;
    assert_eq!(w.ctx.reactions.len(), 1, "the launch holds its reactions");
    assert!(w.rig.fire_deadline(APP), "the launch armed a deadline");
    w.rig.settle().await;
    tick(&w.rig, 1000).await;
    assert_eq!(
        w.ctx.reactions.len(),
        0,
        "the deadline left its entry behind"
    );
    stop_all_monitors(&w.ctx);
}

fn direct_plan() -> ReactionPlan {
    ReactionPlan {
        drm_trace: None,
        overlay: false,
        without_steam: true,
        launch_started_ms: 0,
    }
}

/// Lets the session's own monitor see the game's process, and `lived_ms` later see it gone: the whole path from the first
/// match through the raise to the stop, with no event handed to the session by the test.
async fn play_for(w: &World, lived_ms: u64) {
    w.rig.settle().await;
    w.rig
        .set_listing(&format!("4242 {} -windowed\n", w.exe.to_string_lossy()));
    tick(&w.rig, POLL_INTERVAL_MS + 100).await;
    tick(&w.rig, lived_ms).await;
    w.rig.set_listing("");
    tick(&w.rig, POLL_INTERVAL_MS + 100).await;
    assert!(
        w.ctx.registry.live_app_ids().is_empty(),
        "the monitor saw the game go and the session ended"
    );
}

#[tokio::test(start_paused = true)]
async fn a_without_steam_game_that_showed_its_window_and_was_quit_is_not_reported() {
    let w = raising_world();
    w.started(w.input((true, false, false), true, Some(direct_plan())))
        .await;
    w.effects.zero();

    play_for(&w, 4000).await;

    assert_eq!(w.effects.lines(), Vec::<String>::new());
    assert!(w.rig.calls_starting("dialog").is_empty());
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn a_without_steam_game_with_no_window_is_still_reported() {
    let w = world();
    w.started(w.input((true, false, false), true, Some(direct_plan())))
        .await;
    w.effects.zero();

    play_for(&w, 4000).await;

    let names = w.effects.names();
    assert_eq!(names.len(), 1, "{names:?}");
    assert!(names[0].starts_with("early "), "{names:?}");
    stop_all_monitors(&w.ctx);
}

/// How many overlay exit reports the run made.
fn exit_reports(w: &World) -> usize {
    w.effects.names().iter().filter(|n| *n == "exit").count()
}

/// An overlay launch whose game appears and is gone 5 s later, ended by its own monitor.
async fn overlay_quit(w: &World) {
    w.started(w.input((false, false, true), true, Some(overlay_plan())))
        .await;
    w.effects.zero();
    play_for(w, 5000).await;
}

#[tokio::test(start_paused = true)]
async fn an_overlay_game_that_showed_its_window_is_not_reported_after_the_grace() {
    let w = raising_world();
    overlay_quit(&w).await;
    tick(&w.rig, 6000).await;
    assert_eq!(exit_reports(&w), 0, "{:?}", w.effects.lines());
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn an_overlay_game_that_showed_its_window_is_not_reported_for_a_failed_wrapper_code() {
    let w = raising_world();
    overlay_quit(&w).await;
    assert!(w.rig.settle_wrapper(APP, 0, Some(1)));
    w.rig.settle().await;
    tick(&w.rig, 6000).await;
    assert_eq!(exit_reports(&w), 0, "{:?}", w.effects.lines());
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn an_overlay_game_with_no_window_is_still_reported_at_the_grace_and_at_a_failed_code() {
    // The wrapper never settles: the grace reports it.
    let w = world();
    overlay_quit(&w).await;
    tick(&w.rig, 6000).await;
    assert_eq!(exit_reports(&w), 1, "{:?}", w.effects.lines());
    stop_all_monitors(&w.ctx);

    // A failed code inside the grace reports it at the settle.
    let w = world();
    overlay_quit(&w).await;
    assert!(w.rig.settle_wrapper(APP, 0, Some(1)));
    w.rig.settle().await;
    assert_eq!(exit_reports(&w), 1, "{:?}", w.effects.lines());
    tick(&w.rig, 6000).await;
    assert_eq!(exit_reports(&w), 1, "{:?}", w.effects.lines());
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn a_without_steam_game_that_wine_reports_as_crashed_is_reported_although_its_window_appeared(
) {
    let w = raising_world();
    w.started(w.input((true, false, false), true, Some(direct_plan())))
        .await;
    w.effects.zero();
    assert!(w.rig.report_crash(APP, 0));

    play_for(&w, 4000).await;

    let names = w.effects.names();
    assert_eq!(names.len(), 1, "{names:?}");
    assert!(names[0].starts_with("early "), "{names:?}");
    stop_all_monitors(&w.ctx);
}

#[tokio::test(start_paused = true)]
async fn an_overlay_game_that_wine_reports_as_crashed_is_reported_although_its_window_appeared() {
    let w = raising_world();
    w.started(w.input((false, false, true), true, Some(overlay_plan())))
        .await;
    w.effects.zero();
    assert!(w.rig.report_crash(APP, 0));

    play_for(&w, 5000).await;
    // Even a wrapper that ends cleanly inside the grace says nothing against Wine's own report.
    assert!(w.rig.settle_wrapper(APP, 0, Some(0)));
    w.rig.settle().await;
    tick(&w.rig, 6000).await;

    assert_eq!(exit_reports(&w), 1, "{:?}", w.effects.lines());
    stop_all_monitors(&w.ctx);
}
