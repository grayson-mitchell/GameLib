//! The bridge session reactions, in Rust (Phase 97.2-07, SC2, D-05, D-09, D-13): the port of `createReactions` of
//! `bridgeSessionReactions.ts`, the session-time reactions of the DRM, overlay and without-Steam arms, as a state machine
//! over a port of effects.
//!
//! **Why the state is its own value.** A wrapper's settle can arrive after the session record has ended (the game stops
//! first, the CrossOver wrapper exits a moment later), and the record guards of the session effects drop that late event
//! (RESEARCH Pitfall 1). So the reactions' state is not in the record's `Copy` notes: a [`Reactions`] is created at launch,
//! held by a [`ReactionsTable`] keyed by `(app id, generation)`, and fed every event, the late settle included.
//!
//! **When it runs.** Only for an in-process launch that hands a [`ReactionPlan`]. A launch that arrives through the wire op
//! keeps sending the `steamBridgeSessionEvent` frame for the TypeScript residue until 97.3 retires it, so the reactions
//! never run twice for one launch (RESEARCH Pitfall 3, assumption A1).
//!
//! **Built dark (D-13).** Nothing calls this yet: 97.2-08 hooks the events into `session/effects.rs`, and 97.3 builds
//! [`ProdReactionEffects`] in the shell. Nothing under `src-tauri/src` builds a plan.
//!
//! **The reaction table** (every row is the TypeScript's, in its order):
//!
//! | event | reaction |
//! |---|---|
//! | `spawned` | record the spawn and whether a monitor runs; with no monitor, start the attach watch |
//! | `first-match` | record the first match once; start the attach watch (once; only with the overlay arm) |
//! | `launcher-settled` | the wrapper has settled, with its code; decide the overlay exit; relog the DRM trace when no monitor runs |
//! | `stopped` | relog once; the without-Steam early exit once; the overlay: record the stop and the run evidence, arm the 3 s grace, decide |
//! | `launch-failed` | the wrapper has settled; decide the overlay exit; relog once; report the failure once |
//! | the grace | decide the overlay exit with the grace fired |
//!
//! **The overlay's abnormal-exit decision** is made once, at the first moment the stop and the wrapper's settle are both
//! known or the grace has passed ([`OVERLAY_EXIT_GRACE_MS`]); an abnormal exit
//! ([`crate::overlay::policy::is_abnormal_overlay_exit`]) logs the `[bridge-notice]` line and then reports (the in-app push,
//! the pushed line, the OS notification: [`ReactionEffects::report_overlay_exit`]). It reads the run evidence handed to
//! `stopped` as well as the time and the wrapper's code (quick 261224-e7i): a crash Wine reported is abnormal; else a game
//! that showed its window is not, and one info line says when only that kept the notice quiet.
//!
//! **The Rust shutdown contract (D-09).** The grace timer is a task on the handle the reactions were built with. It holds a
//! [`GRACE_REGISTRANT`] for its whole life, races the shutdown token, and is aborted when the decision is made first.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::Duration;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use serde_json::Map;
use tokio::runtime::Handle;
use tokio::task::AbortHandle;

use super::registry::{Generation, RunEvidence};
use crate::drm::mode::drm_step_error;
use crate::drm::trace::relog_drm_trace;
use crate::head::notices::{
    notify_drm_mode_failed, push_direct_launch_notice, report_direct_launch_early_exit,
    DirectLaunchKind, DirectLaunchNotice, DrmStep,
};
use crate::head::ports::NoticePorts;
use crate::overlay::attach_watch::{
    mac_steam_console_log_path, watch_overlay_attach_registered, AttachWatchPorts,
    AttachWatchRequest, OVERLAY_ATTACH_DRM_TIMEOUT_MS, OVERLAY_ATTACH_TIMEOUT_MS, WATCH_REGISTRANT,
};
use crate::overlay::notice::format_overlay_exit_notice_line;
use crate::overlay::policy::is_abnormal_overlay_exit;
use crate::overlay::steps::OverlayStatePort;

/// How long after the process monitor reports the game gone the reactions wait for the wine wrapper's exit code before they
/// decide on the game's lifetime alone (`OVERLAY_EXIT_GRACE_MS`, Phase 60 D-10).
pub const OVERLAY_EXIT_GRACE_MS: u64 = 3000;

/// The name the grace timer holds on the shutdown for as long as it runs.
pub const GRACE_REGISTRANT: &str = "steambridge-overlay-grace";

/// What a launch hands the reactions (`BridgeSessionArms`): the arms it was prepared with. It derives no `Debug`: it holds a
/// path (T-28-04).
#[derive(Default)]
pub struct ReactionPlan {
    /// A DRM launch: the trace file to relog once the game is gone.
    pub drm_trace: Option<PathBuf>,
    /// True only where overlay tokens were applied to the launch: it gates the attach watch and the abnormal-exit notice.
    pub overlay: bool,
    /// A launch without Steam: the early-exit report and the direct-launch failure notice.
    pub without_steam: bool,
    /// Wall time the launch started at, in Unix milliseconds, for the overlay attach watch's console-log match.
    pub launch_started_ms: i64,
}

