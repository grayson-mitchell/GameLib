//! The epoch fence across threads (92.2 review WR-17, T-49-10): a sign-in that completes on another thread while a probe
//! is writing its verdict must not have its fresh session latched `expired`, nor its `healthy` outcome overwritten. The
//! check, the flag write and the outcome record are one step behind [`Epochs::guarded`]; the sign-in's bump waits for it,
//! so the sign-in's own writes land last.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use gamelib_core::emitter::FrontendEmitter;
use gamelib_signin::{
    apply_verdict_then, Epochs, FlagStore, Outcomes, SignInProbeOutcome, SignInStore,
    SignInVerdict, VerdictStore,
};
use serde_json::Value;

struct Silent;

impl FrontendEmitter for Silent {
    fn emit(&self, _channel: &str, _args: Vec<Value>) {}
}

/// Flags whose latch write is slow, and during which a sign-in completes on another thread: the sign-in bumps the epoch,
/// records `healthy` and clears the flag, as a real sign-in does (bump first, then its own writes).
struct SignInDuringTheWrite {
    data: Arc<Mutex<BTreeMap<VerdictStore, bool>>>,
    outcomes: Arc<Outcomes>,
    sign_in: Mutex<Option<JoinHandle<()>>>,
}

impl FlagStore for SignInDuringTheWrite {
    fn expired(&self, store: VerdictStore) -> Option<bool> {
        self.data.lock().unwrap().get(&store).copied()
    }

    fn set_expired(&self, store: VerdictStore, expired: bool) {
        let outcomes = self.outcomes.clone();
        let data = self.data.clone();
        *self.sign_in.lock().unwrap() = Some(std::thread::spawn(move || {
            outcomes.note_sign_in_succeeded(store.into());
            data.lock().unwrap().remove(&store);
        }));
        // A slow write: the sign-in thread has every chance to run first.
        std::thread::sleep(Duration::from_millis(100));
        if expired {
            self.data.lock().unwrap().insert(store, true);
        } else {
            self.data.lock().unwrap().remove(&store);
        }
    }
}

#[test]
fn a_sign_in_during_the_verdict_write_is_never_overwritten() {
    let epochs = Arc::new(Epochs::new());
    let outcomes = Arc::new(Outcomes::new(epochs.clone(), Arc::new(Silent)));
    let flags = SignInDuringTheWrite {
        data: Arc::default(),
        outcomes: outcomes.clone(),
        sign_in: Mutex::new(None),
    };
    let store = VerdictStore::Nile;
    let epoch = epochs.capture(store.into());

    let verdict = apply_verdict_then(
        store,
        SignInProbeOutcome::Expired,
        epoch,
        &epochs,
        &flags,
        || outcomes.record(store.into(), Some(SignInProbeOutcome::Expired)),
    );
    assert_eq!(
        verdict,
        SignInVerdict::Latched,
        "the probe began on the current epoch"
    );
    flags
        .sign_in
        .lock()
        .unwrap()
        .take()
        .expect("the sign-in ran")
        .join()
        .unwrap();

    assert_eq!(
        flags.expired(store),
        None,
        "the fresh session is not latched expired"
    );
    assert_eq!(
        outcomes.snapshot().get(&SignInStore::Nile),
        Some(&SignInProbeOutcome::Healthy),
        "the sign-in's healthy is the outcome that stands"
    );
    assert!(
        !epochs.is_current(SignInStore::Nile, epoch),
        "the sign-in moved the epoch"
    );
}

#[test]
fn a_write_behind_a_moved_epoch_runs_nothing() {
    let epochs = Epochs::new();
    let epoch = epochs.capture(SignInStore::Gog);
    epochs.bump(SignInStore::Gog);
    let mut ran = false;
    assert_eq!(epochs.guarded(SignInStore::Gog, epoch, || ran = true), None);
    assert!(!ran);
    assert_eq!(epochs.guarded(SignInStore::Gog, epoch + 1, || 7), Some(7));
}
