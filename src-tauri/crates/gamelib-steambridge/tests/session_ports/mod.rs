//! Recording ports for the session monitor's replay (96.2-03): the frontend, the window raiser, the play-session record
//! and the process lister the Rust monitor runs against, and the monitor's own callbacks, all writing one ordered
//! timeline in the shape the TypeScript recorder wrote it (`recordMonitorCallbacks` in `sessionRig.ts`).
//!
//! Every entry carries the virtual time (milliseconds since the timeline was made, on the paused tokio clock) and the
//! session it belongs to. A frame, a raise and a play-session record belong to the NEWEST session when they are made, as
//! in the TypeScript; a callback belongs to the session whose `start` handed it over, so a superseded loop that spoke
//! late would be seen under its own number.
//!
//! 96.2-05 adds the launch deadline's half: [`DeadlineRig`] implements the five ports a fired deadline's effects run
//! against (`SessionDeadline`, `BottleControl`, `HelperControl`, `SessionLibrary`, `SessionDialogs`) over the recording.
//! Every call that crossed the TypeScript-to-Rust boundary is asserted against the step's next recorded `rust` entry
//! through [`Scripted`] (channel and arguments, in order) and answered with its recorded reply, and the order those calls
//! and the deadline's own frames were made in is kept, to be held to the recorded `effects` list. The frames the fired
//! deadline sends itself (`done`, `showDialog`) are the TypeScript rig's `emits`, where the monitor's own Stop frame is a
//! callback; the one place the two meet is the deadline's first effect after the monitor stop (the kill), which opens
//! the deadline's frames ([`Timeline::mark_deadline_phase`]).
//!
//! 96.2-06 adds the user's Stop: [`BottleControl::stop`] of [`DeadlineRig`] is the `steambridge_bottle_stop` call in
//! `stop` mode, answered with its recorded `{ status }`.
//!
//! 96.2-08 adds the launch's last two ports: [`ReplayRedist`] (the shared-redist pass answered from the recording, with
//! the engine's deadline able to fire inside it) and [`ReplayWine`] (the wine launcher, recording what it was asked to
//! start and what the session looked like at that moment).
//!
//! 96.2-09 adds the exit half of a launch replay: [`HeldLister`] (a listing that never answers, so the real monitor
//! stays quiet and the replay fires its callbacks by hand, as the TypeScript rig's fake monitor was driven),
//! [`RecordingSidecar`] (the one-way session event frames the residue is told) and [`ReplayWine`]'s children, whose
//! exits the replay delivers (`settle`, `reject`) at the recorded step.
//!
//! Nothing here reads a path or spawns a process, and nothing derives `Debug` (T-28-04).
#![allow(dead_code)]

use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_core::process::BoxFuture;
use gamelib_engine::launch::deadline::CancelReason;
use gamelib_steambridge::bottle::settle::SETTLE_DELAY_MS;
use gamelib_steambridge::bottle::stop::StopAnswer;
use gamelib_steambridge::bottle::BottleFacts;
use gamelib_steambridge::helper::ready::ReadyStatus;
use gamelib_steambridge::helper::secret::new_secret;
use gamelib_steambridge::ports::BridgeEngine;
use gamelib_steambridge::session::monitor::{
    MonitorEvents, StopReason, RUNS_FOR_ME_AUTO_THRESHOLD_MS,
};
use gamelib_steambridge::session::ports::{
    BottleControl, EnsureAnswer, HelperControl, PlaySessions, ProcessLister, RaiseTarget,
    RedistRun, SessionDeadline, SessionDialogs, SessionLibrary, SidecarFrames, WindowRaiser,
    WineChild, WineExit, WineLaunch, WineLaunchSpec, LISTING_UNAVAILABLE,
};
use gamelib_steambridge::session::registry::Registry;
use gamelib_steambridge::session::server_watch::ServerWatch;
use gamelib_steaminstall::ports::Frontend;
use serde_json::{json, Map, Value};
use tokio::time::Instant;