/// What the reactions reach outside themselves for. Every method answers at once and never fails a launch; the one that
/// does more than a call is async and is awaited by the reaction that makes it.
pub trait ReactionEffects: Send + Sync {
    /// Relogs the DRM trace the game wrote (`relogDrmTrace`).
    fn relog_drm_trace(&self, app_id: &str, trace: &Path);

    /// Starts the overlay attach watch (`watchOverlayAttach`): bounded, abortable, never awaited by the reaction.
    fn start_attach_watch(&self, app_id: &str, launch_started_ms: i64, timeout_ms: u64);

    /// The abnormal overlay exit's notices, in order: the engine's in-app push (awaited), the `pushed=` line, the OS
    /// notification (`reportOverlayExit`, [`report_overlay_exit_with`]).
    fn report_overlay_exit(&self, app_id: &str) -> BoxFuture<()>;

    /// Logs the without-Steam early exit and pushes the needs-Steam notice (`reportDirectLaunchEarlyExit`).
    fn report_direct_launch_early_exit(&self, app_id: &str, elapsed_ms: u64);

    /// Pushes the `direct-launch-failed` notice (`pushDirectLaunchNotice`).
    fn push_direct_launch_failed(&self, app_id: &str);

    /// The DRM bottle-stage notice for a wine launch that failed (`maybeNotifyDrmModeFailed`); `failure` is the frame's word.
    fn notify_drm_launch_failed(&self, app_id: &str, failure: &str);
}

/// The [`ReactionEffects`] of a context nobody filled: every effect is a no-op. The default of
/// [`super::SessionCtx::reaction_effects`] (D-13: nothing under `src-tauri/src` fills it before 97.3).
pub struct NoReactionEffects;

impl ReactionEffects for NoReactionEffects {
    fn relog_drm_trace(&self, _app_id: &str, _trace: &Path) {}
    fn start_attach_watch(&self, _app_id: &str, _launch_started_ms: i64, _timeout_ms: u64) {}
    fn report_overlay_exit(&self, _app_id: &str) -> BoxFuture<()> {
        Box::pin(async {})
    }
    fn report_direct_launch_early_exit(&self, _app_id: &str, _elapsed_ms: u64) {}
    fn push_direct_launch_failed(&self, _app_id: &str) {}
    fn notify_drm_launch_failed(&self, _app_id: &str, _failure: &str) {}
}

/// Everything the reactions have learned and done.
#[derive(Default)]
struct State {
    spawned_ms: Option<u64>,
    monitored: Option<bool>,
    first_match_ms: Option<u64>,
    stopped_ms: Option<u64>,
    /// What the run showed about the game, as of the stop.
    evidence: RunEvidence,
    wrapper_settled: bool,
    wrapper_code: Option<i32>,
    relogged: bool,
    attach_started: bool,
    overlay_exit_decided: bool,
    failure_reported: bool,
    direct_exit_decided: bool,
    /// A stop or a failure has been seen: the without-Steam arm has nothing more to report.
    ended: bool,
    /// The grace timer's cancel handle, while it runs.
    grace: Option<AbortHandle>,
}

