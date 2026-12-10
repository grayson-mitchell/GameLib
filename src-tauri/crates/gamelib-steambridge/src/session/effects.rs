//! What a fired launch deadline does, and the callbacks that wire a session's monitor to its deadline (96.2-05, STM-04;
//! the TypeScript is `onBridgeLaunchDeadline` in `bridgeLaunchNotices.ts` and `bridgeDeadline.ts`).
//!
//! **The deadline's effects are Rust's (D-05, SC2).** The launch arms the engine's one timer with a callback
//! ([`deadline_effect`] builds it, [`arm_deadline`] arms it); when the 180 s pass with no game process seen the engine
//! runs the callback once, the callback hands [`on_deadline`] to the session runtime and returns (the engine's task is
//! never held), and nothing is sent to the sidecar. The effects run in the recorded order:
//!
//! 1. stop the session's monitor (one terminal `done` from the monitor, as the TypeScript's Stop did),
//! 2. kill the bottle's wineserver through the 96.1 stop family, capped at [`DEADLINE_KILL_TIMEOUT_MS`], with the facts
//!    the session record kept (96.2 plan-time decision Q6; the registry is cleared after, never read before),
//! 3. stop the helper,
//! 4. clear the session record,
//! 5. clear the engine selection,
//! 6. clear the bridge-running flag (only when this fire cleared the record),
//! 7. send `gameStatusUpdate done`,
//! 8. show the `didntStart` dialog with `{{title}}` and `{{seconds}}` = 180.
//!
//! A kill or a helper stop that fails does not stop what follows (a game that never appeared is no evidence the bridge
//! is broken, and the dialog is the user's only word of it). **Nothing runs once the shutdown token is cancelled**
//! (Pitfall 3): it is checked before each effect, and the callback registers a `steambridge-deadline` [`Registrant`]
//! first and checks the token second, so a drain that began in between waits for the task or sees the cancel.
//!
//! **A session is identified by its generation (Pitfall 7).** A fire for a generation whose record has been replaced by
//! a newer launch does nothing at all. A fire whose record is already gone (the monitor's `onStopped` cleared it before
//! the deadline fired, 59 UAT G5) still stops the bottle and shows the dialog, with default facts and the selection label
//! the deadline was armed with, because the engine's own generation claim already made this the one fire of its arm.
//!
//! **Engine calls never run on a runtime thread**: the ports that reach the engine answer futures and own the plain
//! thread (see [`super::ports`]), so nothing here calls `BridgeEngine::op` and nothing uses `spawn_blocking` (96.1 CR-01).
//!
//! Secret hygiene (T-28-04): a log line names an appId and an engine label, never a path or a command.

use std::sync::Arc;

use gamelib_core::shutdown::Registrant;
use gamelib_engine::launch::deadline::{CancelReason, LAUNCH_DEADLINE_MS};
use serde_json::{json, Map, Value};

use super::monitor::{stop_monitor, MonitorEvents, StopReason};
use super::registry::Generation;
use super::SessionCtx;
use crate::bottle::BottleFacts;

/// The cap on the deadline's `wineserver -k` (`killBridgeBottleWineServer(.., 15_000)`).
pub const DEADLINE_KILL_TIMEOUT_MS: u64 = 15_000;

/// The `[engine-notice]` tag of the dialog.
pub const DIDNT_START_KIND: &str = "didnt-start";
/// The catalogue key of the dialog's title.
pub const DIDNT_START_TITLE_KEY: &str = "gamelib:steam.engine.didntStart.title";
/// The catalogue key of the dialog's body (`{{title}}` and `{{seconds}}`).
pub const DIDNT_START_BODY_KEY: &str = "gamelib:steam.engine.didntStart.body";
/// The title's English default.
pub const DIDNT_START_TITLE_DEFAULT: &str = "Game didn't start";
/// The body's English default.
pub const DIDNT_START_BODY_DEFAULT: &str = "{{title}} did not start within {{seconds}} seconds, so GameLib stopped it. Check the launch log (Settings > Logs) and this game's known fixes.";

/// The channel of the status frames.
const STATUS_CHANNEL: &str = "gameStatusUpdate";

/// What the fired line names when neither the engine's selection nor the armed one is known.
const UNKNOWN_SELECTION_LABEL: &str = "engine=crossover";

