//! Replays `golden/session` against the owner's session flags (D-26, STM-01).
//!
//! The oracle recorded the TS `MirroredInFlightMap` and `bridgeFailedThisSession`: per step the ops it
//! was given, the pushes it sent to Rust (`{appId, inFlight}`), which of them Rust accepted, and the view
//! Rust was left with (`rustView`). The owner does not take pushes: it takes `(appId, token, op)`. Each
//! case is therefore translated into the calls 89-18 will make, by running the TS map's own rules over
//! the recorded ops:
//!
//! - a `set` of an appId the map does not hold is a `Begin` with a fresh token from a per-case counter in
//!   call order (the push `inFlight: true`);
//! - a `delete` of an appId it holds, and each held appId of a `clear`, is an `End` with the token of the
//!   run it closes (the push `inFlight: false`);
//! - a `set` that carries `aborted: true`, and a `stop` of a held appId, is an `Aborted` with the token of
//!   the run in flight (no push: the aborted flag is not mirrored today).
//!
//! The derived pushes are checked against the recorded `sent` events, so the translation cannot drift
//! from what the oracle saw. A push the oracle recorded as rejected never reached Rust and is not
//! delivered.
//!
//! Each case is replayed in recorded order (the flags after every step equal `rustView`), then in every
//! permutation of its native deliveries: the final flags must equal the in-order result in each. That is
//! the C-WR-06 shape closed in the receiver, with no serialised chain in the sender.

mod common;

use std::collections::{BTreeMap, BTreeSet, HashSet};

use common::*;
use gamelib_steamlib::owner::HostPlatform;
use gamelib_steamlib::session::{BridgeFailedOp, NativeOp, SessionFlags};
use serde_json::Value;
use tokio::runtime::Handle;

/// The longest delivery list the permutation replay will expand (8! = 40320).
const PERMUTATION_LIMIT: usize = 8;

#[derive(Debug, Clone, PartialEq)]
enum Call {
    Native {
        app: String,
        token: u64,
        op: NativeOp,
    },
    BridgeMark(String),
    BridgeClear(String),
}

/// One recorded step, translated.
struct StepPlan {
    /// The calls to deliver, in the order the TS made them (a rejected push is already dropped).
    calls: Vec<Call>,
    /// `rustView`: appId to in flight, as Rust was left after the step.
    rust_view: BTreeMap<String, bool>,
    /// The apps TS held in flight at the end of the step, with their aborted flag.
    ts_in_flight: BTreeMap<String, bool>,
    /// `bridgeFailedThisSession` after the step.
    bridge_failed: Vec<String>,
}

/// The case recorded with no Rust requester behind the map: nothing is pushed and Rust never hears of
/// the apps. The oracle does not record that, so the case is recognised by its id.
fn has_no_rust(id: &str) -> bool {
    id.ends_with("native-no-rust-no-push")
}

