//! A1 (Phase 90.1, headline 5): `asyncapi::call_blocking` is the one primitive the in-process host needs.
//! The depot crate asks `JobHost::manifest_request_code` from inside a `spawn_blocking` worker of its own
//! runtime, where the steamcm sync facade and `asyncapi::block_on` both refuse with
//! `steamcm:nested-runtime` (90-02 probe (b)). `call_blocking` must answer there, and from a plain
//! thread (the shell's rustInvoke thread).

use gamelib_steamcm::asyncapi;
use serde_json::Value;

const NESTED: &str = "steamcm:nested-runtime";

fn assert_status_shape(reply: Value) {
    // Unconfigured, the facade answers its own not-connected object. Asserted by shape, not by text.
    let Value::Object(map) = reply else {
        panic!("session_status is a JSON object");
    };
    assert!(map.contains_key("connected"));
    assert!(map.contains_key("leaseCount"));
}

#[test]
fn call_blocking_answers_inside_spawn_blocking_where_block_on_refuses() {
    // A separately built multi-thread runtime, standing in for the depot crate's own.
    let other = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("the other runtime builds");
    let (called, refused) = other.block_on(async {
        tokio::task::spawn_blocking(|| {
            (
                asyncapi::call_blocking(asyncapi::session_status()),
                asyncapi::block_on(asyncapi::session_status()),
            )
        })
        .await
        .expect("the blocking task completes")
    });
    let reply = called
        .expect("call_blocking answers from a spawn_blocking worker")
        .expect("the async facade answers");
    assert_status_shape(reply);
    assert_eq!(refused.err(), Some(NESTED.to_string()));
}

#[test]
fn call_blocking_answers_from_a_plain_thread() {
    let answer = std::thread::spawn(|| asyncapi::call_blocking(asyncapi::session_status()))
        .join()
        .expect("the plain thread completes");
    let reply = answer
        .expect("call_blocking answers from a plain thread")
        .expect("the async facade answers");
    assert_status_shape(reply);
}

#[test]
fn call_blocking_maps_a_panicked_task_to_the_fixed_join_code() {
    let answer = std::thread::spawn(|| {
        asyncapi::call_blocking(async {
            panic!("the probe task panics");
        })
    })
    .join()
    .expect("the plain thread completes");
    let err: Result<(), String> = answer;
    assert_eq!(err, Err(asyncapi::JOIN_FAILED.to_string()));
}