/// The registrant a fired deadline holds while its effects run.
const DEADLINE_REGISTRANT: &str = "steambridge-deadline";

/// The registrant a record end holds while it runs.
const END_REGISTRANT: &str = "steambridge-session-end";

/// `true` while the app is quitting: no effect runs (Pitfall 3).
fn quitting(ctx: &SessionCtx) -> bool {
    ctx.shutdown.token().is_cancelled()
}

/// The engine label the fired line names: the selection the launch holds now, else the one the deadline was armed with
/// (59 UAT G5: the monitor's `onStopped` can clear the selection first), else the TypeScript's own fallback.
pub fn fired_label(current: Option<String>, armed: Option<String>) -> String {
    current
        .or(armed)
        .unwrap_or_else(|| UNKNOWN_SELECTION_LABEL.to_string())
}

/// Ends `generation`'s session record: the record is cleared, then the engine selection, then the bridge-running flag
/// (the `onStopped` reactions that are the same for every end). `false`, and nothing touched, when the generation is
/// not the one `app_id` holds: a superseded session's late end must not clear its successor's selection or flag.
pub async fn end_record(ctx: &SessionCtx, app_id: &str, generation: Generation) -> bool {
    if ctx.registry.end_if_current(app_id, generation).is_none() {
        return false;
    }
    if quitting(ctx) {
        return true;
    }
    ctx.library.clear_selection(app_id).await;
    if quitting(ctx) {
        return true;
    }
    ctx.library.set_running(app_id, false);
    true
}

/// Cancels `generation`'s launch deadline with `reason`. `true` when this call cancelled one: the record's armed flag is
/// claimed first, so a second cancel of the same deadline makes no engine call, and a generation that is not current
/// cancels nothing (a newer launch's deadline is not this session's to cancel).
pub fn cancel_deadline(
    ctx: &SessionCtx,
    app_id: &str,
    generation: Generation,
    reason: CancelReason,
) -> bool {
    if !ctx.registry.disarm_deadline(app_id, generation) {
        return false;
    }
    ctx.deadline.cancel(app_id, reason)
}

/// 59-REVIEW CR-01 (`bindDeadlineToMonitor`): nothing but a live process monitor can cancel the deadline at first
/// match, so a session that started no monitor stands its deadline down at once. `true` when one was stood down.
pub fn stand_down_without_monitor(ctx: &SessionCtx, app_id: &str, generation: Generation) -> bool {
    if !ctx.registry.disarm_deadline(app_id, generation) {
        return false;
    }
    log::info!(
        "Steam {app_id}: no process monitor started; launch deadline stood down (monitor-unavailable)"
    );
    ctx.deadline.stand_down(app_id)
}

/// Arms `generation`'s launch deadline: the armed flag and the selection label seen now go on the record, and the
/// engine's timer gets [`deadline_effect`]. A deadline already armed for the appId is superseded by the engine. `Err`
/// carries a fixed word (a session that is not current, or the engine refused); the launch goes on without a deadline,
/// as it did before the deadline existed.
pub fn arm_deadline(
    ctx: &Arc<SessionCtx>,
    app_id: &str,
    generation: Generation,
) -> Result<(), String> {
    let selection = ctx.library.selection_label(app_id);
    if !ctx
        .registry
        .arm_deadline(app_id, generation, selection.clone())
    {
        return Err("session-not-current".to_string());
    }
    let effect = deadline_effect(ctx, app_id, generation, selection);
    ctx.deadline.arm(app_id, effect).inspect_err(|_| {
        ctx.registry.disarm_deadline(app_id, generation);
        log::warn!("Steam {app_id}: the launch deadline could not be armed, launching without one");
    })
}

