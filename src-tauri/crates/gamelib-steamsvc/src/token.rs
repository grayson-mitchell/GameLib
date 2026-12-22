//! The Steam refresh-token cache over [`crate::ports::TokenSource`] (Phase 90, STM-02, D-10): a copy of the
//! TypeScript slot store the Steam instance used (`SidecarKeyringSlotStore`, `sidecar/keyringTokenStore.ts`)
//! read through `readTokenOutcome` (`steam/tokenStore.ts`), replayed against `tests/fixtures/golden/token`.
//!
//! The keyring read is already Rust; what keeps the Keychain from prompting more than once is this cache, so
//! it carries the four behaviours the TS store carried, and the golden pins each by the keyring calls the
//! source receives (a call that is not issued cannot prompt):
//!
//! - a process-lifetime success cache: a read that answered, present or confirmed empty, is never repeated;
//! - in-flight dedupe: concurrent readers share one source call, unless [`CachedToken::invalidate`] ran after
//!   that call began (a sign-out during a read must not hand the next caller the pre-sign-out token);
//! - a failure memo: a failed read is remembered for [`FAILURE_MEMO_MS`] on the injected [`Clock`] and answered
//!   as unreadable with the original reason, without asking the Keychain again. At exactly the window's end
//!   the source is asked again;
//! - an epoch: [`CachedToken::invalidate`] bumps it, as does a write or a clear when its source call lands, and
//!   a read already in flight when it moved answers its callers but never writes its result, or a memo, over the
//!   newer state.
//!
//! A [`CachedToken::write`] or [`CachedToken::clear`] moves the epoch TWICE (90 WR-06). It invalidates BEFORE it
//! calls the source (a sign-out cannot resurrect a cached session), and it supersedes every read again when the
//! call lands: a read that began while the call was in flight may have been answered with the value from before
//! it, and the first move cannot catch that read. When the call lands the cache holds the value the source
//! confirmed, and otherwise (a refused call) nothing, so the next read asks the source rather than guessing.
//! Every method is total: a failure is a fixed category, never an OS message. [`CachedToken::write`] and [`CachedToken::clear`] answer the source's own result to their caller (quick
//! 261203-a4l), so a refused call is never silent: after a refused write the slot holds whatever it held before
//! (the sign-in that wanted it stored is not completed), after a refused delete the stored token is still there,
//! and the caller says so.
//!
//! No value reaches a log line, an error or a `Debug` rendering (T-28-04, T-90-18): [`TokenOutcome`]'s `Debug`
//! redacts the token, and the source's failures are the two fixed [`TokenFailure`] words. This crate has no log
//! port; the source the shell implements logs the channel, account and outcome of each real keyring call.
//!
//! The shared in-flight read is a [`futures_util::future::Shared`] future stored in the state, not a spawned
//! task: it is driven by whichever caller polls it, so no task outlives the callers. If every caller is
//! cancelled mid-read the stored future stays resumable, and the next reader of the same epoch joins and
//! drives it.

use std::sync::{Arc, Mutex, MutexGuard};

use futures_util::future::{BoxFuture, FutureExt, Shared};

use crate::ports::{Clock, TokenFailure, TokenSource};

/// How long a failed read is remembered (`KEYRING_FAILURE_MEMO_MS` in `keyringTokenStore.ts`, more than twice
/// the shell's 45 s read bound and longer than the 101 s a live session once left between two prompts).
pub const FAILURE_MEMO_MS: u64 = 120_000;

/// What a token read answered: the three states `readTokenOutcome` distinguishes. An unreadable store is
/// never a signed-out signal.
#[derive(Clone, PartialEq, Eq)]
pub enum TokenOutcome {
    /// A stored, non-empty refresh token.
    Present(String),
    /// The slot is confirmed empty.
    Absent,
    /// The read failed, or answered from the failure memo (the reason is the original failure's).
    Unreadable(TokenFailure),
}

