//! Replays every `golden/store_embed` case against `gamelib_app::store_embed` (98-07).
//!
//! The goldens are recorded from the real `registerStoreEmbedFlows` by `src/backend/testUtils/storeEmbedOracle` before the TypeScript
//! is deleted. A case holds one renderer call: its positional args, what the scripted Rust answered, what the TypeScript sent to Rust
//! (`rustCalls`), what the renderer's handler answered (`reply`) and the message it logged for a failure (`failure`). The replay
//! repacks the args and holds the result to `rustCalls` (or, for a case that sent nothing, holds the refusal to `failure`), then
//! feeds the scripted Rust outcome to `answer` and holds the reply and the failure to the record, byte for byte.
//!
//! A case named in `deltas.json` (when the file exists) is a deliberate Rust difference: it is not replayed. There are none yet.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use gamelib_app::store_embed::{answer, repack, Channel};
use serde_json::Value;

/// The fewest cases the family may hold. The replay fails below it, and so does the manifest's floor, so deleting goldens (or
/// lowering the JSON alone) cannot turn the replay vacuous. Raise it with the case table.
const CASE_FLOOR: usize = 58;

fn family_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/store_embed")
}

fn read_json(path: &PathBuf) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// Every committed case sorted by id, the manifest, and the deltas (case id to reason; empty when there is no file).
fn load_family() -> (Vec<(String, Value)>, Value, HashMap<String, String>) {
    let dir = family_dir();
    let manifest = read_json(&dir.join("MANIFEST.json"));
    let mut cases = Vec::new();
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name == "MANIFEST.json" || name == "deltas.json" || !name.ends_with(".json") {
            continue;
        }
        cases.push((name.trim_end_matches(".json").to_string(), read_json(&path)));
    }
    cases.sort_by(|a, b| a.0.cmp(&b.0));
    let deltas_path = dir.join("deltas.json");
    let deltas = if deltas_path.exists() {
        serde_json::from_value(read_json(&deltas_path)).unwrap()
    } else {
        HashMap::new()
    };
    (cases, manifest, deltas)
}

/// The scripted Rust outcome of a case: `{ ok }` or `{ error }`.
fn outcome_of(rust: &Value) -> Result<Value, String> {
    match rust.get("error") {
        Some(error) => Err(error
            .as_str()
            .expect("the scripted error is text")
            .to_string()),
        None => Ok(rust["ok"].clone()),
    }
}

fn replay_case(id: &str, golden: &Value) {
    let name = golden["channel"].as_str().unwrap();
    let channel = Channel::from_renderer_name(name)
        .unwrap_or_else(|| panic!("{id}: {name} is not a store embed channel"));
    let args = golden["args"].as_array().unwrap();
    let failure = golden["failure"].as_str();
    let calls = golden["rustCalls"].as_array().unwrap();

    let repacked = repack(channel, args);
    if calls.is_empty() {
        // The TypeScript refused before calling Rust: the refusal is the text it logged, and a send has no reply.
        let refusal = repacked.expect_err(&format!(
            "{id}: the TypeScript sent nothing, so the repack must refuse"
        ));
        assert_eq!(Some(refusal.0.as_str()), failure, "{id}: refusal text");
        assert_eq!(golden["reply"], Value::Null, "{id}: a refusal has no reply");
        return;
    }
    assert_eq!(
        calls.len(),
        1,
        "{id}: one renderer call makes one Rust call"
    );
    assert_eq!(
        calls[0]["channel"].as_str(),
        Some(channel.rust_name()),
        "{id}: the Rust channel"
    );
    let wire = repacked.unwrap_or_else(|refusal| panic!("{id}: repack refused: {refusal}"));
    assert_eq!(Value::Array(wire), calls[0]["args"], "{id}: wire args");

    let answered = answer(channel, outcome_of(&golden["rust"]));
    assert_eq!(answered.value, golden["reply"], "{id}: reply");
    assert_eq!(answered.failure.as_deref(), failure, "{id}: failure text");
}

#[test]
fn every_store_embed_golden_replays() {
    let (cases, manifest, deltas) = load_family();
    assert!(
        cases.len() >= CASE_FLOOR,
        "{} cases, the floor is {CASE_FLOOR}",
        cases.len()
    );
    assert_eq!(manifest["count"].as_u64(), Some(cases.len() as u64));
    assert!(
        manifest["floor"].as_u64().unwrap() >= CASE_FLOOR as u64,
        "the manifest floor was lowered below the replay's"
    );
    let mut replayed = 0;
    for (id, golden) in &cases {
        if deltas.contains_key(id) {
            continue;
        }
        replay_case(id, golden);
        replayed += 1;
    }
    assert!(replayed >= CASE_FLOOR - deltas.len(), "{replayed} replayed");
}

#[test]
fn the_goldens_cover_every_channel_and_every_reply_shape() {
    let (cases, _, _) = load_family();
    for channel in Channel::ALL {
        assert!(
            cases
                .iter()
                .any(|(_, golden)| golden["channel"].as_str() == Some(channel.renderer_name())),
            "no golden for {}",
            channel.renderer_name()
        );
    }
    // The surface facts the renderer's chrome relies on: an 'epic' state passes, an event with no surface is accepted, a bad surface
    // is refused, and `storeKey` is on the open wire object.
    let has = |needle: &str| cases.iter().any(|(id, _)| id == needle);
    assert!(has("take-nav-events-epic-event"));
    assert!(has("take-nav-events-event-without-surface-accepted"));
    assert!(has("back-malformed-surface"));
    assert!(has("open-store-key-reaches-the-wire"));
    let open_wire = &cases
        .iter()
        .find(|(id, _)| id == "open-store-key-reaches-the-wire")
        .unwrap()
        .1["rustCalls"][0]["args"][0];
    assert_eq!(open_wire["storeKey"], "epic");
}

#[test]
fn a_recorded_failure_is_never_replayed_as_a_success() {
    // Guards the replay against going vacuous: at least one case of every outcome kind exists.
    let (cases, _, _) = load_family();
    let any = |pred: &dyn Fn(&Value) -> bool| cases.iter().any(|(_, golden)| pred(golden));
    assert!(any(&|g| g["rust"].get("error").is_some()));
    assert!(any(
        &|g| g["failure"].is_null() && g["rustCalls"].as_array().is_some_and(|c| !c.is_empty())
    ));
    assert!(any(&|g| g["rustCalls"]
        .as_array()
        .is_some_and(Vec::is_empty)));
}
