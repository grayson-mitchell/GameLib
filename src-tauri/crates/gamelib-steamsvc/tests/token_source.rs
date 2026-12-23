//! Call-count tests of [`CachedToken`] over a counting fake source (90-07, D-10): the number of source calls is
//! the number of Keychain prompts a person can see, so every behaviour here is asserted as a count. The golden
//! (`golden_token.rs`) pins the same behaviours against what the TypeScript store recorded; these pin the
//! boundaries (the exact edge of the memo, the late reply of a superseded read, the order of invalidate and
//! source call) on a source the test controls.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use gamelib_steamsvc::ports::{Clock, PortFuture, TokenFailure, TokenSource};
use gamelib_steamsvc::token::{CachedToken, TokenOutcome, FAILURE_MEMO_MS};
use tokio::sync::oneshot;

const TOKEN: &str = "fake-refresh-token-0001";
const OTHER: &str = "fake-refresh-token-0002";

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

struct TestClock(AtomicU64);

impl TestClock {
    fn advance(&self, ms: u64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for TestClock {
    fn now_ms(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// A source that counts calls, answers a script (then the default token), and can hold the next read's or
/// write's or clear's answer.
struct CountingSource {
    reads: AtomicUsize,
    writes: AtomicUsize,
    clears: AtomicUsize,
    script: Mutex<VecDeque<Result<Option<String>, TokenFailure>>>,
    write_result: Mutex<Result<(), TokenFailure>>,
    clear_result: Mutex<Result<(), TokenFailure>>,
    read_gate: Mutex<Option<oneshot::Receiver<()>>>,
    write_gate: Mutex<Option<oneshot::Receiver<()>>>,
    clear_gate: Mutex<Option<oneshot::Receiver<()>>>,
}

impl CountingSource {
    fn new(script: Vec<Result<Option<String>, TokenFailure>>) -> Arc<CountingSource> {
        Arc::new(CountingSource {
            reads: AtomicUsize::new(0),
            writes: AtomicUsize::new(0),
            clears: AtomicUsize::new(0),
            script: Mutex::new(script.into()),
            write_result: Mutex::new(Ok(())),
            clear_result: Mutex::new(Ok(())),
            read_gate: Mutex::new(None),
            write_gate: Mutex::new(None),
            clear_gate: Mutex::new(None),
        })
    }
    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
    fn hold_next_read(&self) -> oneshot::Sender<()> {
        let (release, gate) = oneshot::channel();
        *locked(&self.read_gate) = Some(gate);
        release
    }
    fn hold_next_write(&self) -> oneshot::Sender<()> {
        let (release, gate) = oneshot::channel();
        *locked(&self.write_gate) = Some(gate);
        release
    }
    fn hold_next_clear(&self) -> oneshot::Sender<()> {
        let (release, gate) = oneshot::channel();
        *locked(&self.clear_gate) = Some(gate);
        release
    }
}

impl TokenSource for CountingSource {
    fn read(&self, _trigger: String) -> PortFuture<'_, Result<Option<String>, TokenFailure>> {
        Box::pin(async move {
            self.reads.fetch_add(1, Ordering::SeqCst);
            let answer = locked(&self.script)
                .pop_front()
                .unwrap_or(Ok(Some(TOKEN.to_string())));
            let gate = locked(&self.read_gate).take();
            if let Some(gate) = gate {
                let _ = gate.await;
            }
            answer
        })
    }
    fn write(&self, _token: String) -> PortFuture<'_, Result<(), TokenFailure>> {
        Box::pin(async move {
            self.writes.fetch_add(1, Ordering::SeqCst);
            let gate = locked(&self.write_gate).take();
            if let Some(gate) = gate {
                let _ = gate.await;
            }
            *locked(&self.write_result)
        })
    }
    fn clear(&self) -> PortFuture<'_, Result<(), TokenFailure>> {
        Box::pin(async move {
            self.clears.fetch_add(1, Ordering::SeqCst);
            let gate = locked(&self.clear_gate).take();
            if let Some(gate) = gate {
                let _ = gate.await;
            }
            *locked(&self.clear_result)
        })
    }
}

struct Rig {
    cached: Arc<CachedToken>,
    source: Arc<CountingSource>,
    clock: Arc<TestClock>,
}

fn rig(script: Vec<Result<Option<String>, TokenFailure>>) -> Rig {
    let source = CountingSource::new(script);
    let clock = Arc::new(TestClock(AtomicU64::new(1_000_000)));
    let cached = Arc::new(CachedToken::new(source.clone(), clock.clone()));
    Rig {
        cached,
        source,
        clock,
    }
}

fn spawn_read(cached: &Arc<CachedToken>) -> tokio::task::JoinHandle<TokenOutcome> {
    let cached = Arc::clone(cached);
    tokio::spawn(async move { cached.read("test").await })
}

/// Lets every spawned task run to its next await point.
async fn settle() {
    for _ in 0..4 {
        tokio::task::yield_now().await;
    }
}

fn present() -> TokenOutcome {
    TokenOutcome::Present(TOKEN.to_string())
}

#[tokio::test]
async fn five_concurrent_readers_are_one_source_read() {
    let rig = rig(vec![]);
    let release = rig.source.hold_next_read();
    let readers: Vec<_> = (0..5).map(|_| spawn_read(&rig.cached)).collect();
    settle().await;
    assert_eq!(rig.source.reads(), 1, "joined while the read is in flight");
    let _ = release.send(());
    for reader in readers {
        assert_eq!(reader.await.unwrap(), present());
    }
    assert_eq!(rig.source.reads(), 1);
}

#[tokio::test]
async fn a_success_is_cached_for_the_life_of_the_process() {
    let rig = rig(vec![]);
    assert_eq!(rig.cached.read("test").await, present());
    rig.clock.advance(10 * 60 * 1000);
    assert_eq!(rig.cached.read("test").await, present());
    assert_eq!(rig.source.reads(), 1);
}

#[tokio::test]
async fn a_confirmed_empty_slot_is_cached_too() {
    let rig = rig(vec![Ok(None)]);
    assert_eq!(rig.cached.read("test").await, TokenOutcome::Absent);
    assert_eq!(rig.cached.read("test").await, TokenOutcome::Absent);
    assert_eq!(rig.source.reads(), 1);
}

#[tokio::test]
async fn a_failure_is_memoised_until_one_ms_before_the_window_ends() {
    let rig = rig(vec![Err(TokenFailure::Timeout)]);
    assert_eq!(
        rig.cached.read("test").await,
        TokenOutcome::Unreadable(TokenFailure::Timeout)
    );
    rig.clock.advance(FAILURE_MEMO_MS - 1);
    assert_eq!(
        rig.cached.read("test").await,
        TokenOutcome::Unreadable(TokenFailure::Timeout),
        "still memoised at +119 999 ms"
    );
    assert_eq!(rig.source.reads(), 1);
}

#[tokio::test]
async fn the_source_is_asked_again_at_the_exact_end_of_the_window() {
    let rig = rig(vec![Err(TokenFailure::Timeout)]);
    let _ = rig.cached.read("test").await;
    rig.clock.advance(FAILURE_MEMO_MS);
    assert_eq!(rig.cached.read("test").await, present());
    assert_eq!(rig.source.reads(), 2, "at +120 000 ms the memo is over");
    // The recovered read is cached and the memo is gone.
    rig.clock.advance(60_000);
    assert_eq!(rig.cached.read("test").await, present());
    assert_eq!(rig.source.reads(), 2);
}

#[tokio::test]
async fn a_memo_hit_answers_with_the_reason_of_the_failure_that_armed_it() {
    let rig = rig(vec![Err(TokenFailure::Unavailable)]);
    let _ = rig.cached.read("test").await;
    rig.clock.advance(1_000);
    assert_eq!(
        rig.cached.read("test").await,
        TokenOutcome::Unreadable(TokenFailure::Unavailable)
    );
    assert_eq!(rig.source.reads(), 1);
}

#[tokio::test]
async fn an_invalidate_during_an_in_flight_read_means_the_late_reply_is_not_cached() {
    let rig = rig(vec![]);
    let release = rig.source.hold_next_read();
    let first = spawn_read(&rig.cached);
    settle().await;
    rig.cached.invalidate();
    let _ = release.send(());
    assert_eq!(
        first.await.unwrap(),
        present(),
        "the caller that began it still gets its answer"
    );
    assert_eq!(rig.cached.read("test").await, present());
    assert_eq!(rig.source.reads(), 2, "the late reply wrote nothing");
}

#[tokio::test]
async fn a_late_failure_after_an_invalidate_arms_no_memo() {
    let rig = rig(vec![Err(TokenFailure::Timeout)]);
    let release = rig.source.hold_next_read();
    let first = spawn_read(&rig.cached);
    settle().await;
    rig.cached.invalidate();
    let _ = release.send(());
    assert_eq!(
        first.await.unwrap(),
        TokenOutcome::Unreadable(TokenFailure::Timeout)
    );
    assert_eq!(rig.cached.read("test").await, present());
    assert_eq!(rig.source.reads(), 2, "no memo stopped the second read");
}

#[tokio::test]
async fn a_read_begun_after_an_invalidate_does_not_join_the_older_one() {
    let rig = rig(vec![Ok(Some(OTHER.to_string()))]);
    let release = rig.source.hold_next_read();
    let first = spawn_read(&rig.cached);
    settle().await;
    rig.cached.invalidate();
    let second = spawn_read(&rig.cached);
    settle().await;
    assert_eq!(rig.source.reads(), 2, "the second read issued its own call");
    let _ = release.send(());
    assert_eq!(
        first.await.unwrap(),
        TokenOutcome::Present(OTHER.to_string())
    );
    assert_eq!(second.await.unwrap(), present());
    // The second read ran under the current epoch, so it is what is cached.
    assert_eq!(rig.cached.read("test").await, present());
    assert_eq!(rig.source.reads(), 2);
}

#[tokio::test]
async fn a_read_whose_first_caller_was_cancelled_is_driven_by_the_next_reader() {
    let rig = rig(vec![]);
    let release = rig.source.hold_next_read();
    let first = spawn_read(&rig.cached);
    settle().await;
    first.abort();
    let _ = first.await;
    let second = spawn_read(&rig.cached);
    settle().await;
    let _ = release.send(());
    assert_eq!(second.await.unwrap(), present());
    assert_eq!(
        rig.source.reads(),
        1,
        "joined the stored read, did not start another"
    );
}

#[tokio::test]
async fn write_then_read_makes_no_source_read() {
    let rig = rig(vec![]);
    assert_eq!(
        rig.cached.write(OTHER).await,
        Ok(()),
        "the source confirmed it"
    );
    assert_eq!(rig.source.writes.load(Ordering::SeqCst), 1);
    assert_eq!(
        rig.cached.read("test").await,
        TokenOutcome::Present(OTHER.to_string())
    );
    assert_eq!(rig.source.reads(), 0);
}

#[tokio::test]
async fn a_write_drops_the_failure_memo() {
    let rig = rig(vec![Err(TokenFailure::Timeout)]);
    let _ = rig.cached.read("test").await;
    assert_eq!(rig.cached.write(TOKEN).await, Ok(()));
    assert_eq!(rig.cached.read("test").await, present());
    assert_eq!(rig.source.reads(), 1);
}

#[tokio::test]
async fn a_failed_write_leaves_the_slot_invalidated_not_guessed() {
    let rig = rig(vec![]);
    let _ = rig.cached.read("test").await;
    *locked(&rig.source.write_result) = Err(TokenFailure::Unavailable);
    assert_eq!(
        rig.cached.write(OTHER).await,
        Err(TokenFailure::Unavailable),
        "the source's own failure reaches the caller"
    );
    assert_eq!(rig.cached.read("test").await, present());
    assert_eq!(rig.source.reads(), 2, "the cache was dropped, not replaced");
}

#[tokio::test]
async fn clear_then_read_is_served_empty_without_a_source_read() {
    let rig = rig(vec![]);
    let _ = rig.cached.read("test").await;
    assert_eq!(rig.cached.clear().await, Ok(()), "the source confirmed it");
    assert_eq!(rig.source.clears.load(Ordering::SeqCst), 1);
    assert_eq!(rig.cached.read("test").await, TokenOutcome::Absent);
    assert_eq!(
        rig.source.reads(),
        1,
        "only the first read reached the source"
    );
}

#[tokio::test]
async fn a_failed_clear_leaves_the_slot_invalidated_so_the_next_read_asks() {
    let rig = rig(vec![]);
    let _ = rig.cached.read("test").await;
    *locked(&rig.source.clear_result) = Err(TokenFailure::Unavailable);
    assert_eq!(
        rig.cached.clear().await,
        Err(TokenFailure::Unavailable),
        "the source's own failure reaches the caller"
    );
    assert_eq!(rig.cached.read("test").await, present());
    assert_eq!(rig.source.reads(), 2);
}

#[tokio::test]
async fn a_write_invalidates_before_the_source_call_not_after() {
    let rig = rig(vec![]);
    let _ = rig.cached.read("test").await;
    let release = rig.source.hold_next_write();
    let cached = Arc::clone(&rig.cached);
    let write = tokio::spawn(async move { cached.write(OTHER).await });
    settle().await;
    assert_eq!(
        rig.source.writes.load(Ordering::SeqCst),
        1,
        "the write is in flight"
    );
    // A reader arriving while the write is in flight must not be handed the token being replaced.
    assert_eq!(rig.cached.read("test").await, present());
    assert_eq!(rig.source.reads(), 2, "the stale cache was already gone");
    let _ = release.send(());
    assert_eq!(write.await.unwrap(), Ok(()));
}

#[tokio::test]
async fn a_read_that_raced_a_write_never_replaces_the_written_token() {
    let rig = rig(vec![]);
    let release_write = rig.source.hold_next_write();
    let cached = Arc::clone(&rig.cached);
    let write = tokio::spawn(async move { cached.write(OTHER).await });
    settle().await;
    // Begun while the write is in flight, so the source answers it with the token being replaced.
    let release_read = rig.source.hold_next_read();
    let reader = spawn_read(&rig.cached);
    settle().await;
    assert_eq!(rig.source.reads(), 1, "the read is in flight");

    let _ = release_write.send(());
    assert_eq!(write.await.unwrap(), Ok(()));
    let _ = release_read.send(());
    assert_eq!(reader.await.unwrap(), present(), "its own caller");

    assert_eq!(
        rig.cached.read("test").await,
        TokenOutcome::Present(OTHER.to_string())
    );
    assert_eq!(rig.source.reads(), 1, "no further source read");
}

#[tokio::test]
async fn a_read_that_raced_a_clear_never_brings_the_token_back() {
    let rig = rig(vec![]);
    let release_clear = rig.source.hold_next_clear();
    let cached = Arc::clone(&rig.cached);
    let clear = tokio::spawn(async move { cached.clear().await });
    settle().await;
    let release_read = rig.source.hold_next_read();
    let reader = spawn_read(&rig.cached);
    settle().await;
    assert_eq!(rig.source.reads(), 1, "the read is in flight");

    let _ = release_clear.send(());
    assert_eq!(clear.await.unwrap(), Ok(()));
    let _ = release_read.send(());
    assert_eq!(reader.await.unwrap(), present(), "its own caller");

    assert_eq!(rig.cached.read("test").await, TokenOutcome::Absent);
    assert_eq!(rig.source.reads(), 1, "no further source read");
}

#[tokio::test]
async fn what_was_seen_during_a_write_that_failed_is_not_kept() {
    let rig = rig(vec![]);
    *locked(&rig.source.write_result) = Err(TokenFailure::Unavailable);
    let release_write = rig.source.hold_next_write();
    let cached = Arc::clone(&rig.cached);
    let write = tokio::spawn(async move { cached.write(OTHER).await });
    settle().await;
    assert_eq!(rig.cached.read("test").await, present());
    assert_eq!(rig.source.reads(), 1, "begun and landed during the write");

    let _ = release_write.send(());
    assert_eq!(write.await.unwrap(), Err(TokenFailure::Unavailable));

    assert_eq!(rig.cached.read("test").await, present());
    assert_eq!(rig.source.reads(), 2, "the source is asked again");
}

#[tokio::test]
async fn no_outcome_renders_the_token() {
    let rig = rig(vec![]);
    let outcome = rig.cached.read("test").await;
    assert_eq!(outcome, present());
    for rendered in [
        format!("{outcome:?}"),
        format!("{:?}", TokenOutcome::Unreadable(TokenFailure::Timeout)),
        format!("{:?}", TokenOutcome::Absent),
    ] {
        assert!(!rendered.contains("fake-refresh"), "{rendered}");
    }
}
