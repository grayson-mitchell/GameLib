//! The session flags: which apps have a native install in flight (D-03 group 2, D-26).
//!
//! Rust owns the flags and the TS keeps the promise-bearing join tables (`nativeInstallsInFlight`,
//! `bridgeLaunchesInFlight`, `bridgeLaunchBottles`): a promise cannot cross the process boundary, a flag
//! can. The install poll reads [`Owner::native_in_flight`] every tick.
//!
//! # Why three max registers
//!
//! The TS used to push `{appId, inFlight}` down one promise chain so that a fast set then delete could
//! not land in Rust as false-then-true (80-REVIEW C-WR-06). That ordering lived in the sender. Here it
//! lives in the receiver. Per appId the owner keeps three registers, `begun`, `ended` and `aborted`.
//! Each op carries the token of the run it belongs to (the TS gives every `Begin` a fresh per-boot
//! counter value and sends `End` and `Aborted` with the token of the `Begin` they close), and raises its
//! register to `max(register, token)`:
//!
//! - in flight is `begun > ended`;
//! - aborted is `aborted == begun` while in flight.
//!
//! A register only rises, and `max` is commutative, associative and idempotent, so any delivery order of
//! one sequence converges on the same registers and therefore the same flags. An `End` that arrives
//! before its `Begin` leaves `ended` at the run's token, and the `Begin` that follows cannot lift
//! `begun` above it: the app is not in flight, which is the in-order answer. The registers are never
//! removed, because dropping one would forget the `End` that makes a late `Begin` harmless.
//!
//! Tokens are positive. A token of 0 cannot raise a register and is ignored.
//!
//! The bridge-failed set (`bridgeFailedThisSession`) is a plain set with no run behind it. Its `Mark` and
//! `Clear` do not commute (mark then clear is not clear then mark), so unlike the native flags it relies
//! on being delivered in the order the TS made the calls: the TS sends them from one async function
//! each, never concurrently for one appId.
//!
//! The bridge-running set (90.2-07, ruling 5, D-17) is the owner's copy of the union of the TS
//! `bridgeLaunchesInFlight` and `bridgeLaunchBottles` tables: the appIds of bridged games GameLib launched this boot
//! that are still starting or running. The TS writes it through one `set`/`clear` pair after each table change, and the
//! Mac Steam restart check reads [`Owner::running_bridged_app_id`] instead of asking the TS (Rust never calls TS). Like
//! the tables it mirrors it is per-boot: it is never persisted, and the shell empties it when the sidecar's stdout ends
//! ([`Owner::clear_bridge_running`]), because the tables die with the sidecar.
//!
//! The bridge-session set (96.2-10, plan-time decision Q5) is the Rust session registry's own: the appIds of bridged
//! sessions that are live in Rust. It sits beside the bridge-running set and [`Owner::running_bridged_app_id`] answers
//! the lowest appId of the union. A sidecar EOF empties only the TS set, because a Rust session survives the sidecar:
//! it keeps refusing a Mac Steam restart for as long as it runs.
//!
//! # An op that never arrives
//!
//! The registers make the ORDER of delivery irrelevant. They cannot recover a message that is lost: an
//! `End` that never arrives leaves the app in flight until the `End` of a later run of that app. The
//! only realistic loss is the transport's own 60 s timeout on a pipe frame, so the TS sender
//! (`TokenedInFlightMap`) sends a rejected `End` once more with the token of the run it closes. `max`
//! makes the second `End` a no-op if the first did arrive, and harmless to a newer run, whose `begun` is
//! higher. The pin is `a_lost_end_that_is_sent_again_never_ends_a_newer_run` in `golden_session`.
//!
//! The owner does not time a flag out. A native download runs with no install poll behind it (the poll
//! starts after the depot download has finished) and a token is linked to no poll run (D-29), so nothing
//! here tells a lost `End` from a long download, and clearing a live flag would let the poll's grace
//! window stop a poll while the download still runs.

use std::collections::{BTreeSet, HashMap};

use indexmap::IndexSet;

