//! The one single-flight table for launches (88.3-04, D-04): a second Play of the same game, from any entry
//! point, joins the first launch instead of starting another (WR-03). The Rust twin of `launchSingleFlight.ts`.
//!
//! The table keys a flight by the pair (runner, app name), never a joined text (quick 261128-dte). The TS key
//! `<runner>:<appName>` let runner `a` with app `b:c` and runner `a:b` with app `c` share one flight. The
//! `launch_flight_*` ops also refuse a colon in the runner (88.3 WR-04).
//!
//! - **One decision, one lock.** [`LaunchFlights::enter`] decides lead or join under one `Mutex` and never
//!   awaits while it holds it, so two calls cannot both lead. A caller must call it before its first await.
//! - **A leader's entry always leaves.** A [`FlightGuard`] gives the key back when the leader settles, when it
//!   ends without settling (an error path that drops it) and when it panics; and it only gives back an entry that
//!   is still its own (a serial number, the TS `get(key) === p` check), so a slow old leader cannot remove its
//!   successor's entry.
//! - **A joiner never waits forever.** A leader that ends without a result tells its joiners `abandoned`
//!   (Pitfall 8), and a joiner also ends when the shutdown token fires. A joiner that is dropped changes nothing
//!   for the leader.
//! - **Not only the funnel.** `enter` is public and takes a plain runner string, so the Steam launch dispatch
//!   can lead the pair (`steam`, appId) through the same table. A leader outside Rust (the TS Steam dispatch until 90.2)
//!   does it through [`LaunchFlights::begin_owned`], [`LaunchFlights::wait`] and [`LaunchFlights::end`] (88.3-11):
//!   the guard lives in a side table under an opaque [`FlightId`] the crate minted, and
//!   [`LaunchFlights::release_owned_by_sidecar`] drops every one of them when the sidecar goes away, so their
//!   joiners answer `abandoned` and nothing waits forever (Pitfall 8). A `begin` that answers `join` parks that
//!   join under an opaque [`JoinId`] and answers the id; the `wait` takes it by id, so a leader that settles
//!   between the two calls still gives the joiner its value (88.3 WR-07) and a joiner can only ever take the join
//!   its own `begin` made, never another flight's (88.3 WR-13).
//!
//! The table holds a value, not a status: what a leader settles is up to its caller.

use std::collections::hash_map::RandomState;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::Value;
use tokio::sync::watch;

use gamelib_core::shutdown::Shutdown;

/// The word a joiner gets from a leader that ended without a result.
pub const ABANDONED: &str = "abandoned";
/// The word a joiner gets when the app is shutting down while it waits.
pub const SHUTDOWN: &str = "shutdown";

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// (runner, app name): what the table keys a flight by.
type FlightKey = (String, String);

/// The pair the table keys by.
fn key_of(runner: &str, app_name: &str) -> FlightKey {
    (runner.to_string(), app_name.to_string())
}

/// What a leader published.
#[derive(Debug, Clone)]
enum Outcome {
    Settled(Value),
    Abandoned,
}

struct Entry {
    serial: u64,
    result: watch::Receiver<Option<Outcome>>,
}

#[derive(Default)]
struct Inner {
    entries: Mutex<HashMap<FlightKey, Entry>>,
    serial: AtomicU64,
}

impl Inner {
    /// Gives `key` back, but only if the entry is still `serial`'s.
    fn release(&self, key: &FlightKey, serial: u64) {
        let mut entries = lock(&self.entries);
        if entries.get(key).is_some_and(|e| e.serial == serial) {
            entries.remove(key);
        }
    }
}

