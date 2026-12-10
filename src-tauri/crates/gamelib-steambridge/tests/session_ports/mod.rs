//! Recording ports for the session monitor's replay (96.2-03): the frontend, the window raiser, the play-session record
//! and the process lister the Rust monitor runs against, and the monitor's own callbacks, all writing one ordered
//! timeline in the shape the TypeScript recorder wrote it (`recordMonitorCallbacks` in `sessionRig.ts`).
//!
//! Every entry carries the virtual time (milliseconds since the timeline was made, on the paused tokio clock) and the
//! session it belongs to. A frame, a raise and a play-session record belong to the NEWEST session when they are made, as
//! in the TypeScript; a callback belongs to the session whose `start` handed it over, so a superseded loop that spoke
//! late would be seen under its own number.
//!
//! Nothing here reads a path or spawns a process, and nothing derives `Debug` (T-28-04).
#![allow(dead_code)]

use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use gamelib_core::process::BoxFuture;
use gamelib_steambridge::session::monitor::{
    MonitorEvents, StopReason, RUNS_FOR_ME_AUTO_THRESHOLD_MS,
};
use gamelib_steambridge::session::ports::{
    PlaySessions, ProcessLister, RaiseTarget, WindowRaiser, LISTING_UNAVAILABLE,
};
use gamelib_steambridge::session::server_watch::ServerWatch;
use gamelib_steaminstall::ports::Frontend;
use serde_json::{json, Value};
use tokio::time::Instant;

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
        })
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
        let session = self.session.fetch_add(1, Ordering::SeqCst) + 1;
        Arc::new(SessionEvents {
            timeline: self.clone(),
            session,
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
}

impl MonitorEvents for SessionEvents {
    fn on_first_match(&self) {
        self.timeline
            .add_for(self.session, "onFirstMatch", Value::Null);
    }

    fn on_unavailable(&self) {
        self.timeline
            .add_for(self.session, "onUnavailable", Value::Null);
    }

    fn on_stopped(&self, reason: StopReason) {
        self.timeline.add_for(
            self.session,
            "onStopped",
            json!({ "reason": reason.as_str() }),
        );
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
