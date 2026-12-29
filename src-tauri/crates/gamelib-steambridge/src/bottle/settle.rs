//! The exit settle of a bridged game's per-game bottle (96.1-05, D-05): the Rust port of `bridgeBottleSettle.ts`.
//!
//! When a bridged game exits on its own, nothing in GameLib looks at the bottle again: Wine is trusted to shut its
//! session down (about 3 to 4 s after the last user process). When it does not (the HID-hosting `winedevice.exe` of the
//! session outlived its wineserver and stayed for days), the survivor is an orphan that ignores SIGTERM and that Mac
//! Steam still tracks as the game, so the Mac keeps announcing "playing". This waits past Wine's own shutdown
//! ([`SETTLE_DELAY_MS`]), then reaps what is left of the bottle in `IdleOnly` scope: nothing is touched while any member
//! is not Wine plumbing, so it can never end a program somebody is using (T-96.1-13). The scope is not a parameter.
//!
//! Only a game's own per-game bottle is ever settled (`GameLibSteamBridge-<appId>`, one game per bottle). A relaunch of
//! the same app id calls [`cancel`] first: it clears the pending settle and waits, bounded, for one already running, so a
//! settle can never end the services of the session it raced.
//!
//! # The Rust shutdown contract (T-96.1-14)
//!
//! - A pending settle holds no `Registrant`, and never fires once shutdown has begun.
//! - A running reap holds one `steambridge-bottle-settle` Registrant for exactly its own duration, bounded by the
//!   reap's grace (`DEFAULT_GRACE_MS` 2 s, inside the 3.5 s drain budget).
//! - Nothing exists until the first [`schedule`]: the timer's runtime and driver are built then. At boot that is only when
//!   [`schedule_boot_sweep`] finds a per-game bottle.
//!
//! # The boot sweep
//!
//! A crash or a Force Quit of GameLib leaves a bridged game running, by design (96.2 D-07 as amended 2026-12-29: the player
//! can still save), and with it a bottle no session looks after. [`schedule_boot_sweep`] settles every per-game bottle once
//! at the next start: what is only Wine plumbing is ended, and a bottle whose game is still open is left alone.
//!
//! # Timers
//!
//! The delay is a [`SettleTimer`] so a test can run it on virtual time. Callbacks due at the same instant fire in the
//! order they were scheduled, on every timer: [`RuntimeSettleTimer`] holds one ordered queue (deadline, then schedule
//! order) behind one driver task instead of one sleeping task per settle, because tasks that wake together have no
//! order of their own. This fixes a TypeScript quirk (`setTimeout` ties fire in an unspecified order across apps).
//!
//! Secret hygiene (T-28-04): a line carries the app id and a count of milliseconds, never a path.

use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::task::Poll;
use std::time::{Duration, Instant};

use gamelib_core::shutdown::Shutdown;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use super::reap::{reap, ReapScope};
use super::BottleCtx;
use crate::helper::runtime::runtime;
use gamelib_steaminstall::bridge_facts::{
    bottle_dir, bridge_bottle_name_for, DEFAULT_BRIDGE_BOTTLE_NAME,
};

/// Past Wine's own orderly shutdown (measured 3 to 4 s after the last user process, CrossOver 26.3).
pub const SETTLE_DELAY_MS: u64 = 6_000;

/// The longest [`cancel`] waits for a running settle reap: `MAX_GRACE_MS` of the engine's reap, the longest one may
/// run. An overrun is one warn line and `cancel` returns.
pub const SETTLE_CANCEL_WAIT_MS: u64 = 10_000;

/// The shutdown registrant a running settle reap holds.
const REGISTRANT: &str = "steambridge-bottle-settle";

/// A scheduled callback that can be called off.
pub trait TimerHandle: Send + Sync {
    /// Calls the callback off. A no-op once it has fired or was already cancelled. Never blocks on the callback.
    fn cancel(&self);

    /// Whether the callback is queued and will run when due. `false` for a handle whose callback never will (the
    /// timer could not start, or shutdown had begun): [`schedule`] then answers `false` and keeps nothing pending.
    fn armed(&self) -> bool {
        true
    }
}

/// Runs a callback once, after a delay.
///
/// The callback never runs inside [`SettleTimer::after`]: the caller holds its registry lock across the call.
pub trait SettleTimer: Send + Sync + 'static {
    /// Schedules `fire` to run `delay_ms` from now. Callbacks due at the same instant run in the order scheduled.
    fn after(&self, delay_ms: u64, fire: Box<dyn FnOnce() + Send>) -> Box<dyn TimerHandle>;
}

/// The pending and running settles of one [`BottleCtx`], by app id. Shared by every clone of the context.
#[derive(Default)]
pub(super) struct Settles {
    state: Mutex<SettleState>,
    /// Signalled whenever a running reap ends.
    ended: Condvar,
}