/// One launch's reactions. Built by [`Reactions::new`], which answers the `Arc` the table and the grace timer share.
pub struct Reactions {
    app_id: String,
    plan: ReactionPlan,
    effects: Arc<dyn ReactionEffects>,
    shutdown: Shutdown,
    handle: Handle,
    /// This value's own weak handle, for the grace timer (which must not keep the reactions alive).
    me: Weak<Reactions>,
    state: Mutex<State>,
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Reactions {
    /// The reactions of one launch of `app_id`. `shutdown` and `handle` are what the grace timer registers with and runs on:
    /// the handle is the session runtime's.
    pub fn new(
        app_id: &str,
        plan: ReactionPlan,
        effects: Arc<dyn ReactionEffects>,
        shutdown: Shutdown,
        handle: Handle,
    ) -> Arc<Reactions> {
        Arc::new_cyclic(|me| Reactions {
            app_id: app_id.to_string(),
            plan,
            effects,
            shutdown,
            handle,
            me: me.clone(),
            state: Mutex::new(State::default()),
        })
    }

    /// The app these reactions belong to.
    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    /// Whether every reaction that can still fire has: the overlay decision made (or no overlay arm), the DRM trace relogged
    /// (or no DRM arm), and, for the without-Steam arm, a stop or a failure seen. The rule 97.2-08 drops a table entry by; the
    /// grace timer has ended by then too, because the decision ends it. An entry that never settles (a game that never
    /// stops) is dropped on the quit.
    pub fn settled(&self) -> bool {
        let state = locked(&self.state);
        (!self.plan.overlay || state.overlay_exit_decided)
            && (self.plan.drm_trace.is_none() || state.relogged)
            && (!self.plan.without_steam || state.ended)
    }

    /// Whether no reaction is still owed: every reaction has fired, or no grace timer is armed (a session that ended without a
    /// stop, so the overlay has nothing to decide) and no unmonitored DRM relog waits for the wrapper's settle (with no monitor
    /// that settle is the only event left that relogs the trace, and it comes after the Stop's own kill). The rule an ended
    /// session's entry is dropped by.
    fn nothing_pending(&self) -> bool {
        if self.settled() {
            return true;
        }
        let state = locked(&self.state);
        let owes_unmonitored_relog =
            self.plan.drm_trace.is_some() && !state.relogged && state.monitored == Some(false);
        state.grace.is_none() && !owes_unmonitored_relog
    }

    /// The attach watch's timeout: a DRM launch's helper hop attaches about 13 s in (60-UAT G2).
    fn attach_timeout_ms(&self) -> u64 {
        if self.plan.drm_trace.is_some() {
            OVERLAY_ATTACH_DRM_TIMEOUT_MS
        } else {
            OVERLAY_ATTACH_TIMEOUT_MS
        }
    }

    /// Starts the attach watch, once and only with the overlay arm (`startAttachWatch`).
    fn start_attach_watch_once(&self) {
        if !self.plan.overlay {
            return;
        }
        {
            let mut state = locked(&self.state);
            if state.attach_started {
                return;
            }
            state.attach_started = true;
        }
        self.effects.start_attach_watch(
            &self.app_id,
            self.plan.launch_started_ms,
            self.attach_timeout_ms(),
        );
    }

    /// Relogs the DRM trace, once (`relogOnce`, D-15).
    fn relog_once(&self) {
        let Some(trace) = &self.plan.drm_trace else {
            return;
        };
        {
            let mut state = locked(&self.state);
            if state.relogged {
                return;
            }
            state.relogged = true;
        }
        self.effects.relog_drm_trace(&self.app_id, trace);
    }

    /// `spawned`: the wine child exists. With no process monitor there is no first match to wait for.
    pub fn on_spawned(&self, at_ms: u64, monitored: bool) {
        let settled_first = {
            let mut state = locked(&self.state);
            state.spawned_ms = Some(at_ms);
            state.monitored = Some(monitored);
            state.wrapper_settled
        };
        if !monitored {
            self.start_attach_watch_once();
            // The wrapper's settle can arrive before the spawn is reported (97.2 WR-02): it could not tell then that no monitor
            // runs, so the relog it owed is taken here. `relog_once` makes whichever event is second the only one that relogs.
            if settled_first {
                self.relog_once();
            }
        }
    }

    /// `first-match`: the game's process was seen.
    pub fn on_first_match(&self, at_ms: u64) {
        locked(&self.state).first_match_ms.get_or_insert(at_ms);
        self.start_attach_watch_once();
    }

    /// `launcher-settled`: the wrapper exited with `wrapper_code`. The order of the stop and this settle does not matter.
    pub async fn on_launcher_settled(&self, wrapper_code: Option<i32>) {
        let unmonitored = {
            let mut state = locked(&self.state);
            state.wrapper_settled = true;
            state.wrapper_code = wrapper_code;
            state.monitored == Some(false)
        };
        self.maybe_report_overlay_abnormal_exit(false).await;
        // With a monitor, its stop is the game's end; the launcher exiting says nothing about the game.
        if unmonitored {
            self.relog_once();
        }
    }

    /// `stopped`: the game is gone. `direct_early_exit_ms` is the elapsed time the session's stop site decided for the
    /// without-Steam early exit, `None` when the game ran longer (or its start is unknown, or its run does not look
    /// failed). `evidence` is what the run showed about the game, which the overlay's decision reads.
    pub async fn on_stopped(
        &self,
        at_ms: u64,
        ended_on_its_own: bool,
        direct_early_exit_ms: Option<u64>,
        evidence: RunEvidence,
    ) {
        self.relog_once();
        let report_early_exit = {
            let mut state = locked(&self.state);
            state.ended = true;
            if self.plan.without_steam && ended_on_its_own && !state.direct_exit_decided {
                state.direct_exit_decided = true;
                direct_early_exit_ms
            } else {
                None
            }
        };
        if let Some(elapsed_ms) = report_early_exit {
            self.effects
                .report_direct_launch_early_exit(&self.app_id, elapsed_ms);
        }
        let overlay_stop = {
            let mut state = locked(&self.state);
            if self.plan.overlay && state.stopped_ms.is_none() {
                state.stopped_ms = Some(at_ms);
                state.evidence = evidence;
                if !state.wrapper_settled && !state.overlay_exit_decided {
                    state.grace = self.arm_grace();
                }
                true
            } else {
                false
            }
        };
        if overlay_stop {
            self.maybe_report_overlay_abnormal_exit(false).await;
        }
    }

    /// `launch-failed`: the wine launch did not start. It settles the wrapper (there will be no more news of it).
    pub async fn on_launch_failed(&self, failure: &str) {
        {
            let mut state = locked(&self.state);
            state.wrapper_settled = true;
            state.ended = true;
        }
        self.maybe_report_overlay_abnormal_exit(false).await;
        self.relog_once();
        self.report_launch_failure(failure);
    }

    /// The launch-failure notices of the arms the reactions own (`reportLaunchFailure`), once. A direct-launch failure must
    /// not poison the bridge route and a DRM failure has its own notice (D-13): neither marks the app. A plain launch's
    /// failure is the session's whole.
    fn report_launch_failure(&self, failure: &str) {
        {
            let mut state = locked(&self.state);
            if state.failure_reported {
                return;
            }
            state.failure_reported = true;
        }
        if self.plan.without_steam {
            self.effects.push_direct_launch_failed(&self.app_id);
            return;
        }
        if self.plan.drm_trace.is_some() {
            self.effects.notify_drm_launch_failed(&self.app_id, failure);
        }
    }

    /// Arms the grace timer: a task on the session runtime that holds a [`GRACE_REGISTRANT`] for its life, races the quit,
    /// and decides with the grace fired once [`OVERLAY_EXIT_GRACE_MS`] passes. `None` when the quit has begun (no timer, and
    /// the registrant is released again).
    fn arm_grace(&self) -> Option<AbortHandle> {
        let registrant = self.shutdown.register(GRACE_REGISTRANT);
        let token = self.shutdown.token();
        if token.is_cancelled() {
            return None;
        }
        let me = self.me.clone();
        let task = self.handle.spawn(async move {
            // Held until the task ends, however it ends (the sleep, the cancel, or the abort that drops the future).
            let _registrant = registrant;
            let decide = async {
                tokio::time::sleep(Duration::from_millis(OVERLAY_EXIT_GRACE_MS)).await;
                if let Some(reactions) = me.upgrade() {
                    reactions.maybe_report_overlay_abnormal_exit(true).await;
                }
            };
            tokio::select! {
                () = decide => {}
                () = token.cancelled() => {}
            }
        });
        Some(task.abort_handle())
    }

    /// The overlay arm's abnormal-exit decision (`maybeReportOverlayAbnormalExit`): needs the arm, no earlier decision, the
    /// stop, and the wrapper's settle or the grace. Decides once; an abnormal exit is logged and reported.
    async fn maybe_report_overlay_abnormal_exit(&self, grace_fired: bool) {
        let (abnormal, quiet_lifetime_ms) = {
            let mut state = locked(&self.state);
            if !self.plan.overlay || state.overlay_exit_decided {
                return;
            }
            let Some(stopped_ms) = state.stopped_ms else {
                return;
            };
            if !state.wrapper_settled && !grace_fired {
                return;
            }
            state.overlay_exit_decided = true;
            // The decision made first ends the timer. The timer's own decision is running inside it: it ends itself.
            if let Some(grace) = state.grace.take() {
                if !grace_fired {
                    grace.abort();
                }
            }
            let verdict = |evidence| {
                is_abnormal_overlay_exit(
                    state.first_match_ms,
                    stopped_ms,
                    state.wrapper_code,
                    evidence,
                )
            };
            let abnormal = verdict(state.evidence);
            // The lifetime, when only the evidence keeps this exit quiet.
            let quiet = state
                .first_match_ms
                .filter(|_| !abnormal && verdict(RunEvidence::default()))
                .map(|first| stopped_ms.saturating_sub(first));
            (abnormal, quiet)
        };
        if let Some(lifetime_ms) = quiet_lifetime_ms {
            log::info!(
                "Steam {}: the game had shown its window, so its exit after {lifetime_ms} ms is not reported as abnormal",
                self.app_id
            );
        }
        if !abnormal {
            return;
        }
        log::warn!("{}", format_overlay_exit_notice_line(&self.app_id));
        self.effects.report_overlay_exit(&self.app_id).await;
    }
}

/// The reactions of the live launches, keyed by `(app id, generation)` (not in the session record, Pitfall 1). An event for
/// any other key finds nothing, so a superseded session's late event reaches no reaction. The TypeScript adopted the
/// generation from the first event; the Rust knows it at launch, so this is a structural difference, not a behaviour one.
#[derive(Default)]
pub struct ReactionsTable {
    entries: Mutex<HashMap<(String, Generation), Arc<Reactions>>>,
}

impl ReactionsTable {
    /// An empty table.
    pub fn new() -> ReactionsTable {
        ReactionsTable::default()
    }