use crate::common::Scripted;

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The one ordered record of everything the monitor did, and the port that is every seam but the lister.
pub struct Timeline {
    t0: Instant,
    events: Mutex<Vec<Value>>,
    /// The 1-based number of the newest session (0 before the first `start`).
    session: AtomicU32,
    /// Every app-runtime bus event the monitor sent: the TypeScript monitor sent none.
    bus: Mutex<Vec<Value>>,
    /// The games already marked "Runs for me" (an unset game becomes `auto`, once).
    marked: Mutex<HashSet<String>>,
    /// Every play session the monitor handed over, whatever the record did with it.
    plays: Mutex<Vec<(String, u64)>>,
    /// The deadline's own frames are being sent (set by the kill, cleared by [`Timeline::take_late`]).
    deadline_phase: AtomicBool,
    /// The frames the fired deadline sent itself, `{ channel, args }` each: the TypeScript rig's `emits`.
    late: Mutex<Vec<Value>>,
    /// What crossed a boundary, in order: `rust <channel>`, `frame gameStatusUpdate done`, `toast`, `frame showDialog`.
    /// The recorded `effects` list, less what only the TypeScript rig could see.
    order: Mutex<Vec<String>>,
}

impl Timeline {
    /// A timeline whose time zero is now. Built inside the runtime, on its paused clock.
    pub fn new() -> Arc<Timeline> {
        Arc::new(Timeline {
            t0: Instant::now(),
            events: Mutex::new(Vec::new()),
            session: AtomicU32::new(0),
            bus: Mutex::new(Vec::new()),
            marked: Mutex::new(HashSet::new()),
            plays: Mutex::new(Vec::new()),
            deadline_phase: AtomicBool::new(false),
            late: Mutex::new(Vec::new()),
            order: Mutex::new(Vec::new()),
        })
    }

    /// Opens the fired deadline's own frames: every frame from here to [`Timeline::take_late`] is the deadline's.
    pub fn mark_deadline_phase(&self) {
        self.deadline_phase.store(true, Ordering::SeqCst);
    }

    /// The frames the fired deadline sent itself since the last call; closes the deadline's frames.
    pub fn take_late(&self) -> Vec<Value> {
        self.deadline_phase.store(false, Ordering::SeqCst);
        std::mem::take(&mut *locked(&self.late))
    }

    /// Notes one boundary crossing in the order it happened.
    pub fn note_order(&self, what: impl Into<String>) {
        locked(&self.order).push(what.into());
    }

    /// How many boundary crossings are noted and not yet taken: what a settle watches for quiet.
    pub fn order_len(&self) -> usize {
        locked(&self.order).len()
    }

    /// The boundary crossings since the last call, in order.
    pub fn take_order(&self) -> Vec<String> {
        std::mem::take(&mut *locked(&self.order))
    }

    /// Pushes one of the deadline's own frames.
    fn push_late(&self, channel: &str, args: Value) {
        let label = match args
            .get(0)
            .and_then(|a| a.get("status"))
            .and_then(Value::as_str)
        {
            Some(status) => format!("frame {channel} {status}"),
            None => format!("frame {channel}"),
        };
        self.note_order(label);
        locked(&self.late).push(json!({ "channel": channel, "args": args }));
    }

    /// Virtual milliseconds since the timeline was made.
    pub fn at_ms(&self) -> u64 {
        u64::try_from(self.t0.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn add_for(&self, session: u32, kind: &str, detail: Value) {
        locked(&self.events).push(json!({
            "atMs": self.at_ms(),
            "session": session,
            "kind": kind,
            "detail": detail,
        }));
    }

    fn add(&self, kind: &str, detail: Value) {
        self.add_for(self.session.load(Ordering::SeqCst), kind, detail);
    }

    /// Opens the next session and answers the callbacks the monitor is handed for it.
    pub fn begin_session(self: &Arc<Self>) -> Arc<SessionEvents> {
        self.begin_session_over(None)
    }

    /// [`Timeline::begin_session`], with the callbacks also handed on to `inner` (the production
    /// `session::effects::SessionEvents`) after they are recorded.
    pub fn begin_session_over(
        self: &Arc<Self>,
        inner: Option<Arc<dyn MonitorEvents>>,
    ) -> Arc<SessionEvents> {
        let session = self.session.fetch_add(1, Ordering::SeqCst) + 1;
        Arc::new(SessionEvents {
            timeline: self.clone(),
            session,
            inner,
        })
    }

    /// The events since the last call, in order.
    pub fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *locked(&self.events))
    }

    /// The bus events since the last call.
    pub fn take_bus(&self) -> Vec<Value> {
        std::mem::take(&mut *locked(&self.bus))
    }

    /// The play sessions handed over since the last call.
    pub fn take_plays(&self) -> Vec<(String, u64)> {
        std::mem::take(&mut *locked(&self.plays))
    }
}