impl std::fmt::Debug for TokenOutcome {
    /// Never the token.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TokenOutcome::Present(_) => f.write_str("Present(..)"),
            TokenOutcome::Absent => f.write_str("Absent"),
            TokenOutcome::Unreadable(reason) => write!(f, "Unreadable({})", failure_word(*reason)),
        }
    }
}

impl TokenOutcome {
    /// The TS `status` word: `present`, `absent` or `unreadable`.
    pub fn status(&self) -> &'static str {
        match self {
            TokenOutcome::Present(_) => "present",
            TokenOutcome::Absent => "absent",
            TokenOutcome::Unreadable(_) => "unreadable",
        }
    }

    /// The token, when one is stored.
    pub fn token(&self) -> Option<&str> {
        match self {
            TokenOutcome::Present(token) => Some(token),
            _ => None,
        }
    }

    /// An outcome from what the cache holds: `""` is the confirmed empty slot.
    fn from_value(value: &str) -> TokenOutcome {
        if value.is_empty() {
            TokenOutcome::Absent
        } else {
            TokenOutcome::Present(value.to_string())
        }
    }
}

/// The fixed word of a failure (`timeout` or `unavailable`), the TS `TokenUnreadableReason`.
pub fn failure_word(failure: TokenFailure) -> &'static str {
    match failure {
        TokenFailure::Timeout => "timeout",
        TokenFailure::Unavailable => "unavailable",
    }
}

/// The in-flight read every concurrent caller of one epoch awaits.
type InFlight = Shared<BoxFuture<'static, TokenOutcome>>;

struct Pending {
    id: u64,
    epoch: u64,
    read: InFlight,
}

#[derive(Default)]
struct State {
    epoch: u64,
    next_id: u64,
    /// `Some("")` is a confirmed empty slot; `None` is not cached.
    cached: Option<String>,
    /// The time (on the injected clock) and reason of the last failed read.
    failed: Option<(u64, TokenFailure)>,
    pending: Option<Pending>,
}

fn locked(m: &Mutex<State>) -> MutexGuard<'_, State> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

enum Begin {
    Done(TokenOutcome),
    Wait(InFlight),
}

/// The Steam refresh-token slot behind its cache. Share one instance (an `Arc`) between the boot probe, the
/// session policy, sign-in and sign-out, so every path reads through the same cache and the same epoch.
pub struct CachedToken {
    source: Arc<dyn TokenSource>,
    clock: Arc<dyn Clock>,
    state: Arc<Mutex<State>>,
}

impl CachedToken {
    pub fn new(source: Arc<dyn TokenSource>, clock: Arc<dyn Clock>) -> CachedToken {
        CachedToken {
            source,
            clock,
            state: Arc::new(Mutex::new(State::default())),
        }
    }

    /// `readTokenOutcome(store, trigger)`: the cache, then a join onto a read already in flight, then the
    /// failure memo, then one source read. `trigger` is a fixed label naming why the read happened (the auth
    /// trigger's word), handed to the source for its log line and used nowhere else.
    pub async fn read(&self, trigger: &str) -> TokenOutcome {
        match self.begin_read(trigger) {
            Begin::Done(outcome) => outcome,
            Begin::Wait(read) => read.await,
        }
    }

