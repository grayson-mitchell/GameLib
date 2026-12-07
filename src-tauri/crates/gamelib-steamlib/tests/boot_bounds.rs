//! The boot bounds (D-21, T-89-13, Rust shutdown contract rule 4): nothing at boot waits without a limit.
//!
//! - `open` serves the persisted store before any manifest is read,
//! - a reconcile whose second root stalls returns at `RECONCILE_BOUND_MS` with the first root's answers
//!   applied and the entries that needed the second root left as they were,
//! - a cancelled shutdown token stops a stalled reconcile at once,
//! - a reconcile holds a `global()`-style registrant while it runs and none after,
//! - a manifest read that fails skips the whole pass (WR-01): a failed scan says nothing about the disk.
//!
//! The stalled reader is a blocking one, as a real read of a dead mount is: it parks its thread until the
//! test lets it go, and the reconcile abandons it.

mod common;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration as StdDuration;

use common::*;
use gamelib_core::shutdown::Shutdown;
use gamelib_steamlib::groups::AcfSource;
use gamelib_steamlib::owner::{HostPlatform, Owner};
use gamelib_steamlib::reconcile::{
    InstalledAcf, InstalledMap, ReconcileFs, ReconcileInput, ReconcileMode, RECONCILE_BOUND_MS,
};
use gamelib_steampoll::acf_state::{AcfState, PollRoots};
use gamelib_store::json::Json;
use tokio::runtime::Handle;
use tokio::time::{advance, Duration, Instant};

/// Lets a stalled read go when the test ends, however it ends: the runtime waits for blocking threads, so
/// a failed assertion would otherwise leave the test hung on the very read it was checking.
struct ReleaseOnDrop(Arc<ScriptedRoots>);

impl Drop for ReleaseOnDrop {
    fn drop(&mut self) {
        self.0.release.store(true, Ordering::SeqCst);
    }
}

fn roots_with_bottle() -> PollRoots {
    PollRoots {
        steam_root: "/fake/Steam".to_string(),
        bottle_steamapps_root: Some("/fake/bottle/steamapps".to_string()),
        bridge_steamapps_root: None,
    }
}

/// A reader that answers for the native root and stalls (or fails) on one other source.
struct ScriptedRoots {
    /// The source whose read parks its thread until `release` is set.
    stall_on: Option<AcfSource>,
    /// The source whose read fails.
    fail_on: Option<AcfSource>,
    native: InstalledMap,
    started: AtomicBool,
    release: AtomicBool,
    reads: AtomicUsize,
}

impl ScriptedRoots {
    fn new(native_ids: &[&str]) -> Arc<ScriptedRoots> {
        Arc::new(ScriptedRoots {
            stall_on: None,
            fail_on: None,
            native: native_ids
                .iter()
                .map(|id| {
                    (
                        id.to_string(),
                        InstalledAcf {
                            install_path: format!("/fake/native/steamapps/common/G{id}"),
                            size_on_disk: "1048576".to_string(),
                            buildid: Some("100".to_string()),
                        },
                    )
                })
                .collect(),
            started: AtomicBool::new(false),
            release: AtomicBool::new(false),
            reads: AtomicUsize::new(0),
        })
    }

    fn stalling_on(mut self: Arc<Self>, source: AcfSource) -> Arc<Self> {
        Arc::get_mut(&mut self).expect("not shared yet").stall_on = Some(source);
        self
    }

    fn failing_on(mut self: Arc<Self>, source: AcfSource) -> Arc<Self> {
        Arc::get_mut(&mut self).expect("not shared yet").fail_on = Some(source);
        self
    }

    fn read_count(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
}

impl ReconcileFs for ScriptedRoots {
    fn installed(&self, _: &PollRoots, source: AcfSource) -> Result<InstalledMap, String> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        if self.stall_on == Some(source) {
            self.started.store(true, Ordering::SeqCst);
            while !self.release.load(Ordering::SeqCst) {
                std::thread::sleep(StdDuration::from_millis(5));
            }
        }
        if self.fail_on == Some(source) {
            return Err("read: scripted failure".to_string());
        }
        Ok(match source {
            AcfSource::Native => self.native.clone(),
            _ => InstalledMap::new(),
        })
    }
    fn downloading(&self, _: &PollRoots) -> Option<Vec<String>> {
        Some(Vec::new())
    }
    fn breadcrumb_installed(&self, _: &str, _: &str) -> bool {
        false
    }
    fn read_state(&self, _: &PollRoots, _: &str, _: AcfSource) -> AcfState {
        AcfState::Absent
    }
}

/// An owner over three not-installed games on its own shutdown registry.
fn open_three(fx: &Fixture, shutdown: &Shutdown) -> Owner {
    fx.seed(
        &[game("1000"), game("2000"), game("3000")],
        Some(PINNED_NOW_MS),
    );
    fx.open_with_shutdown(Handle::current(), shutdown.clone())
}