fn plan_of(id: &str, case: &Value) -> Vec<StepPlan> {
    let mut counter = 0u64;
    // The TS map: appId to the token of the run it holds.
    let mut held: Vec<(String, u64)> = Vec::new();
    let mut pushes = 0usize;
    let mut plans = Vec::new();
    for step in case["steps"].as_array().expect("steps") {
        let mut calls = Vec::new();
        let mut derived: Vec<(usize, String, bool)> = Vec::new();
        for op in step["input"]["ops"].as_array().expect("ops") {
            let app = op["appId"].as_str().unwrap_or("").to_string();
            match op["op"].as_str().expect("op name") {
                "inFlightSet" => {
                    let token = match held.iter().find(|(a, _)| *a == app) {
                        Some((_, t)) => *t,
                        None => {
                            counter += 1;
                            held.push((app.clone(), counter));
                            derived.push((pushes, app.clone(), true));
                            calls.push(Call::Native {
                                app: app.clone(),
                                token: counter,
                                op: NativeOp::Begin,
                            });
                            pushes += 1;
                            counter
                        }
                    };
                    if op["aborted"].as_bool() == Some(true) {
                        calls.push(Call::Native {
                            app,
                            token,
                            op: NativeOp::Aborted,
                        });
                    }
                }
                "inFlightDelete" => {
                    if let Some(i) = held.iter().position(|(a, _)| *a == app) {
                        let (_, token) = held.remove(i);
                        derived.push((pushes, app.clone(), false));
                        calls.push(Call::Native {
                            app,
                            token,
                            op: NativeOp::End,
                        });
                        pushes += 1;
                    }
                }
                "inFlightClear" => {
                    for (app, token) in std::mem::take(&mut held) {
                        derived.push((pushes, app.clone(), false));
                        calls.push(Call::Native {
                            app,
                            token,
                            op: NativeOp::End,
                        });
                        pushes += 1;
                    }
                }
                "stop" => {
                    if let Some((_, token)) = held.iter().find(|(a, _)| *a == app) {
                        calls.push(Call::Native {
                            app,
                            token: *token,
                            op: NativeOp::Aborted,
                        });
                    }
                }
                "markBridgeFailed" => calls.push(Call::BridgeMark(app)),
                "clearBridgeFailed" => calls.push(Call::BridgeClear(app)),
                other => panic!("an op the replay does not know: {other}"),
            }
        }

        // The derived pushes are the recorded `sent` events, in order.
        let events = step["events"].as_array().expect("events");
        let sent: Vec<(usize, String, bool)> = events
            .iter()
            .filter(|e| e["kind"] == "sent")
            .map(|e| {
                (
                    e["push"].as_u64().expect("push") as usize,
                    e["appId"].as_str().expect("appId").to_string(),
                    e["inFlight"].as_bool().expect("inFlight"),
                )
            })
            .collect();
        if has_no_rust(id) {
            assert!(sent.is_empty(), "{id}: no push was sent");
            calls.retain(|c| !matches!(c, Call::Native { .. }));
            derived.clear();
        }
        assert_eq!(derived, sent, "the translated pushes are the recorded ones");

        // A rejected push never reached Rust.
        let rejected: HashSet<usize> = events
            .iter()
            .filter(|e| e["kind"] == "rejected")
            .map(|e| e["push"].as_u64().expect("push") as usize)
            .collect();
        let mut kept = Vec::new();
        let mut push_calls = derived.iter().map(|(n, _, _)| *n);
        for call in calls {
            let is_push = matches!(
                &call,
                Call::Native {
                    op: NativeOp::Begin | NativeOp::End,
                    ..
                }
            );
            if is_push {
                let n = push_calls.next().expect("a push per Begin and End");
                if rejected.contains(&n) {
                    continue;
                }
            }
            kept.push(call);
        }

        let rust_view = step["rustView"]
            .as_object()
            .expect("rustView")
            .iter()
            .map(|(k, v)| (k.clone(), v.as_bool().expect("bool")))
            .collect();
        let ts_in_flight = step["flagsAfter"]["nativeInFlight"]
            .as_array()
            .expect("nativeInFlight")
            .iter()
            .map(|e| {
                (
                    e["appId"].as_str().expect("appId").to_string(),
                    e["aborted"].as_bool().expect("aborted"),
                )
            })
            .collect();
        let bridge_failed = step["flagsAfter"]["bridgeFailedThisSession"]
            .as_array()
            .expect("bridgeFailedThisSession")
            .iter()
            .map(|v| v.as_str().expect("appId").to_string())
            .collect();
        plans.push(StepPlan {
            calls: kept,
            rust_view,
            ts_in_flight,
            bridge_failed,
        });
    }
    plans
}

fn apps_of(plans: &[StepPlan]) -> BTreeSet<String> {
    let mut apps = BTreeSet::new();
    for p in plans {
        apps.extend(p.rust_view.keys().cloned());
        apps.extend(p.ts_in_flight.keys().cloned());
        for c in &p.calls {
            if let Call::Native { app, .. } = c {
                apps.insert(app.clone());
            }
        }
    }
    apps
}

fn deliver(owner: &gamelib_steamlib::owner::Owner, call: &Call) {
    match call {
        Call::Native { app, token, op } => {
            owner.session_native(app, *token, *op);
        }
        Call::BridgeMark(app) => {
            owner.bridge_failed(app, BridgeFailedOp::Mark);
        }
        Call::BridgeClear(app) => {
            owner.bridge_failed(app, BridgeFailedOp::Clear);
        }
    }
}

fn open(fx: &Fixture) -> gamelib_steamlib::owner::Owner {
    fx.open(Handle::current())
}

/// The Rust view of every app after the in-order replay of `plans`, checked against the recording at the
/// end of each step.
fn replay_in_order(id: &str, plans: &[StepPlan]) -> BTreeMap<String, (bool, bool)> {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open(&fx);
    let apps = apps_of(plans);
    for (n, plan) in plans.iter().enumerate() {
        for call in &plan.calls {
            deliver(&owner, call);
        }
        for app in &apps {
            let expected = plan.rust_view.get(app).copied().unwrap_or(false);
            assert_eq!(
                owner.native_in_flight(app),
                expected,
                "{id} step {n} app {app}: in flight"
            );
        }
        assert_eq!(
            owner.bridge_failed_ids(),
            plan.bridge_failed,
            "{id} step {n}: bridgeFailedThisSession"
        );
    }
    final_flags(&apps, |app| {
        let r = owner.session_native(app, 0, NativeOp::End);
        (r.in_flight, r.aborted)
    })
}

fn final_flags(
    apps: &BTreeSet<String>,
    read: impl Fn(&str) -> (bool, bool),
) -> BTreeMap<String, (bool, bool)> {
    apps.iter().map(|a| (a.clone(), read(a))).collect()
}

/// The next permutation in lexicographic order of the indices; false at the last one.
fn next_permutation(v: &mut [usize]) -> bool {
    let Some(i) = (0..v.len().saturating_sub(1))
        .rev()
        .find(|&i| v[i] < v[i + 1])
    else {
        return false;
    };
    let j = (i + 1..v.len()).rev().find(|&j| v[j] > v[i]).expect("j");
    v.swap(i, j);
    v[i + 1..].reverse();
    true
}