#[derive(Default)]
struct SettleState {
    next_generation: u64,
    pending: HashMap<String, Pending>,
    /// Reaps running now, by app id. More than one for an app only when a reschedule raced a running reap.
    running: HashMap<String, usize>,
}

struct Pending {
    generation: u64,
    handle: Box<dyn TimerHandle>,
}

impl Settles {
    fn lock(&self) -> MutexGuard<'_, SettleState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// A running reap's entry in the registry: leaving it, also by a panic, wakes a waiting [`cancel`].
struct RunningReap {
    settles: Arc<Settles>,
    app_id: String,
}

impl Drop for RunningReap {
    fn drop(&mut self) {
        let mut state = self.settles.lock();
        if let Some(count) = state.running.get_mut(&self.app_id) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                state.running.remove(&self.app_id);
            }
        }
        drop(state);
        self.settles.ended.notify_all();
    }
}

/// The app id as a log line may carry it: digits only, else a fixed word.
fn logged_id(app_id: &str) -> &str {
    if bridge_bottle_name_for(app_id).is_some() {
        app_id
    } else {
        "unknown"
    }
}

/// Schedules the settle for `app_id`'s bottle after `delay_ms` (`None`: [`SETTLE_DELAY_MS`]).
///
/// `false`, and nothing scheduled, unless `bottle_name` is exactly this app id's per-game bottle (T-96.1-13). A settle
/// already pending for the app id is replaced (and is gone even when this one is not armed). The fire reaps the bottle
/// `IdleOnly`, holds a `steambridge-bottle-settle` Registrant for the reap only, and does nothing once shutdown has
/// begun. `false` too when the timer is inert (shutdown has begun, or its runtime could not be built): nothing will
/// fire. Never fails.
pub fn schedule(ctx: &BottleCtx, app_id: &str, bottle_name: &str, delay_ms: Option<u64>) -> bool {
    if bridge_bottle_name_for(app_id).as_deref() != Some(bottle_name) {
        return false;
    }
    let settles = ctx.settles.clone();
    let mut state = settles.lock();
    if let Some(earlier) = state.pending.remove(app_id) {
        earlier.handle.cancel();
    }
    let generation = state.next_generation;
    state.next_generation += 1;
    let fire = fire_closure(ctx, app_id, bottle_name, generation);
    let handle = ctx
        .settle_timer
        .after(delay_ms.unwrap_or(SETTLE_DELAY_MS), fire);
    if !handle.armed() {
        return false;
    }
    state
        .pending
        .insert(app_id.to_string(), Pending { generation, handle });
    true
}

/// The app ids of the per-game bottles on disk under `user_home`, in numeric order. Only a directory named exactly
/// `GameLibSteamBridge-<digits>` counts, never a link. A Bottles directory that is missing or unreadable holds none.
pub(crate) fn per_game_bottles(user_home: &Path) -> Vec<String> {
    let prefix = format!("{DEFAULT_BRIDGE_BOTTLE_NAME}-");
    // The empty name is the Bottles directory itself.
    let Ok(entries) = std::fs::read_dir(bottle_dir(user_home, "")) else {
        return Vec::new();
    };
    let mut ids: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let id = name.strip_prefix(&prefix)?;
            (bridge_bottle_name_for(id)? == name).then(|| id.to_string())
        })
        .collect();
    ids.sort_by(|a, b| (a.len(), a).cmp(&(b.len(), b)));
    ids
}

/// Settles every per-game bottle on disk at once: what a GameLib that crashed or was force-quit left behind (96.2 D-07 as
/// amended). Each is an ordinary settle without the delay, so it is `IdleOnly` (a game still open keeps its whole bottle),
/// a launch of the app id calls it off or waits for it ([`cancel`]), and an exit drops the ones not yet run.
///
/// Call it once at boot, before anything can launch a game: a sweep scheduled after a launch's [`cancel`] could end the
/// services of the bottle that launch is starting. It lists one directory and queues; the reaps run one after another on
/// the settle's own thread. Answers how many were scheduled.
pub fn schedule_boot_sweep(ctx: &BottleCtx) -> usize {
    per_game_bottles(&ctx.user_home)
        .into_iter()
        .filter(|id| {
            bridge_bottle_name_for(id).is_some_and(|name| schedule(ctx, id, &name, Some(0)))
        })
        .count()
}

