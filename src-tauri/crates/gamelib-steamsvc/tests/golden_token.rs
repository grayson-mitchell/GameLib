//! Replays `golden/token` (90-01, recorded from the TypeScript `SidecarKeyringTokenStore` read through
//! `readTokenOutcome`) against [`CachedToken`] over the scripted source (90-02).
//!
//! A step's `input` is the operation the TypeScript oracle ran (`read`, `readConcurrent`, `write`, `clear`,
//! `invalidate`, `readInvalidateRelease`, each with an optional `afterMs`), so this test drives the same
//! operations and types none of what the TypeScript recorded. What it compares is the step's `result` and the
//! keyring calls: the scripted source asserts each call (op, slot, written value) and its `atMs` against the next
//! recorded one under paused tokio time, and a call the recording does not hold, or one that is missing, fails
//! the case naming the op.
//!
//! The recorded reply of a `deferred` keyring call is the reply, not the hold: the oracle held it until the case
//! released it so a read stayed in flight. A [`GatedSource`] does the same here (the call is recorded when it is
//! issued, the answer is held), for `readConcurrent` and `readInvalidateRelease`, so the in-flight dedupe and the
//! epoch are exercised rather than skipped by a source that answers in the same poll.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use gamelib_steamsvc::ports::{Clock, PortFuture, TokenFailure, TokenSource};
use gamelib_steamsvc::token::{failure_word, CachedToken, TokenOutcome};
use serde_json::{json, Value};
use tokio::sync::oneshot;

/// The wall clock of a case: the recorded base plus the paused tokio time since the case began.
struct PausedClock {
    start: tokio::time::Instant,
}

impl Clock for PausedClock {
    fn now_ms(&self) -> u64 {
        BASE_MS + self.start.elapsed().as_millis() as u64
    }
}

/// The scripted source, with a gate that can hold the next read's answer and a call counter.
struct GatedSource {
    inner: Arc<ScriptedTokenSource>,
    gate: Mutex<Option<oneshot::Receiver<()>>>,
    calls: AtomicUsize,
}

impl GatedSource {
    fn arm(&self, gate: oneshot::Receiver<()>) {
        *self.gate.lock().unwrap() = Some(gate);
    }
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl TokenSource for GatedSource {
    fn read(&self, trigger: String) -> PortFuture<'_, Result<Option<String>, TokenFailure>> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let answer = self.inner.read(trigger).await;
            let gate = self.gate.lock().unwrap().take();
            if let Some(gate) = gate {
                let _ = gate.await;
            }
            answer
        })
    }
    fn write(&self, token: String) -> PortFuture<'_, Result<(), TokenFailure>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.write(token)
    }
    fn clear(&self) -> PortFuture<'_, Result<(), TokenFailure>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.clear()
    }
}

/// The oracle's JSON rendering of a `TokenReadOutcome`.
fn outcome_json(outcome: &TokenOutcome) -> Value {
    match outcome {
        TokenOutcome::Present(token) => json!({ "status": "present", "token": token }),
        TokenOutcome::Absent => json!({ "status": "absent" }),
        TokenOutcome::Unreadable(reason) => {
            json!({ "status": "unreadable", "reason": failure_word(*reason) })
        }
    }
}

/// Lets every spawned task run to its next await point.
async fn settle() {
    for _ in 0..4 {
        tokio::task::yield_now().await;
    }
}

struct Rig {
    cached: Arc<CachedToken>,
    source: Arc<GatedSource>,
    scripted: Arc<ScriptedTokenSource>,
    start: tokio::time::Instant,
}

fn rig(case: &Case) -> Rig {
    let start = tokio::time::Instant::now();
    let scripted = Arc::new(ScriptedTokenSource::for_case(case, start));
    let source = Arc::new(GatedSource {
        inner: Arc::clone(&scripted),
        gate: Mutex::new(None),
        calls: AtomicUsize::new(0),
    });
    let cached = Arc::new(CachedToken::new(
        source.clone(),
        Arc::new(PausedClock { start }),
    ));
    Rig {
        cached,
        source,
        scripted,
        start,
    }
}