fn installed(owner: &Owner, app_id: &str) -> bool {
    owner
        .get(app_id)
        .and_then(|e| e.get("is_installed").cloned())
        == Some(Json::Bool(true))
}

#[test]
fn the_bound_is_ten_seconds() {
    assert_eq!(RECONCILE_BOUND_MS, 10_000);
}

#[tokio::test]
async fn open_serves_the_store_before_any_manifest_is_read() {
    let fx = Fixture::new(HostPlatform::Mac);
    let shutdown = Shutdown::new();
    let owner = open_three(&fx, &shutdown);
    let script = ScriptedRoots::new(&["1000"]);

    // The library is readable at once, from the store alone.
    assert_eq!(owner.len(), 3);
    assert!(owner.get("2000").is_some());
    assert_eq!(
        script.read_count(),
        0,
        "no manifest was read to serve the store"
    );

    // The reconcile that follows is what reads them.
    let reply = owner
        .reconcile_with(
            script.clone(),
            ReconcileInput::new(roots_with_bottle(), ReconcileMode::Focus),
        )
        .await;
    assert!(script.read_count() > 0);
    assert!(reply.complete && !reply.skipped);
    assert!(installed(&owner, "1000"), "the native copy flips it");
    assert!(!installed(&owner, "2000"));
    assert!(owner.flush(StdDuration::from_secs(10)));
}

#[tokio::test(start_paused = true)]
async fn a_stalled_second_root_returns_at_the_bound_with_the_first_root_applied() {
    let fx = Fixture::new(HostPlatform::Mac);
    let shutdown = Shutdown::new();
    let owner = open_three(&fx, &shutdown);
    let script = ScriptedRoots::new(&["1000"]).stalling_on(AcfSource::Bottle);
    let _release = ReleaseOnDrop(script.clone());

    // Paused time does not run on by itself while a blocking read is outstanding (tokio holds the clock
    // back so a slow thread cannot fake a timeout), so the test moves it: one millisecond short of the
    // bound the pass is still waiting, one millisecond past it the pass has returned.
    let running = {
        let (owner, script) = (owner.clone(), script.clone());
        tokio::spawn(async move {
            owner
                .reconcile_with(
                    script,
                    ReconcileInput::new(roots_with_bottle(), ReconcileMode::Focus),
                )
                .await
        })
    };
    let waited = std::time::Instant::now();
    while !script.started.load(Ordering::SeqCst) {
        assert!(
            waited.elapsed() < StdDuration::from_secs(5),
            "the second root was never read"
        );
        tokio::task::yield_now().await;
        std::thread::sleep(StdDuration::from_millis(1));
    }
    let bound = Duration::from_millis(RECONCILE_BOUND_MS);
    advance(bound - Duration::from_millis(1)).await;
    for _ in 0..8 {
        tokio::task::yield_now().await;
    }
    assert!(
        !running.is_finished(),
        "still waiting one millisecond short of the bound"
    );
    let before_deadline = Instant::now();
    advance(Duration::from_millis(2)).await;
    // A bound that did not hold would leave the pass parked on the read: fail rather than hang.
    let waited = std::time::Instant::now();
    while !running.is_finished() {
        assert!(
            waited.elapsed() < StdDuration::from_secs(5),
            "the pass is still parked on the stalled read after the bound"
        );
        tokio::task::yield_now().await;
        std::thread::sleep(StdDuration::from_millis(1));
    }
    let reply = running.await.expect("the pass did not panic");
    assert!(
        Instant::now() - before_deadline <= Duration::from_millis(500),
        "it returned within 500 ms of the bound"
    );
    assert!(!reply.complete, "the pass says it did not finish");
    assert!(!reply.skipped);

    // Root one is applied: the entry the native root answers for is corrected, and the one whose answer
    // would come from the root that stalled is left as it was (not flipped by a map that was never read).
    assert!(installed(&owner, "1000"));
    assert!(!installed(&owner, "2000"));
    assert_eq!(reply.upserts.len(), 1);

    // Let the abandoned read end, so the runtime can shut down.
    script.release.store(true, Ordering::SeqCst);
    assert!(owner.flush(StdDuration::from_secs(10)));
    assert!(owner.wait_mirror_idle(StdDuration::from_secs(5)));
    assert!(
        shutdown.drain(StdDuration::ZERO).is_empty(),
        "nothing is held once the pass is over"
    );
}