impl Frontend for Timeline {
    fn emit(&self, channel: &str, payload: Value) {
        let args = if payload.is_array() {
            payload
        } else {
            json!([payload])
        };
        if self.deadline_phase.load(Ordering::SeqCst) {
            self.push_late(channel, args);
            return;
        }
        self.add("frame", json!({ "channel": channel, "args": args }));
    }

    fn bus(&self, event: &str, payload: Value) {
        locked(&self.bus).push(json!({ "event": event, "payload": payload }));
    }
}

impl WindowRaiser for Timeline {
    fn raise(&self, _app_id: &str, target: &RaiseTarget) {
        self.add(
            "raise",
            json!({
                "context": target.context,
                "pids": target.pids,
                "processNames": target.process_names,
            }),
        );
    }
}

impl PlaySessions for Timeline {
    /// The runs-for-me store's rule (`nextRunsForMeAfterSession`): an unset game that played the threshold becomes
    /// `auto`, and the change is pushed to the renderer before the monitor's own `done`, as `recordPlaySession` did.
    fn record(&self, app_id: &str, duration_ms: u64) {
        locked(&self.plays).push((app_id.to_string(), duration_ms));
        if duration_ms >= RUNS_FOR_ME_AUTO_THRESHOLD_MS
            && locked(&self.marked).insert(app_id.to_string())
        {
            let mut written = serde_json::Map::new();
            written.insert(format!("{app_id}_steam"), json!("auto"));
            self.add(
                "frame",
                json!({ "channel": "runsForMeChanged", "args": [written] }),
            );
        }
    }
}

/// The monitor's three callbacks for one session.
pub struct SessionEvents {
    timeline: Arc<Timeline>,
    session: u32,
    /// What the callbacks are handed on to after they are recorded (the session's own reactions).
    inner: Option<Arc<dyn MonitorEvents>>,
}

impl MonitorEvents for SessionEvents {
    fn on_first_match(&self) {
        self.timeline
            .add_for(self.session, "onFirstMatch", Value::Null);
        if let Some(inner) = &self.inner {
            inner.on_first_match();
        }
    }

    fn on_unavailable(&self) {
        self.timeline
            .add_for(self.session, "onUnavailable", Value::Null);
        if let Some(inner) = &self.inner {
            inner.on_unavailable();
        }
    }

    fn on_stopped(&self, reason: StopReason) {
        self.timeline.add_for(
            self.session,
            "onStopped",
            json!({ "reason": reason.as_str() }),
        );
        if let Some(inner) = &self.inner {
            inner.on_stopped(reason);
        }
    }
}

/// The process lister: answers its queue in order, one entry per poll. A poll the queue cannot answer fails by name and
/// is counted, so a poll a case did not script is loud (the TypeScript rejected `unscripted ps listing`).
pub struct ScriptedLister {
    queue: Mutex<VecDeque<Result<String, &'static str>>>,
    calls: AtomicUsize,
    unscripted: AtomicUsize,
}

impl ScriptedLister {
    pub fn new() -> Arc<ScriptedLister> {
        Arc::new(ScriptedLister {
            queue: Mutex::new(VecDeque::new()),
            calls: AtomicUsize::new(0),
            unscripted: AtomicUsize::new(0),
        })
    }

    /// Queues one poll's listing text.
    pub fn push_text(&self, text: String) {
        locked(&self.queue).push_back(Ok(text));
    }

    /// Queues one poll that fails (`ps` and the `pgrep` fallback both).
    pub fn push_failure(&self) {
        locked(&self.queue).push_back(Err(LISTING_UNAVAILABLE));
    }

    /// Entries queued and not yet consumed.
    pub fn pending(&self) -> usize {
        locked(&self.queue).len()
    }

    /// The polls made since the last call.
    pub fn take_calls(&self) -> usize {
        self.calls.swap(0, Ordering::SeqCst)
    }

    /// The polls made with nothing scripted for them since the last call.
    pub fn take_unscripted(&self) -> usize {
        self.unscripted.swap(0, Ordering::SeqCst)
    }
}

impl ProcessLister for ScriptedLister {
    fn list(&self) -> BoxFuture<Result<String, &'static str>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let next = locked(&self.queue).pop_front();
        if next.is_none() {
            self.unscripted.fetch_add(1, Ordering::SeqCst);
        }
        let answer = next.unwrap_or(Err("unscripted-listing"));
        Box::pin(async move { answer })
    }
}