/// Runs one recorded step's operation and returns the result in the oracle's shape.
async fn run_step(rig: &Rig, step: &Step) -> Result<Value, String> {
    let input = step.input();
    if let Some(after) = input["afterMs"].as_u64() {
        tokio::time::advance(Duration::from_millis(after)).await;
    }
    let spawn_read = || {
        let cached = Arc::clone(&rig.cached);
        tokio::spawn(async move { cached.read("golden").await })
    };
    match input["op"].as_str().unwrap_or_default() {
        "read" => Ok(outcome_json(&rig.cached.read("golden").await)),
        "readConcurrent" => {
            let n = input["n"].as_u64().ok_or("readConcurrent without n")?;
            let (release, gate) = oneshot::channel();
            rig.source.arm(gate);
            let readers: Vec<_> = (0..n).map(|_| spawn_read()).collect();
            settle().await;
            let _ = release.send(());
            let mut results = Vec::new();
            for reader in readers {
                results.push(outcome_json(&reader.await.map_err(|e| e.to_string())?));
            }
            Ok(Value::Array(results))
        }
        "write" => {
            let token = input["token"].as_str().ok_or("write without a token")?;
            // The recording has no return value for a write; `token_source.rs` asserts what it answers.
            let _ = rig.cached.write(token).await;
            Ok(Value::Null)
        }
        "clear" => {
            // The recording has no return value for a clear; `token_source.rs` asserts what it answers.
            let _ = rig.cached.clear().await;
            Ok(Value::Null)
        }
        "invalidate" => {
            rig.cached.invalidate();
            Ok(Value::Null)
        }
        "readInvalidateRelease" => {
            let (release, gate) = oneshot::channel();
            rig.source.arm(gate);
            let first = spawn_read();
            settle().await;
            rig.cached.invalidate();
            let again = input["readAgain"].as_bool().unwrap_or(false);
            let second = again.then(spawn_read);
            settle().await;
            let _ = release.send(());
            let first = outcome_json(&first.await.map_err(|e| e.to_string())?);
            match second {
                Some(second) => Ok(json!({
                    "first": first,
                    "second": outcome_json(&second.await.map_err(|e| e.to_string())?)
                })),
                None => Ok(first),
            }
        }
        other => Err(format!("an op the oracle never recorded: {other}")),
    }
}

/// Replays one case, returning every way it differed from the recording.
async fn replay(case: &Case) -> Vec<String> {
    let rig = rig(case);
    let mut problems = Vec::new();
    for (index, step) in case.steps().iter().enumerate() {
        let calls_before = rig.source.calls();
        let result = match run_step(&rig, step).await {
            Ok(result) => result,
            Err(e) => {
                problems.push(format!("{} step {index}: {e}", case.id));
                continue;
            }
        };
        if &result != step.result() {
            problems.push(format!(
                "{} step {index} ({}): the outcome was {result}, the recording says {}",
                case.id,
                step.op(),
                step.result()
            ));
        }
        let made = rig.source.calls() - calls_before;
        if made != step.keyring().len() {
            problems.push(format!(
                "{} step {index} ({}): the Rust made {made} keyring calls, the recording says {}",
                case.id,
                step.op(),
                step.keyring().len()
            ));
        }
        let at = rig.start.elapsed().as_millis() as u64;
        if at != step.at_ms() {
            problems.push(format!(
                "{} step {index}: the case clock is at {at} ms, the recording says {}",
                case.id,
                step.at_ms()
            ));
        }
    }
    if let Err(left) = rig.scripted.finish() {
        problems.extend(left.into_iter().map(|p| format!("{}: {p}", case.id)));
    }
    problems
}

#[tokio::test(start_paused = true)]
async fn the_token_cache_issues_the_keyring_calls_the_typescript_store_issued() {
    let (cases, manifest) = load_family("token").expect("golden/token loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "token");
        problems.extend(replay(case).await);
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(compared, manifest.count, "every manifest case ran");
    report(&format!(
        "golden token: compared {compared} floor {}",
        manifest.floor
    ));
}
