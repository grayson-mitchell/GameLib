//! The mirror protocol (Phase 89 plan 12, D-01, D-02): frames are queued in `rev` order under the owner
//! lock, written by one thread off it, bounded, and collapse to one full frame on overflow.
//!
//! The stalled host is a real blocking `send_frame`, as a pipe whose reader has stopped is. It parks the
//! writer thread until the test lets it go (or two seconds pass), and every test that stalls it releases
//! it on the way out, however it ends, so a failed assertion cannot hang the runtime's shutdown.

mod common;

use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use common::*;
use gamelib_core::shutdown::Shutdown;
use gamelib_steamlib::groups::{AcfSource, InstallFields};
use gamelib_steamlib::mirror::{MirrorFrame, MIRROR_QUEUE_CAP};
use gamelib_steamlib::owner::{HostPlatform, KnownFixReport, Owner, OwnerHost};
use gamelib_steamlib::persist::PersistClass;
use gamelib_steamlib::refresh::RefreshInput;
use gamelib_steamlib::session::{BridgeFailedOp, NativeOp};
use gamelib_steamlib::updates::{PicsInput, UpdateKind, UpdateObservation};
use gamelib_steampoll::acf_state::AcfUpdateFields;
use gamelib_steampoll::host::Notification;
use serde_json::{json, Value};
use tokio::runtime::Handle;

/// A host whose `send_frame` can be made to block, and which keeps every frame it was given.
struct GateHost {
    frames: Mutex<Vec<Value>>,
    /// While `true`, `send_frame` parks (for at most `max_park`).
    closed: Mutex<bool>,
    opened: Condvar,
    /// How many `send_frame` calls have begun (so a test can wait for the writer to be parked).
    entered: Mutex<usize>,
    entered_cv: Condvar,
    max_park: Duration,
}

impl GateHost {
    fn open() -> Arc<GateHost> {
        GateHost::build(false, Duration::from_secs(2))
    }

    /// Blocks every `send_frame` until `release`, or for `max_park`.
    fn stalled(max_park: Duration) -> Arc<GateHost> {
        GateHost::build(true, max_park)
    }

    fn build(closed: bool, max_park: Duration) -> Arc<GateHost> {
        Arc::new(GateHost {
            frames: Mutex::new(Vec::new()),
            closed: Mutex::new(closed),
            opened: Condvar::new(),
            entered: Mutex::new(0),
            entered_cv: Condvar::new(),
            max_park,
        })
    }

    fn release(&self) {
        *self.closed.lock().unwrap() = false;
        self.opened.notify_all();
    }

    fn wait_entered(&self, n: usize) {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut entered = self.entered.lock().unwrap();
        while *entered < n {
            let left = deadline
                .checked_duration_since(Instant::now())
                .expect("the writer never reached send_frame");
            entered = self.entered_cv.wait_timeout(entered, left).unwrap().0;
        }
    }

    fn frames(&self) -> Vec<Value> {
        self.frames.lock().unwrap().clone()
    }
}

impl OwnerHost for GateHost {
    fn emit_frontend(&self, _channel: &str, _args: Vec<Value>) {}
    fn notify(&self, _n: Notification) {}
    fn send_frame(&self, channel: &str, args: Vec<Value>) {
        if channel != "steamLibraryChanged" {
            return;
        }
        *self.entered.lock().unwrap() += 1;
        self.entered_cv.notify_all();
        let deadline = Instant::now() + self.max_park;
        let mut closed = self.closed.lock().unwrap();
        while *closed {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            closed = self.opened.wait_timeout(closed, left).unwrap().0;
        }
        drop(closed);
        self.frames.lock().unwrap().extend(args);
    }
    fn report_known_fix(&self, _report: KnownFixReport) {}
    fn host_platform(&self) -> HostPlatform {
        HostPlatform::Mac
    }
    fn log(&self, _line: &str) {}
}

/// Lets a stalled writer go when the test ends, however it ends.
struct ReleaseOnDrop(Arc<GateHost>);

impl Drop for ReleaseOnDrop {
    fn drop(&mut self) {
        self.0.release();
    }
}

fn fields(path: &str) -> InstallFields {
    InstallFields {
        install_path: path.to_string(),
        size_on_disk: "1024".to_string(),
        buildid: Some("100".to_string()),
        source: AcfSource::Native,
    }
}

fn open_gated(host: Arc<GateHost>, ids: &[&str]) -> (Fixture, Owner) {
    let fx = Fixture::new(HostPlatform::Mac);
    let library: Vec<_> = ids.iter().map(|id| game(id)).collect();
    fx.seed(&library, None);
    let owner = fx.open_with_host_and_shutdown(Handle::current(), Shutdown::new(), host);
    (fx, owner)
}

