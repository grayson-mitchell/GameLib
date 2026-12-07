//! The mirror protocol: how the owner's changes reach the sidecar's read-only copy (Phase 89, D-01, D-02).
//!
//! # Frames
//!
//! Every op that moves `rev` appends, under the owner lock, one [`MirrorFrame`]: `{ rev, full, upserts,
//! removed, syncedAt?, bridgeFailed?, updates? }`. A Refresh is one frame, whatever it touched. An op
//! that changes only a native-install flag moves `rev` and so sends a frame with nothing in it, which
//! keeps the revs of consecutive frames gapless: a mirror that sees a gap knows it lost one.
//!
//! - `upserts` are whole entries; `removed` are appIds.
//! - `bridgeFailed`, when present, is the whole bridge-failed set (it is small, and a set sent whole needs
//!   no merge rule).
//! - `updates`, when present, is a list of `{ appId, state }`: a state replaces the app's, `null` drops it.
//! - `full: true` means the frame is the whole picture (every entry in order, the whole set, every update
//!   state): the mirror replaces what it holds. [`Owner::resend_full`] queues one, and so does an overflow.
//!
//! # The writer queue (D-02, Pitfall 7, 80-REVIEW B/WR-01)
//!
//! Frames are appended under the owner lock, so they are queued in `rev` order, and written to the
//! sidecar by one thread that holds no owner lock (`OwnerHost::send_frame` can block on a pipe whose
//! reader has stalled, and a blocked write under the lock would stop every op). The queue is bounded by
//! [`MIRROR_QUEUE_CAP`]: when a frame would overflow it, every queued frame is dropped and one `full:
//! true` frame at the current `rev` is queued instead (latest wins). The writer holds a
//! `steamlib-mirror` shutdown registrant only while frames are queued or being written, and drops what is
//! queued when the shutdown token is cancelled.
//!
//! Frames travel as `serde_json::Value`, so the key order inside one entry is by key. The order that
//! matters, the order of `upserts` and of a full frame's entries, is kept.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use gamelib_core::shutdown::{Registrant, Shutdown};
use gamelib_store::json::Json;
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::owner::{Inner, Owner, OwnerHost, State};
use crate::updates::UpdateState;

/// The most frames the queue holds before it collapses to one full frame.
pub const MIRROR_QUEUE_CAP: usize = 64;

/// The sidecar channel every frame goes out on.
pub const MIRROR_FRAME_CHANNEL: &str = "steamLibraryChanged";

/// The registrant the writer holds while frames are queued or being written.
const REGISTRANT_NAME: &str = "steamlib-mirror";

/// How long an idle writer sleeps between looks at the shutdown token and the owner it serves.
const IDLE_TICK: Duration = Duration::from_millis(500);

/// One change to an app's update state, as a frame carries it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateChange {
    pub app_id: String,
    /// `None` drops the app's state.
    pub state: Option<UpdateState>,
}

/// One `steamLibraryChanged` frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MirrorFrame {
    /// The owner's `rev` after the change the frame carries.
    pub rev: u64,
    /// The frame is the whole picture: the mirror replaces what it holds.
    pub full: bool,
    pub upserts: Vec<Json>,
    pub removed: Vec<String>,
    pub synced_at: Option<u64>,
    /// The whole bridge-failed set, when it changed.
    pub bridge_failed: Option<Vec<String>>,
    pub updates: Option<Vec<UpdateChange>>,
}

impl MirrorFrame {
    /// A frame with nothing in it but the `rev`.
    pub fn at(rev: u64) -> MirrorFrame {
        MirrorFrame {
            rev,
            ..MirrorFrame::default()
        }
    }

    /// A frame carrying these upserts.
    pub fn upserting(rev: u64, upserts: Vec<Json>) -> MirrorFrame {
        MirrorFrame {
            rev,
            upserts,
            ..MirrorFrame::default()
        }
    }