/// The launches in flight of one context. Cloning gives another handle on the same table.
#[derive(Clone, Default)]
pub struct LaunchFlights {
    inner: Arc<Inner>,
    /// The guards of flights a leader outside Rust holds, by flight id. Kept beside `Inner` (not in it): a guard
    /// holds an `Arc<Inner>`, so a guard inside `Inner` would be a reference cycle.
    owned: Arc<Mutex<HashMap<String, FlightGuard>>>,
    /// The joins a sidecar `begin` answered `join` to, by the [`JoinId`] it answered, taken by the `wait` that
    /// names that id. A joiner is bound to the flight it joined at `begin`, so a leader that settles between the two
    /// calls still gives it its value instead of `abandoned` (88.3 WR-07), and no other joiner can take it (88.3
    /// WR-13). Receivers only (no guard), so no cycle with `Inner`.
    parked: Arc<Mutex<HashMap<String, Parked>>>,
    /// Feeds the flight and join ids.
    minted: Arc<AtomicU64>,
}

/// A join waiting for its `wait`: the key it joined (for the per-key cap), its order, and the join itself.
struct Parked {
    key: FlightKey,
    seq: u64,
    join: FlightJoin,
}

/// How many joins one key parks. A sidecar that begins a join and never waits cannot grow the table: the oldest
/// join of the key is dropped (its `wait`, if it ever comes, answers `abandoned`).
const PARKED_PER_KEY: usize = 64;

/// The opaque handle of a flight a leader outside Rust holds: 32 lowercase hex digits the crate minted, never
/// derived from the key. A caller can only end the flights it was handed the id of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlightId(String);

