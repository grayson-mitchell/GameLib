//! The named differences of a replayed golden family (98.4-03).
//!
//! A family's `deltas.json` is `{ "family", "deltas": [{ name, decision, reason, cases, ops }] }`. A replay never edits a
//! golden: it applies each delta to the recorded case by name and replays against the result, so an intended difference is
//! written down once with its decision id and reason, and a difference that is not named fails the replay. `cases` is a list
//! of case names, or `"all"` for a difference every case shows. The ops:
//!
//! - `insert_after_log { contains, effects }`: inserts after the first `log` effect whose message contains the text.
//! - `insert_before_log { contains, effects }`: inserts before the first `log` effect whose message contains the text (98.5-18).
//! - `append { effects }`: appends effects after the last recorded one.
//! - `strip_key { effect, key }`: removes a member from every effect that has the `effect` member.
//! - `drop_calls { calls }`: removes every effect whose `call` is named.
//! - `drop_from_call { call }`: removes the first effect whose `call` is named and every effect after it.
//! - `replace_message { from, to }`: replaces text in the `message` of every `showMessageBox` effect's options.
//! - `replace_log_message { from, to }`: replaces text in the `message` of every `log` effect (98.4-04).
//! - `drop_log_containing { contains }`: removes every `log` effect whose message contains the text (98.4-04).
//! - `copy_call_before { call, before }`: copies the first recorded `call` effect to just before the first `before` effect
//!   (98.5-19); a case that lacks either is left as it is.
//! - `set_effects { effects }`: replaces the whole effect list.
//! - `set_settle { settle }` and `set_returned { returned }`: replace how the case settled and what it returned.

#![allow(dead_code)]

use std::fs;
use std::path::Path;

use serde_json::Value;

/// What a case is held to once its deltas are applied.
#[derive(Debug, Clone, PartialEq)]
pub struct Expected {
    pub effects: Vec<Value>,
    pub settle: Value,
    pub returned: Value,
}

pub struct Delta {
    pub name: String,
    cases: Value,
    ops: Vec<Value>,
}

impl Delta {
    fn applies_to(&self, case: &str) -> bool {
        match &self.cases {
            Value::String(word) => word == "all",
            Value::Array(names) => names.iter().any(|name| name == case),
            other => panic!("{}: `cases` is {other}", self.name),
        }
    }

    fn is_all(&self) -> bool {
        self.cases == "all"
    }