/// The callback the engine runs when the deadline fires. It registers the `steambridge-deadline` [`Registrant`], then
/// checks the shutdown token (a quit that began first fires nothing), then hands [`on_deadline`] to the session runtime
/// and returns: the engine's task is never held (T-96.2-09).
pub fn deadline_effect(
    ctx: &Arc<SessionCtx>,
    app_id: &str,
    generation: Generation,
    armed_selection: Option<String>,
) -> Box<dyn Fn() + Send + Sync> {
    let ctx = ctx.clone();
    let app_id = app_id.to_string();
    Box::new(move || {
        // The fire is on the record before anything else: the launch op that armed this deadline reads it after each of
        // its steps (96.2-08, T-96.2-18), and the effects below end the record only after a kill and a helper stop.
        ctx.registry.mark_deadline_fired(&app_id, generation);
        let held: Registrant = ctx.shutdown.register(DEADLINE_REGISTRANT);
        if quitting(&ctx) {
            return;
        }
        let Some(tasks) = ctx.tasks() else {
            log::warn!(
                "Steam {app_id}: the session runtime is unavailable, the launch deadline's effects did not run"
            );
            return;
        };
        let (ctx, app_id, armed) = (ctx.clone(), app_id.clone(), armed_selection.clone());
        tasks.spawn(async move {
            let _held = held;
            on_deadline(&ctx, &app_id, generation, armed).await;
        });
    })
}

/// The fired deadline's effects, in the recorded order (see the module docs). `armed_selection` is the label the
/// deadline was armed with.
pub async fn on_deadline(
    ctx: &SessionCtx,
    app_id: &str,
    generation: Generation,
    armed_selection: Option<String>,
) {
    if quitting(ctx) {
        return;
    }
    let current = ctx.registry.is_current(app_id, generation);
    if !current && ctx.registry.phase(app_id).is_some() {
        log::info!("Steam {app_id}: a launch deadline of a superseded session fired; ignored");
        return;
    }
    let label = fired_label(ctx.library.selection_label(app_id), armed_selection);
    log::warn!("Steam {app_id}: launch deadline fired ({label}); stopping the bottle");

    // 1. The monitor. The record's own handle when the launch attached one; else whichever monitor is live for the
    //    appId, which is this session's (a newer session would have replaced the record).
    match ctx.registry.monitor_of(app_id, generation) {
        Some(handle) => handle.stop(),
        None => stop_monitor(ctx, app_id),
    }
    if quitting(ctx) {
        return;
    }

    // 2. The bottle's wineserver, with the facts the record kept. A record already gone (G5) has none to keep.
    let facts: BottleFacts = ctx
        .registry
        .facts_of(app_id, generation)
        .unwrap_or_default();
    let killed = ctx
        .bottle
        .kill(app_id, &facts, DEADLINE_KILL_TIMEOUT_MS)
        .await;
    if !killed {
        log::warn!("Steam {app_id}: the launch deadline's kill did not end a wineserver; going on");
    }
    if quitting(ctx) {
        return;
    }

    // 3. The helper. A failed stop reads as a no-op and the effects go on.
    ctx.helper.stop(app_id).await;
    if quitting(ctx) {
        return;
    }

    // 4. The record. A launch that began since (a newer generation now holds the appId) owns the selection, the flag
    //    and the frame, so nothing after this touches them.
    let ended = ctx.registry.end_if_current(app_id, generation);
    if ended.is_none() && ctx.registry.phase(app_id).is_some() {
        log::info!(
            "Steam {app_id}: a newer launch began while the deadline's effects ran; stopping here"
        );
        return;
    }

    // 5. The engine selection.
    ctx.library.clear_selection(app_id).await;
    if quitting(ctx) {
        return;
    }

    // 6. The bridge-running flag, only when this fire cleared a record that held the launch: the flag is set at the
    //    hold (96.2-08), so a deadline that fires before it (inside the redist step) has nothing to clear, as the
    //    TypeScript's `clearLaunchRecord` found no record to sync.
    if ended.as_ref().is_some_and(|ended| ended.launch_held) {
        ctx.library.set_running(app_id, false);
    }
    if quitting(ctx) {
        return;
    }

    // 7. The terminal status the renderer's `launching` hold waits for.
    ctx.frontend.emit(
        STATUS_CHANNEL,
        json!({ "appName": app_id, "runner": "steam", "status": "done" }),
    );

    // 8. The dialog, with the game's title and the 180 s.
    let mut params = Map::<String, Value>::new();
    params.insert(
        "title".to_string(),
        Value::String(ctx.library.title(app_id)),
    );
    params.insert("seconds".to_string(), json!(LAUNCH_DEADLINE_MS / 1000));
    ctx.dialogs.show(
        app_id,
        DIDNT_START_KIND,
        DIDNT_START_TITLE_KEY,
        DIDNT_START_BODY_KEY,
        &params,
    );
}