/// One answer of the scripted server watch's lookup: a pid or none, or a rejection (`ServerAnswer`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScriptedAnswer {
    /// `findServerPid` answered this pid (`None`: it named no single wineserver).
    Pid(Option<String>),
    /// `findServerPid` rejected with this text.
    Rejects(String),
}

/// The rig's server watch (`recorder.serverWatch`): answers the scripted lookups in order, then none, and records each
/// call in the timeline at the moment it is made, as the TypeScript rig did.
pub struct ScriptedServerWatch {
    timeline: Arc<Timeline>,
    answers: Mutex<VecDeque<ScriptedAnswer>>,
    throws_on_gone: bool,
}

impl ScriptedServerWatch {
    pub fn new(
        timeline: Arc<Timeline>,
        answers: Vec<ScriptedAnswer>,
        throws_on_gone: bool,
    ) -> Arc<ScriptedServerWatch> {
        Arc::new(ScriptedServerWatch {
            timeline,
            answers: Mutex::new(answers.into()),
            throws_on_gone,
        })
    }
}

impl ServerWatch for ScriptedServerWatch {
    fn lookup(&self) -> BoxFuture<Result<Option<String>, String>> {
        let next = locked(&self.answers).pop_front();
        let answer = match next {
            Some(ScriptedAnswer::Rejects(text)) => {
                self.timeline
                    .add("findServerPid", json!({ "rejects": text }));
                Err(text)
            }
            Some(ScriptedAnswer::Pid(pid)) => {
                self.timeline.add("findServerPid", json!({ "answer": pid }));
                Ok(pid)
            }
            None => {
                self.timeline
                    .add("findServerPid", json!({ "answer": Value::Null }));
                Ok(None)
            }
        };
        Box::pin(async move { answer })
    }

    fn on_gone(&self, server_pid: &str) -> Result<(), String> {
        self.timeline
            .add("onServerGone", json!({ "serverPid": server_pid }));
        if self.throws_on_gone {
            Err("onServerGone failed".to_string())
        } else {
            Ok(())
        }
    }
}

/// One armed deadline of the rig's virtual timer (`deadlines[]` of a recorded result).
struct DeadlineEntry {
    key: String,
    state: &'static str,
    effect: Option<Arc<dyn Fn() + Send + Sync>>,
}

/// The five ports a fired deadline's effects run against, over the recording (96.2-05). The timer is virtual: nothing
/// fires until the replay's `fire` step calls [`DeadlineRig::fire`], as the TypeScript rig's `fire` step delivered the
/// frame by hand. The engine's own timer is held by `gamelib-engine`'s `launch::deadline` tests.
pub struct DeadlineRig {
    timeline: Arc<Timeline>,
    scripted: Arc<Scripted>,
    deadlines: Mutex<Vec<DeadlineEntry>>,
    /// The engine name of the selection the launch holds (`crossover`), `None` once cleared.
    selection: Mutex<Option<String>>,
    title: String,
    /// Every dialog shown: `{ kind, params }`.
    dialogs: Mutex<Vec<Value>>,
    acks: AtomicU32,
    /// Every exit settle the session scheduled: `{ op, appId, bottleName, delayMs, scheduled }` (the TypeScript rig's
    /// `settles`).
    settles: Mutex<Vec<Value>>,
}

impl DeadlineRig {
    /// A rig for a game titled `title`, answering from `scripted` and writing its order to `timeline`.
    pub fn new(timeline: Arc<Timeline>, scripted: Arc<Scripted>, title: &str) -> Arc<DeadlineRig> {
        Arc::new(DeadlineRig {
            timeline,
            scripted,
            deadlines: Mutex::new(Vec::new()),
            selection: Mutex::new(None),
            title: title.to_string(),
            dialogs: Mutex::new(Vec::new()),
            acks: AtomicU32::new(0),
            settles: Mutex::new(Vec::new()),
        })
    }

    /// The exit settles scheduled since the last call, as a recorded result spells them.
    pub fn take_settles(&self) -> Vec<Value> {
        std::mem::take(&mut *locked(&self.settles))
    }

    /// The launch holds an engine selection named `engine` (the rig's `select` step).
    pub fn select(&self, engine: &str) {
        *locked(&self.selection) = Some(engine.to_string());
    }