use crate::mirror::MirrorFrame;
use crate::owner::Owner;

/// An appId longer than this is not an appId; the op is ignored, so a bad caller cannot grow the
/// registers with arbitrary text.
pub const SESSION_APP_ID_MAX_BYTES: usize = 64;

/// The three ops a native install sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NativeOp {
    /// The install began: the run with this token is in flight.
    Begin,
    /// The install ended (finished, failed or was cancelled): the run with this token is over.
    End,
    /// The user stopped the install: the run with this token is aborting.
    Aborted,
}

/// What the owner holds per appId.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NativeRegisters {
    pub begun: u64,
    pub ended: u64,
    pub aborted: u64,
}

impl NativeRegisters {
    /// Raises the register `op` names to `max(register, token)`. Returns whether it rose.
    pub fn raise(&mut self, op: NativeOp, token: u64) -> bool {
        let register = match op {
            NativeOp::Begin => &mut self.begun,
            NativeOp::End => &mut self.ended,
            NativeOp::Aborted => &mut self.aborted,
        };
        if token > *register {
            *register = token;
            true
        } else {
            false
        }
    }

    /// A run began that has not ended.
    pub fn in_flight(&self) -> bool {
        self.begun > self.ended
    }

    /// The run in flight was stopped.
    pub fn is_aborted(&self) -> bool {
        self.in_flight() && self.aborted == self.begun
    }
}

/// The session flags of every app.
#[derive(Debug, Default)]
pub struct SessionFlags {
    native: HashMap<String, NativeRegisters>,
    /// `bridgeFailedThisSession`, in the insertion order a JS `Set` iterates.
    bridge_failed: IndexSet<String>,
    /// The appIds of bridged games launched this boot that are still starting or running (ruling 5). Ordered, so the
    /// lowest is the first member. Never persisted.
    bridge_running: BTreeSet<u32>,
    /// The appIds of bridged sessions the Rust session registry holds live (96.2-10, plan-time decision Q5). A set of its
    /// own, beside `bridge_running`: the sidecar's EOF empties the TS set because the TS tables died with the sidecar,
    /// but a Rust session outlives the sidecar, so [`SessionFlags::clear_bridge_running`] leaves this one alone. Never
    /// persisted.
    bridge_sessions: BTreeSet<u32>,
}

impl SessionFlags {
    pub fn new() -> SessionFlags {
        SessionFlags::default()
    }

    /// Applies one op and returns the flags it leaves: `(in_flight, aborted)`. `changed` is whether those
    /// flags differ from before it (a register can rise without the flags moving, an `End` that arrives
    /// before its `Begin`).
    pub fn apply(&mut self, app_id: &str, token: u64, op: NativeOp) -> NativeFlagsChange {
        let before = self.flags(app_id);
        if token > 0 && !app_id.is_empty() && app_id.len() <= SESSION_APP_ID_MAX_BYTES {
            self.native
                .entry(app_id.to_string())
                .or_default()
                .raise(op, token);
        }
        let after = self.flags(app_id);
        NativeFlagsChange {
            in_flight: after.0,
            aborted: after.1,
            changed: before != after,
        }
    }

    /// `(in_flight, aborted)` for `app_id`; an app never heard of is not in flight.
    pub fn flags(&self, app_id: &str) -> (bool, bool) {
        self.native
            .get(app_id)
            .map(|r| (r.in_flight(), r.is_aborted()))
            .unwrap_or((false, false))
    }

    pub fn native_in_flight(&self, app_id: &str) -> bool {
        self.flags(app_id).0
    }

    /// Marks or clears `app_id` in the bridge-failed set. Returns whether the set changed.
    pub fn bridge_failed_op(&mut self, app_id: &str, op: BridgeFailedOp) -> bool {
        if app_id.is_empty() || app_id.len() > SESSION_APP_ID_MAX_BYTES {
            return false;
        }
        match op {
            BridgeFailedOp::Mark => self.bridge_failed.insert(app_id.to_string()),
            BridgeFailedOp::Clear => self.bridge_failed.shift_remove(app_id),
        }
    }

