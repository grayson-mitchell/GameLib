//! Replays every `golden/epochs` case against `Epochs` (92.2-05).

mod common;

use std::collections::HashMap;

use gamelib_signin::{Epochs, SignInStore};
use serde_json::{json, Value};

fn store_of(name: &str) -> SignInStore {
    serde_json::from_value(json!(name)).unwrap()
}

#[test]
fn every_epochs_golden_replays() {
    let (cases, floor) = common::load_family("epochs");
    let mut compared = 0;
    for (id, golden) in &cases {
        // Instances by owner: a step without an owner uses the default one.
        let mut owners: HashMap<String, Epochs> = HashMap::new();
        let mut captured: HashMap<String, u64> = HashMap::new();
        for (n, step) in golden["steps"].as_array().unwrap().iter().enumerate() {
            let owner = step["owner"].as_str().unwrap_or("").to_string();
            let epochs = owners.entry(owner).or_default();
            let store = store_of(step["store"].as_str().unwrap());
            let at = format!("{id} step {n}");
            let answer = match step["op"].as_str().unwrap() {
                "capture" => {
                    let value = epochs.capture(store);
                    captured.insert(step["as"].as_str().unwrap().to_string(), value);
                    json!(value)
                }
                "isCurrent" => {
                    let epoch = match step["epoch"].as_u64() {
                        Some(explicit) => explicit,
                        None => captured[step["of"].as_str().unwrap()],
                    };
                    json!(epochs.is_current(store, epoch))
                }
                "bump" => {
                    epochs.bump(store);
                    Value::Null
                }
                "observeExternal" => {
                    json!(epochs.observe_external(store, step["epoch"].as_u64().unwrap()))
                }
                other => panic!("{at}: unknown op {other}"),
            };
            assert_eq!(answer, step["answer"], "{at}: {}", step["op"]);
        }
        // The default owner's counters, as the recording read them last.
        let last = owners.entry(String::new()).or_default();
        let finals: Value = SignInStore::ALL
            .iter()
            .map(|s| {
                (
                    serde_json::to_value(s)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .to_string(),
                    json!(last.capture(*s)),
                )
            })
            .collect::<serde_json::Map<_, _>>()
            .into();
        assert_eq!(finals, golden["finalCaptures"], "{id}: finalCaptures");
        compared += 1;
    }
    common::assert_floor("epochs", compared, floor);
}
