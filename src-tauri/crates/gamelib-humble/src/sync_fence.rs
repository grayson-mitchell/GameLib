//! The sync fence (Phase 94, D-21), a port of `src/backend/humble/syncFence.ts` and of the single-flight
//! slot `library.ts` keeps beside it.
//!
//! Two things live here, because both answer "may this sync (or this pass) still act":
//!
//! - **The generation (CR-01 disconnect fence).** A counter that only goes up. A sync captures it at its
//!   start; `HumbleUser.disconnect()` bumps it BEFORE the stores are wiped. A sync whose captured value is
//!   no longer current is stale: it makes no further authenticated request, commits nothing, writes no
//!   sync state and pushes nothing, so a disconnect can never be undone by a sync that was already
//!   running.
//! - **The single flight.** One sync runs at a time. A second caller does not start another: it joins the
//!   run in flight and gets that run's outcome (`syncInFlight` in `library.ts`: startup, sign-in and the
//!   manual refresh button can all ask, and concurrent syncs would double the request pressure on Humble
//!   and interleave the renderer's progress counters).
//!
//! The Steam app-id pass has its own one-at-a-time slot ([`PassGuard`], `resolveInFlight`).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::watch;

use crate::library::sync::SyncStatus;

/// What a joiner waits on: `None` until the leader finishes.
type Flight = watch::Receiver<Option<SyncStatus>>;

/// The fence, one per boot (it lives in [`crate::ctx::HumbleCtx`]).
#[derive(Default)]
pub struct SyncFence {
    generation: AtomicU64,
    flight: Mutex<Option<(u64, Flight)>>,
    next_ticket: AtomicU64,
    pass_in_flight: AtomicBool,
}

/// What [`SyncFence::begin`] decided for a caller.
pub enum Begin<'a> {
    /// No sync was running: this caller runs it and must call [`Lead::finish`].
    Lead(Lead<'a>),
    /// A sync is running: wait for its outcome with [`join`].
    Join(Flight),
}

impl SyncFence {
    pub fn new() -> SyncFence {
        SyncFence::default()
    }

    /// The current store generation, as `current()` answers in the TypeScript. A sync captures it at its
    /// start.
    pub fn current(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// Invalidates every sync (and Steam app-id pass) already running. Called BEFORE the store wipes of a
    /// disconnect, so no pre-disconnect sync work can survive them.
    pub fn invalidate(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    fn flight(&self) -> MutexGuard<'_, Option<(u64, Flight)>> {
        self.flight.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Claims the one flight, or hands back the run in flight. Synchronous on purpose: the check and
    /// the claim happen before the caller's first await, so two callers polled in turn can never both
    /// lead.
    pub fn begin(&self) -> Begin<'_> {
        let mut slot = self.flight();
        if let Some((_, running)) = slot.as_ref() {
            return Begin::Join(running.clone());
        }
        let (tx, rx) = watch::channel(None);
        let ticket = self.next_ticket.fetch_add(1, Ordering::SeqCst);
        *slot = Some((ticket, rx));
        Begin::Lead(Lead {
            fence: self,
            ticket,
            tx,
        })
    }

    /// Claims the one Steam app-id pass slot, or `None` when a pass is already running
    /// (`resolveInFlight`). The slot frees when the guard drops, on every path.
    pub fn begin_pass(self: &Arc<Self>) -> Option<PassGuard> {
        self.pass_in_flight
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| PassGuard {
                fence: Arc::clone(self),
            })
    }

    /// Whether a sync is running now.
    pub fn sync_running(&self) -> bool {
        self.flight().is_some()
    }
}

/// The leader of the one flight. Dropping it without [`Lead::finish`] (the sync's future was dropped by
/// a shutdown) frees the slot and wakes the joiners, who then read the run as failed.
pub struct Lead<'a> {
    fence: &'a SyncFence,
    ticket: u64,
    tx: watch::Sender<Option<SyncStatus>>,
}

impl Lead<'_> {
    /// Frees the slot first, then tells the joiners (`syncInFlight = null`, then the promise settles).
    pub fn finish(self, status: SyncStatus) {
        self.release();
        let _ = self.tx.send(Some(status));
    }

    fn release(&self) {
        let mut slot = self.fence.flight();
        // Only the slot this leader claimed: a later leader's is never cleared by an earlier one.
        if slot
            .as_ref()
            .is_some_and(|(ticket, _)| *ticket == self.ticket)
        {
            *slot = None;
        }
    }
}

impl Drop for Lead<'_> {
    fn drop(&mut self) {
        self.release();
    }
}

/// Waits for the run in flight and answers its outcome. A leader that went away without one (its future
/// was dropped) reads as failed, which is what a sync cut short is.
pub async fn join(mut running: Flight) -> SyncStatus {
    match running.wait_for(Option::is_some).await {
        Ok(done) => (*done).unwrap_or(SyncStatus::Failed),
        Err(_) => SyncStatus::Failed,
    }
}

/// The one Steam app-id pass. Frees its slot when dropped.
pub struct PassGuard {
    fence: Arc<SyncFence>,
}

impl Drop for PassGuard {
    fn drop(&mut self) {
        self.fence.pass_in_flight.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lead(fence: &SyncFence) -> Lead<'_> {
        match fence.begin() {
            Begin::Lead(lead) => lead,
            Begin::Join(_) => panic!("expected to lead"),
        }
    }

    #[test]
    fn the_generation_only_goes_up_and_a_captured_one_goes_stale() {
        let fence = SyncFence::new();
        let captured = fence.current();
        assert_eq!(captured, 0);
        fence.invalidate();
        assert_ne!(fence.current(), captured);
        fence.invalidate();
        assert_eq!(fence.current(), 2);
    }

    #[tokio::test]
    async fn a_second_caller_joins_the_run_in_flight_and_gets_its_outcome() {
        let fence = SyncFence::new();
        let first = lead(&fence);
        let Begin::Join(running) = fence.begin() else {
            panic!("a second caller must join");
        };
        assert!(fence.sync_running());
        first.finish(SyncStatus::Ok);
        assert_eq!(join(running).await, SyncStatus::Ok);
        assert!(!fence.sync_running());
        // The slot is free again: the next caller leads.
        let _again = lead(&fence);
    }

    #[tokio::test]
    async fn a_leader_that_is_dropped_frees_the_slot_and_its_joiners_read_failed() {
        let fence = SyncFence::new();
        let first = lead(&fence);
        let Begin::Join(running) = fence.begin() else {
            panic!("a second caller must join");
        };
        drop(first);
        assert_eq!(join(running).await, SyncStatus::Failed);
        assert!(!fence.sync_running());
        let _again = lead(&fence);
    }

    #[test]
    fn a_stale_leader_never_frees_a_later_leaders_slot() {
        let fence = SyncFence::new();
        let first = lead(&fence);
        // The first finishes, a second leads, and the first's own drop must leave the second's slot.
        let first_ticket = first.ticket;
        first.finish(SyncStatus::Ok);
        let second = lead(&fence);
        assert_ne!(second.ticket, first_ticket);
        assert!(fence.sync_running());
        drop(second);
        assert!(!fence.sync_running());
    }

    #[test]
    fn the_pass_slot_is_one_at_a_time_and_frees_on_drop() {
        let fence = Arc::new(SyncFence::new());
        let guard = fence.begin_pass().expect("the first pass starts");
        assert!(fence.begin_pass().is_none());
        drop(guard);
        assert!(fence.begin_pass().is_some());
    }
}