fn factorial(n: usize) -> u64 {
    (1..=n as u64).product()
}

/// Delivers `natives` in every order through a bare `SessionFlags`. Returns how many orders it tried.
fn replay_every_order(
    id: &str,
    natives: &[Call],
    apps: &BTreeSet<String>,
    want: &BTreeMap<String, (bool, bool)>,
) -> u64 {
    assert!(
        natives.len() <= PERMUTATION_LIMIT,
        "{id}: {} native deliveries is too many to permute",
        natives.len()
    );
    let mut order: Vec<usize> = (0..natives.len()).collect();
    let mut tried = 0u64;
    loop {
        let mut flags = SessionFlags::new();
        for &i in &order {
            if let Call::Native { app, token, op } = &natives[i] {
                flags.apply(app, *token, *op);
            }
        }
        let got = final_flags(apps, |a| flags.flags(a));
        assert_eq!(&got, want, "{id}: order {order:?} converged elsewhere");
        tried += 1;
        if !next_permutation(&mut order) {
            break;
        }
    }
    assert_eq!(
        tried,
        factorial(natives.len()),
        "{id}: every order was tried"
    );
    tried
}

/// Replays one case: in order, through the owner, then every order of the native deliveries.
fn replay_case(id: &str, case: &Value) -> u64 {
    let plans = plan_of(id, case);
    let want = replay_in_order(id, &plans);

    // The aborted flag: an app Rust holds in flight is aborted when the TS held it aborted.
    let last = plans.last().expect("a step");
    for (app, (in_flight, aborted)) in &want {
        let expected = *in_flight && last.ts_in_flight.get(app).copied().unwrap_or(false);
        assert_eq!(*aborted, expected, "{id} app {app}: aborted");
    }

    let natives: Vec<Call> = plans
        .iter()
        .flat_map(|p| p.calls.iter().cloned())
        .filter(|c| matches!(c, Call::Native { .. }))
        .collect();
    let apps = apps_of(&plans);

    // Reversed, through the owner itself: the tracer's reading of the case.
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open(&fx);
    for call in natives.iter().rev() {
        deliver(&owner, call);
    }
    for app in &apps {
        assert_eq!(
            (
                owner.native_in_flight(app),
                owner.session_native(app, 0, NativeOp::End).aborted
            ),
            want[app],
            "{id} app {app}: delivered in reverse through the owner"
        );
    }

    replay_every_order(id, &natives, &apps, &want)
}

#[tokio::test]
async fn the_tracer_in_flight_flag_is_the_same_in_either_delivery_order() {
    let cases = slice_cases("session");
    let (_, case) = cases
        .iter()
        .find(|(id, _)| id == "session--native-set-delete")
        .expect("the tracer case");
    let case = case.to_value();
    let plans = plan_of("session--native-set-delete", &case);
    let natives: Vec<Call> = plans.iter().flat_map(|p| p.calls.iter().cloned()).collect();
    assert_eq!(
        natives,
        vec![
            Call::Native {
                app: "1000".into(),
                token: 1,
                op: NativeOp::Begin
            },
            Call::Native {
                app: "1000".into(),
                token: 1,
                op: NativeOp::End
            },
        ]
    );
    let fx = Fixture::new(HostPlatform::Mac);

    // In order: in flight after the Begin, not after the End.
    let owner = open(&fx);
    assert!(owner.session_native("1000", 1, NativeOp::Begin).in_flight);
    assert!(owner.native_in_flight("1000"));
    assert!(!owner.session_native("1000", 1, NativeOp::End).in_flight);
    assert!(!owner.native_in_flight("1000"));

    // End(1) before Begin(1): the same answer.
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open(&fx);
    assert!(!owner.session_native("1000", 1, NativeOp::End).in_flight);
    assert!(!owner.session_native("1000", 1, NativeOp::Begin).in_flight);
    assert!(!owner.native_in_flight("1000"));
    replay_case("session--native-set-delete", &case);
}

/// How many orders `replay_case` tried over the whole slice, so a corpus that shrinks to nothing to permute
/// is noticed.
const PERMUTATION_FLOOR: u64 = 798;

#[tokio::test]
async fn golden_session_replays_every_case_in_every_delivery_order() {
    let cases = slice_cases("session");
    let (count, floor) = manifest("session");
    assert_eq!(cases.len() as u64, count, "every recorded case is a file");
    assert!(cases.len() as u64 >= floor);
    let mut compared = 0u64;
    let mut orders = 0u64;
    for (id, case) in &cases {
        orders += replay_case(id, &case.to_value());
        compared += 1;
    }
    assert_eq!(compared, count);
    assert!(
        orders >= PERMUTATION_FLOOR,
        "{orders} delivery orders replayed"
    );
    report(&format!(
        "golden session: compared {compared} floor {floor}"
    ));
    report(&format!(
        "golden session: delivery orders replayed {orders}"
    ));
}