    fn begin_read(&self, trigger: &str) -> Begin {
        let mut st = locked(&self.state);
        if let Some(value) = &st.cached {
            return Begin::Done(TokenOutcome::from_value(value));
        }
        if let Some(pending) = &st.pending {
            // A read begun before the last `invalidate` is not joined.
            if pending.epoch == st.epoch {
                return Begin::Wait(pending.read.clone());
            }
        }
        if let Some((at, reason)) = st.failed {
            if self.clock.now_ms().saturating_sub(at) < FAILURE_MEMO_MS {
                return Begin::Done(TokenOutcome::Unreadable(reason));
            }
        }

        let id = st.next_id;
        st.next_id += 1;
        let epoch = st.epoch;
        let source = Arc::clone(&self.source);
        let clock = Arc::clone(&self.clock);
        let state = Arc::clone(&self.state);
        let trigger = trigger.to_string();
        let read: BoxFuture<'static, TokenOutcome> = Box::pin(async move {
            let result = source.read(trigger).await;
            let now = clock.now_ms();
            let mut st = locked(&state);
            // Only this read's own entry: a newer-epoch read may have replaced it meanwhile.
            if st.pending.as_ref().is_some_and(|p| p.id == id) {
                st.pending = None;
            }
            match result {
                Ok(value) => {
                    let value = value.unwrap_or_default();
                    // A read superseded by an invalidate answers its callers and writes nothing.
                    if st.epoch == epoch {
                        st.cached = Some(value.clone());
                        st.failed = None;
                    }
                    TokenOutcome::from_value(&value)
                }
                Err(reason) => {
                    if st.epoch == epoch {
                        st.failed = Some((now, reason));
                    }
                    TokenOutcome::Unreadable(reason)
                }
            }
        });
        let read = read.shared();
        st.pending = Some(Pending {
            id,
            epoch,
            read: read.clone(),
        });
        Begin::Wait(read)
    }

    /// `setToken`: invalidates first, then writes, and on success caches the new token. A failure leaves the
    /// slot invalidated (a write that did not land is never cached, and neither is what a read saw meanwhile). Total: it answers what the source answered
    /// (`Err` is a fixed [`TokenFailure`] category, never an OS message). A caller that drops the answer takes a
    /// token the store never kept for a stored one (quick 261203-a4l).
    pub async fn write(&self, token: &str) -> Result<(), TokenFailure> {
        self.invalidate();
        let answer = self.source.write(token.to_string()).await;
        self.supersede_reads(answer.is_ok().then(|| token.to_string()));
        answer
    }

    /// `clearToken`, the sign-out path: invalidates first, then deletes, and on success caches the slot as
    /// confirmed empty. A failure leaves it invalidated. Total: it answers what the source answered (`Err` is a
    /// fixed [`TokenFailure`] category, never an OS message), and a caller that drops the answer has not
    /// noticed a token that is still stored (quick 261203-a4l).
    pub async fn clear(&self) -> Result<(), TokenFailure> {
        self.invalidate();
        let answer = self.source.clear().await;
        self.supersede_reads(answer.is_ok().then(String::new));
        answer
    }

    /// The second half of a write or a clear, run when its source call lands: in one hold of the state lock the
    /// epoch moves, the pending read and the failure memo are dropped, and the cache becomes `confirmed` (`None`
    /// when the source refused the call).
    fn supersede_reads(&self, confirmed: Option<String>) {
        let mut st = locked(&self.state);
        st.epoch += 1;
        st.pending = None;
        st.failed = None;
        st.cached = confirmed;
    }

    /// `invalidateCache`: drops the cache and the failure memo, and moves the epoch so a read already in
    /// flight cannot write over what this cleared. An in-flight read is not cancelled.
    pub fn invalidate(&self) {
        let mut st = locked(&self.state);
        st.cached = None;
        st.failed = None;
        st.epoch += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outcome_never_prints_its_token() {
        let text = format!(
            "{:?}",
            TokenOutcome::Present("fake-refresh-token-0001".to_string())
        );
        assert!(!text.contains("fake-refresh"));
        assert_eq!(format!("{:?}", TokenOutcome::Absent), "Absent");
        assert_eq!(
            format!("{:?}", TokenOutcome::Unreadable(TokenFailure::Timeout)),
            "Unreadable(timeout)"
        );
    }

    #[test]
    fn an_empty_value_is_a_confirmed_empty_slot() {
        assert_eq!(TokenOutcome::from_value(""), TokenOutcome::Absent);
        assert_eq!(TokenOutcome::Absent.status(), "absent");
        assert_eq!(
            TokenOutcome::Unreadable(TokenFailure::Unavailable).status(),
            "unreadable"
        );
        assert_eq!(TokenOutcome::Absent.token(), None);
    }
}
