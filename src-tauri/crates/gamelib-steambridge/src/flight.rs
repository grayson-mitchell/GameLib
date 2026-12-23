//! The bridge ops' one per-app flight table (Phase 95.3-06).
//!
//! One bridge op runs per app id at a time (one bottle per app id), whichever op it is. A second call of the SAME
//! kind for an app joins the leader and gets its answer, running nothing, for an install and an update. A call of
//! a DIFFERENT kind, and any second verify or uninstall, answers `<op>:busy` and runs nothing (research Pitfall
//! 11: the TS refused a verify while an install or update ran, and joined an update to a live update). A leader
//! that unwinds publishes `<op>:panic`, so no joiner waits forever.
//!
//! The redist runner keeps its own flight (`redist::single_flight`): a different table with different rules.
//!
//! Secret hygiene (T-28-04): nothing here logs an argument; an answer is whatever the leader returned.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

use serde_json::Value;

/// The four ops that take the per-app flight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlightKind {
    Install,
    Update,
    Verify,
    Uninstall,
}

impl FlightKind {
    /// The op's channel name, the prefix of its `:busy` and `:panic` words.
    pub const fn op(self) -> &'static str {
        match self {
            FlightKind::Install => "steambridge_install",
            FlightKind::Update => "steambridge_update",
            FlightKind::Verify => "steambridge_verify",
            FlightKind::Uninstall => "steambridge_uninstall",
        }
    }

    /// Whether a second call of this kind joins a leader of this kind. A verify and an uninstall refuse instead.
    const fn joins(self) -> bool {
        matches!(self, FlightKind::Install | FlightKind::Update)
    }

    pub(crate) fn busy(self) -> String {
        format!("{}:busy", self.op())
    }

    fn panicked(self) -> String {
        format!("{}:panic", self.op())
    }
}

/// What a flight answers to its caller: the op's wire answer, or the op's own error word.
type Answer = Result<Value, String>;

/// One op in flight for one app id.
struct Flight {
    kind: FlightKind,
    /// The leader's answer, set once when it ends (a panic included).
    answer: Mutex<Option<Answer>>,
    done: Condvar,
    /// How many callers joined this flight (a test waits on it).
    joined: AtomicUsize,
}

impl Flight {
    /// Blocks until the leader answered.
    fn wait(&self) -> Answer {
        let mut slot = self.answer.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(answer) = slot.as_ref() {
                return answer.clone();
            }
            slot = self.done.wait(slot).unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// The ops in flight, by app id. An entry lives exactly as long as its leader's [`Lead`] guard.
static FLIGHTS: Mutex<BTreeMap<String, Arc<Flight>>> = Mutex::new(BTreeMap::new());

/// The leader's guard. On drop (a return or an unwind) it removes the flight, so nobody arriving later joins a
/// finished op, then publishes the answer and wakes every joiner. An op that panicked publishes its `:panic`
/// word.
struct Lead<'a> {
    app_id: &'a str,
    flight: Arc<Flight>,
    answer: Option<Answer>,
}

impl Drop for Lead<'_> {
    fn drop(&mut self) {
        {
            let mut table = FLIGHTS.lock().unwrap_or_else(|e| e.into_inner());
            if table
                .get(self.app_id)
                .is_some_and(|f| Arc::ptr_eq(f, &self.flight))
            {
                table.remove(self.app_id);
            }
        }
        let answer = self
            .answer
            .take()
            .unwrap_or_else(|| Err(self.flight.kind.panicked()));
        *self.flight.answer.lock().unwrap_or_else(|e| e.into_inner()) = Some(answer);
        self.flight.done.notify_all();
    }
}

