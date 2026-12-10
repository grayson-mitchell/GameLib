//! The typed, never-failing reap (96.1-05): the Rust port of `reapBottleSurvivors` (`bridgeBottleReap.ts`).
//!
//! `wineserver -k` signals the bottle's wineserver, so when the server is already gone it reaches nothing, and its
//! clients (the HID-hosting `winedevice.exe` above all, which ignores SIGTERM) carry on as orphans that keep Mac
//! Steam's game tracker, and so the account's "playing" claim, open. The engine ends them
//! (`engine_bottle_reap_survivors`); this wrapper gives the caller a typed report and the guarantee that a refused or
//! failed call is only a warning, because the stop or the launch that asked must go on.
//!
//! It is a plain function over the engine port, with no wire of its own (OD-3): 96.2's launch op calls it in-process.
//!
//! Secret hygiene (T-28-04): a failure line names the app id (or nothing) and never the engine's own error text,
//! which can carry a path.

use serde_json::{json, Value};

use super::guard;
use crate::ports::BridgeEngine;

/// The scope of one reap, by its wire word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReapScope {
    /// For a caller whose own `wineserver -k` has just declared the prefix dead: every member is ended.
    All,
    /// Leaves a game, a launcher or a user's `winecfg` alone: the bottle is ended only while nothing but Wine
    /// plumbing is left in it. The settle's scope, always (T-96.1-13).
    IdleOnly,
    /// Ends nothing and only reports what the bottle holds.
    Observe,
}

impl ReapScope {
    /// The word `engine_bottle_reap_survivors` takes in `scope`.
    pub fn as_str(self) -> &'static str {
        match self {
            ReapScope::All => "all",
            ReapScope::IdleOnly => "idle-only",
            ReapScope::Observe => "observe",
        }
    }
}

/// What `engine_bottle_reap_survivors` answered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReapReport {
    /// Every member of the bottle the engine found (`{ pid, name }` each), passed through as it answered.
    pub found: Vec<Value>,
    /// Members that left inside the grace after SIGTERM.
    pub terminated: u64,
    /// Members that ignored SIGTERM and were SIGKILLed.
    pub killed: u64,
    /// `IdleOnly`: the names of the members that are not Wine plumbing; nothing was signalled when there are any.
    pub kept: Vec<String>,
}

impl ReapReport {
    /// The report as the TypeScript's `ReapSurvivorsReply` held it.
    pub fn to_json(&self) -> Value {
        json!({
            "found": self.found,
            "terminated": self.terminated,
            "killed": self.killed,
            "kept": self.kept,
        })
    }
}

/// Narrows the engine's reply the way the TypeScript did: no `found` array is no report; a missing count is 0 and a
/// missing or non-array `kept` is empty.
fn narrow(reply: &Value) -> Option<ReapReport> {
    let found = reply.get("found")?.as_array()?.clone();
    let count = |member: &str| reply.get(member).and_then(Value::as_u64).unwrap_or(0);
    let kept = reply
        .get("kept")
        .and_then(Value::as_array)
        .map(|names| {
            names
                .iter()
                .filter_map(|n| n.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    Some(ReapReport {
        found,
        terminated: count("terminated"),
        killed: count("killed"),
        kept,
    })
}

/// Ends the Wine processes of `bottle_name` that outlived its session, in `scope`. `grace_ms` is left out of the call
/// when `None`, and the engine applies its own (`DEFAULT_GRACE_MS` 2 s, at most `MAX_GRACE_MS` 10 s).
///
/// `None` when the engine's reply is not a report, and, after one warn line, when the call fails. Never panics.
pub fn reap(
    engine: &dyn BridgeEngine,
    bottle_name: &str,
    scope: ReapScope,
    grace_ms: Option<u64>,
) -> Option<ReapReport> {
    let mut args = json!({ "bottleName": bottle_name, "scope": scope.as_str() });
    if let (Some(ms), Some(map)) = (grace_ms, args.as_object_mut()) {
        map.insert("graceMs".to_string(), json!(ms));
    }
    match engine.op("engine_bottle_reap_survivors", args) {
        Ok(reply) => narrow(&reply),
        Err(_) => {
            match guard::per_game_app_id(bottle_name) {
                Some(app_id) => log::warn!("Steam {app_id}: the bottle reap call failed"),
                None => log::warn!("Steam: a bottle reap call failed"),
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    struct Fake {
        calls: Mutex<Vec<Value>>,
        reply: Result<Value, String>,
    }

    impl Fake {
        fn new(reply: Result<Value, String>) -> Fake {
            Fake {
                calls: Mutex::new(Vec::new()),
                reply,
            }
        }
    }

    impl BridgeEngine for Fake {
        fn op(&self, op: &str, args: Value) -> Result<Value, String> {
            assert_eq!(op, "engine_bottle_reap_survivors");
            self.calls.lock().unwrap().push(args);
            self.reply.clone()
        }
    }

    const NAME: &str = "GameLibSteamBridge-206060";

    #[test]
    fn the_scope_words_are_the_wire_words() {
        assert_eq!(ReapScope::All.as_str(), "all");
        assert_eq!(ReapScope::IdleOnly.as_str(), "idle-only");
        assert_eq!(ReapScope::Observe.as_str(), "observe");
    }

    #[test]
    fn the_call_carries_no_grace_unless_one_is_given() {
        let engine = Fake::new(Ok(json!({ "found": [] })));
        reap(&engine, NAME, ReapScope::All, None);
        reap(&engine, NAME, ReapScope::IdleOnly, Some(2000));
        let calls = engine.calls.lock().unwrap();
        assert_eq!(calls[0], json!({ "bottleName": NAME, "scope": "all" }));
        assert_eq!(
            calls[1],
            json!({ "bottleName": NAME, "scope": "idle-only", "graceMs": 2000 })
        );
    }

    #[test]
    fn an_empty_found_is_a_report_with_zero_counts() {
        let engine = Fake::new(Ok(json!({ "found": [] })));
        let report = reap(&engine, NAME, ReapScope::Observe, None).expect("a report");
        assert_eq!(report, ReapReport::default());
        assert_eq!(
            report.to_json(),
            json!({ "found": [], "terminated": 0, "killed": 0, "kept": [] })
        );
    }

    #[test]
    fn a_short_reply_fills_the_counts_and_kept() {
        let engine = Fake::new(Ok(
            json!({ "found": [{ "pid": 1, "name": "a" }], "killed": 2 }),
        ));
        let report = reap(&engine, NAME, ReapScope::All, None).expect("a report");
        assert_eq!((report.terminated, report.killed), (0, 2));
        assert!(report.kept.is_empty());
        assert_eq!(report.found.len(), 1);
    }

    #[test]
    fn a_reply_that_is_not_a_report_is_none() {
        for reply in [
            json!(null),
            json!({}),
            json!({ "found": "x" }),
            json!("x"),
            json!([]),
        ] {
            assert!(
                reap(&Fake::new(Ok(reply)), NAME, ReapScope::All, None).is_none(),
                "not a report"
            );
        }
    }

    #[test]
    fn a_failed_call_is_none() {
        let engine = Fake::new(Err("engine_bottle_reap_survivors: refused".to_string()));
        assert!(reap(&engine, NAME, ReapScope::All, None).is_none());
    }
}