    pub fn is_bridge_failed(&self, app_id: &str) -> bool {
        self.bridge_failed.contains(app_id)
    }

    /// The marked appIds, in the order they were marked.
    pub fn bridge_failed_ids(&self) -> Vec<String> {
        self.bridge_failed.iter().cloned().collect()
    }

    /// Sets or clears `app_id` in the bridge-running set. `None` when `app_id` is not a positive numeric appId (one to
    /// ten ASCII digits that fit a `u32` and are not 0): the set is then unchanged. Otherwise whether the app is in the
    /// set after the op.
    pub fn bridge_running_op(&mut self, app_id: &str, op: BridgeRunningOp) -> Option<bool> {
        let id = bridge_app_id(app_id)?;
        match op {
            BridgeRunningOp::Set => self.bridge_running.insert(id),
            BridgeRunningOp::Clear => self.bridge_running.remove(&id),
        };
        Some(self.bridge_running.contains(&id))
    }

    /// Sets (`live`) or clears `app_id` in the bridge-session set. `None` when `app_id` is not a positive numeric appId (the
    /// set is then unchanged); otherwise whether the app is in the set after the call.
    pub fn bridge_session_op(&mut self, app_id: &str, live: bool) -> Option<bool> {
        let id = bridge_app_id(app_id)?;
        if live {
            self.bridge_sessions.insert(id);
        } else {
            self.bridge_sessions.remove(&id);
        }
        Some(self.bridge_sessions.contains(&id))
    }

    /// The lowest appId of the union of the bridge-running set (the TS tables' mirror) and the bridge-session set (the Rust
    /// session registry's), or 0 when both are empty: the TS `runningBridgedAppId`'s answer, which picks the lowest positive
    /// appId so the answer is deterministic.
    pub fn running_bridged_app_id(&self) -> u32 {
        let ts = self.bridge_running.first().copied();
        let rust = self.bridge_sessions.first().copied();
        match (ts, rust) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => 0,
        }
    }

    /// Empties the bridge-running set (the TS tables' mirror) and returns how many appIds it held. The bridge-session
    /// set is left alone (96.2 plan-time decision Q5): a Rust session outlives a dead sidecar, so a sidecar EOF forgets
    /// no live session and a Mac Steam restart stays refused while one runs.
    pub fn clear_bridge_running(&mut self) -> usize {
        let held = self.bridge_running.len();
        self.bridge_running.clear();
        held
    }

    /// The registers of `app_id`, for the tests.
    pub fn registers(&self, app_id: &str) -> Option<NativeRegisters> {
        self.native.get(app_id).copied()
    }
}

/// What [`SessionFlags::apply`] reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeFlagsChange {
    pub in_flight: bool,
    pub aborted: bool,
    pub changed: bool,
}

/// The two ops on the bridge-failed set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BridgeFailedOp {
    Mark,
    Clear,
}

/// The two ops on the bridge-running set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BridgeRunningOp {
    Set,
    Clear,
}

/// `app_id` as a positive `u32`: one to ten ASCII digits (the dispatch's numeric rule), not 0, no larger than
/// `u32::MAX` (a Steam appId is a `u32`). `None` otherwise.
pub fn bridge_app_id(app_id: &str) -> Option<u32> {
    if !(1..=10).contains(&app_id.len()) || !app_id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    app_id.parse::<u32>().ok().filter(|id| *id > 0)
}

/// What a session op reports: the owner's `rev` after it and the app's flags (read-your-writes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionReply {
    pub rev: u64,
    pub in_flight: bool,
    pub aborted: bool,
    /// Whether the app is in the bridge-failed set.
    pub bridge_failed: bool,
}