    /// The engine name the selection holds now.
    pub fn selection_name(&self) -> Option<String> {
        locked(&self.selection).clone()
    }

    /// `deadlines` as a recorded result spells it: `[{ key, state }]` in arm order.
    pub fn deadline_states(&self) -> Value {
        Value::Array(
            locked(&self.deadlines)
                .iter()
                .map(|d| json!({ "key": d.key, "state": d.state }))
                .collect(),
        )
    }

    /// The dialogs shown since the last call.
    pub fn take_dialogs(&self) -> Vec<Value> {
        std::mem::take(&mut *locked(&self.dialogs))
    }

    /// Delivers the fired frame for `key`: the armed deadline of the key (if any) becomes `fired` and its effect runs,
    /// on this thread, as the engine's timer task would run it. A key with no armed deadline does nothing.
    pub fn fire(&self, key: &str) {
        let effect = {
            let mut deadlines = locked(&self.deadlines);
            let Some(entry) = deadlines
                .iter_mut()
                .find(|d| d.key == key && d.state == "armed")
            else {
                return;
            };
            entry.state = "fired";
            entry.effect.take()
        };
        if let Some(effect) = effect {
            effect();
        }
    }

    /// One call across the TypeScript-to-Rust boundary: noted in order, asserted against the next recorded entry and
    /// answered with its reply.
    fn call(&self, channel: &str, args: Value) -> Result<Value, String> {
        self.timeline.note_order(format!("rust {channel}"));
        self.scripted.take(channel, vec![args])
    }

    fn cancel_armed(&self, app_id: &str, reason: CancelReason) -> bool {
        {
            let mut deadlines = locked(&self.deadlines);
            let Some(entry) = deadlines
                .iter_mut()
                .find(|d| d.key == app_id && d.state == "armed")
            else {
                return false;
            };
            entry.state = "cancelled";
            entry.effect = None;
        }
        self.call(
            "engine_deadline_cancel",
            json!({ "key": app_id, "reason": reason.as_str() }),
        )
        .is_ok_and(|reply| reply == json!(true))
    }
}

/// `facts` as the `steambridge_bottle_stop` wire spells them.
fn facts_json(facts: &BottleFacts) -> Value {
    json!({
        "protectedNames": facts.protected_names,
        "drmRunnerBinDir": facts.drm_runner_bin_dir,
        "registeredWineserverBin": facts.registered_wineserver_bin,
        "hintWineBins": facts.hint_wine_bins,
    })
}

impl SessionDeadline for DeadlineRig {
    fn arm(&self, app_id: &str, effect: Box<dyn Fn() + Send + Sync>) -> Result<(), String> {
        {
            let mut deadlines = locked(&self.deadlines);
            // The engine supersedes a deadline the key already holds, with no call of the session's.
            for earlier in deadlines
                .iter_mut()
                .filter(|d| d.key == app_id && d.state == "armed")
            {
                earlier.state = "cancelled";
                earlier.effect = None;
            }
            deadlines.push(DeadlineEntry {
                key: app_id.to_string(),
                state: "armed",
                effect: Some(Arc::from(effect)),
            });
        }
        self.call("engine_deadline_arm", json!({ "key": app_id }))
            .map(|_| ())
    }

    fn cancel(&self, app_id: &str, reason: CancelReason) -> bool {
        self.cancel_armed(app_id, reason)
    }

    fn stand_down(&self, app_id: &str) -> bool {
        self.cancel_armed(app_id, CancelReason::MonitorUnavailable)
    }
}

impl BottleControl for DeadlineRig {
    fn kill(&self, app_id: &str, facts: &BottleFacts, timeout_ms: u64) -> BoxFuture<bool> {
        // The monitor's Stop frame (its own callback) came first; from here the frames are the deadline's.
        self.timeline.mark_deadline_phase();
        let killed = self
            .call(
                "steambridge_bottle_stop",
                json!({
                    "mode": "kill",
                    "timeoutMs": timeout_ms,
                    "appId": app_id,
                    "facts": facts_json(facts),
                }),
            )
            .is_ok_and(|reply| reply["killed"] == json!(true));
        Box::pin(async move { killed })
    }