fn rev_of(frame: &Value) -> u64 {
    frame["rev"].as_u64().expect("a frame carries a rev")
}

#[tokio::test(flavor = "multi_thread")]
async fn frames_arrive_in_rev_order() {
    let host = GateHost::open();
    let (_fx, owner) = open_gated(host.clone(), &["1", "2", "3"]);
    let start = owner.rev();
    for round in 0..20 {
        for id in ["1", "2", "3"] {
            owner.install_set(id, &fields(&format!("/g/{id}/{round}")), PersistClass::Skip);
        }
    }
    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    let revs: Vec<u64> = host.frames().iter().map(rev_of).collect();
    assert_eq!(revs, (start + 1..=start + 60).collect::<Vec<_>>());
    assert!(host.frames().iter().all(|f| f["full"] == json!(false)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refresh_is_one_frame() {
    let host = GateHost::open();
    let (_fx, owner) = open_gated(host.clone(), &["1", "2"]);
    let reply = owner.apply_refresh(RefreshInput {
        entries: vec![game("2"), game("3"), game("4")],
        synced_at_ms: PINNED_NOW_MS,
    });
    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    let frames = host.frames();
    assert_eq!(frames.len(), 1, "a Refresh is one frame");
    let frame = &frames[0];
    assert_eq!(rev_of(frame), reply.rev);
    assert_eq!(frame["full"], json!(false));
    assert_eq!(frame["upserts"].as_array().unwrap().len(), 3);
    let ids: Vec<&str> = frame["upserts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["app_name"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["2", "3", "4"], "result order");
    assert_eq!(frame["removed"], json!(["1"]));
    assert_eq!(frame["syncedAt"], json!(PINNED_NOW_MS));
}

#[tokio::test(flavor = "multi_thread")]
async fn replacing_the_library_is_one_full_frame() {
    let host = GateHost::open();
    let (_fx, owner) = open_gated(host.clone(), &["1"]);
    let reply = owner.replace_entries(vec![game("7"), game("8")], PersistClass::Skip);
    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    let frames = host.frames();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0]["full"], json!(true));
    assert_eq!(rev_of(&frames[0]), reply.rev);
    assert_eq!(frames[0]["upserts"].as_array().unwrap().len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn session_and_update_ops_put_their_changes_in_the_frame() {
    let host = GateHost::open();
    let (_fx, owner) = open_gated(host.clone(), &["1"]);

    let begun = owner.session_native("1", 1, NativeOp::Begin);
    let failed = owner.bridge_failed("1", BridgeFailedOp::Mark);
    let candidate: AcfUpdateFields = serde_json::from_value(json!({
        "steamappsDir": "/fake/steamapps",
        "buildid": "100",
        "targetBuildId": "100",
        "stateFlags": 4,
        "bytesToDownload": 0,
        "bytesDownloaded": 0,
        "scheduledAutoUpdate": 0,
        "betaKey": null,
    }))
    .expect("candidate fields");
    let observed = owner.update_observe(&UpdateObservation {
        app_id: "1".to_string(),
        kind: UpdateKind::Registered,
        candidate: Some(candidate),
        pics: PicsInput::NotAsked,
        steam_not_running: false,
        force: false,
        now_ms: PINNED_NOW_MS,
    });
    let invalidated = owner.update_invalidate("1");
    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));

    let frames = host.frames();
    assert_eq!(frames.len(), 4, "each of the four ops moved the rev once");
    // The native flag moved the rev and nothing a mirror holds.
    assert_eq!(rev_of(&frames[0]), begun.rev);
    assert!(frames[0].get("bridgeFailed").is_none() && frames[0].get("updates").is_none());
    assert_eq!(frames[0]["upserts"], json!([]));
    // The bridge-failed set travels whole.
    assert_eq!(rev_of(&frames[1]), failed.rev);
    assert_eq!(frames[1]["bridgeFailed"], json!(["1"]));
    // An update state travels as { appId, state }; an invalidation as a null state.
    assert_eq!(rev_of(&frames[2]), observed.rev);
    assert_eq!(frames[2]["updates"][0]["appId"], json!("1"));
    assert_eq!(frames[2]["updates"][0]["state"]["appId"], json!("1"));
    assert_eq!(rev_of(&frames[3]), invalidated.rev);
    assert_eq!(
        frames[3]["updates"],
        json!([{ "appId": "1", "state": null }])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn the_snapshot_answers_the_rev_the_games_and_what_rides_with_them() {
    let host = GateHost::open();
    let (_fx, owner) = open_gated(host.clone(), &["1", "2"]);
    owner.apply_refresh(RefreshInput {
        entries: vec![game("1"), game("2")],
        synced_at_ms: PINNED_NOW_MS,
    });
    owner.bridge_failed("2", BridgeFailedOp::Mark);
    let snap = owner.snapshot();
    assert_eq!(snap.rev, owner.rev());
    assert_eq!(snap.games.len(), 2);
    assert_eq!(snap.synced_at, Some(PINNED_NOW_MS));
    assert_eq!(snap.bridge_failed, ["2"]);
    let wire = snap.to_value();
    assert_eq!(wire["rev"], json!(snap.rev));
    assert_eq!(wire["games"].as_array().unwrap().len(), 2);
    assert_eq!(wire["syncedAt"], json!(PINNED_NOW_MS));
    assert_eq!(wire["bridgeFailed"], json!(["2"]));
    assert_eq!(wire["updates"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn resend_full_queues_one_full_frame_at_the_current_rev() {
    let host = GateHost::open();
    let (_fx, owner) = open_gated(host.clone(), &["1", "2"]);
    owner.bridge_failed("1", BridgeFailedOp::Mark);
    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    let before = host.frames().len();
    owner.resend_full();
    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    let frames = host.frames();
    assert_eq!(frames.len(), before + 1);
    let full = frames.last().unwrap();
    assert_eq!(full["full"], json!(true));
    assert_eq!(rev_of(full), owner.rev());
    assert_eq!(full["upserts"].as_array().unwrap().len(), 2);
    assert_eq!(full["bridgeFailed"], json!(["1"]));
    assert_eq!(full["removed"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_blocked_host_does_not_block_an_op_on_another_thread() {
    let host = GateHost::stalled(Duration::from_secs(2));
    let _release = ReleaseOnDrop(host.clone());
    let (_fx, owner) = open_gated(host.clone(), &["1"]);
    // The first op parks the writer inside `send_frame` for two seconds.
    owner.install_set("1", &fields("/g/1/a"), PersistClass::Skip);
    host.wait_entered(1);

    let other = owner.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let t = Instant::now();
        other.install_set("1", &fields("/g/1/b"), PersistClass::Skip);
        let _ = tx.send(t.elapsed());
    });
    // The plan's bound is 50 ms for a call that takes microseconds; the margin is for a loaded machine.
    // What it proves is that the op did not wait out the two-second stall.
    let took = rx
        .recv_timeout(Duration::from_secs(1))
        .expect("the op was blocked behind the writer's stalled send");
    assert!(took < Duration::from_millis(250), "the op took {took:?}");

    host.release();
    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    assert_eq!(host.frames().len(), 2, "both frames arrived once released");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hundred_ops_against_a_stalled_host_leave_one_full_frame_and_a_bounded_queue() {
    let host = GateHost::stalled(Duration::from_secs(30));
    let _release = ReleaseOnDrop(host.clone());
    let ids: Vec<String> = (1..=5).map(|n| n.to_string()).collect();
    let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let (_fx, owner) = open_gated(host.clone(), &id_refs);
    let start = owner.rev();

    // The first op parks the writer in `send_frame`; every later frame queues behind it.
    owner.install_set("1", &fields("/g/0"), PersistClass::Skip);
    host.wait_entered(1);
    for n in 1..100 {
        let id = ids[n % ids.len()].as_str();
        owner.install_set(id, &fields(&format!("/g/{n}")), PersistClass::Skip);
        assert!(
            owner.mirror_queued() <= MIRROR_QUEUE_CAP,
            "op {n}: the queue grew past its cap"
        );
    }
    let end = owner.rev();
    assert_eq!(end, start + 100);
    assert_eq!(
        owner.mirror_overflows(),
        1,
        "99 frames behind one parked: one collapse"
    );
    assert_eq!(
        owner.mirror_queued(),
        1 + (99 - (MIRROR_QUEUE_CAP + 1)),
        "one full frame, then the frames that followed it"
    );

    host.release();
    assert!(owner.wait_mirror_idle(Duration::from_secs(10)));
    let frames = host.frames();
    let full: Vec<&Value> = frames.iter().filter(|f| f["full"] == json!(true)).collect();
    assert_eq!(full.len(), 1, "exactly one full frame");
    assert_eq!(
        full[0]["upserts"].as_array().unwrap().len(),
        5,
        "it holds the whole library"
    );
    assert_eq!(
        rev_of(frames.last().unwrap()),
        end,
        "the last frame is the owner's rev"
    );
    // The first frame was already on its way; the full frame stands in for the ones it replaced.
    let revs: Vec<u64> = frames.iter().map(rev_of).collect();
    assert!(
        revs.windows(2).all(|w| w[0] < w[1]),
        "strictly increasing: {revs:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn eight_threads_get_strictly_increasing_revs_and_a_gapless_frame_sequence() {
    const THREADS: usize = 8;
    const OPS: usize = 200;
    let host = GateHost::open();
    let ids: Vec<String> = (1..=THREADS).map(|n| n.to_string()).collect();
    let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let (_fx, owner) = open_gated(host.clone(), &id_refs);
    let start = owner.rev();

    let mut workers = Vec::new();
    for (t, id) in ids.iter().cloned().enumerate() {
        let owner = owner.clone();
        workers.push(thread::spawn(move || {
            let mut revs = Vec::with_capacity(OPS);
            for n in 0..OPS {
                let reply =
                    owner.install_set(&id, &fields(&format!("/g/{t}/{n}")), PersistClass::Skip);
                revs.push(reply.rev);
            }
            revs
        }));
    }
    let per_thread: Vec<Vec<u64>> = workers.into_iter().map(|w| w.join().unwrap()).collect();

    // Each thread saw its own revs strictly increase, and together they are every rev exactly once:
    // no op was lost and none shared a rev.
    for revs in &per_thread {
        assert!(revs.windows(2).all(|w| w[0] < w[1]), "a thread's revs rose");
    }
    let mut all: Vec<u64> = per_thread.into_iter().flatten().collect();
    all.sort_unstable();
    assert_eq!(
        all,
        (start + 1..=start + (THREADS * OPS) as u64).collect::<Vec<_>>()
    );

    assert!(owner.wait_mirror_idle(Duration::from_secs(10)));
    let frames = host.frames();
    let end = start + (THREADS * OPS) as u64;
    assert_eq!(
        rev_of(frames.last().unwrap()),
        end,
        "the last state reached the host"
    );
    // After any full frame (a collapse the writer could not keep up with) and from the start, each frame
    // is the next rev: nothing between two kept frames went missing.
    let mut expect = start + 1;
    for frame in &frames {
        let rev = rev_of(frame);
        if frame["full"] == json!(true) {
            assert!(
                rev >= expect,
                "a full frame stands in for the ones it replaced"
            );
        } else {
            assert_eq!(rev, expect, "a gap in the frame sequence");
        }
        expect = rev + 1;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancelled_shutdown_drops_what_is_queued_and_releases_the_registrant() {
    let host = GateHost::stalled(Duration::from_secs(30));
    let _release = ReleaseOnDrop(host.clone());
    let shutdown = Shutdown::new();
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1")], None);
    let owner = fx.open_with_host_and_shutdown(Handle::current(), shutdown.clone(), host.clone());
    owner.install_set("1", &fields("/g/a"), PersistClass::Skip);
    host.wait_entered(1);
    for n in 0..5 {
        owner.install_set("1", &fields(&format!("/g/{n}")), PersistClass::Skip);
    }
    assert_eq!(owner.mirror_queued(), 5);

    // The exit begins: `drain` cancels the token and waits. The writer is parked inside `send_frame`, so
    // it still holds its registrant and the drain names it.
    let held = shutdown.drain(Duration::from_millis(100));
    assert!(
        held.contains(&"steamlib-mirror"),
        "held at the deadline: {held:?}"
    );

    // The write returns; the writer sees the token, drops what is queued and lets go.
    host.release();
    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    assert_eq!(owner.mirror_queued(), 0, "the exit drops what was queued");
    assert!(
        shutdown.drain(Duration::from_secs(5)).is_empty(),
        "the registrant is released"
    );
    assert_eq!(
        host.frames().len(),
        1,
        "only the frame already on its way was written"
    );

    // An op after the exit began queues nothing, so it registers nothing no one would release.
    owner.install_set("1", &fields("/g/late"), PersistClass::Skip);
    assert_eq!(owner.mirror_queued(), 0);
    assert!(shutdown.drain(Duration::ZERO).is_empty());
}

#[test]
fn a_frame_without_the_optional_members_omits_them() {
    let frame = MirrorFrame::at(7).to_value();
    assert_eq!(
        frame,
        json!({ "rev": 7, "full": false, "upserts": [], "removed": [] })
    );
}