/// What a due settle does.
fn fire_closure(
    ctx: &BottleCtx,
    app_id: &str,
    bottle_name: &str,
    generation: u64,
) -> Box<dyn FnOnce() + Send> {
    let engine = ctx.engine.clone();
    let shutdown = ctx.shutdown.clone();
    let settles = ctx.settles.clone();
    let app_id = app_id.to_string();
    let bottle_name = bottle_name.to_string();
    Box::new(move || {
        // Claim: only the settle still pending for the app id under this generation runs (a replaced or cancelled
        // one whose callback was already on its way does not), and never after shutdown began.
        let _running = {
            let mut state = settles.lock();
            if state.pending.get(&app_id).map(|p| p.generation) != Some(generation) {
                return;
            }
            state.pending.remove(&app_id);
            if shutdown.token().is_cancelled() {
                return;
            }
            *state.running.entry(app_id.clone()).or_default() += 1;
            RunningReap {
                settles: settles.clone(),
                app_id: app_id.clone(),
            }
        };
        // Register first and check the token second: a drain that began in between is then either seen here or
        // waits for this Registrant.
        let _registrant = shutdown.register(REGISTRANT);
        if shutdown.token().is_cancelled() {
            return;
        }
        reap(engine.as_ref(), &bottle_name, ReapScope::IdleOnly, None);
    })
}

/// Cancels the pending settle for `app_id` and waits for one already running, at most [`SETTLE_CANCEL_WAIT_MS`]. Call it
/// before a launch of the same app id touches the bottle. `true` when nothing is left running at return; `false`
/// after one warn line when a reap overran the wait. Nothing pending is `true` and touches nothing. Blocks: call it from
/// a blocking context.
pub fn cancel(ctx: &BottleCtx, app_id: &str) -> bool {
    cancel_within(ctx, app_id, Duration::from_millis(SETTLE_CANCEL_WAIT_MS))
}

fn cancel_within(ctx: &BottleCtx, app_id: &str, wait: Duration) -> bool {
    let settles = &ctx.settles;
    let mut state = settles.lock();
    if let Some(pending) = state.pending.remove(app_id) {
        pending.handle.cancel();
    }
    let deadline = Instant::now() + wait;
    while state.running.get(app_id).copied().unwrap_or(0) > 0 {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            log::warn!(
                "Steam {}: a bottle settle reap is still running, not waiting any longer",
                logged_id(app_id)
            );
            return false;
        }
        state = settles
            .ended
            .wait_timeout(state, left)
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
    true
}

/// A handle whose callback never runs (no runtime, or shutdown already began).
struct Inert;

impl TimerHandle for Inert {
    fn cancel(&self) {}

    fn armed(&self) -> bool {
        false
    }
}

type Fire = Box<dyn FnOnce() + Send>;

/// The callbacks waiting on the runtime timer, ordered by (deadline, schedule order).
#[derive(Default)]
struct WheelQueue {
    next_seq: u64,
    due: BTreeMap<(Instant, u64), Fire>,
}

struct Wheel {
    queue: Mutex<WheelQueue>,
    /// Woken when a callback is queued.
    wake: Notify,
    /// Whether the driver task was spawned.
    driver: AtomicBool,
}

impl Wheel {
    fn lock(&self) -> MutexGuard<'_, WheelQueue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn next_deadline(&self) -> Option<Instant> {
        self.lock().due.keys().next().map(|(at, _)| *at)
    }

    /// Every callback due at `now`, in (deadline, schedule) order.
    fn take_due(&self, now: Instant) -> Vec<Fire> {
        let mut queue = self.lock();
        let mut due = Vec::new();
        while let Some(entry) = queue.due.first_entry() {
            if entry.key().0 > now {
                break;
            }
            due.push(entry.remove());
        }
        due
    }

    fn clear(&self) {
        self.lock().due.clear();
    }
}

struct WheelHandle {
    wheel: Arc<Wheel>,
    key: (Instant, u64),
}

impl TimerHandle for WheelHandle {
    fn cancel(&self) {
        self.wheel.lock().due.remove(&self.key);
    }
}

/// Resolves `true` when `cancel` is cancelled, `false` when `wake` is notified.
async fn wake_or_cancel(wake: &Notify, cancel: &CancellationToken) -> bool {
    let mut cancelled = std::pin::pin!(cancel.cancelled());
    let mut woken = std::pin::pin!(wake.notified());
    std::future::poll_fn(|cx| {
        if cancelled.as_mut().poll(cx).is_ready() {
            return Poll::Ready(true);
        }
        if woken.as_mut().poll(cx).is_ready() {
            return Poll::Ready(false);
        }
        Poll::Pending
    })
    .await
}

