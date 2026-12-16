//! The per-store session-epoch fence (`sessionEpoch.ts`).
//!
//! A probe captures its store's epoch at start; the verdict compares it before any latch. The epoch moves on every
//! sign-in success and sign-out. `observe_external` adds the epoch a Rust-owned session counter answered (GOG,
//! 92.1-12). Counters only, never a value or a secret. One instance per boot; two instances never share counters.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::store::SignInStore;

#[derive(Debug, Default)]
struct State {
    counters: HashMap<SignInStore, u64>,
    /// The newest Rust-owned epoch each store's probe has answered; absent until one has.
    external: HashMap<SignInStore, u64>,
}

#[derive(Debug, Default)]
pub struct Epochs {
    state: Mutex<State>,
}

impl Epochs {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn capture(&self, store: SignInStore) -> u64 {
        self.lock().counters.get(&store).copied().unwrap_or(0)
    }

    pub fn is_current(&self, store: SignInStore, epoch: u64) -> bool {
        self.capture(store) == epoch
    }

    /// Runs `write` only while `epoch` is still the store's current one, and holds the fence for the whole of it: a bump
    /// (a sign-in or a sign-out) waits until the write is done, so it can never land between the check and the write
    /// (T-49-10 across threads; the TypeScript ran both on one thread). `None`, and nothing runs, when the epoch moved.
    ///
    /// A sign-in bumps before it writes its own flag and outcome ([`crate::Outcomes::note_sign_in_succeeded`]), so
    /// whichever side holds the fence first, the sign-in's writes land last. `write` must not call back into this
    /// `Epochs`: the fence is held while it runs.
    pub fn guarded<R>(
        &self,
        store: SignInStore,
        epoch: u64,
        write: impl FnOnce() -> R,
    ) -> Option<R> {
        let state = self.lock();
        if state.counters.get(&store).copied().unwrap_or(0) != epoch {
            return None;
        }
        let written = write();
        drop(state);
        Some(written)
    }

    pub fn bump(&self, store: SignInStore) {
        *self.lock().counters.entry(store).or_insert(0) += 1;
    }

    /// Records the epoch a probe answered and says whether it is current, that is not older than the newest one
    /// already seen for the store. An older epoch is not recorded.
    pub fn observe_external(&self, store: SignInStore, epoch: u64) -> bool {
        let mut state = self.lock();
        if let Some(newest) = state.external.get(&store) {
            if epoch < *newest {
                return false;
            }
        }
        state.external.insert(store, epoch);
        true
    }
}