/// The [`MonitorEvents`] a session installs on its monitor: a first match and an unavailable monitor cancel the launch
/// deadline, and the monitor's own end clears the session's record. (96.2-09 adds the rest of the exit reactions.)
pub struct SessionEvents {
    ctx: Arc<SessionCtx>,
    app_id: String,
    generation: Generation,
}

impl SessionEvents {
    /// The callbacks of `generation`'s session of `app_id`.
    pub fn new(ctx: Arc<SessionCtx>, app_id: &str, generation: Generation) -> Arc<SessionEvents> {
        Arc::new(SessionEvents {
            ctx,
            app_id: app_id.to_string(),
            generation,
        })
    }
}

impl MonitorEvents for SessionEvents {
    fn on_first_match(&self) {
        cancel_deadline(
            &self.ctx,
            &self.app_id,
            self.generation,
            CancelReason::FirstMatch,
        );
    }

    fn on_unavailable(&self) {
        cancel_deadline(
            &self.ctx,
            &self.app_id,
            self.generation,
            CancelReason::MonitorUnavailable,
        );
    }

    fn on_stopped(&self, _reason: StopReason) {
        let ctx = &self.ctx;
        if quitting(ctx) {
            return;
        }
        let held = ctx.shutdown.register(END_REGISTRANT);
        if quitting(ctx) {
            return;
        }
        let Some(tasks) = ctx.tasks() else {
            // No runtime to run the engine call on: the record still goes, so a stopped monitor never leaves a live one.
            ctx.registry.end_if_current(&self.app_id, self.generation);
            return;
        };
        let (ctx, app_id, generation) = (ctx.clone(), self.app_id.clone(), self.generation);
        tasks.spawn(async move {
            let _held = held;
            end_record(&ctx, &app_id, generation).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::Duration;

    use gamelib_core::process::BoxFuture;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_steaminstall::ports::Frontend;
    use tokio::runtime::Handle;

    use super::*;
    use crate::bottle::stop::StopAnswer;
    use crate::session::ports::{
        BottleControl, EnsureAnswer, HelperControl, SessionDeadline, SessionDialogs, SessionLibrary,
    };

    /// Every port a fired deadline reaches, in one fake: each call is one line of `calls`, in order.
    #[derive(Default)]
    struct Probe {
        calls: Mutex<Vec<String>>,
        kill_answer: AtomicBool,
        helper_answer: AtomicBool,
        kill_facts: Mutex<Option<BottleFacts>>,
        kill_cap: AtomicU64,
        /// Runs when the helper stop is called (a newer launch beginning while the effects run).
        on_helper_stop: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
    }

    impl Probe {
        fn new() -> Arc<Probe> {
            let probe = Probe::default();
            probe.kill_answer.store(true, Ordering::SeqCst);
            probe.helper_answer.store(true, Ordering::SeqCst);
            Arc::new(probe)
        }

        fn note(&self, call: impl Into<String>) {
            self.calls.lock().unwrap().push(call.into());
        }

        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl Frontend for Probe {
        fn emit(&self, channel: &str, payload: Value) {
            self.note(format!("frame {channel} {}", payload["status"]));
        }
        fn bus(&self, _event: &str, _payload: Value) {}
    }

    impl SessionDeadline for Probe {
        fn arm(&self, app_id: &str, _effect: Box<dyn Fn() + Send + Sync>) -> Result<(), String> {
            self.note(format!("arm {app_id}"));
            Ok(())
        }
        fn cancel(&self, app_id: &str, reason: CancelReason) -> bool {
            self.note(format!("cancel {app_id} {}", reason.as_str()));
            true
        }
        fn stand_down(&self, app_id: &str) -> bool {
            self.note(format!("stand-down {app_id}"));
            true
        }
    }

    impl BottleControl for Probe {
        fn kill(&self, app_id: &str, facts: &BottleFacts, timeout_ms: u64) -> BoxFuture<bool> {
            self.note(format!("kill {app_id}"));
            *self.kill_facts.lock().unwrap() = Some(facts.clone());
            self.kill_cap.store(timeout_ms, Ordering::SeqCst);
            let answer = self.kill_answer.load(Ordering::SeqCst);
            Box::pin(async move { answer })
        }
        fn stop(&self, _app_id: &str, _facts: &BottleFacts) -> BoxFuture<StopAnswer> {
            Box::pin(async { StopAnswer::Absent })
        }
        fn settle_schedule(&self, _app_id: &str, _bottle: &str) -> bool {
            false
        }
        fn settle_cancel(&self, _app_id: &str) -> BoxFuture<bool> {
            Box::pin(async { true })
        }
    }

    impl HelperControl for Probe {
        fn ensure(&self, app_id: &str, _offline: bool) -> BoxFuture<EnsureAnswer> {
            self.note(format!("helper-ensure {app_id}"));
            Box::pin(async { EnsureAnswer::Rejected("probe-has-no-helper") })
        }
        fn stop(&self, app_id: &str) -> BoxFuture<bool> {
            self.note(format!("helper-stop {app_id}"));
            if let Some(hook) = self.on_helper_stop.lock().unwrap().as_ref() {
                hook();
            }
            let answer = self.helper_answer.load(Ordering::SeqCst);
            Box::pin(async move { answer })
        }
    }

    impl SessionLibrary for Probe {
        fn mark_failed(&self, app_id: &str) -> BoxFuture<()> {
            self.note(format!("mark-failed {app_id}"));
            Box::pin(async {})
        }
        fn set_running(&self, app_id: &str, running: bool) {
            self.note(format!("running {app_id} {running}"));
        }
        fn title(&self, _app_id: &str) -> String {
            "Launch Fixture".to_string()
        }
        fn selection_label(&self, _app_id: &str) -> Option<String> {
            None
        }
        fn clear_selection(&self, app_id: &str) -> BoxFuture<()> {
            self.note(format!("selection-clear {app_id}"));
            Box::pin(async {})
        }
    }

    impl SessionDialogs for Probe {
        fn show(&self, app_id: &str, kind: &str, _t: &str, _b: &str, params: &Map<String, Value>) {
            self.note(format!(
                "dialog {app_id} {kind} {}",
                Value::Object(params.clone())
            ));
        }
    }

    /// A context over `probe` for every port, its tasks on the test's own runtime.
    fn ctx_over(probe: &Arc<Probe>) -> Arc<SessionCtx> {
        Arc::new(
            SessionCtx::new(Shutdown::new())
                .with_frontend(probe.clone())
                .with_deadline(probe.clone())
                .with_bottle(probe.clone())
                .with_helper(probe.clone())
                .with_library(probe.clone())
                .with_dialogs(probe.clone())
                .with_task_handle(Handle::current()),
        )
    }

    /// A session that holds its launch record, as one is when its deadline fires after the wine spawn's setup.
    fn begin(ctx: &SessionCtx, facts: BottleFacts) -> Generation {
        let generation = begin_unheld(ctx, facts);
        assert!(ctx.registry.hold_launch_record("206060", generation));
        generation
    }

    /// A session whose launch has not held its record yet (the deadline fires inside the shared-redist step).
    fn begin_unheld(ctx: &SessionCtx, facts: BottleFacts) -> Generation {
        ctx.registry
            .begin(&ctx.shutdown, "206060", "GameLibSteamBridge-206060", facts)
            .generation
    }

    async fn settle() {
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
    }

    /// What a complete fire does, in the recorded order.
    fn the_recorded_effects() -> Vec<String> {
        [
            "kill 206060",
            "helper-stop 206060",
            "selection-clear 206060",
            "running 206060 false",
            "frame gameStatusUpdate \"done\"",
            "dialog 206060 didnt-start {\"seconds\":180,\"title\":\"Launch Fixture\"}",
        ]
        .map(str::to_string)
        .to_vec()
    }

    #[test]
    fn the_fired_line_names_the_current_selection_else_the_armed_one_else_the_fallback() {
        let current = Some("engine=crossover build=25.0.0 reason=cx-healthy".to_string());
        let armed = Some("engine=wine build=9 reason=armed".to_string());
        assert_eq!(
            fired_label(current.clone(), armed.clone()),
            "engine=crossover build=25.0.0 reason=cx-healthy"
        );
        // 59 UAT G5: the monitor's onStopped cleared the selection first.
        assert_eq!(fired_label(None, armed), "engine=wine build=9 reason=armed");
        assert_eq!(fired_label(None, None), "engine=crossover");
    }

    #[test]
    fn the_dialog_copy_is_the_recorded_english_default() {
        assert!(DIDNT_START_BODY_DEFAULT.contains("{{title}}"));
        assert!(DIDNT_START_BODY_DEFAULT.contains("{{seconds}}"));
    }

    #[tokio::test]
    async fn on_deadline_runs_every_effect_in_the_recorded_order_with_the_records_facts_and_the_15_second_cap(
    ) {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let facts = BottleFacts {
            registered_wineserver_bin: Some("/engine/bin/wineserver".to_string()),
            ..BottleFacts::default()
        };
        let generation = begin(&ctx, facts.clone());
        on_deadline(&ctx, "206060", generation, None).await;
        assert_eq!(probe.calls(), the_recorded_effects());
        assert_eq!(probe.kill_cap.load(Ordering::SeqCst), 15_000);
        assert_eq!(*probe.kill_facts.lock().unwrap(), Some(facts));
        assert!(!ctx.registry.has_live(), "the record is cleared");
    }

    #[tokio::test]
    async fn a_deadline_that_fires_before_the_launch_held_its_record_clears_no_flag() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin_unheld(&ctx, BottleFacts::default());
        on_deadline(&ctx, "206060", generation, None).await;
        let mut expected = the_recorded_effects();
        expected.retain(|call| call != "running 206060 false");
        assert_eq!(
            probe.calls(),
            expected,
            "the kill, the helper stop, the selection clear, the frame and the dialog: no flag was ever set"
        );
        assert!(!ctx.registry.has_live(), "the record is cleared");
    }

    #[tokio::test]
    async fn a_failed_kill_and_a_failed_helper_stop_do_not_stop_the_effects_that_follow() {
        let probe = Probe::new();
        probe.kill_answer.store(false, Ordering::SeqCst);
        probe.helper_answer.store(false, Ordering::SeqCst);
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        on_deadline(&ctx, "206060", generation, None).await;
        assert_eq!(probe.calls(), the_recorded_effects());
    }

    #[tokio::test]
    async fn on_deadline_with_a_cancelled_shutdown_token_makes_no_port_call() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        // The exit drain cancels the token; the session's own registrant is what it names.
        assert_eq!(
            ctx.shutdown.drain(Duration::ZERO),
            vec!["steambridge-session"]
        );
        on_deadline(&ctx, "206060", generation, None).await;
        assert_eq!(probe.calls(), Vec::<String>::new());
        assert!(
            ctx.registry.is_current("206060", generation),
            "a quit leaves the record to the exit drain"
        );
    }

    #[tokio::test]
    async fn the_quit_beginning_between_two_effects_stops_the_ones_after_it() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        let during = ctx.clone();
        *probe.on_helper_stop.lock().unwrap() = Some(Box::new(move || {
            during.shutdown.drain(Duration::ZERO);
        }));
        on_deadline(&ctx, "206060", generation, None).await;
        assert_eq!(
            probe.calls(),
            vec!["kill 206060".to_string(), "helper-stop 206060".to_string()],
            "nothing after the quit began: no selection clear, no frame, no dialog"
        );
    }

    #[tokio::test]
    async fn on_deadline_for_a_superseded_generation_makes_no_port_call() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let first = begin(&ctx, BottleFacts::default());
        let second = begin(&ctx, BottleFacts::default());
        assert_ne!(first, second);
        on_deadline(&ctx, "206060", first, None).await;
        assert_eq!(probe.calls(), Vec::<String>::new());
        assert!(
            ctx.registry.is_current("206060", second),
            "the newer launch's record stands"
        );
    }