    fn stop(&self, app_id: &str, facts: &BottleFacts) -> BoxFuture<StopAnswer> {
        // The user's Stop of the app's own bottle (96.2-06): the same channel as the deadline's kill, in `stop` mode.
        let answer = match self.call(
            "steambridge_bottle_stop",
            json!({
                "appId": app_id,
                "mode": "stop",
                "facts": facts_json(facts),
            }),
        ) {
            Ok(reply) => match reply["status"].as_str() {
                Some("stopped") => StopAnswer::Stopped,
                Some("absent") => StopAnswer::Absent,
                _ => StopAnswer::Refused(reply["error"].as_str().unwrap_or_default().to_string()),
            },
            // A call the recording does not hold is already a problem of the step; the answer here is only a word.
            Err(error) => StopAnswer::Refused(error),
        };
        Box::pin(async move { answer })
    }

    fn settle_schedule(&self, app_id: &str, bottle: &str) -> bool {
        locked(&self.settles).push(json!({
            "op": "schedule",
            "appId": app_id,
            "bottleName": bottle,
            "delayMs": SETTLE_DELAY_MS,
            "scheduled": true,
        }));
        true
    }

    fn settle_cancel(&self, _app_id: &str) -> BoxFuture<bool> {
        Box::pin(async { true })
    }
}

impl HelperControl for DeadlineRig {
    fn ensure(&self, app_id: &str, offline: bool) -> BoxFuture<EnsureAnswer> {
        // The recorded reply is `{ status, ready, port?, secret? }` with the secret redacted (`<secret>`): a ready one is
        // answered with a secret the rig mints, which the op hands to the cfg writer as it would the helper's own.
        let answer = match self.call(
            "steambridge_helper_ensure",
            json!({ "appId": app_id, "offline": offline }),
        ) {
            Ok(reply) => {
                let status = reply["status"].as_str().unwrap_or_default().to_string();
                let port = reply["port"].as_u64().and_then(|p| u16::try_from(p).ok());
                let ready_status = match status.as_str() {
                    "ready" => Some(ReadyStatus::Ready),
                    "fallback-identity" => Some(ReadyStatus::FallbackIdentity),
                    _ => None,
                };
                match (reply["ready"] == json!(true), ready_status, port) {
                    (true, Some(status), Some(port)) => EnsureAnswer::Ready {
                        status,
                        port,
                        secret: new_secret().expect("the OS RNG answers"),
                    },
                    _ => EnsureAnswer::NotReady { status },
                }
            }
            // A recorded rejection is the ensure's own word; a call the recording does not hold is already a problem
            // of the step, and reads here as a rejection too.
            Err(word) => EnsureAnswer::Rejected(match word.as_str() {
                "steambridge:not-ready" => gamelib_steambridge::ops::NOT_READY,
                "steambridge:shutting-down" => gamelib_steambridge::ops::SHUTTING_DOWN,
                _ => "rejected",
            }),
        };
        Box::pin(async move { answer })
    }

    fn stop(&self, app_id: &str) -> BoxFuture<bool> {
        let stopped = self
            .call("steambridge_helper_stop", json!({ "appId": app_id }))
            .is_ok_and(|reply| reply["stopped"] == json!(true));
        Box::pin(async move { stopped })
    }
}

impl SessionLibrary for DeadlineRig {
    fn mark_failed(&self, app_id: &str) -> BoxFuture<()> {
        let _ = self.call(
            "steamlib_bridge_failed",
            json!({ "appId": app_id, "op": "mark" }),
        );
        Box::pin(async {})
    }

    fn set_running(&self, app_id: &str, running: bool) {
        let op = if running { "set" } else { "clear" };
        let _ = self.call(
            "steamlib_bridge_running",
            json!({ "appId": app_id, "op": op }),
        );
    }

    fn title(&self, _app_id: &str) -> String {
        self.title.clone()
    }

    fn selection_label(&self, _app_id: &str) -> Option<String> {
        self.selection_name()
            .map(|engine| format!("engine={engine} build=25.0.0 reason=cx-healthy"))
    }

    fn clear_selection(&self, app_id: &str) -> BoxFuture<()> {
        let _ = self.call("engine_selection_clear", json!({ "key": app_id }));
        *locked(&self.selection) = None;
        Box::pin(async {})
    }
}

/// The engine ops a session effect makes itself (the running-games ledger's stop mark the fired deadline sends since quick
/// 261211-9uv), asserted against the recording like every other call.
impl BridgeEngine for DeadlineRig {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.call(op, args)
    }
}