#[tokio::test]
async fn a_cancelled_token_stops_a_stalled_reconcile_at_once() {
    let fx = Fixture::new(HostPlatform::Mac);
    let shutdown = Shutdown::new();
    let owner = open_three(&fx, &shutdown);
    let script = ScriptedRoots::new(&["1000"]).stalling_on(AcfSource::Bottle);
    let _release = ReleaseOnDrop(script.clone());

    let running = {
        let (owner, script) = (owner.clone(), script.clone());
        tokio::spawn(async move {
            owner
                .reconcile_with(
                    script,
                    ReconcileInput::new(roots_with_bottle(), ReconcileMode::Focus),
                )
                .await
        })
    };
    // Wait (real time, bounded) until the stalled read is the one the pass is parked on.
    let waited = Instant::now();
    while !script.started.load(Ordering::SeqCst) {
        assert!(
            waited.elapsed() < Duration::from_secs(5),
            "the read never started"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    // The pass is running, so it holds its registrant: the exit would wait for it.
    let held = shutdown.drain(StdDuration::ZERO);
    assert!(
        held.contains(&"steamlib-reconcile"),
        "a running reconcile is registered: {held:?}"
    );
    // `drain` cancelled the token. The pass ends without the bound.
    let reply = tokio::time::timeout(Duration::from_secs(2), running)
        .await
        .expect("the cancelled pass returns promptly")
        .expect("the pass did not panic");
    assert!(!reply.complete);
    assert!(installed(&owner, "1000"), "what it had read is applied");
    assert!(!installed(&owner, "2000"));

    script.release.store(true, Ordering::SeqCst);
    assert!(owner.flush(StdDuration::from_secs(10)));
    assert!(owner.wait_mirror_idle(StdDuration::from_secs(5)));
    assert!(
        !shutdown
            .drain(StdDuration::ZERO)
            .contains(&"steamlib-reconcile"),
        "the registrant is released with the pass"
    );
}

#[tokio::test]
async fn a_failed_read_skips_the_whole_pass() {
    // WR-01: a scan that fails says nothing about what is installed. The native answer is in hand when
    // the bottle read fails, and it must not be applied on its own.
    let fx = Fixture::new(HostPlatform::Mac);
    let shutdown = Shutdown::new();
    let owner = open_three(&fx, &shutdown);
    let rev = owner.rev();
    let script = ScriptedRoots::new(&["1000"]).failing_on(AcfSource::Bottle);
    let reply = owner
        .reconcile_with(
            script,
            ReconcileInput::new(roots_with_bottle(), ReconcileMode::Focus),
        )
        .await;
    assert!(reply.skipped);
    assert!(reply.upserts.is_empty());
    assert!(!installed(&owner, "1000"));
    assert_eq!(owner.rev(), rev, "nothing moved");
    assert!(!owner.is_dirty(), "and nothing is waiting for a write");
}

#[tokio::test]
async fn a_pass_with_nothing_to_diff_reads_nothing() {
    let fx = Fixture::new(HostPlatform::Mac);
    let shutdown = Shutdown::new();
    let owner = open_three(&fx, &shutdown);
    let script = ScriptedRoots::new(&["1000"]);
    // A Refresh that inserted nothing has nothing to reconcile.
    let reply = owner
        .reconcile_with(
            script.clone(),
            ReconcileInput::new(
                roots_with_bottle(),
                ReconcileMode::AfterRefresh {
                    app_ids: Vec::new(),
                },
            ),
        )
        .await;
    assert!(reply.complete && reply.upserts.is_empty());
    assert_eq!(script.read_count(), 0);

    // An AfterRefresh pass diffs only the appIds it was given.
    let reply = owner
        .reconcile_with(
            script.clone(),
            ReconcileInput::new(
                roots_with_bottle(),
                ReconcileMode::AfterRefresh {
                    app_ids: vec!["2000".to_string()],
                },
            ),
        )
        .await;
    assert!(reply.complete);
    assert!(!installed(&owner, "1000"), "1000 was not named");
}

#[tokio::test]
async fn a_focus_pass_with_an_only_list_diffs_only_those_titles() {
    // 89-17: one bridge root is one bottle, so a caller with several per-game bridge bottles scopes each pass to the
    // titles that root holds. A title the list does not name is not decided against a root that cannot hold it.
    let fx = Fixture::new(HostPlatform::Mac);
    let shutdown = Shutdown::new();
    let owner = open_three(&fx, &shutdown);
    let script = ScriptedRoots::new(&["1000"]);

    let mut scoped = ReconcileInput::new(roots_with_bottle(), ReconcileMode::Focus);
    scoped.only = Some(vec!["2000".to_string()]);
    let reply = owner.reconcile_with(script.clone(), scoped).await;
    assert!(reply.complete && !reply.skipped);
    assert!(!installed(&owner, "1000"), "1000 was not named");

    let mut named = ReconcileInput::new(roots_with_bottle(), ReconcileMode::Focus);
    named.only = Some(vec!["1000".to_string()]);
    let reply = owner.reconcile_with(script.clone(), named).await;
    assert!(reply.complete);
    assert!(
        installed(&owner, "1000"),
        "1000 was named and its manifest is there"
    );

    // No list is the whole library, as before.
    let fresh = open_three(&fx, &Shutdown::new());
    let reply = fresh
        .reconcile_with(
            script,
            ReconcileInput::new(roots_with_bottle(), ReconcileMode::Focus),
        )
        .await;
    assert!(reply.complete);
    assert!(installed(&fresh, "1000"));
}
