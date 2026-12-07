//! `LaunchFlights::adopt_guard` (90.2-06, D-16, H10): the in-process Rust Steam play op enters the single-flight
//! table first, and when its route is the bridge it hands its lead guard to the owned side table, so the bridge
//! branch's TypeScript ends the flight through the existing `launch_flight_end` shim. An adopted guard behaves
//! exactly like a `begin_owned` lead: `end` settles it, joiners hear the result, and `release_owned_by_sidecar`
//! drains it.

use gamelib_core::shutdown::Shutdown;
use gamelib_launch::funnel::flights::{Enter, FlightGuard, FlightJoin, LaunchFlights, ABANDONED};
use serde_json::json;

fn lead(flights: &LaunchFlights, runner: &str, app: &str) -> FlightGuard {
    match flights.enter(runner, app) {
        Enter::Lead(guard) => guard,
        Enter::Join(_) => panic!("expected to lead {runner}:{app}"),
    }
}

fn join(flights: &LaunchFlights, runner: &str, app: &str) -> FlightJoin {
    match flights.enter(runner, app) {
        Enter::Join(join) => join,
        Enter::Lead(_) => panic!("expected to join {runner}:{app}"),
    }
}

#[test]
fn an_adopted_lead_is_ended_by_its_id_and_releases_the_flight() {
    let flights = LaunchFlights::new();
    let guard = lead(&flights, "steam", "480");
    let id = flights.adopt_guard(guard);
    assert_eq!(flights.len(), 1, "the adopted flight is still in flight");
    assert!(flights.end(&id, json!({ "status": "done" })));
    assert!(flights.is_empty(), "end released the key");
    assert!(
        !flights.end(&id, json!(false)),
        "an adopted flight ends once"
    );
}

#[tokio::test]
async fn a_joiner_that_entered_before_the_adopt_hears_the_end() {
    let flights = LaunchFlights::new();
    let shutdown = Shutdown::new();
    let guard = lead(&flights, "steam", "480");
    let joiner = join(&flights, "steam", "480");
    let id = flights.adopt_guard(guard);
    assert!(flights.end(&id, json!({ "status": "bridged" })));
    assert_eq!(
        joiner.wait(&shutdown).await,
        Ok(json!({ "status": "bridged" }))
    );
}

#[tokio::test]
async fn an_adopted_guard_is_released_with_the_sidecar() {
    let flights = LaunchFlights::new();
    let shutdown = Shutdown::new();
    let guard = lead(&flights, "steam", "480");
    let joiner = join(&flights, "steam", "480");
    let id = flights.adopt_guard(guard);
    assert_eq!(flights.release_owned_by_sidecar(), 1);
    assert!(flights.is_empty(), "the key is free again");
    assert_eq!(joiner.wait(&shutdown).await, Err(ABANDONED));
    assert!(!flights.end(&id, json!(true)), "nothing is left to end");
}

#[test]
fn an_enter_after_the_end_leads_a_fresh_flight() {
    let flights = LaunchFlights::new();
    let guard = lead(&flights, "steam", "480");
    let id = flights.adopt_guard(guard);
    assert!(flights.end(&id, json!(true)));
    let fresh = lead(&flights, "steam", "480");
    let again = flights.adopt_guard(fresh);
    assert_ne!(again, id, "a fresh flight gets a fresh id");
    assert!(flights.end(&again, json!(true)));
    assert!(flights.is_empty());
}
