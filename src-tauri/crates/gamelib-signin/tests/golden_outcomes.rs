//! Replays every `golden/outcomes` case against `Outcomes` (92.2-05).

mod common;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use gamelib_core::emitter::FrontendEmitter;
use gamelib_signin::{Epochs, Outcomes, SignInStore, SIGN_IN_PROBE_OUTCOMES_CHANNEL};
use serde_json::{json, Value};

#[derive(Default)]
struct Recording(Mutex<Vec<(String, Vec<Value>)>>);

impl FrontendEmitter for Recording {
    fn emit(&self, channel: &str, args: Vec<Value>) {
        self.0.lock().unwrap().push((channel.to_string(), args));
    }
}

fn store_of(name: &str) -> SignInStore {
    serde_json::from_value(json!(name)).unwrap()
}

fn map_json(outcomes: &Outcomes) -> Value {
    serde_json::to_value(outcomes.snapshot()).unwrap()
}

#[test]
fn every_outcomes_golden_replays() {
    let (cases, floor) = common::load_family("outcomes");
    let mut compared = 0;
    for (id, golden) in &cases {
        let epochs = Arc::new(Epochs::new());
        let rec = Arc::new(Recording::default());
        let outcomes = Outcomes::new(epochs.clone(), rec.clone());
        let mut captured: HashMap<String, u64> = HashMap::new();
        let mut registrations: Vec<&str> = Vec::new();
        for (n, step) in golden["steps"].as_array().unwrap().iter().enumerate() {
            let at = format!("{id} step {n}");
            let store = step["store"].as_str().map(store_of);
            let mut map_after = None;
            let answer = match step["op"].as_str().unwrap() {
                "capture" => {
                    let value = epochs.capture(store.unwrap());
                    captured.insert(step["as"].as_str().unwrap().to_string(), value);
                    json!(value)
                }
                "isCurrent" => {
                    let epoch = captured[step["of"].as_str().unwrap()];
                    json!(epochs.is_current(store.unwrap(), epoch))
                }
                "record" => {
                    let outcome = serde_json::from_value(step["outcome"].clone()).unwrap();
                    outcomes.record(store.unwrap(), outcome);
                    Value::Null
                }
                "publish" => {
                    outcomes.publish();
                    Value::Null
                }
                "noteSignInSucceeded" => {
                    outcomes.note_sign_in_succeeded(store.unwrap());
                    Value::Null
                }
                "noteSignedOut" => {
                    outcomes.note_signed_out(store.unwrap());
                    Value::Null
                }
                "registerHandler" => {
                    if outcomes.register_handler() {
                        registrations.push("getSignInProbeOutcomes");
                    }
                    Value::Null
                }
                // `get` and the registered handler both answer a copy: mutating it changes nothing.
                "get" | "callHandler" => {
                    let mut copy = outcomes.snapshot();
                    let answer = serde_json::to_value(&copy).unwrap();
                    if step["mutateResult"].as_bool() == Some(true) {
                        copy.clear();
                    }
                    map_after = Some(map_json(&outcomes));
                    answer
                }
                other => panic!("{at}: unknown op {other}"),
            };
            assert_eq!(answer, step["answer"], "{at}: answer");
            if let Some(after) = map_after {
                assert_eq!(after, step["mapAfter"], "{at}: mapAfter");
            }
        }
        let frames: Vec<Value> = rec
            .0
            .lock()
            .unwrap()
            .iter()
            .map(|(channel, args)| {
                assert_eq!(args.len(), 1, "{id}: one payload per frame");
                json!({ "channel": channel, "payload": args[0] })
            })
            .collect();
        assert!(frames
            .iter()
            .all(|f| f["channel"] == SIGN_IN_PROBE_OUTCOMES_CHANNEL));
        assert_eq!(Value::Array(frames), golden["frames"], "{id}: frames");
        assert_eq!(
            json!(registrations),
            golden["handlerRegistrations"],
            "{id}: registrations"
        );
        assert_eq!(map_json(&outcomes), golden["finalMap"], "{id}: finalMap");
        compared += 1;
    }
    common::assert_floor("outcomes", compared, floor);
}