impl SessionDialogs for DeadlineRig {
    fn show(
        &self,
        _app_id: &str,
        kind: &str,
        title_key: &str,
        body_key: &str,
        params: &Map<String, Value>,
    ) {
        // The toast and the dialog frame: the TypeScript's `showEngineDialog` sent both, the toast first. The frame
        // carries an ack id the Rust dialog port has no use for (a seam translation).
        self.timeline.note_order("toast");
        self.scripted.record_notify(title_key, body_key);
        let ack = self.acks.fetch_add(1, Ordering::SeqCst) + 1;
        self.timeline.push_late(
            "showDialog",
            json!([title_key, body_key, "MESSAGE", null, format!("ack-{ack}")]),
        );
        locked(&self.dialogs).push(json!({ "kind": kind, "params": params }));
    }
}

/// The shared-redist pass answered from the recording (96.2-08): the op's arguments are held to the next recorded
/// `steambridge_redist_install` call, which answers its recorded reply or rejection. A replay can arm
/// [`ReplayRedist::fire_after`]: the engine's deadline then fires inside the pass, after the call is taken and before it
/// answers, as the recorded `deadline-fires-before-first-match` step's order shows.
pub struct ReplayRedist {
    scripted: Arc<Scripted>,
    after: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    calls: AtomicUsize,
}

impl ReplayRedist {
    pub fn new(scripted: Arc<Scripted>) -> Arc<ReplayRedist> {
        Arc::new(ReplayRedist {
            scripted,
            after: Mutex::new(None),
            calls: AtomicUsize::new(0),
        })
    }

    /// Runs `hook` once, inside the pass, after its recorded call was taken and before it answers.
    pub fn fire_after(&self, hook: Box<dyn FnOnce() + Send>) {
        *locked(&self.after) = Some(hook);
    }

    /// How many times the pass ran.
    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl RedistRun for ReplayRedist {
    fn run(&self, args: &Value) -> Result<Value, String> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let reply = self
            .scripted
            .take("steambridge_redist_install", vec![args.clone()]);
        let hook = locked(&self.after).take();
        if let Some(hook) = hook {
            hook();
        }
        reply
    }
}

/// What one spawn asked for and what the session looked like at that moment.
pub struct SpawnSeen {
    /// The spec as the recording's `wineLaunches` entry spells it (`settings` reduced as the TypeScript rig reduced them).
    pub spec: Value,
    /// A monitor was attached to the session before the spawn (51-23).
    pub monitor_attached: bool,
    /// The session held its launch record at the spawn.
    pub launch_held: bool,
    /// The registry's phase word at the spawn.
    pub phase: Option<&'static str>,
}

/// The wine launcher of a replay: records every spawn and answers a child whose exit the replay delivers ([`ReplayWine::settle`],
/// [`ReplayWine::reject`]; until then the game is running and the launcher never exits), or a refusal when told to.
pub struct ReplayWine {
    registry: Arc<Registry>,
    seen: Mutex<Vec<SpawnSeen>>,
    refuse: AtomicBool,
    /// The exit of each child spawned, in spawn order: taken when the replay delivers it.
    exits: Mutex<Vec<Option<tokio::sync::oneshot::Sender<WineExit>>>>,
}

impl ReplayWine {
    pub fn new(registry: Arc<Registry>) -> Arc<ReplayWine> {
        Arc::new(ReplayWine {
            registry,
            seen: Mutex::new(Vec::new()),
            refuse: AtomicBool::new(false),
            exits: Mutex::new(Vec::new()),
        })
    }

    /// The next spawn is refused with a fixed word.
    pub fn refuse_next(&self) {
        self.refuse.store(true, Ordering::SeqCst);
    }

    /// The spawns since the last call.
    pub fn take_seen(&self) -> Vec<SpawnSeen> {
        std::mem::take(&mut *locked(&self.seen))
    }

    /// How many children have been spawned.
    pub fn children(&self) -> usize {
        locked(&self.exits).len()
    }

    fn deliver(&self, session: Option<usize>, exit: WineExit) -> bool {
        let mut exits = locked(&self.exits);
        let at = session.unwrap_or_else(|| exits.len().saturating_sub(1));
        match exits.get_mut(at).and_then(Option::take) {
            Some(tx) => tx.send(exit).is_ok(),
            None => false,
        }
    }

    /// Delivers the exit of child `session` (default the newest): the launcher settled with `code` (`None`: a signal).
    pub fn settle(&self, session: Option<usize>, code: Option<i32>) -> bool {
        self.deliver(session, WineExit { code, error: None })
    }