/// Runs `run` as the one `kind` op in flight for `app_id`, or joins the one that is (an install joining an
/// install, an update joining an update), or answers `<op>:busy` without running `run`. `run` runs at most once,
/// and only on the caller that leads.
pub(crate) fn single_flight(
    kind: FlightKind,
    app_id: &str,
    run: impl FnOnce() -> Answer,
) -> Answer {
    let flight = {
        let mut table = FLIGHTS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(flight) = table.get(app_id).cloned() {
            if flight.kind != kind || !kind.joins() {
                return Err(kind.busy());
            }
            flight.joined.fetch_add(1, Ordering::SeqCst);
            flight
        } else {
            let flight = Arc::new(Flight {
                kind,
                answer: Mutex::new(None),
                done: Condvar::new(),
                joined: AtomicUsize::new(0),
            });
            table.insert(app_id.to_string(), flight.clone());
            drop(table);
            let mut lead = Lead {
                app_id,
                flight,
                answer: None,
            };
            let answer = run();
            lead.answer = Some(answer.clone());
            return answer;
        }
    };
    flight.wait()
}

/// Every app with a bridge op in flight (install, update, verify or uninstall), sorted (98.2-14: a Refresh
/// must not flip one).
pub fn apps_in_flight() -> Vec<String> {
    FLIGHTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .keys()
        .cloned()
        .collect()
}

