//! P-06 (RESEARCH Open Question 4, Pitfall 1): the steamcm async facade is awaitable from inside another
//! tokio runtime, and the sync facade refuses there. The refusal is the recorded A1 answer.

use gamelib_steamcm::asyncapi;
use gamelib_steamsvc::cm::SteamCmPort;
use gamelib_steamsvc::ports::CmPort;
use serde_json::Value;

const NESTED: &str = "steamcm:nested-runtime";

#[tokio::test(flavor = "multi_thread")]
async fn the_cm_port_is_awaitable_from_inside_a_tokio_runtime() {
    let reply = SteamCmPort
        .session_status()
        .await
        .expect("the async facade answers inside a runtime");
    // Unconfigured, the facade answers its own not-connected object. Asserted by shape, not by text.
    let Value::Object(map) = reply else {
        panic!("session_status is a JSON object");
    };
    assert!(map.contains_key("connected"));
    assert!(map.contains_key("leaseCount"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_sync_facade_and_block_on_refuse_inside_spawn_blocking() {
    let (sync_answer, block_on_answer) = tokio::task::spawn_blocking(|| {
        (
            gamelib_steamcm::facade::session_status(),
            asyncapi::block_on(asyncapi::session_status()),
        )
    })
    .await
    .expect("the blocking task completes");
    assert_eq!(sync_answer, Err(NESTED.to_string()));
    assert_eq!(block_on_answer, Err(NESTED.to_string()));
}

#[test]
fn block_on_drives_an_async_facade_future_from_a_plain_thread() {
    let answer = std::thread::spawn(|| asyncapi::block_on(asyncapi::session_status()))
        .join()
        .expect("the plain thread completes");
    let reply = answer
        .expect("a plain thread is not inside a runtime")
        .expect("the async facade answers");
    assert!(reply.get("connected").is_some());
}