    /// The frame's wire form. Optional members are absent, not `null`, when the frame does not carry them.
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("rev".to_string(), json!(self.rev));
        m.insert("full".to_string(), json!(self.full));
        m.insert(
            "upserts".to_string(),
            Value::Array(self.upserts.iter().map(Json::to_value).collect()),
        );
        m.insert("removed".to_string(), json!(self.removed));
        if let Some(at) = self.synced_at {
            m.insert("syncedAt".to_string(), json!(at));
        }
        if let Some(ids) = &self.bridge_failed {
            m.insert("bridgeFailed".to_string(), json!(ids));
        }
        if let Some(updates) = &self.updates {
            m.insert(
                "updates".to_string(),
                serde_json::to_value(updates).unwrap_or(Value::Null),
            );
        }
        Value::Object(m)
    }
}

/// What `steamlib_snapshot` answers: the whole library and what rides with it, at one `rev`.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub rev: u64,
    /// Every entry, in order.
    pub games: Vec<Json>,
    pub synced_at: Option<u64>,
    pub bridge_failed: Vec<String>,
    /// Every update state the owner holds, by appId.
    pub updates: Vec<UpdateState>,
}

impl Snapshot {
    /// The snapshot's wire form. `syncedAt` is `null` when no Refresh is recorded.
    pub fn to_value(&self) -> Value {
        json!({
            "rev": self.rev,
            "games": self.games.iter().map(Json::to_value).collect::<Vec<_>>(),
            "syncedAt": self.synced_at,
            "bridgeFailed": self.bridge_failed,
            "updates": self.updates,
        })
    }
}

/// The queue the owner appends to and the writer drains. Guarded by its own mutex, always taken after the
/// owner's (an op holds the owner lock while it appends); the writer takes it alone.
pub(crate) struct MirrorShared {
    q: Mutex<MirrorQueue>,
    /// Signalled when a frame is queued or the queue is closed.
    wake: Condvar,
    /// Signalled when the queue has emptied and nothing is being written.
    idle: Condvar,
}

struct MirrorQueue {
    frames: VecDeque<MirrorFrame>,
    /// The writer has popped a frame and is inside `send_frame`.
    sending: bool,
    /// The owner is gone, or the exit began: the writer has ended and nothing more is queued.
    closed: bool,
    /// Held while frames are queued or being written.
    registrant: Option<Registrant>,
    /// How many times the queue collapsed to a full frame (diagnostics and tests).
    overflows: u64,
}