impl Owner {
    /// Applies a native-install op (`steamlib_session_native`). The owner's `rev` moves only when the
    /// app's flags do; an op that leaves them as they were (a repeat, a stale token, an `End` that
    /// arrives before its `Begin`) moves nothing.
    pub fn session_native(&self, app_id: &str, token: u64, op: NativeOp) -> SessionReply {
        let mut st = self.inner.lock();
        let change = st.session.apply(app_id, token, op);
        if change.changed {
            st.rev += 1;
            // Nothing the mirror holds changed, but the rev moved: an empty frame keeps the revs gapless.
            self.inner.mirror_push(&st, MirrorFrame::at(st.rev));
        }
        SessionReply {
            rev: st.rev,
            in_flight: change.in_flight,
            aborted: change.aborted,
            bridge_failed: st.session.is_bridge_failed(app_id),
        }
    }

    /// Marks or clears `app_id` in the bridge-failed set (`steamlib_bridge_failed`). `rev` moves only
    /// when the set does. The reply carries the app's native flags too, so one call reads both.
    pub fn bridge_failed(&self, app_id: &str, op: BridgeFailedOp) -> SessionReply {
        let mut st = self.inner.lock();
        if st.session.bridge_failed_op(app_id, op) {
            st.rev += 1;
            let frame = MirrorFrame {
                rev: st.rev,
                bridge_failed: Some(st.session.bridge_failed_ids()),
                ..MirrorFrame::default()
            };
            self.inner.mirror_push(&st, frame);
        }
        let (in_flight, aborted) = st.session.flags(app_id);
        SessionReply {
            rev: st.rev,
            in_flight,
            aborted,
            bridge_failed: st.session.is_bridge_failed(app_id),
        }
    }

    /// Every appId marked bridge-failed this session, in the order they were marked.
    pub fn bridge_failed_ids(&self) -> Vec<String> {
        self.inner.lock().session.bridge_failed_ids()
    }

    /// Sets or clears `app_id` in the bridge-running set (`steamlib_bridge_running`, ruling 5). `None` when `app_id` is
    /// not a positive numeric appId; otherwise whether the app is running after the op. Nothing the mirror holds
    /// changes (the TS keeps its own tables) and nothing is persisted, so `rev` does not move.
    pub fn bridge_running(&self, app_id: &str, op: BridgeRunningOp) -> Option<bool> {
        self.inner.lock().session.bridge_running_op(app_id, op)
    }

    /// The lowest appId of a bridged game GameLib launched this boot that is still starting or running, or 0. The
    /// Mac Steam restart check reads it (90.2-13): quitting Mac Steam mid-session breaks the bridge's connection.
    pub fn running_bridged_app_id(&self) -> u32 {
        self.inner.lock().session.running_bridged_app_id()
    }

    /// Sets (`live`) or clears `app_id` in the bridge-session set, the Rust session registry's own (96.2-10, Q5). `None`
    /// when `app_id` is not a positive numeric appId; otherwise whether the app is in the set after the call. Nothing the
    /// mirror holds changes and nothing is persisted, so `rev` does not move. [`Owner::running_bridged_app_id`] reads this
    /// set and the TS one together.
    pub fn bridge_session(&self, app_id: &str, live: bool) -> Option<bool> {
        self.inner.lock().session.bridge_session_op(app_id, live)
    }

    /// Empties the bridge-running set, returning how many appIds it held. The shell calls it when the sidecar's stdout
    /// ends: the TS tables the set mirrors died with the sidecar, so a set left behind would refuse a Mac Steam restart
    /// for the rest of the boot. The bridge-session set is not touched (Q5): a Rust session outlives the sidecar.
    pub fn clear_bridge_running(&self) -> usize {
        self.inner.lock().session.clear_bridge_running()
    }

    /// Whether a native install of `app_id` is in flight. A cheap read under the owner lock: the install
    /// poll calls it every tick.
    pub fn native_in_flight(&self, app_id: &str) -> bool {
        self.inner.lock().session.native_in_flight(app_id)
    }

    /// Whether a native install of `app_id` is in flight and has not been stopped. The bridge launch's update gate
    /// reads it (93-19): a run that is tearing down after a pause or a cancel is not an update in progress.
    pub fn native_in_flight_live(&self, app_id: &str) -> bool {
        let (in_flight, aborted) = self.inner.lock().session.flags(app_id);
        in_flight && !aborted
    }
}
