//! One depot flight per app (98.3-02), the `runJoinedInstallFlight` rule of `installFlight.ts`: a second run of a
//! title that already has one live gets the first's answer and runs nothing; a run that finds a cancelled one waits
//! for it to settle and then runs its own.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::Value;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

struct Flight {
    /// The leading run's token: cancelled means the flight is tearing down.
    token: CancellationToken,
    answer: watch::Sender<Option<Value>>,
}

static FLIGHTS: Mutex<BTreeMap<String, Arc<Flight>>> = Mutex::new(BTreeMap::new());

fn flights() -> MutexGuard<'static, BTreeMap<String, Arc<Flight>>> {
    FLIGHTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// How a run's part in the flight ended.
pub enum Joined {
    /// This run led the flight.
    Ran(Value),
    /// Another run led it: its answer, `None` when it ended without one (a panic).
    Followed(Option<Value>),
    /// This run was cancelled while it waited for a cancelled flight to settle.
    Cancelled,
}

/// Takes the flight out of the table however the leader ends; a follower of one that ended with no answer sees
/// the channel close.
struct Lead {
    app_id: String,
    flight: Arc<Flight>,
}

impl Drop for Lead {
    fn drop(&mut self) {
        let mut flights = flights();
        if flights
            .get(&self.app_id)
            .is_some_and(|entry| Arc::ptr_eq(entry, &self.flight))
        {
            flights.remove(&self.app_id);
        }
    }
}

/// Runs `work` as `app_id`'s flight, or follows the live one.
pub async fn joined<F>(app_id: &str, token: &CancellationToken, work: impl FnOnce() -> F) -> Joined
where
    F: Future<Output = Value>,
{
    let lead = loop {
        let (mut answer, tearing_down) = {
            let mut flights = flights();
            match flights.get(app_id) {
                Some(flight) => (flight.answer.subscribe(), flight.token.is_cancelled()),
                None => {
                    let flight = Arc::new(Flight {
                        token: token.clone(),
                        answer: watch::Sender::new(None),
                    });
                    flights.insert(app_id.to_string(), flight.clone());
                    break Lead {
                        app_id: app_id.to_string(),
                        flight,
                    };
                }
            }
        };
        let settled = answer
            .wait_for(Option::is_some)
            .await
            .ok()
            .and_then(|value| value.clone());
        if !tearing_down {
            return Joined::Followed(settled);
        }
        if token.is_cancelled() {
            return Joined::Cancelled;
        }
    };
    let value = work().await;
    let flight = lead.flight.clone();
    // Out of the table before the answer goes out, so a woken waiter never finds this flight again.
    drop(lead);
    flight.answer.send_replace(Some(value.clone()));
    Joined::Ran(value)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    async fn settle() {
        for _ in 0..4 {
            tokio::task::yield_now().await;
        }
    }

    #[tokio::test]
    async fn a_follower_of_a_leader_that_panicked_gets_no_answer_and_runs_nothing() {
        let token = CancellationToken::new();
        let leader = tokio::spawn({
            let token = token.clone();
            async move {
                joined("900010", &token, || async {
                    settle().await;
                    panic!("the leader's work panics")
                })
                .await;
            }
        });
        tokio::task::yield_now().await;
        let followed = joined("900010", &token, || async { json!("ran again") }).await;
        assert!(matches!(followed, Joined::Followed(None)));
        assert!(leader.await.is_err());
        assert!(!flights().contains_key("900010"));
    }

    #[tokio::test]
    async fn a_run_cancelled_while_it_waits_for_a_cancelled_flight_runs_nothing() {
        let old = CancellationToken::new();
        old.cancel();
        let waiter = CancellationToken::new();
        let leader = tokio::spawn({
            let old = old.clone();
            async move {
                joined("900011", &old, || async {
                    settle().await;
                    json!("old")
                })
                .await
            }
        });
        tokio::task::yield_now().await;
        let waiting = joined("900011", &waiter, || async { json!("ran") });
        let cancel = async {
            waiter.cancel();
        };
        let (outcome, ()) = tokio::join!(waiting, cancel);
        assert!(matches!(outcome, Joined::Cancelled));
        assert!(matches!(leader.await, Ok(Joined::Ran(_))));
    }
}