impl MirrorShared {
    pub(crate) fn new() -> MirrorShared {
        MirrorShared {
            q: Mutex::new(MirrorQueue {
                frames: VecDeque::new(),
                sending: false,
                closed: false,
                registrant: None,
                overflows: 0,
            }),
            wake: Condvar::new(),
            idle: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, MirrorQueue> {
        self.q.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The owner is dropped: end the writer.
    pub(crate) fn close(&self) {
        self.lock().closed = true;
        self.wake.notify_all();
        self.idle.notify_all();
    }
}

impl Inner {
    /// The whole picture at the current `rev`.
    fn full_frame(st: &State) -> MirrorFrame {
        MirrorFrame {
            rev: st.rev,
            full: true,
            upserts: st.entries.values().map(|s| s.entry.clone()).collect(),
            removed: Vec::new(),
            synced_at: st.synced_at,
            bridge_failed: Some(st.session.bridge_failed_ids()),
            updates: Some(
                st.updates
                    .states()
                    .into_iter()
                    .map(|s| UpdateChange {
                        app_id: s.app_id.clone(),
                        state: Some(s),
                    })
                    .collect(),
            ),
        }
    }

    /// Appends `frame` to the writer queue. The caller holds the owner lock (`st`), so frames are queued
    /// in `rev` order. A frame that would overflow the queue is replaced, with everything queued, by one
    /// full frame at the current `rev`.
    pub(crate) fn mirror_push(&self, st: &State, frame: MirrorFrame) {
        let mut q = self.mirror.lock();
        if q.closed {
            return;
        }
        if q.registrant.is_none() {
            q.registrant = Some(self.shutdown.register(REGISTRANT_NAME));
        }
        if q.frames.len() >= MIRROR_QUEUE_CAP {
            q.frames.clear();
            q.overflows += 1;
            q.frames.push_back(Inner::full_frame(st));
        } else {
            q.frames.push_back(frame);
        }
        drop(q);
        self.mirror.wake.notify_one();
    }

    /// Queues one full frame at the current `rev`, dropping what is queued: it says everything they did.
    pub(crate) fn mirror_push_full(&self, st: &State) {
        let mut q = self.mirror.lock();
        if q.closed {
            return;
        }
        if q.registrant.is_none() {
            q.registrant = Some(self.shutdown.register(REGISTRANT_NAME));
        }
        q.frames.clear();
        q.frames.push_back(Inner::full_frame(st));
        drop(q);
        self.mirror.wake.notify_one();
    }
}

/// The writer: one thread, no owner lock held while it writes.
pub(crate) fn run_writer(shared: Arc<MirrorShared>, host: Arc<dyn OwnerHost>, shutdown: Shutdown) {
    let token = shutdown.token();
    loop {
        let frame = {
            let mut q = shared.lock();
            loop {
                if q.closed || token.is_cancelled() {
                    // Closed for good: an op after the exit began must not register a holder nobody
                    // would ever release.
                    q.closed = true;
                    q.frames.clear();
                    q.registrant = None;
                    q.sending = false;
                    shared.idle.notify_all();
                    // Closed (the owner is gone) or the exit began: nothing more is wanted.
                    return;
                }
                if let Some(frame) = q.frames.pop_front() {
                    q.sending = true;
                    break frame;
                }
                q.registrant = None;
                shared.idle.notify_all();
                let (guard, _) = shared
                    .wake
                    .wait_timeout(q, IDLE_TICK)
                    .unwrap_or_else(|e| e.into_inner());
                q = guard;
            }
        };
        host.send_frame(MIRROR_FRAME_CHANNEL, vec![frame.to_value()]);
        let mut q = shared.lock();
        q.sending = false;
        if q.frames.is_empty() {
            q.registrant = None;
            shared.idle.notify_all();
        }
    }
}

impl Owner {
    /// The whole library and what rides with it, at one `rev` (`steamlib_snapshot`).
    pub fn snapshot(&self) -> Snapshot {
        let st = self.inner.lock();
        Snapshot {
            rev: st.rev,
            games: st.entries.values().map(|s| s.entry.clone()).collect(),
            synced_at: st.synced_at,
            bridge_failed: st.session.bridge_failed_ids(),
            updates: st.updates.states(),
        }
    }

    /// Queues one full frame at the current `rev`, ahead of nothing and behind nothing: what was queued
    /// is dropped, as the full frame says it all. The shell calls it when the sidecar says READY, because
    /// a frame sent before the sidecar existed was dropped.
    pub fn resend_full(&self) {
        let st = self.inner.lock();
        self.inner.mirror_push_full(&st);
    }

    /// Waits until every queued frame has been handed to the host, or `bound` passes. Returns whether
    /// the queue emptied. For tests and for a caller that wants its frames out before it goes on.
    pub fn wait_mirror_idle(&self, bound: Duration) -> bool {
        let deadline = Instant::now() + bound;
        let shared = &self.inner.mirror;
        let mut q = shared.lock();
        loop {
            if q.frames.is_empty() && !q.sending {
                return true;
            }
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            let (guard, _) = shared
                .idle
                .wait_timeout(q, deadline - now)
                .unwrap_or_else(|e| e.into_inner());
            q = guard;
        }
    }

    /// How many frames wait in the queue (not counting one being written).
    pub fn mirror_queued(&self) -> usize {
        self.inner.mirror.lock().frames.len()
    }

    /// How many times the queue collapsed to one full frame.
    pub fn mirror_overflows(&self) -> u64 {
        self.inner.mirror.lock().overflows
    }
}