    /// Holds `reactions` for `(app_id, generation)`, replacing an entry already there, and drops every older entry of the same
    /// app whose reactions have all settled (97.2 WR-01: a superseded session's entry is never read again, so it must not
    /// outlive the launch that replaced it). An older entry that has not settled is kept, so a late wrapper settle still
    /// reaches it; it goes when it settles or at the quit. Other apps' entries are untouched.
    pub fn insert(&self, app_id: &str, generation: Generation, reactions: Arc<Reactions>) {
        let mut entries = locked(&self.entries);
        entries.retain(|(held_app, held_generation), held| {
            held_app != app_id || *held_generation >= generation || !held.settled()
        });
        entries.insert((app_id.to_string(), generation), reactions);
    }

    /// Drops the entry of `(app_id, generation)` for a session that ended without a stop reaction (the user's Stop, the launch
    /// deadline: the monitor is cancelled, so `stopped` never comes), unless the entry still owes a reaction: a grace timer
    /// pending that only its own decision ends (the stop was seen, the wrapper has not settled), or the relog of an unmonitored
    /// DRM launch whose wrapper has not settled. That one is dropped when it settles. `true` when the entry was dropped.
    pub fn remove_when_settled(&self, app_id: &str, generation: Generation) -> bool {
        let mut entries = locked(&self.entries);
        let key = (app_id.to_string(), generation);
        let droppable = entries
            .get(&key)
            .is_some_and(|reactions| reactions.nothing_pending());
        if droppable {
            entries.remove(&key);
        }
        droppable
    }

    /// The reactions of `(app_id, generation)`, if held.
    pub fn get(&self, app_id: &str, generation: Generation) -> Option<Arc<Reactions>> {
        locked(&self.entries)
            .get(&(app_id.to_string(), generation))
            .cloned()
    }