/// How many callers joined the op in flight for `app_id`, `None` when nothing is in flight. A test that replays
/// a join waits on it; it carries no wire meaning.
#[doc(hidden)]
pub fn flight_joiners(app_id: &str) -> Option<usize> {
    FLIGHTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(app_id)
        .map(|f| f.joined.load(Ordering::SeqCst))
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    use serde_json::json;

    /// Runs `kind` for `app` on a thread, parked inside `run` until released. Returns the join handle, the
    /// release sender, once the leader is inside.
    fn leader(
        kind: FlightKind,
        app: &'static str,
    ) -> (std::thread::JoinHandle<Answer>, std::sync::mpsc::Sender<()>) {
        let (entered_tx, entered_rx) = channel();
        let (release_tx, release_rx) = channel::<()>();
        let handle = std::thread::spawn(move || {
            single_flight(kind, app, || {
                entered_tx.send(()).unwrap();
                let _ = release_rx.recv_timeout(Duration::from_secs(10));
                Ok(json!({ "led": kind.op() }))
            })
        });
        entered_rx
            .recv_timeout(Duration::from_secs(10))
            .expect("the leader is inside");
        (handle, release_tx)
    }

    fn wait_for_joiners(app: &str, n: usize) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while flight_joiners(app) != Some(n) {
            assert!(Instant::now() < deadline, "the joiner never joined");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn must_not_run() -> Answer {
        panic!("a refused or joined call ran its work");
    }

    #[test]
    fn an_app_is_listed_in_flight_exactly_while_its_op_runs() {
        for (kind, app) in [
            (FlightKind::Install, "810021"),
            (FlightKind::Update, "810022"),
            (FlightKind::Verify, "810023"),
            (FlightKind::Uninstall, "810024"),
        ] {
            let listed = |app: &str| apps_in_flight().iter().any(|a| a == app);
            assert!(!listed(app));
            let (handle, release) = leader(kind, app);
            assert!(listed(app), "{}", kind.op());
            release.send(()).unwrap();
            handle.join().unwrap().unwrap();
            assert!(!listed(app), "{}", kind.op());
        }
    }

    #[test]
    fn op_names_the_four_channels() {
        assert_eq!(FlightKind::Install.op(), "steambridge_install");
        assert_eq!(FlightKind::Update.op(), "steambridge_update");
        assert_eq!(FlightKind::Verify.op(), "steambridge_verify");
        assert_eq!(FlightKind::Uninstall.op(), "steambridge_uninstall");
    }

    #[test]
    fn install_joins_install_and_update_joins_update_each_running_one_flow() {
        for (kind, app) in [
            (FlightKind::Install, "810001"),
            (FlightKind::Update, "810002"),
        ] {
            let (lead, release) = leader(kind, app);
            let joiner = std::thread::spawn(move || single_flight(kind, app, must_not_run));
            wait_for_joiners(app, 1);
            release.send(()).unwrap();
            let first = lead.join().expect("leader returned");
            let second = joiner.join().expect("joiner returned");
            assert_eq!(first, second);
            assert_eq!(first, Ok(json!({ "led": kind.op() })));
            assert_eq!(flight_joiners(app), None, "the flight is over");
        }
    }

    #[test]
    fn a_different_kind_answers_busy_and_runs_nothing() {
        let (lead, release) = leader(FlightKind::Install, "810003");
        assert_eq!(
            single_flight(FlightKind::Update, "810003", must_not_run),
            Err("steambridge_update:busy".to_string())
        );
        assert_eq!(
            single_flight(FlightKind::Verify, "810003", must_not_run),
            Err("steambridge_verify:busy".to_string())
        );
        assert_eq!(
            single_flight(FlightKind::Uninstall, "810003", must_not_run),
            Err("steambridge_uninstall:busy".to_string())
        );
        assert_eq!(flight_joiners("810003"), Some(0), "a refusal is not a join");
        release.send(()).unwrap();
        assert!(lead.join().unwrap().is_ok());

        let (lead, release) = leader(FlightKind::Update, "810004");
        assert_eq!(
            single_flight(FlightKind::Install, "810004", must_not_run),
            Err("steambridge_install:busy".to_string())
        );
        release.send(()).unwrap();
        assert!(lead.join().unwrap().is_ok());
    }

    #[test]
    fn a_second_verify_or_uninstall_is_busy_not_a_join() {
        for (kind, app) in [
            (FlightKind::Verify, "810005"),
            (FlightKind::Uninstall, "810006"),
        ] {
            let (lead, release) = leader(kind, app);
            assert_eq!(single_flight(kind, app, must_not_run), Err(kind.busy()));
            assert_eq!(flight_joiners(app), Some(0));
            release.send(()).unwrap();
            assert!(lead.join().unwrap().is_ok());
        }
    }

    #[test]
    fn a_verify_or_uninstall_while_an_update_runs_is_busy() {
        let (lead, release) = leader(FlightKind::Update, "810007");
        assert_eq!(
            single_flight(FlightKind::Verify, "810007", must_not_run),
            Err("steambridge_verify:busy".to_string())
        );
        assert_eq!(
            single_flight(FlightKind::Uninstall, "810007", must_not_run),
            Err("steambridge_uninstall:busy".to_string())
        );
        release.send(()).unwrap();
        assert!(lead.join().unwrap().is_ok());
    }

    #[test]
    fn another_app_is_not_blocked() {
        let (lead, release) = leader(FlightKind::Verify, "810008");
        assert_eq!(
            single_flight(FlightKind::Verify, "810009", || Ok(json!(1))),
            Ok(json!(1))
        );
        release.send(()).unwrap();
        assert!(lead.join().unwrap().is_ok());
    }

    #[test]
    fn a_panicking_leader_publishes_its_own_panic_word_to_every_joiner_and_empties_the_table() {
        for (kind, app) in [
            (FlightKind::Update, "810010"),
            (FlightKind::Verify, "810011"),
        ] {
            let (entered_tx, entered_rx) = channel();
            let (release_tx, release_rx) = channel::<()>();
            let lead = std::thread::spawn(move || {
                single_flight(kind, app, || {
                    entered_tx.send(()).unwrap();
                    let _ = release_rx.recv_timeout(Duration::from_secs(10));
                    panic!("the leader unwinds");
                })
            });
            entered_rx.recv_timeout(Duration::from_secs(10)).unwrap();
            let joiner = kind
                .joins()
                .then(|| std::thread::spawn(move || single_flight(kind, app, must_not_run)));
            if joiner.is_some() {
                wait_for_joiners(app, 1);
            }
            release_tx.send(()).unwrap();
            assert!(
                lead.join().is_err(),
                "the leader's panic unwinds its thread"
            );
            if let Some(joiner) = joiner {
                assert_eq!(joiner.join().unwrap(), Err(kind.panicked()));
            }
            assert_eq!(flight_joiners(app), None, "the table is empty afterwards");
            assert_eq!(
                single_flight(kind, app, || Ok(json!("again"))),
                Ok(json!("again"))
            );
        }
    }
}