    #[tokio::test]
    async fn a_newer_launch_that_began_while_the_effects_ran_keeps_its_selection_flag_and_frame() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        let during = ctx.clone();
        *probe.on_helper_stop.lock().unwrap() = Some(Box::new(move || {
            during.registry.begin(
                &during.shutdown,
                "206060",
                "GameLibSteamBridge-206060",
                BottleFacts::default(),
            );
        }));
        on_deadline(&ctx, "206060", generation, None).await;
        assert_eq!(
            probe.calls(),
            vec!["kill 206060".to_string(), "helper-stop 206060".to_string()]
        );
        assert!(ctx.registry.has_live(), "the newer record is not cleared");
    }

    #[tokio::test]
    async fn a_record_already_cleared_still_stops_the_bottle_and_shows_the_dialog_but_clears_no_flag(
    ) {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        // The monitor's onStopped came first (59 UAT G5).
        assert!(end_record(&ctx, "206060", generation).await);
        probe.calls.lock().unwrap().clear();
        on_deadline(
            &ctx,
            "206060",
            generation,
            Some("engine=crossover".to_string()),
        )
        .await;
        let mut expected = the_recorded_effects();
        expected.remove(3); // the flag was cleared with the record, once
        assert_eq!(probe.calls(), expected);
    }

    #[tokio::test]
    async fn the_deadline_effect_hands_its_work_to_the_session_runtime_and_returns() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        let effect = deadline_effect(&ctx, "206060", generation, None);
        effect();
        assert_eq!(
            probe.calls(),
            Vec::<String>::new(),
            "the effect itself ran no port call: the work is the runtime's"
        );
        settle().await;
        assert_eq!(probe.calls(), the_recorded_effects());
        // The task's own registrant went with it; the record was cleared by the effects, so nothing is held.
        assert!(ctx.shutdown.drain(Duration::ZERO).is_empty());
    }

    #[tokio::test]
    async fn a_deadline_effect_run_after_the_quit_began_spawns_nothing_and_holds_nothing() {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let generation = begin(&ctx, BottleFacts::default());
        let effect = deadline_effect(&ctx, "206060", generation, None);
        ctx.shutdown.drain(Duration::ZERO);
        effect();
        settle().await;
        assert_eq!(probe.calls(), Vec::<String>::new());
        // Only the record's own registrant is left, as before.
        assert_eq!(
            ctx.shutdown.drain(Duration::ZERO),
            vec!["steambridge-session"]
        );
    }

    #[tokio::test]
    async fn a_second_cancel_of_one_deadline_and_a_cancel_of_another_generation_make_no_engine_call(
    ) {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let first = begin(&ctx, BottleFacts::default());
        assert!(arm_deadline(&ctx, "206060", first).is_ok());
        assert!(cancel_deadline(
            &ctx,
            "206060",
            first,
            CancelReason::LauncherExited
        ));
        assert!(!cancel_deadline(
            &ctx,
            "206060",
            first,
            CancelReason::FirstMatch
        ));
        // A newer launch arms its own deadline: the older session's late cancel is not its to make.
        let second = begin(&ctx, BottleFacts::default());
        assert!(arm_deadline(&ctx, "206060", second).is_ok());
        assert!(!cancel_deadline(
            &ctx,
            "206060",
            first,
            CancelReason::LaunchError
        ));
        assert_eq!(
            probe.calls(),
            vec![
                "arm 206060".to_string(),
                "cancel 206060 launcher-exited".to_string(),
                "arm 206060".to_string(),
            ]
        );
        assert!(stand_down_without_monitor(&ctx, "206060", second));
        assert!(!stand_down_without_monitor(&ctx, "206060", second));
        assert_eq!(
            probe.calls().last().map(String::as_str),
            Some("stand-down 206060")
        );
    }

    #[tokio::test]
    async fn arming_a_session_that_is_not_current_is_refused_and_a_refused_arm_leaves_nothing_armed(
    ) {
        let probe = Probe::new();
        let ctx = ctx_over(&probe);
        let first = begin(&ctx, BottleFacts::default());
        let _second = begin(&ctx, BottleFacts::default());
        assert_eq!(
            arm_deadline(&ctx, "206060", first),
            Err("session-not-current".to_string())
        );
        assert_eq!(probe.calls(), Vec::<String>::new());
        // The engine refusing (no port filled) leaves the flag clear, so a later cancel makes no call.
        let bare = Arc::new(SessionCtx::new(Shutdown::new()));
        let generation = begin(&bare, BottleFacts::default());
        assert_eq!(
            arm_deadline(&bare, "206060", generation),
            Err("no-deadline-port".to_string())
        );
        assert!(!cancel_deadline(
            &bare,
            "206060",
            generation,
            CancelReason::FirstMatch
        ));
    }
}