    /// Drops the entry of `(app_id, generation)`.
    pub fn remove(&self, app_id: &str, generation: Generation) -> Option<Arc<Reactions>> {
        locked(&self.entries).remove(&(app_id.to_string(), generation))
    }

    /// How many launches are held.
    pub fn len(&self) -> usize {
        locked(&self.entries).len()
    }

    /// Whether no launch is held.
    pub fn is_empty(&self) -> bool {
        locked(&self.entries).is_empty()
    }
}

/// The catalogue key of the abnormal-exit toast's title.
pub const OVERLAY_EXIT_TITLE_KEY: &str = "gamelib:steam.overlay.exit.title";
/// The English text of the abnormal-exit toast's title.
pub const OVERLAY_EXIT_TITLE_DEFAULT: &str = "Game closed soon after starting";
/// The catalogue key of the abnormal-exit toast's body.
pub const OVERLAY_EXIT_BODY_KEY: &str = "gamelib:steam.overlay.exit.body";
/// The English text of the abnormal-exit toast's body.
pub const OVERLAY_EXIT_BODY_DEFAULT: &str = "The game exited within 30 seconds with the Steam overlay on. If this is a crash and keeps happening, try turning the overlay off in this game's settings: Run > Steam overlay.";

/// The abnormal overlay exit's notices (`reportOverlayExit`, 87-54), in the TypeScript's order: the engine's in-app push
/// (awaited, so it precedes the notification it goes with), the `overlay exit notice surface=in-app pushed=<bool>` line, then
/// the OS notification. A refused push is only the missing in-app toast: it logs `overlay exit notice could not be pushed`
/// (the TypeScript added the thrown error's text, which can hold a path; the Rust logs fixed words, RESEARCH delta 3) and the
/// notification still goes out.
pub async fn report_overlay_exit_with(
    notices: &dyn NoticePorts,
    state: &dyn OverlayStatePort,
    app_id: &str,
) {
    let pushed = match state.publish_overlay_exit_notice(app_id.to_string()).await {
        Ok(published) => published,
        Err(_) => {
            notices.warn(&format!(
                "SteamGame: appId {app_id} overlay exit notice could not be pushed"
            ));
            false
        }
    };
    notices.info(&format!(
        "SteamGame: appId {app_id} overlay exit notice surface=in-app pushed={pushed}"
    ));
    let title = notices.copy(
        OVERLAY_EXIT_TITLE_KEY,
        OVERLAY_EXIT_TITLE_DEFAULT,
        &Map::new(),
    );
    let body = notices.copy(
        OVERLAY_EXIT_BODY_KEY,
        OVERLAY_EXIT_BODY_DEFAULT,
        &Map::new(),
    );
    notices.notify(&title, &body);
}

/// The name the DRM trace relog holds on the shutdown while its blocking read runs.
pub const RELOG_REGISTRANT: &str = "steambridge-drm-relog";

/// The production [`ReactionEffects`], over what already exists: the head's [`NoticePorts`] (the DRM notice latch, the notice
/// counter and the toast, so there is one latch and one counter across the head and the session, RESEARCH A4), the overlay's
/// [`OverlayStatePort`], [`relog_drm_trace`] and [`watch_overlay_attach_registered`]. No new notice text and no new frame.
///
/// Built dark (D-13): nothing in `src-tauri/src` constructs it before 97.3, which builds it in the shell over the head's own
/// `ProdNoticePorts`, so the latch and the counter are the ones the head holds.
pub struct ProdReactionEffects {
    /// The head's notice ports: lines, the toast, the DRM latch, the notice counter and frames.
    pub notices: Arc<dyn NoticePorts>,
    /// The engine's two overlay pushes (the abnormal-exit notice is the one used here).
    pub state: Arc<dyn OverlayStatePort>,
    /// The attach watch's tail reader and zone.
    pub watch: Arc<dyn AttachWatchPorts>,
    /// The user's home, under which Mac Steam's console log is read.
    pub user_home: PathBuf,
    /// The app-wide shutdown the relog and the watch register with.
    pub shutdown: Shutdown,
    /// The session runtime's handle: the watch and the relog's blocking read run on it.
    pub handle: Handle,
}

impl ReactionEffects for ProdReactionEffects {
    fn relog_drm_trace(&self, app_id: &str, trace: &Path) {
        // The read is bounded and blocking, so it runs on a blocking thread, never on the session's worker; the registrant
        // keeps a quit from racing it.
        let registrant = self.shutdown.register(RELOG_REGISTRANT);
        let notices = Arc::clone(&self.notices);
        let app_id = app_id.to_string();
        let trace = trace.to_path_buf();
        self.handle.spawn_blocking(move || {
            let _registrant = registrant;
            for line in relog_drm_trace(&app_id, &trace) {
                notices.info(&line);
            }
        });
    }

    fn start_attach_watch(&self, app_id: &str, launch_started_ms: i64, timeout_ms: u64) {
        let request = AttachWatchRequest {
            app_id: app_id.to_string(),
            console_log: mac_steam_console_log_path(&self.user_home),
            launch_started_ms,
            game_pid: None,
            timeout_ms: Some(timeout_ms),
        };
        // Never awaited by the reaction: the watch is bounded and ends itself at the quit. Its registrant is taken here, before
        // the spawn, so a drain that starts between the spawn and the task's first poll still waits for it (97.2 IN-03).
        let registrant = self.shutdown.register(WATCH_REGISTRANT);
        self.handle.spawn(watch_overlay_attach_registered(
            request,
            Arc::clone(&self.watch),
            self.shutdown.clone(),
            registrant,
        ));
    }

