//! Replays every `golden/verdict` case against `apply_verdict` (92.2-05).

mod common;

use std::collections::BTreeMap;
use std::sync::Mutex;

use gamelib_signin::{
    apply_verdict, flag_key, Epochs, FlagStore, SignInProbeOutcome, SignInStore, VerdictStore,
};
use serde_json::{json, Value};

#[derive(Default)]
struct Recording {
    data: Mutex<BTreeMap<VerdictStore, bool>>,
    sets: Mutex<Vec<(VerdictStore, bool)>>,
    deletes: Mutex<Vec<VerdictStore>>,
}

impl FlagStore for Recording {
    fn expired(&self, store: VerdictStore) -> Option<bool> {
        self.data.lock().unwrap().get(&store).copied()
    }
    fn set_expired(&self, store: VerdictStore, expired: bool) {
        if expired {
            self.data.lock().unwrap().insert(store, true);
            self.sets.lock().unwrap().push((store, true));
        } else {
            self.data.lock().unwrap().remove(&store);
            self.deletes.lock().unwrap().push(store);
        }
    }
}

fn store_of(name: &str) -> VerdictStore {
    serde_json::from_value(json!(name)).unwrap()
}

#[test]
fn every_verdict_golden_replays() {
    let (cases, floor) = common::load_family("verdict");
    let mut compared = 0;
    for (id, golden) in &cases {
        let store = store_of(golden["store"].as_str().unwrap());
        let outcome: SignInProbeOutcome =
            serde_json::from_value(golden["outcome"].clone()).unwrap();
        let epochs = Epochs::new();
        let flags = Recording::default();
        match golden["prior"].as_str().unwrap() {
            "absent" => {}
            prior => {
                flags.data.lock().unwrap().insert(store, prior == "true");
            }
        }
        let epoch_at_start = epochs.capture(SignInStore::from(store));
        assert_eq!(
            epoch_at_start,
            golden["epochAtStart"].as_u64().unwrap(),
            "{id}"
        );
        if golden["epochMoved"].as_bool().unwrap() {
            epochs.bump(store.into());
        }

        let result = apply_verdict(store, outcome, epoch_at_start, &epochs, &flags);

        assert_eq!(
            result.label(),
            golden["result"].as_str().unwrap(),
            "{id}: result"
        );
        assert_eq!(
            flag_key(store),
            golden["flagKey"].as_str().unwrap(),
            "{id}: flagKey"
        );
        let key = flag_key(store);
        let sets: Vec<Value> = flags
            .sets
            .lock()
            .unwrap()
            .iter()
            .map(|(_, v)| json!([key, v]))
            .collect();
        let deletes: Vec<Value> = flags
            .deletes
            .lock()
            .unwrap()
            .iter()
            .map(|_| json!(key))
            .collect();
        let writes = if sets.is_empty() && deletes.is_empty() {
            json!({})
        } else {
            json!({ golden["store"].as_str().unwrap(): { "sets": sets, "deletes": deletes } })
        };
        assert_eq!(writes, golden["flagWrites"], "{id}: flagWrites");
        let after = flags
            .data
            .lock()
            .unwrap()
            .get(&store)
            .map_or(Value::Null, |v| json!(v));
        assert_eq!(after, golden["flagAfter"], "{id}: flagAfter");
        assert_eq!(
            golden["frames"],
            json!([]),
            "{id}: the verdict pushes no frame"
        );
        compared += 1;
    }
    common::assert_floor("verdict", compared, floor);
}

#[test]
fn humble_is_not_a_verdict_store() {
    assert_eq!(
        VerdictStore::try_from(SignInStore::Humble),
        Err(SignInStore::Humble)
    );
}