impl FlightId {
    /// Whether `text` has the shape of a minted id. A wrong shape is refused at the edge; a right shape that was
    /// never minted (or was already ended) releases nothing.
    pub fn parse(text: &str) -> Option<FlightId> {
        let shaped =
            text.len() == 32 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        shaped.then(|| FlightId(text.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn mint(counter: u64) -> FlightId {
        FlightId(mint_text(counter))
    }
}

/// The opaque handle of a parked join, minted at a `begin` that answered `join` and taken by the one `wait` that
/// names it: 32 lowercase hex digits, never derived from the key, and distinct from every [`FlightId`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinId(String);

impl JoinId {
    /// Whether `text` has the shape of a minted id. A wrong shape is refused at the edge; a right shape that was
    /// never minted (or was already taken) waits on nothing and answers `abandoned`.
    pub fn parse(text: &str) -> Option<JoinId> {
        FlightId::parse(text).map(|id| JoinId(id.0))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Two hashes under the process's random hasher keys, mixed with a counter, the clock and the pid. Opaque and
/// unrepeated, which is all an id here needs to be (the peer is the sidecar the shell spawned).
fn mint_text(counter: u64) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut text = String::with_capacity(32);
    for round in 0..2u64 {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(counter);
        hasher.write_u64(round);
        hasher.write_u128(nanos);
        hasher.write_u32(std::process::id());
        text.push_str(&format!("{:016x}", hasher.finish()));
    }
    text
}

/// What [`LaunchFlights::begin_owned`] decided.
#[derive(Debug, PartialEq, Eq)]
pub enum Begin {
    /// Nothing was in flight for the key: the caller leads, and ends the flight with this id.
    Lead(FlightId),
    /// A launch is in flight: the caller waits for its result with this id.
    Join(JoinId),
}

/// What [`LaunchFlights::enter`] decided.
pub enum Enter {
    /// Nothing was in flight for the key: the caller runs the launch and settles (or drops) the guard.
    Lead(FlightGuard),
    /// A launch is in flight: the caller waits for its result.
    Join(FlightJoin),
}

impl LaunchFlights {
    pub fn new() -> LaunchFlights {
        LaunchFlights::default()
    }

    /// Decides lead or join under one lock. Plain synchronous: it can be called before a caller's first await.
    pub fn enter(&self, runner: &str, app_name: &str) -> Enter {
        let key = key_of(runner, app_name);
        let mut entries = lock(&self.inner.entries);
        if let Some(existing) = entries.get(&key) {
            return Enter::Join(FlightJoin {
                result: existing.result.clone(),
            });
        }
        let serial = self.inner.serial.fetch_add(1, Ordering::SeqCst);
        let (sender, receiver) = watch::channel::<Option<Outcome>>(None);
        entries.insert(
            key.clone(),
            Entry {
                serial,
                result: receiver,
            },
        );
        Enter::Lead(FlightGuard {
            inner: Arc::clone(&self.inner),
            key,
            serial,
            sender: Some(sender),
        })
    }

    /// [`LaunchFlights::enter`] for a leader outside Rust (88.3-11, D-04): decides under the same one lock, and a
    /// leader's guard goes into the side table under a fresh [`FlightId`]. Plain synchronous.
    pub fn begin_owned(&self, runner: &str, app_name: &str) -> Begin {
        match self.enter(runner, app_name) {
            Enter::Join(join) => {
                let key = key_of(runner, app_name);
                let counter = self.minted.fetch_add(1, Ordering::SeqCst);
                let id = JoinId(mint_text(counter));
                let mut parked = lock(&self.parked);
                let held = parked.values().filter(|p| p.key == key).count();
                if held >= PARKED_PER_KEY {
                    // The oldest join of this key goes.
                    let oldest = parked
                        .iter()
                        .filter(|(_, p)| p.key == key)
                        .min_by_key(|(_, p)| p.seq)
                        .map(|(id, _)| id.clone());
                    if let Some(oldest) = oldest {
                        parked.remove(&oldest);
                    }
                }
                parked.insert(
                    id.as_str().to_string(),
                    Parked {
                        key,
                        seq: counter,
                        join,
                    },
                );
                Begin::Join(id)
            }
            Enter::Lead(guard) => {
                let id = FlightId::mint(self.minted.fetch_add(1, Ordering::SeqCst));
                lock(&self.owned).insert(id.as_str().to_string(), guard);
                Begin::Lead(id)
            }
        }
    }

    /// Hands a lead [`FlightGuard`] that [`LaunchFlights::enter`] answered to the owned side table, under a fresh
    /// [`FlightId`] minted the way [`LaunchFlights::begin_owned`] mints one (90.2, D-16, H10). From here the flight
    /// is exactly a `begin_owned` lead: [`LaunchFlights::end`] settles it by id, its joiners (including any that
    /// entered before the adopt) hear that result, and [`LaunchFlights::release_owned_by_sidecar`] drops it at
    /// sidecar EOF so no joiner waits forever (Pitfall 8). There is never a second owner: the guard is moved in.
    ///
    /// Why it exists: the in-process Rust Steam play op enters the table first, before it routes (H10: one flight
    /// before the route, so a second Play joins whichever branch runs). When the route is the bridge, the play is
    /// finished by the bridge branch's TypeScript, so the op adopts its guard here and hands the id over; the TS
    /// ends it through the existing `launch_flight_end` shim.
    ///
    /// `guard` must come from this table's own `enter` (a clone of this `LaunchFlights` counts). A guard from
    /// another table still settles its own table when ended; it is a caller bug, and debug builds assert on it.
    pub fn adopt_guard(&self, guard: FlightGuard) -> FlightId {
        debug_assert!(
            Arc::ptr_eq(&guard.inner, &self.inner),
            "adopt_guard: the guard belongs to another LaunchFlights table"
        );
        let id = FlightId::mint(self.minted.fetch_add(1, Ordering::SeqCst));
        lock(&self.owned).insert(id.as_str().to_string(), guard);
        id
    }

    /// The joiner half: waits on the join a [`LaunchFlights::begin_owned`] answer of `Join(id)` parked, so it waits
    /// on exactly the flight that `begin` joined (the funnel's or a leader outside Rust's), even when that leader
    /// settles before this call arrives. Answers the leader's value, [`ABANDONED`] when it ended without one, or
    /// [`SHUTDOWN`]. An id that holds nothing (never minted, already waited on, dropped by the per-key cap or at
    /// sidecar EOF) answers [`ABANDONED`]: another flight's value is never handed over for it (88.3 WR-13).
    ///
    /// The lookup runs when this is called, not when the future is first polled: a caller that calls it and awaits
    /// later still holds the join taken at the call.
    pub fn wait<'a>(
        &self,
        join_id: &JoinId,
        shutdown: &'a Shutdown,
    ) -> impl std::future::Future<Output = Result<Value, &'static str>> + 'a {
        let join = lock(&self.parked).remove(join_id.as_str()).map(|p| p.join);
        async move {
            match join {
                Some(join) => join.wait(shutdown).await,
                None => Err(ABANDONED),
            }
        }
    }

    /// Settles the flight `flight_id` leads and releases its key. `false` for an id this table does not hold (a
    /// forged one, one already ended, one released at sidecar EOF): nothing is settled or released then.
    pub fn end(&self, flight_id: &FlightId, result: Value) -> bool {
        let guard = lock(&self.owned).remove(flight_id.as_str());
        match guard {
            Some(guard) => {
                guard.settle(result);
                true
            }
            None => false,
        }
    }

    /// The (runner, app name) of the flight a leader outside Rust holds as `flight_id` (a `begin_owned` lead or an
    /// adopted guard), `None` when the table holds no such flight (never minted, already ended, or released at
    /// sidecar EOF). A read only: nothing is settled or released (90.2-17: Play checks a flight it is handed back).
    pub fn owned_key(&self, flight_id: &FlightId) -> Option<(String, String)> {
        lock(&self.owned)
            .get(flight_id.as_str())
            .map(|guard| guard.key.clone())
    }

    /// Drops every flight a leader outside Rust holds, so each key is free again and each joiner answers
    /// [`ABANDONED`]. Called when the sidecar goes away. Answers how many were released.
    pub fn release_owned_by_sidecar(&self) -> usize {
        // A join parked for a sidecar that is gone is never waited on.
        lock(&self.parked).clear();
        let released: Vec<FlightGuard> =
            lock(&self.owned).drain().map(|(_, guard)| guard).collect();
        // Dropped outside the lock: a guard's drop takes the table's lock.
        let count = released.len();
        drop(released);
        count
    }

    /// How many launches are in flight.
    pub fn len(&self) -> usize {
        lock(&self.inner.entries).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A leader's hold on its key. Settling gives the key back and then tells the joiners; dropping it unsettled
/// (an error path, a panic, a dropped future) gives the key back and tells them `abandoned`.
pub struct FlightGuard {
    inner: Arc<Inner>,
    key: FlightKey,
    serial: u64,
    sender: Option<watch::Sender<Option<Outcome>>>,
}

impl FlightGuard {
    /// Publishes the leader's result. The entry leaves the table before anyone is told, so a call made after
    /// the result is a new launch.
    pub fn settle(mut self, value: Value) {
        self.finish(Outcome::Settled(value));
    }

    fn finish(&mut self, outcome: Outcome) {
        self.inner.release(&self.key, self.serial);
        if let Some(sender) = self.sender.take() {
            let _ = sender.send(Some(outcome));
        }
    }
}

impl Drop for FlightGuard {
    fn drop(&mut self) {
        if self.sender.is_some() {
            self.finish(Outcome::Abandoned);
        }
    }
}

/// A joiner's wait for the leader's result.
pub struct FlightJoin {
    result: watch::Receiver<Option<Outcome>>,
}

impl FlightJoin {
    /// The leader's value, [`ABANDONED`] when it ended without one, or [`SHUTDOWN`] when the app is going down.
    pub async fn wait(mut self, shutdown: &Shutdown) -> Result<Value, &'static str> {
        let token = shutdown.token();
        tokio::select! {
            biased;
            _ = token.cancelled() => Err(SHUTDOWN),
            done = self.result.wait_for(Option::is_some) => match done {
                Ok(outcome) => match outcome.as_ref() {
                    Some(Outcome::Settled(value)) => Ok(value.clone()),
                    _ => Err(ABANDONED),
                },
                // The sender went away without publishing: the same as a guard dropped unsettled.
                Err(_) => Err(ABANDONED),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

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

    #[tokio::test]
    async fn a_second_enter_joins_and_receives_the_leaders_value() {
        let flights = LaunchFlights::new();
        let shutdown = Shutdown::new();
        let guard = lead(&flights, "legendary", "alpha");
        let joiner = join(&flights, "legendary", "alpha");
        guard.settle(json!({ "status": "done" }));
        assert_eq!(
            joiner.wait(&shutdown).await,
            Ok(json!({ "status": "done" }))
        );
        assert!(flights.is_empty());
    }

    #[tokio::test]
    async fn a_dropped_unsettled_guard_releases_the_key_and_tells_joiners_abandoned() {
        let flights = LaunchFlights::new();
        let shutdown = Shutdown::new();
        let guard = lead(&flights, "gog", "beta");
        let joiner = join(&flights, "gog", "beta");
        drop(guard);
        assert_eq!(joiner.wait(&shutdown).await, Err(ABANDONED));
        let _fresh = lead(&flights, "gog", "beta");
    }

    #[tokio::test]
    async fn a_late_release_never_removes_a_newer_entry() {
        let flights = LaunchFlights::new();
        let old = lead(&flights, "nile", "gamma");
        // The old leader's entry is taken out from under it (as a test of the serial check): a new leader
        // takes the key, then the old guard is dropped.
        lock(&flights.inner.entries).remove(&key_of("nile", "gamma"));
        let newer = lead(&flights, "nile", "gamma");
        drop(old);
        assert_eq!(flights.len(), 1, "the newer leader's entry is still held");
        newer.settle(Value::Null);
        assert!(flights.is_empty());
    }

    fn join_id(flights: &LaunchFlights, runner: &str, app: &str) -> JoinId {
        match flights.begin_owned(runner, app) {
            Begin::Join(id) => id,
            Begin::Lead(_) => panic!("expected to join {runner}:{app}"),
        }
    }

    #[tokio::test]
    async fn a_sidecar_flight_ends_with_its_id_only() {
        let flights = LaunchFlights::new();
        let shutdown = Shutdown::new();
        let Begin::Lead(id) = flights.begin_owned("steam", "480") else {
            panic!("expected to lead");
        };
        assert!(FlightId::parse(id.as_str()).is_some());
        let joined = join_id(&flights, "steam", "480");
        let waiter = flights.wait(&joined, &shutdown);
        assert!(flights.end(&id, json!(true)));
        assert_eq!(waiter.await, Ok(json!(true)));
        assert!(!flights.end(&id, json!(false)), "ended once");
        assert!(flights.is_empty());
    }

    #[tokio::test]
    async fn a_join_keeps_its_flight_when_the_leader_ends_before_the_wait_arrives() {
        let flights = LaunchFlights::new();
        let shutdown = Shutdown::new();
        let Begin::Lead(id) = flights.begin_owned("steam", "480") else {
            panic!("expected to lead");
        };
        let joined = join_id(&flights, "steam", "480");
        // The leader settles between the joiner's `begin` and its `wait` (88.3 WR-07).
        assert!(flights.end(&id, json!(true)));
        assert!(flights.is_empty());
        assert_eq!(flights.wait(&joined, &shutdown).await, Ok(json!(true)));
        // The join was taken: the same id waits on nothing.
        assert_eq!(flights.wait(&joined, &shutdown).await, Err(ABANDONED));
    }

    #[tokio::test]
    async fn a_join_is_bound_to_its_flight_whatever_order_the_waits_arrive_in() {
        let flights = LaunchFlights::new();
        let shutdown = Shutdown::new();
        // Joiner A joins F1, F1 ends, a new leader starts F2, joiner B joins F2 (88.3 WR-13).
        let Begin::Lead(first) = flights.begin_owned("steam", "480") else {
            panic!("expected to lead");
        };
        let a = join_id(&flights, "steam", "480");
        assert!(flights.end(&first, json!("first")));
        let Begin::Lead(second) = flights.begin_owned("steam", "480") else {
            panic!("expected to lead again");
        };
        let b = join_id(&flights, "steam", "480");
        assert!(flights.end(&second, json!("second")));
        // B's wait reaches Rust before A's: each still hears its own flight.
        assert_eq!(flights.wait(&b, &shutdown).await, Ok(json!("second")));
        assert_eq!(flights.wait(&a, &shutdown).await, Ok(json!("first")));
    }

    #[tokio::test]
    async fn a_stale_join_never_gives_a_later_joiner_its_value() {
        let flights = LaunchFlights::new();
        let shutdown = Shutdown::new();
        let Begin::Lead(first) = flights.begin_owned("steam", "480") else {
            panic!("expected to lead");
        };
        // A joiner whose `wait` is lost (a rejected call, a transport error).
        let _lost = join_id(&flights, "steam", "480");
        assert!(flights.end(&first, json!("stale")));
        let Begin::Lead(second) = flights.begin_owned("steam", "480") else {
            panic!("expected to lead again");
        };
        let current = join_id(&flights, "steam", "480");
        assert!(flights.end(&second, json!("current")));
        assert_eq!(
            flights.wait(&current, &shutdown).await,
            Ok(json!("current"))
        );
    }

    #[tokio::test]
    async fn an_id_that_holds_nothing_waits_on_nothing() {
        let flights = LaunchFlights::new();
        let shutdown = Shutdown::new();
        let Begin::Lead(_leader) = flights.begin_owned("steam", "480") else {
            panic!("expected to lead");
        };
        // A well-shaped id nothing minted.
        let forged = JoinId::parse(&"0".repeat(32)).expect("the shape is valid");
        assert_eq!(flights.wait(&forged, &shutdown).await, Err(ABANDONED));
        assert!(JoinId::parse("steam:480").is_none());
    }

    #[tokio::test]
    async fn the_oldest_join_of_a_key_is_dropped_past_the_cap() {
        let flights = LaunchFlights::new();
        let shutdown = Shutdown::new();
        let Begin::Lead(id) = flights.begin_owned("steam", "480") else {
            panic!("expected to lead");
        };
        let ids: Vec<JoinId> = (0..=PARKED_PER_KEY)
            .map(|_| join_id(&flights, "steam", "480"))
            .collect();
        assert!(flights.end(&id, json!(true)));
        assert_eq!(flights.wait(&ids[0], &shutdown).await, Err(ABANDONED));
        assert_eq!(flights.wait(&ids[1], &shutdown).await, Ok(json!(true)));
        assert_eq!(
            flights.wait(&ids[PARKED_PER_KEY], &shutdown).await,
            Ok(json!(true))
        );
    }

    #[tokio::test]
    async fn parked_joins_are_dropped_with_the_sidecar() {
        let flights = LaunchFlights::new();
        let shutdown = Shutdown::new();
        let Begin::Lead(id) = flights.begin_owned("steam", "480") else {
            panic!("expected to lead");
        };
        let joined = join_id(&flights, "steam", "480");
        assert!(flights.end(&id, json!(true)));
        assert_eq!(flights.release_owned_by_sidecar(), 0);
        assert_eq!(flights.wait(&joined, &shutdown).await, Err(ABANDONED));
    }

    #[test]
    fn minted_ids_differ_and_have_the_shape_parse_accepts() {
        let flights = LaunchFlights::new();
        let mut seen = std::collections::HashSet::new();
        for n in 0..64 {
            let Begin::Lead(id) = flights.begin_owned("steam", &n.to_string()) else {
                panic!("a fresh key leads");
            };
            assert!(FlightId::parse(id.as_str()).is_some());
            assert!(seen.insert(id.as_str().to_string()));
        }
        for bad in ["", "abc", &"G".repeat(32), &"A".repeat(32), &"a".repeat(33)] {
            assert!(FlightId::parse(bad).is_none(), "{bad}");
        }
    }

    #[tokio::test]
    async fn a_colon_in_a_name_never_makes_two_pairs_one_flight() {
        let flights = LaunchFlights::new();
        let shutdown = Shutdown::new();
        let first = lead(&flights, "a", "b:c");
        let second = lead(&flights, "a:b", "c");
        assert_eq!(flights.len(), 2);
        let joiner = join(&flights, "a", "b:c");
        first.settle(json!(1));
        assert_eq!(joiner.wait(&shutdown).await, Ok(json!(1)));
        assert_eq!(flights.len(), 1, "the second pair is still held");
        drop(second);
        assert!(flights.is_empty());
    }
}