    fn report_overlay_exit(&self, app_id: &str) -> BoxFuture<()> {
        let notices = Arc::clone(&self.notices);
        let state = Arc::clone(&self.state);
        let app_id = app_id.to_string();
        Box::pin(async move { report_overlay_exit_with(&*notices, &*state, &app_id).await })
    }

    fn report_direct_launch_early_exit(&self, app_id: &str, elapsed_ms: u64) {
        report_direct_launch_early_exit(
            &*self.notices,
            app_id,
            DirectLaunchKind::Bridge,
            elapsed_ms,
        );
    }

    fn push_direct_launch_failed(&self, app_id: &str) {
        push_direct_launch_notice(&*self.notices, app_id, DirectLaunchNotice::Failed);
    }

    fn notify_drm_launch_failed(&self, app_id: &str, failure: &str) {
        let error = drm_step_error(
            DrmStep::BottleStage,
            &format!("wine launch failed: {}", failure_word(failure)),
        );
        notify_drm_mode_failed(&*self.notices, app_id, error.step, &error.cause);
    }
}

/// Where [`LazyReactionEffects`] gets the session runtime's handle: production asks [`super::runtime::runtime`].
type HandleSource = Box<dyn Fn() -> Result<Handle, String> + Send + Sync>;

/// [`ProdReactionEffects`] whose session-runtime handle is taken on first use, so building the shell's context at boot builds
/// no runtime (97.3 RESEARCH Pitfall 3, the bounded-boot rule). The first effect call asks for the runtime, builds the real
/// effects once and delegates; every later call reuses them. After the quit, a call that finds nothing built builds nothing and
/// does nothing; a runtime that cannot be built makes the call a no-op with one fixed log line (no error text).
pub struct LazyReactionEffects {
    notices: Arc<dyn NoticePorts>,
    state: Arc<dyn OverlayStatePort>,
    watch: Arc<dyn AttachWatchPorts>,
    user_home: PathBuf,
    shutdown: Shutdown,
    handle: HandleSource,
    inner: OnceLock<ProdReactionEffects>,
}

impl LazyReactionEffects {
    /// The fields of [`ProdReactionEffects`] except `handle`, which is [`super::runtime::runtime`]'s, asked on first use.
    pub fn new(
        notices: Arc<dyn NoticePorts>,
        state: Arc<dyn OverlayStatePort>,
        watch: Arc<dyn AttachWatchPorts>,
        user_home: PathBuf,
        shutdown: Shutdown,
    ) -> LazyReactionEffects {
        LazyReactionEffects {
            notices,
            state,
            watch,
            user_home,
            shutdown,
            handle: Box::new(|| super::runtime::runtime().map(|runtime| runtime.handle().clone())),
            inner: OnceLock::new(),
        }
    }

    /// Replaces where the handle comes from (a test's own runtime, so the process-wide one is not touched).
    pub fn with_handle_source(
        mut self,
        handle: impl Fn() -> Result<Handle, String> + Send + Sync + 'static,
    ) -> LazyReactionEffects {
        self.handle = Box::new(handle);
        self
    }

    /// The real effects: the ones built already, else (unless the quit began) the ones this call builds.
    fn effects(&self) -> Option<&ProdReactionEffects> {
        if let Some(built) = self.inner.get() {
            return Some(built);
        }
        if self.shutdown.token().is_cancelled() {
            return None;
        }
        let Ok(handle) = (self.handle)() else {
            log::warn!(
                "Steam bridge: reaction effects unavailable: the session runtime did not build"
            );
            return None;
        };
        // A racing second builder loses the `set`; its value holds nothing that acts on construction.
        let _ = self.inner.set(ProdReactionEffects {
            notices: Arc::clone(&self.notices),
            state: Arc::clone(&self.state),
            watch: Arc::clone(&self.watch),
            user_home: self.user_home.clone(),
            shutdown: self.shutdown.clone(),
            handle,
        });
        self.inner.get()
    }
}

impl ReactionEffects for LazyReactionEffects {
    fn relog_drm_trace(&self, app_id: &str, trace: &Path) {
        if let Some(effects) = self.effects() {
            effects.relog_drm_trace(app_id, trace);
        }
    }

    fn start_attach_watch(&self, app_id: &str, launch_started_ms: i64, timeout_ms: u64) {
        if let Some(effects) = self.effects() {
            effects.start_attach_watch(app_id, launch_started_ms, timeout_ms);
        }
    }

    fn report_overlay_exit(&self, app_id: &str) -> BoxFuture<()> {
        match self.effects() {
            Some(effects) => effects.report_overlay_exit(app_id),
            None => Box::pin(async {}),
        }
    }

    fn report_direct_launch_early_exit(&self, app_id: &str, elapsed_ms: u64) {
        if let Some(effects) = self.effects() {
            effects.report_direct_launch_early_exit(app_id, elapsed_ms);
        }
    }

    fn push_direct_launch_failed(&self, app_id: &str) {
        if let Some(effects) = self.effects() {
            effects.push_direct_launch_failed(app_id);
        }
    }