/// Runs a due batch, in order, on a plain OS thread of its own.
///
/// Not on `tokio::task::spawn_blocking`: a blocking-pool thread has the runtime entered, and the production engine's
/// `gamelib_engine::dispatch_sync` answers `wrong-thread` there, so the reap could never run (96.1 CR-01). The thread
/// lives for the batch only (each reap is bounded by its grace) and holds no Registrant itself: every callback takes
/// its own for its reap. A thread that cannot start drops the batch with one warn line, best-effort like the settle.
fn fire_batch(due: Vec<Fire>) {
    let spawned = std::thread::Builder::new()
        .name("steambridge-bottle-settle".to_string())
        .spawn(move || {
            for fire in due {
                fire();
            }
        });
    if spawned.is_err() {
        log::warn!("Steam: the bottle settle thread could not start, so a settle did not run");
    }
}

/// The one driver task: sleeps to the earliest deadline, hands every due callback to one plain thread in order
/// ([`fire_batch`]), and ends (dropping what is still queued) when shutdown begins. It holds no Registrant.
async fn drive(wheel: Arc<Wheel>, cancel: CancellationToken) {
    loop {
        let next = wheel.next_deadline();
        let woken = wake_or_cancel(&wheel.wake, &cancel);
        let cancelled = match next {
            Some(deadline) => match tokio::time::timeout_at(deadline.into(), woken).await {
                Err(_) => {
                    let due = wheel.take_due(Instant::now());
                    if !due.is_empty() {
                        fire_batch(due);
                    }
                    false
                }
                Ok(cancelled) => cancelled,
            },
            None => woken.await,
        };
        if cancelled {
            wheel.clear();
            return;
        }
    }
}

/// The production timer: the crate's runtime ([`runtime`]), built on the first [`SettleTimer::after`] and never at boot.
///
/// A callback runs on a plain OS thread, outside the runtime (a reap is a blocking engine call that must not see one). A runtime that cannot be built logs one warn
/// line and the settle does not run: best-effort, as the TypeScript settle was. Once shutdown has begun no callback is
/// queued and the queued ones are dropped.
pub struct RuntimeSettleTimer {
    shutdown: Shutdown,
    wheel: Arc<Wheel>,
}

impl RuntimeSettleTimer {
    pub fn new(shutdown: Shutdown) -> RuntimeSettleTimer {
        RuntimeSettleTimer {
            shutdown,
            wheel: Arc::new(Wheel {
                queue: Mutex::new(WheelQueue::default()),
                wake: Notify::new(),
                driver: AtomicBool::new(false),
            }),
        }
    }

    /// [`SettleTimer::after`] with the deadline named: how a test holds the same-instant order to the runtime.
    fn after_at(&self, deadline: Instant, fire: Fire) -> Box<dyn TimerHandle> {
        if self.shutdown.token().is_cancelled() {
            return Box::new(Inert);
        }
        let Ok(runtime) = runtime() else {
            log::warn!("Steam: the bottle settle timer could not start, so no settle will run");
            return Box::new(Inert);
        };
        let key = {
            let mut queue = self.wheel.lock();
            let key = (deadline, queue.next_seq);
            queue.next_seq += 1;
            queue.due.insert(key, fire);
            key
        };
        if !self.wheel.driver.swap(true, Ordering::SeqCst) {
            runtime.spawn(drive(self.wheel.clone(), self.shutdown.token()));
        }
        self.wheel.wake.notify_one();
        Box::new(WheelHandle {
            wheel: self.wheel.clone(),
            key,
        })
    }
}

