//! The probe outcomes store (`outcomes.ts`): the last outcome per store, published to the renderer as
//! `signInProbeOutcomes` and answered by `getSignInProbeOutcomes`.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use gamelib_core::emitter::FrontendEmitter;
use serde_json::json;

use crate::epochs::Epochs;
use crate::store::{SignInProbeOutcome, SignInStore};

/// The frame channel every change publishes on.
pub const SIGN_IN_PROBE_OUTCOMES_CHANNEL: &str = "signInProbeOutcomes";

pub struct Outcomes {
    map: Mutex<BTreeMap<SignInStore, SignInProbeOutcome>>,
    handler_registered: AtomicBool,
    epochs: Arc<Epochs>,
    emitter: Arc<dyn FrontendEmitter>,
}

impl Outcomes {
    pub fn new(epochs: Arc<Epochs>, emitter: Arc<dyn FrontendEmitter>) -> Self {
        Self {
            map: Mutex::new(BTreeMap::new()),
            handler_registered: AtomicBool::new(false),
            epochs,
            emitter,
        }
    }

    /// A copy of the current map (what `getSignInProbeOutcomes` answers).
    pub fn snapshot(&self) -> BTreeMap<SignInStore, SignInProbeOutcome> {
        self.map.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Records one store's outcome; `None` deletes the entry. Does not publish.
    pub fn record(&self, store: SignInStore, outcome: Option<SignInProbeOutcome>) {
        let mut map = self.map.lock().unwrap_or_else(|e| e.into_inner());
        match outcome {
            Some(outcome) => {
                map.insert(store, outcome);
            }
            None => {
                map.remove(&store);
            }
        }
    }

    /// Pushes the whole map as one `signInProbeOutcomes` frame.
    pub fn publish(&self) {
        let payload = json!({ "outcomes": self.snapshot() });
        self.emitter
            .emit(SIGN_IN_PROBE_OUTCOMES_CHANNEL, vec![payload]);
    }

    /// True the first time only: the caller registers its `getSignInProbeOutcomes` handler exactly once.
    pub fn register_handler(&self) -> bool {
        !self.handler_registered.swap(true, Ordering::SeqCst)
    }

    /// A sign-in finished: bump the epoch, record `healthy`, publish once.
    pub fn note_sign_in_succeeded(&self, store: SignInStore) {
        self.epochs.bump(store);
        self.record(store, Some(SignInProbeOutcome::Healthy));
        self.publish();
    }

    /// A sign-out: bump the epoch, drop the entry, publish once.
    pub fn note_signed_out(&self, store: SignInStore) {
        self.epochs.bump(store);
        self.record(store, None);
        self.publish();
    }
}