    fn notify_drm_launch_failed(&self, app_id: &str, failure: &str) {
        if let Some(effects) = self.effects() {
            effects.notify_drm_launch_failed(app_id, failure);
        }
    }
}

/// The failure frame's word as the notice's cause names it: one of the frame's two words, else the general one. The cause
/// reaches the `[bridge-notice]` line, whose token keeps `/` and `:`, so a word that is anything else (a path, a URL, a thrown
/// error's text) must never be echoed (T-28-04, T-97.2-31; the TypeScript's cause named whatever word it was handed).
fn failure_word(failure: &str) -> &'static str {
    match failure {
        "wine-spawn-failed" => "wine-spawn-failed",
        _ => "wine-launch-failed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bottle::BottleFacts;
    use crate::session::registry::Registry;

    /// Records the name of each effect, in order.
    #[derive(Default)]
    struct Names(Mutex<Vec<String>>);

    impl Names {
        fn all(&self) -> Vec<String> {
            self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }
        fn push(&self, name: &str) {
            self.0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(name.to_string());
        }
    }

    impl ReactionEffects for Names {
        fn relog_drm_trace(&self, _app_id: &str, _trace: &Path) {
            self.push("relog");
        }
        fn start_attach_watch(&self, _app_id: &str, _launch_started_ms: i64, timeout_ms: u64) {
            self.push(&format!("watch {timeout_ms}"));
        }
        fn report_overlay_exit(&self, _app_id: &str) -> BoxFuture<()> {
            self.push("exit");
            Box::pin(async {})
        }
        fn report_direct_launch_early_exit(&self, _app_id: &str, elapsed_ms: u64) {
            self.push(&format!("early {elapsed_ms}"));
        }
        fn push_direct_launch_failed(&self, _app_id: &str) {
            self.push("failed-notice");
        }
        fn notify_drm_launch_failed(&self, _app_id: &str, failure: &str) {
            self.push(&format!("drm {failure}"));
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

    fn build(plan: ReactionPlan, shutdown: &Shutdown) -> (Arc<Reactions>, Arc<Names>) {
        let names = Arc::new(Names::default());
        let reactions = Reactions::new(
            "206060",
            plan,
            names.clone(),
            shutdown.clone(),
            Handle::current(),
        );
        (reactions, names)
    }

    /// Lets the tasks the runtime holds run: an aborted task drops its future on the next turn.
    async fn settle_tasks() {
        for _ in 0..4 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_grace_timer_is_a_registered_task_that_the_quit_cancels() {
        let shutdown = Shutdown::new();
        let (reactions, names) = build(overlay_plan(), &shutdown);
        reactions.on_spawned(0, true);
        reactions.on_first_match(1000);
        reactions
            .on_stopped(5000, true, None, RunEvidence::default())
            .await;
        settle_tasks().await;
        // The wrapper has not settled: the timer holds its name for as long as it waits.
        let held = shutdown.drain(Duration::ZERO);
        assert_eq!(held, vec![GRACE_REGISTRANT]);
        // The cancel ends it without a decision, and it lets go of its name.
        tokio::time::sleep(Duration::from_millis(OVERLAY_EXIT_GRACE_MS * 2)).await;
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        assert_eq!(names.all(), vec!["watch 10000".to_string()]);
        assert!(!reactions.settled());
    }

    #[tokio::test(start_paused = true)]
    async fn a_decision_made_first_ends_the_timer_and_releases_its_name() {
        let shutdown = Shutdown::new();
        let (reactions, names) = build(overlay_plan(), &shutdown);
        reactions.on_first_match(1000);
        reactions
            .on_stopped(5000, true, None, RunEvidence::default())
            .await;
        settle_tasks().await;
        reactions.on_launcher_settled(Some(1)).await;
        settle_tasks().await;
        assert!(
            shutdown.drain(Duration::ZERO).is_empty(),
            "the timer's name is still held after the decision"
        );
        tokio::time::sleep(Duration::from_millis(OVERLAY_EXIT_GRACE_MS * 2)).await;
        // One decision, one report: the timer never decided a second time.
        assert_eq!(
            names.all(),
            vec!["watch 10000".to_string(), "exit".to_string()]
        );
        assert!(reactions.settled());
    }

    #[tokio::test(start_paused = true)]
    async fn the_grace_decides_once_when_nothing_settles_and_holds_its_name_to_the_end() {
        let shutdown = Shutdown::new();
        let (reactions, names) = build(overlay_plan(), &shutdown);
        reactions.on_first_match(1000);
        reactions
            .on_stopped(5000, true, None, RunEvidence::default())
            .await;
        tokio::time::sleep(Duration::from_millis(OVERLAY_EXIT_GRACE_MS + 1)).await;
        settle_tasks().await;
        assert_eq!(
            names.all(),
            vec!["watch 10000".to_string(), "exit".to_string()]
        );
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        assert!(reactions.settled());
    }

    #[tokio::test(start_paused = true)]
    async fn no_timer_is_armed_once_the_quit_has_begun() {
        let shutdown = Shutdown::new();
        let (reactions, names) = build(overlay_plan(), &shutdown);
        reactions.on_first_match(1000);
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        reactions
            .on_stopped(5000, true, None, RunEvidence::default())
            .await;
        // Nothing was registered for a timer that was never armed.
        assert!(shutdown.drain(Duration::ZERO).is_empty());
        tokio::time::sleep(Duration::from_millis(OVERLAY_EXIT_GRACE_MS * 2)).await;
        assert_eq!(names.all(), vec!["watch 10000".to_string()]);
    }

    #[tokio::test(start_paused = true)]
    async fn settled_follows_each_arm() {
        let shutdown = Shutdown::new();
        // No arm: nothing can still fire.
        let (none, _) = build(
            ReactionPlan {
                drm_trace: None,
                overlay: false,
                without_steam: false,
                launch_started_ms: 0,
            },
            &shutdown,
        );
        assert!(none.settled());
        // DRM: until the trace is relogged.
        let (drm, _) = build(
            ReactionPlan {
                drm_trace: Some(PathBuf::from("/t/trace")),
                overlay: false,
                without_steam: false,
                launch_started_ms: 0,
            },
            &shutdown,
        );
        assert!(!drm.settled());
        drm.on_stopped(1000, true, None, RunEvidence::default())
            .await;
        assert!(drm.settled());
        // Without Steam: until a stop or a failure.
        let (direct, _) = build(
            ReactionPlan {
                drm_trace: None,
                overlay: false,
                without_steam: true,
                launch_started_ms: 0,
            },
            &shutdown,
        );
        assert!(!direct.settled());
        direct.on_launch_failed("wine-launch-failed").await;
        assert!(direct.settled());
        // Overlay: until the decision.
        let (overlay, _) = build(overlay_plan(), &shutdown);
        assert!(!overlay.settled());
        overlay
            .on_stopped(1000, true, None, RunEvidence::default())
            .await;
        overlay.on_launcher_settled(Some(0)).await;
        assert!(overlay.settled());
    }

    #[tokio::test(start_paused = true)]
    async fn the_table_finds_only_the_key_it_was_given() {
        let shutdown = Shutdown::new();
        let registry = Registry::new();
        let generations: Vec<Generation> = (0..3)
            .map(|_| {
                registry
                    .begin(&shutdown, "206060", "bottle", BottleFacts::default())
                    .generation
            })
            .collect();
        let (reactions, _) = build(overlay_plan(), &shutdown);
        let table = ReactionsTable::new();
        assert!(table.is_empty());
        table.insert("206060", generations[1], reactions.clone());
        assert_eq!(table.len(), 1);
        assert!(table.get("206060", generations[1]).is_some());
        assert!(table.get("206060", generations[0]).is_none());
        assert!(table.get("206060", generations[2]).is_none());
        assert!(table.get("730", generations[1]).is_none());
        assert!(table.remove("206060", generations[1]).is_some());
        assert!(table.is_empty());
        assert_eq!(reactions.app_id(), "206060");
    }

    #[tokio::test(start_paused = true)]
    async fn each_typed_event_reaches_its_reaction() {
        let shutdown = Shutdown::new();
        let (reactions, names) = build(overlay_plan(), &shutdown);
        reactions.on_spawned(0, false);
        reactions.on_first_match(10);
        reactions
            .on_stopped(100, true, None, RunEvidence::default())
            .await;
        reactions.on_launcher_settled(Some(2)).await;
        reactions.on_launch_failed("wine-launch-failed").await;
        assert_eq!(
            names.all(),
            vec!["watch 10000".to_string(), "exit".to_string()]
        );
    }

    fn drm_plan() -> ReactionPlan {
        ReactionPlan {
            drm_trace: Some(PathBuf::from("/t/trace")),
            overlay: false,
            without_steam: false,
            launch_started_ms: 0,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn an_unmonitored_relog_happens_once_whichever_of_the_spawn_and_the_settle_comes_first() {
        let shutdown = Shutdown::new();
        // The spawn first, then the settle.
        let (a, names) = build(drm_plan(), &shutdown);
        a.on_spawned(0, false);
        a.on_launcher_settled(Some(0)).await;
        assert_eq!(names.all(), vec!["relog".to_string()]);
        // The settle first (97.2 WR-02), then the spawn.
        let (b, names) = build(drm_plan(), &shutdown);
        b.on_launcher_settled(Some(0)).await;
        assert!(names.all().is_empty());
        b.on_spawned(0, false);
        assert_eq!(names.all(), vec!["relog".to_string()]);
        b.on_stopped(10, true, None, RunEvidence::default()).await;
        assert_eq!(names.all(), vec!["relog".to_string()]);
        // A monitored spawn after the settle relogs nothing: the stop does, once.
        let (c, names) = build(drm_plan(), &shutdown);
        c.on_launcher_settled(Some(0)).await;
        c.on_spawned(0, true);
        assert!(names.all().is_empty());
        c.on_stopped(10, true, None, RunEvidence::default()).await;
        assert_eq!(names.all(), vec!["relog".to_string()]);
    }

    #[test]
    fn only_the_frames_two_failure_words_reach_a_cause() {
        assert_eq!(failure_word("wine-launch-failed"), "wine-launch-failed");
        assert_eq!(failure_word("wine-spawn-failed"), "wine-spawn-failed");
        for other in ["", "/Users/a/b", "https://x/y", "wine-launch-failed /x"] {
            assert_eq!(failure_word(other), "wine-launch-failed", "{other:?}");
        }
    }
}