    /// Delivers the end of child `session` (default the newest) as a rejection: it could not be waited for.
    pub fn reject(&self, session: Option<usize>) -> bool {
        self.deliver(
            session,
            WineExit {
                code: None,
                error: Some("scripted-wine-rejected".to_string()),
            },
        )
    }
}

/// `settings` reduced as the TypeScript rig's `reducedSettings` did: the wine installation, the bottle, the prefix
/// (`null` when empty) and the user's environment entries.
pub fn reduced_settings(settings: &gamelib_wine::wine_cmd::env::GameSettingsView) -> Value {
    let wine = &settings.wine_version;
    let mut installation = Map::new();
    installation.insert("bin".to_string(), json!(wine.bin));
    installation.insert("name".to_string(), json!(wine.name));
    installation.insert(
        "type".to_string(),
        serde_json::to_value(wine.kind).unwrap_or(Value::Null),
    );
    if let Some(server) = &wine.wineserver {
        installation.insert("wineserver".to_string(), json!(server));
    }
    json!({
        "wineVersion": installation,
        "wineCrossoverBottle": settings.wine_crossover_bottle,
        "winePrefix": if settings.wine_prefix.is_empty() { Value::Null } else { json!(settings.wine_prefix) },
        "env": settings
            .environment_options
            .iter()
            .map(|e| json!({ "key": e.key, "value": e.value }))
            .collect::<Vec<_>>(),
    })
}

impl WineLaunch for ReplayWine {
    fn spawn(&self, spec: WineLaunchSpec) -> Result<WineChild, String> {
        locked(&self.seen).push(SpawnSeen {
            spec: json!({
                "commandParts": spec.command_parts,
                "startFolder": spec.start_folder,
                "wait": spec.wait,
                "protonVerb": spec.proton_verb,
                "skipPrefixCheck": spec.skip_prefix_check,
                "settings": reduced_settings(&spec.settings),
                "hasOutputSink": spec.wine_log.is_some() || spec.forward_shim_trace,
            }),
            monitor_attached: self
                .registry
                .monitor_of(&spec.app_id, spec.generation)
                .is_some(),
            launch_held: self.registry.launch_bottle(&spec.app_id).is_some(),
            phase: self.registry.monitor_phase(&spec.app_id),
        });
        if self.refuse.swap(false, Ordering::SeqCst) {
            return Err("scripted-spawn-refused".to_string());
        }
        // The game is running: the launcher's exit arrives only when the replay delivers it.
        let (tx, rx) = tokio::sync::oneshot::channel::<WineExit>();
        locked(&self.exits).push(Some(tx));
        let exit: BoxFuture<WineExit> = Box::pin(async move {
            match rx.await {
                Ok(exit) => exit,
                Err(_) => std::future::pending().await,
            }
        });
        Ok(WineChild { exit })
    }
}

/// A process listing that never answers: the session's real monitor makes its calls and waits on them for good, so it
/// sees no game process and stops nothing by itself. A replay fires the monitor's callbacks by hand, as the TypeScript
/// rig fired its fake monitor's, and reads [`HeldLister::calls`] to see a launcher-exit check was asked for (the recorded
/// `launcherExited` event).
pub struct HeldLister {
    calls: AtomicUsize,
}

impl HeldLister {
    pub fn new() -> Arc<HeldLister> {
        Arc::new(HeldLister {
            calls: AtomicUsize::new(0),
        })
    }

    /// The listings asked for so far.
    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl ProcessLister for HeldLister {
    fn list(&self) -> BoxFuture<Result<String, &'static str>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Box::pin(std::future::pending())
    }
}

/// The sidecar frames a session sent, in order: `(channel, payload)` each.
pub struct RecordingSidecar {
    frames: Mutex<Vec<(String, Value)>>,
}

impl RecordingSidecar {
    pub fn new() -> Arc<RecordingSidecar> {
        Arc::new(RecordingSidecar {
            frames: Mutex::new(Vec::new()),
        })
    }

    /// The frames sent since the last call.
    pub fn take(&self) -> Vec<(String, Value)> {
        std::mem::take(&mut *locked(&self.frames))
    }
}

impl SidecarFrames for RecordingSidecar {
    fn send(&self, channel: &str, payload: Value) {
        locked(&self.frames).push((channel.to_string(), payload));
    }
}