    /// The case names an explicit delta lists.
    pub fn listed_cases(&self) -> Vec<String> {
        self.cases
            .as_array()
            .map(|names| {
                names
                    .iter()
                    .map(|name| name.as_str().unwrap().to_string())
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Every delta of the family in `dir`, each with a decision id and a reason, under a name no other delta has.
pub fn load(dir: &Path) -> Vec<Delta> {
    let file: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("deltas.json")).unwrap()).unwrap();
    let mut names: Vec<String> = Vec::new();
    let deltas = file["deltas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|delta| {
            let name = delta["name"].as_str().unwrap().to_string();
            assert!(!names.contains(&name), "{name}: named twice");
            names.push(name.clone());
            for member in ["decision", "reason"] {
                assert!(
                    delta[member].as_str().is_some_and(|text| !text.is_empty()),
                    "{name}: no `{member}`"
                );
            }
            Delta {
                name,
                cases: delta["cases"].clone(),
                ops: delta["ops"].as_array().unwrap().clone(),
            }
        })
        .collect();
    deltas
}

fn effects_mut(expected: &mut Expected) -> &mut Vec<Value> {
    &mut expected.effects
}

fn apply_op(delta: &str, op: &Value, expected: &mut Expected) {
    match op["op"].as_str().unwrap() {
        "insert_after_log" => {
            let needle = op["contains"].as_str().unwrap();
            let effects = effects_mut(expected);
            let at = effects
                .iter()
                .position(|effect| {
                    effect["log"]["message"]
                        .as_str()
                        .is_some_and(|message| message.contains(needle))
                })
                .unwrap_or_else(|| panic!("{delta}: no log line contains {needle:?}"));
            for (offset, effect) in op["effects"].as_array().unwrap().iter().enumerate() {
                effects.insert(at + 1 + offset, effect.clone());
            }
        }
        "insert_before_log" => {
            let needle = op["contains"].as_str().unwrap();
            let effects = effects_mut(expected);
            let at = effects
                .iter()
                .position(|effect| {
                    effect["log"]["message"]
                        .as_str()
                        .is_some_and(|message| message.contains(needle))
                })
                .unwrap_or_else(|| panic!("{delta}: no log line contains {needle:?}"));
            for (offset, effect) in op["effects"].as_array().unwrap().iter().enumerate() {
                effects.insert(at + offset, effect.clone());
            }
        }
        "append" => effects_mut(expected).extend(op["effects"].as_array().unwrap().iter().cloned()),
        "strip_key" => {
            let effect = op["effect"].as_str().unwrap();
            let key = op["key"].as_str().unwrap();
            for recorded in effects_mut(expected) {
                if recorded.get(effect).is_some() {
                    recorded.as_object_mut().unwrap().remove(key);
                }
            }
        }
        "drop_calls" => {
            let calls: Vec<&str> = op["calls"]
                .as_array()
                .unwrap()
                .iter()
                .map(|call| call.as_str().unwrap())
                .collect();
            effects_mut(expected).retain(|effect| {
                !effect["call"]
                    .as_str()
                    .is_some_and(|call| calls.contains(&call))
            });
        }
        "drop_from_call" => {
            let call = op["call"].as_str().unwrap();
            let effects = effects_mut(expected);
            let at = effects
                .iter()
                .position(|effect| effect["call"] == call)
                .unwrap_or_else(|| panic!("{delta}: no call {call}"));
            effects.truncate(at);
        }
        "replace_message" => {
            let from = op["from"].as_str().unwrap();
            let to = op["to"].as_str().unwrap();
            for effect in effects_mut(expected) {
                if let Some(message) = effect["options"]["message"].as_str() {
                    let replaced = message.replace(from, to);
                    effect["options"]["message"] = Value::String(replaced);
                }
            }
        }
        "replace_log_message" => {
            let from = op["from"].as_str().unwrap();
            let to = op["to"].as_str().unwrap();
            for effect in effects_mut(expected) {
                if let Some(message) = effect["log"]["message"].as_str() {
                    let replaced = message.replace(from, to);
                    effect["log"]["message"] = Value::String(replaced);
                }
            }
        }
        "drop_log_containing" => {
            let needle = op["contains"].as_str().unwrap();
            effects_mut(expected).retain(|effect| {
                !effect["log"]["message"]
                    .as_str()
                    .is_some_and(|message| message.contains(needle))
            });
        }
        "copy_call_before" => {
            let call = op["call"].as_str().unwrap();
            let before = op["before"].as_str().unwrap();
            let effects = effects_mut(expected);
            let from = effects.iter().position(|effect| effect["call"] == call);
            let to = effects.iter().position(|effect| effect["call"] == before);
            if let (Some(from), Some(to)) = (from, to) {
                let copy = effects[from].clone();
                effects.insert(to, copy);
            }
        }
        "set_effects" => *effects_mut(expected) = op["effects"].as_array().unwrap().clone(),
        "set_settle" => expected.settle = op["settle"].clone(),
        "set_returned" => expected.returned = op["returned"].clone(),
        other => panic!("{delta}: unknown op {other}"),
    }
}

/// The golden `case` as the port is held to it: every delta that names the case applied, in file order. `changed` collects the
/// names of the deltas that moved this case, so a replay can prove none is vacuous.
pub fn apply(case: &str, golden: &Value, deltas: &[Delta], changed: &mut Vec<String>) -> Expected {
    let mut expected = Expected {
        effects: golden["effects"].as_array().unwrap().clone(),
        settle: golden["settle"].clone(),
        returned: golden.get("returned").cloned().unwrap_or(Value::Null),
    };
    for delta in deltas.iter().filter(|delta| delta.applies_to(case)) {
        let before = expected.clone();
        for op in &delta.ops {
            apply_op(&delta.name, op, &mut expected);
        }
        if expected != before {
            changed.push(delta.name.clone());
        } else {
            assert!(
                delta.is_all(),
                "{case}: delta {} changes nothing here",
                delta.name
            );
        }
    }
    expected
}