impl SettleTimer for RuntimeSettleTimer {
    fn after(&self, delay_ms: u64, fire: Fire) -> Box<dyn TimerHandle> {
        self.after_at(Instant::now() + Duration::from_millis(delay_ms), fire)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc;

    use serde_json::{json, Value};

    use super::*;
    use crate::ports::BridgeEngine;

    const BOTTLE: &str = "GameLibSteamBridge-206060";
    const OTHER: &str = "GameLibSteamBridge-1284190";

    /// Records every call; a reap can be held until released.
    struct Engine {
        calls: Mutex<Vec<Value>>,
        entered: Mutex<Option<mpsc::Sender<()>>>,
        release: Mutex<Option<mpsc::Receiver<()>>>,
    }

    impl Engine {
        fn plain() -> Arc<Engine> {
            Arc::new(Engine {
                calls: Mutex::new(Vec::new()),
                entered: Mutex::new(None),
                release: Mutex::new(None),
            })
        }

        /// An engine whose reap announces itself on `entered` and then waits for `release`.
        fn held() -> (Arc<Engine>, mpsc::Receiver<()>, mpsc::Sender<()>) {
            let (entered_tx, entered_rx) = mpsc::channel();
            let (release_tx, release_rx) = mpsc::channel();
            let engine = Engine::plain();
            *engine.entered.lock().unwrap() = Some(entered_tx);
            *engine.release.lock().unwrap() = Some(release_rx);
            (engine, entered_rx, release_tx)
        }

        fn calls(&self) -> Vec<Value> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl BridgeEngine for Engine {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            assert_eq!(op, "engine_bottle_reap_survivors");
            self.calls.lock().unwrap().push(args);
            if let Some(entered) = self.entered.lock().unwrap().as_ref() {
                let _ = entered.send(());
            }
            if let Some(release) = self.release.lock().unwrap().as_ref() {
                let _ = release.recv_timeout(Duration::from_secs(20));
            }
            Ok(json!({ "found": [], "terminated": 0, "killed": 0, "kept": [] }))
        }
    }

    /// Holds every scheduled callback until the test runs them: a timer with no clock.
    type Slot = Arc<Mutex<Option<Fire>>>;

    #[derive(Default)]
    struct Manual {
        scheduled: Mutex<Vec<(u64, Slot)>>,
    }

    struct ManualHandle(Slot);

    impl TimerHandle for ManualHandle {
        fn cancel(&self) {
            self.0.lock().unwrap().take();
        }
    }

    impl SettleTimer for Manual {
        fn after(&self, delay_ms: u64, fire: Fire) -> Box<dyn TimerHandle> {
            let slot = Arc::new(Mutex::new(Some(fire)));
            self.scheduled
                .lock()
                .unwrap()
                .push((delay_ms, slot.clone()));
            Box::new(ManualHandle(slot))
        }
    }

    impl Manual {
        /// Runs every callback still held, in the order scheduled.
        fn run_all(&self) {
            let slots: Vec<_> = self.scheduled.lock().unwrap().drain(..).collect();
            for (_, slot) in slots {
                let fire = slot.lock().unwrap().take();
                if let Some(fire) = fire {
                    fire();
                }
            }
        }

        fn delays(&self) -> Vec<u64> {
            self.scheduled
                .lock()
                .unwrap()
                .iter()
                .map(|(d, _)| *d)
                .collect()
        }
    }

    fn ctx_with(engine: Arc<Engine>, timer: Arc<dyn SettleTimer>, shutdown: Shutdown) -> BottleCtx {
        BottleCtx::new(engine, PathBuf::from("/fake-home"), shutdown).with_settle_timer(timer)
    }

    #[test]
    fn a_settle_for_any_other_bottle_is_refused_and_schedules_nothing() {
        let timer = Arc::new(Manual::default());
        let ctx = ctx_with(Engine::plain(), timer.clone(), Shutdown::new());
        assert!(!schedule(&ctx, "206060", OTHER, None));
        assert!(!schedule(&ctx, "206060", "GameLibSteam", None));
        assert!(!schedule(&ctx, "20x", "GameLibSteamBridge-20x", None));
        assert!(!schedule(&ctx, "2060", BOTTLE, None));
        assert!(timer.delays().is_empty());
    }

    #[test]
    fn the_default_delay_is_six_seconds_and_a_given_one_is_kept() {
        let timer = Arc::new(Manual::default());
        let ctx = ctx_with(Engine::plain(), timer.clone(), Shutdown::new());
        assert!(schedule(&ctx, "206060", BOTTLE, None));
        assert!(schedule(&ctx, "1284190", OTHER, Some(50)));
        assert_eq!(timer.delays(), vec![SETTLE_DELAY_MS, 50]);
        assert_eq!(SETTLE_DELAY_MS, 6_000);
    }

    #[test]
    fn a_fired_settle_reaps_its_own_bottle_idle_only() {
        let engine = Engine::plain();
        let timer = Arc::new(Manual::default());
        let ctx = ctx_with(engine.clone(), timer.clone(), Shutdown::new());
        schedule(&ctx, "206060", BOTTLE, None);
        timer.run_all();
        assert_eq!(
            engine.calls(),
            vec![json!({ "bottleName": BOTTLE, "scope": "idle-only" })]
        );
    }

    #[test]
    fn a_second_schedule_for_the_same_app_replaces_the_pending_one() {
        let engine = Engine::plain();
        let timer = Arc::new(Manual::default());
        let ctx = ctx_with(engine.clone(), timer.clone(), Shutdown::new());
        schedule(&ctx, "206060", BOTTLE, None);
        schedule(&ctx, "206060", BOTTLE, None);
        timer.run_all();
        assert_eq!(engine.calls().len(), 1, "one reap, not two");
    }

    #[test]
    fn a_replaced_settles_callback_already_on_its_way_does_not_run() {
        // The timer's own cancel can lose a race with the callback: the generation holds the line.
        struct Uncancellable(Mutex<Vec<Fire>>);
        struct Nothing;
        impl TimerHandle for Nothing {
            fn cancel(&self) {}
        }
        impl SettleTimer for Uncancellable {
            fn after(&self, _: u64, fire: Fire) -> Box<dyn TimerHandle> {
                self.0.lock().unwrap().push(fire);
                Box::new(Nothing)
            }
        }
        let engine = Engine::plain();
        let timer = Arc::new(Uncancellable(Mutex::new(Vec::new())));
        let ctx = ctx_with(engine.clone(), timer.clone(), Shutdown::new());
        schedule(&ctx, "206060", BOTTLE, None);
        schedule(&ctx, "206060", BOTTLE, None);
        let fires: Vec<Fire> = timer.0.lock().unwrap().drain(..).collect();
        for fire in fires {
            fire();
        }
        assert_eq!(
            engine.calls().len(),
            1,
            "only the settle still pending runs"
        );
    }

    #[test]
    fn two_apps_each_fire_and_neither_cancels_the_other() {
        let engine = Engine::plain();
        let timer = Arc::new(Manual::default());
        let ctx = ctx_with(engine.clone(), timer.clone(), Shutdown::new());
        schedule(&ctx, "206060", BOTTLE, None);
        schedule(&ctx, "1284190", OTHER, None);
        assert!(cancel(&ctx, "206060"));
        timer.run_all();
        let calls = engine.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0]["bottleName"], json!(OTHER));
    }

    #[test]
    fn cancel_with_nothing_pending_answers_and_touches_nothing() {
        let engine = Engine::plain();
        let timer = Arc::new(Manual::default());
        let ctx = ctx_with(engine.clone(), timer.clone(), Shutdown::new());
        assert!(cancel(&ctx, "206060"));
        assert!(timer.delays().is_empty() && engine.calls().is_empty());
    }

    #[test]
    fn cancel_calls_off_a_pending_settle() {
        let engine = Engine::plain();
        let timer = Arc::new(Manual::default());
        let ctx = ctx_with(engine.clone(), timer.clone(), Shutdown::new());
        schedule(&ctx, "206060", BOTTLE, None);
        assert!(cancel(&ctx, "206060"));
        timer.run_all();
        assert!(engine.calls().is_empty());
    }

    #[test]
    fn cancel_returns_only_after_a_running_reap_ended() {
        let (engine, entered, release) = Engine::held();
        let timer = Arc::new(Manual::default());
        let ctx = ctx_with(engine.clone(), timer.clone(), Shutdown::new());
        schedule(&ctx, "206060", BOTTLE, None);
        let firing = {
            let timer = timer.clone();
            std::thread::spawn(move || timer.run_all())
        };
        entered
            .recv_timeout(Duration::from_secs(5))
            .expect("the reap started");

        let cancelled = Arc::new(AtomicBool::new(false));
        let waiting = {
            let (ctx, cancelled) = (ctx.clone(), cancelled.clone());
            std::thread::spawn(move || {
                let answer = cancel(&ctx, "206060");
                cancelled.store(true, Ordering::SeqCst);
                answer
            })
        };
        std::thread::sleep(Duration::from_millis(150));
        assert!(
            !cancelled.load(Ordering::SeqCst),
            "cancel must wait for the running reap"
        );
        release.send(()).unwrap();
        assert!(waiting.join().unwrap(), "the reap ended inside the wait");
        firing.join().unwrap();
    }

    #[test]
    fn cancel_gives_up_after_the_wait_and_says_so() {
        let (engine, entered, release) = Engine::held();
        let timer = Arc::new(Manual::default());
        let ctx = ctx_with(engine.clone(), timer.clone(), Shutdown::new());
        schedule(&ctx, "206060", BOTTLE, None);
        let firing = {
            let timer = timer.clone();
            std::thread::spawn(move || timer.run_all())
        };
        entered
            .recv_timeout(Duration::from_secs(5))
            .expect("the reap started");
        let started = Instant::now();
        assert!(!cancel_within(&ctx, "206060", Duration::from_millis(80)));
        assert!(started.elapsed() >= Duration::from_millis(80));
        release.send(()).unwrap();
        firing.join().unwrap();
        assert!(cancel(&ctx, "206060"), "nothing is left running now");
        assert_eq!(SETTLE_CANCEL_WAIT_MS, 10_000);
    }

    #[test]
    fn a_pending_settle_holds_no_registrant_and_a_running_one_holds_exactly_one() {
        let (engine, entered, release) = Engine::held();
        let timer = Arc::new(Manual::default());
        let shutdown = Shutdown::new();
        let ctx = ctx_with(engine.clone(), timer.clone(), shutdown.clone());
        schedule(&ctx, "206060", BOTTLE, None);

        // Pending: a drain finds nothing held. (It also cancels the token, so measure with a second shutdown.)
        let probe = Shutdown::new();
        let pending_ctx = ctx_with(Engine::plain(), Arc::new(Manual::default()), probe.clone());
        schedule(&pending_ctx, "206060", BOTTLE, None);
        assert!(probe.drain(Duration::from_millis(1)).is_empty());

        let firing = {
            let timer = timer.clone();
            std::thread::spawn(move || timer.run_all())
        };
        entered
            .recv_timeout(Duration::from_secs(5))
            .expect("the reap started");
        // Running: the drain (the token was not yet cancelled when the reap began) sees the one Registrant.
        let held = shutdown.drain(Duration::from_millis(30));
        assert_eq!(held, vec![REGISTRANT]);
        release.send(()).unwrap();
        firing.join().unwrap();
        assert!(
            shutdown.drain(Duration::from_millis(1)).is_empty(),
            "released once the reap ended"
        );
    }

    #[test]
    fn a_settle_due_after_shutdown_began_never_runs_and_takes_no_registrant() {
        let engine = Engine::plain();
        let timer = Arc::new(Manual::default());
        let shutdown = Shutdown::new();
        let ctx = ctx_with(engine.clone(), timer.clone(), shutdown.clone());
        schedule(&ctx, "206060", BOTTLE, None);
        assert!(shutdown.drain(Duration::from_millis(1)).is_empty());
        timer.run_all();
        assert!(engine.calls().is_empty());
        assert!(shutdown.drain(Duration::from_millis(1)).is_empty());
    }

    /// A home whose Bottles directory holds a directory for each of `names`.
    fn home_with_bottles(names: &[&str]) -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        for name in names {
            std::fs::create_dir_all(bottle_dir(home.path(), name)).unwrap();
        }
        home
    }

    #[test]
    fn the_boot_sweep_settles_every_per_game_bottle_idle_only_and_no_other() {
        let home = home_with_bottles(&[
            OTHER,
            BOTTLE,
            "GameLibSteam",
            "GameLibSteamBridge",
            "GameLibSteamBridge-",
            "GameLibSteamBridge-20x",
            "GameLibSteamBridge-206060 copy",
            "My Bottle",
        ]);
        std::fs::write(bottle_dir(home.path(), "GameLibSteamBridge-7"), "a file").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            bottle_dir(home.path(), "My Bottle"),
            bottle_dir(home.path(), "GameLibSteamBridge-8"),
        )
        .unwrap();
        let engine = Engine::plain();
        let timer = Arc::new(Manual::default());
        let ctx = BottleCtx::new(engine.clone(), home.path().to_path_buf(), Shutdown::new())
            .with_settle_timer(timer.clone());
        assert_eq!(schedule_boot_sweep(&ctx), 2);
        assert_eq!(timer.delays(), vec![0, 0]);
        timer.run_all();
        assert_eq!(
            engine.calls(),
            vec![
                json!({ "bottleName": BOTTLE, "scope": "idle-only" }),
                json!({ "bottleName": OTHER, "scope": "idle-only" }),
            ]
        );
    }

    #[test]
    fn a_launch_calls_its_own_bottles_boot_sweep_off() {
        let home = home_with_bottles(&[BOTTLE, OTHER]);
        let engine = Engine::plain();
        let timer = Arc::new(Manual::default());
        let ctx = BottleCtx::new(engine.clone(), home.path().to_path_buf(), Shutdown::new())
            .with_settle_timer(timer.clone());
        assert_eq!(schedule_boot_sweep(&ctx), 2);
        assert!(cancel(&ctx, "206060"));
        timer.run_all();
        let calls = engine.calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0]["bottleName"], json!(OTHER));
    }

    #[test]
    fn the_boot_sweep_without_a_bottles_directory_schedules_nothing() {
        let home = tempfile::tempdir().unwrap();
        let timer = Arc::new(Manual::default());
        let ctx = BottleCtx::new(Engine::plain(), home.path().to_path_buf(), Shutdown::new())
            .with_settle_timer(timer.clone());
        assert_eq!(schedule_boot_sweep(&ctx), 0);
        assert!(timer.delays().is_empty());
    }

    // The runtime timer. These use the crate's real runtime, so the delays are tens of milliseconds.

    fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn the_runtime_timer_fires_after_the_delay_and_not_before() {
        let timer = RuntimeSettleTimer::new(Shutdown::new());
        let fired = Arc::new(AtomicUsize::new(0));
        let started = Instant::now();
        let seen = fired.clone();
        let _handle = timer.after(
            120,
            Box::new(move || {
                seen.fetch_add(1, Ordering::SeqCst);
            }),
        );
        std::thread::sleep(Duration::from_millis(50));
        // Read the count, then the clock: a loaded CI runner can oversleep past the delay (macOS CI, 2026-12-17), and
        // only a probe the clock proves came before the delay can say "not before".
        let count = fired.load(Ordering::SeqCst);
        if started.elapsed() < Duration::from_millis(120) {
            assert_eq!(count, 0, "not before the delay");
        }
        wait_for("the settle to fire", || fired.load(Ordering::SeqCst) == 1);
        assert!(started.elapsed() >= Duration::from_millis(120));
    }

    #[test]
    fn a_cancelled_runtime_settle_never_fires() {
        let timer = RuntimeSettleTimer::new(Shutdown::new());
        let fired = Arc::new(AtomicUsize::new(0));
        let seen = fired.clone();
        let handle = timer.after(
            40,
            Box::new(move || {
                seen.fetch_add(1, Ordering::SeqCst);
            }),
        );
        handle.cancel();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(fired.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn runtime_settles_due_at_the_same_instant_fire_in_the_order_scheduled() {
        // The virtual timer's rule (tests/common): ordered by due time, then by schedule order.
        let timer = RuntimeSettleTimer::new(Shutdown::new());
        let order = Arc::new(Mutex::new(Vec::new()));
        let at = Instant::now() + Duration::from_millis(60);
        let _handles: Vec<_> = (0..8)
            .map(|n| {
                let order = order.clone();
                timer.after_at(at, Box::new(move || order.lock().unwrap().push(n)))
            })
            .collect();
        // An earlier deadline scheduled last still goes first.
        let early = order.clone();
        let _first = timer.after_at(
            Instant::now() + Duration::from_millis(20),
            Box::new(move || early.lock().unwrap().push(99)),
        );
        wait_for("every settle to fire", || order.lock().unwrap().len() == 9);
        assert_eq!(*order.lock().unwrap(), vec![99, 0, 1, 2, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn a_runtime_settle_does_not_fire_once_shutdown_began_and_none_is_queued_after() {
        let shutdown = Shutdown::new();
        let engine = Engine::plain();
        let ctx = BottleCtx::new(
            engine.clone(),
            PathBuf::from("/fake-home"),
            shutdown.clone(),
        );
        assert!(schedule(&ctx, "206060", BOTTLE, Some(120)));
        // No Registrant while pending; the drain also begins shutdown.
        assert!(shutdown.drain(Duration::from_millis(1)).is_empty());
        std::thread::sleep(Duration::from_millis(300));
        assert!(
            engine.calls().is_empty(),
            "never fires after shutdown began"
        );
        // Scheduling after shutdown queues nothing that could fire, and says so (96.1 IN-02).
        assert!(!schedule(&ctx, "1284190", OTHER, Some(10)));
        std::thread::sleep(Duration::from_millis(100));
        assert!(engine.calls().is_empty());
    }

    /// Answers `wrong-thread` as the production `ShellBridgeEngine` does (`gamelib_engine::dispatch_sync`) whenever the
    /// calling thread has a tokio runtime entered.
    struct ThreadStrictEngine {
        reaped: AtomicUsize,
        refused: AtomicUsize,
    }

    impl BridgeEngine for ThreadStrictEngine {
        fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
            if tokio::runtime::Handle::try_current().is_ok() {
                self.refused.fetch_add(1, Ordering::SeqCst);
                return Err(format!("{op}:wrong-thread"));
            }
            self.reaped.fetch_add(1, Ordering::SeqCst);
            Ok(json!({ "found": [], "terminated": 0, "killed": 0, "kept": [] }))
        }
    }

    #[test]
    fn the_production_settle_reaps_on_a_thread_with_no_runtime_entered() {
        // 96.1 CR-01: the fire ran in `spawn_blocking`, where every engine op answered `wrong-thread`.
        let engine = Arc::new(ThreadStrictEngine {
            reaped: AtomicUsize::new(0),
            refused: AtomicUsize::new(0),
        });
        let ctx = BottleCtx::new(engine.clone(), PathBuf::from("/fake-home"), Shutdown::new());
        assert!(schedule(&ctx, "206060", BOTTLE, Some(30)));
        wait_for("the reap or its refusal", || {
            engine.reaped.load(Ordering::SeqCst) + engine.refused.load(Ordering::SeqCst) > 0
        });
        assert_eq!(
            engine.refused.load(Ordering::SeqCst),
            0,
            "the reap ran where a runtime was entered (wrong-thread)"
        );
        assert_eq!(engine.reaped.load(Ordering::SeqCst), 1);
        assert!(cancel(&ctx, "206060"));
    }

    #[test]
    fn the_production_context_settles_through_the_runtime_timer() {
        let engine = Engine::plain();
        let ctx = BottleCtx::new(engine.clone(), PathBuf::from("/fake-home"), Shutdown::new());
        assert!(schedule(&ctx, "206060", BOTTLE, Some(30)));
        wait_for("the reap", || !engine.calls().is_empty());
        assert_eq!(
            engine.calls(),
            vec![json!({ "bottleName": BOTTLE, "scope": "idle-only" })]
        );
        assert!(cancel(&ctx, "206060"));
    }
}
