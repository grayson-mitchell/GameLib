//! The D-12 schedule: the coalescing window, the `Immediate` and `Skip` classes, the registrant, the
//! exit flush, a read-only store and a failing one. Time is paused where the schedule is under test.

mod common;

use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use common::*;
use gamelib_core::shutdown::Shutdown;
use gamelib_steamlib::groups::{AcfSource, InstallFields};
use gamelib_steamlib::owner::{HostPlatform, Owner};
use gamelib_steamlib::persist::{PersistClass, COALESCE_MAX_WAIT_MS, COALESCE_TRAILING_MS};
use gamelib_store::atomic::{write_atomic, Durability};
use gamelib_store::host::{StoreHost, Writer};
use tokio::runtime::Handle;
use tokio::time::advance;

fn fields(n: u64) -> InstallFields {
    InstallFields {
        install_path: format!("/fake/steam/steamapps/common/Game{n}"),
        size_on_disk: (1024 * (n + 1)).to_string(),
        buildid: Some(n.to_string()),
        source: AcfSource::Native,
    }
}

/// Lets the coalescer task run what the last `advance` or op made ready.
async fn settle() {
    for _ in 0..4 {
        tokio::task::yield_now().await;
    }
}

fn open_one(fx: &Fixture) -> Owner {
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    fx.open(Handle::current())
}

#[tokio::test(start_paused = true)]
async fn ten_changes_twenty_ms_apart_make_one_write() {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open_one(&fx);
    for n in 0..10 {
        owner.install_set("1000", &fields(n), PersistClass::Coalesced);
        settle().await;
        advance(Duration::from_millis(20)).await;
    }
    settle().await;
    assert_eq!(
        owner.persist_writes(),
        0,
        "inside the window nothing is written"
    );
    // The last change was 20 ms ago; the window closes COALESCE_TRAILING_MS after it.
    advance(Duration::from_millis(COALESCE_TRAILING_MS - 20 - 1)).await;
    settle().await;
    assert_eq!(owner.persist_writes(), 0, "one millisecond early");
    advance(Duration::from_millis(2)).await;
    settle().await;
    assert_eq!(owner.persist_writes(), 1, "one write for the whole burst");
    assert!(!owner.is_dirty());
    advance(Duration::from_secs(5)).await;
    settle().await;
    assert_eq!(owner.persist_writes(), 1, "and no second one");
    let on_disk = fx.file_text("steam_library").expect("file");
    assert!(
        on_disk.contains("Game9"),
        "the last change is the one on disk"
    );
}

#[tokio::test(start_paused = true)]
async fn a_change_every_100_ms_for_5_s_still_writes_by_2_s() {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open_one(&fx);
    let mut elapsed_ms = 0u64;
    let mut first_write_at = None;
    let mut n = 0;
    while elapsed_ms < 5_000 {
        owner.install_set("1000", &fields(n), PersistClass::Coalesced);
        n += 1;
        settle().await;
        advance(Duration::from_millis(100)).await;
        settle().await;
        elapsed_ms += 100;
        if first_write_at.is_none() && owner.persist_writes() > 0 {
            first_write_at = Some(elapsed_ms);
        }
    }
    let first = first_write_at.expect("a write landed during the burst");
    assert!(
        first <= COALESCE_MAX_WAIT_MS + 100,
        "the first write landed at {first} ms, the cap is {COALESCE_MAX_WAIT_MS} ms"
    );
    assert!(
        first >= COALESCE_MAX_WAIT_MS - 100,
        "and not long before the cap ({first} ms)"
    );
    advance(Duration::from_secs(1)).await;
    settle().await;
    let writes = owner.persist_writes();
    assert!((2..=4).contains(&writes), "{writes} writes for 50 changes");
    assert!(!owner.is_dirty());
}

#[tokio::test(start_paused = true)]
async fn an_immediate_op_is_on_disk_before_it_returns() {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open_one(&fx);
    let reply = owner.install_set("1000", &fields(7), PersistClass::Immediate);
    assert!(reply.entry.is_some());
    // No await since the op: neither the window nor the coalescer has had a chance to run.
    assert_eq!(owner.persist_writes(), 1);
    let on_disk = fx.file_text("steam_library").expect("file");
    assert!(on_disk.contains("Game7"));
    assert!(!owner.is_dirty());
    // The push follows the write: it was delivered by the time the op returned.
    assert_eq!(fx.recording.take_emits().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_skip_op_pushes_but_leaves_the_file_alone() {
    let fx = Fixture::new(HostPlatform::Mac);
    let owner = open_one(&fx);
    let before = fx.file_text("steam_library").expect("seeded file");
    let reply = owner.install_set("1000", &fields(3), PersistClass::Skip);
    assert!(reply.entry.is_some(), "memory holds the change");
    assert_eq!(
        fx.recording.take_emits().len(),
        1,
        "and the renderer was pushed"
    );
    assert!(!owner.is_dirty());
    advance(Duration::from_secs(5)).await;
    settle().await;
    assert_eq!(owner.persist_writes(), 0);
    assert_eq!(fx.file_text("steam_library").expect("file"), before);
}

/// A writer that counts and, while armed, blocks until released or failing on demand.
struct Gate {
    armed: AtomicBool,
    fail: AtomicBool,
    released: Mutex<bool>,
    cv: Condvar,
    calls: AtomicUsize,
}

impl Gate {
    fn new() -> Arc<Gate> {
        Arc::new(Gate {
            armed: AtomicBool::new(false),
            fail: AtomicBool::new(false),
            released: Mutex::new(false),
            cv: Condvar::new(),
            calls: AtomicUsize::new(0),
        })
    }
    fn release(&self) {
        *self.released.lock().unwrap() = true;
        self.cv.notify_all();
    }
    fn writer(self: &Arc<Gate>) -> Writer {
        let gate = self.clone();
        Arc::new(
            move |path: &Path, bytes: &[u8], durability: Durability| -> io::Result<()> {
                gate.calls.fetch_add(1, Ordering::SeqCst);
                if gate.armed.load(Ordering::SeqCst) {
                    let guard = gate.released.lock().unwrap();
                    // A bounded wait: a test bug must not hang the run.
                    let _ = gate
                        .cv
                        .wait_timeout_while(guard, Duration::from_secs(10), |released| !*released)
                        .unwrap();
                }
                if gate.fail.load(Ordering::SeqCst) {
                    return Err(io::Error::from(io::ErrorKind::PermissionDenied));
                }
                write_atomic(path, bytes, durability)
            },
        )
    }
}

fn gated_fixture(gate: &Arc<Gate>) -> Fixture {
    Fixture::with_host(StoreHost::with_writer(gate.writer()), HostPlatform::Mac)
}

#[tokio::test]
async fn a_zero_ms_flush_returns_without_blocking_and_the_write_still_lands() {
    let gate = Gate::new();
    let fx = gated_fixture(&gate);
    let owner = open_one(&fx);
    gate.armed.store(true, Ordering::SeqCst);
    owner.install_set("1000", &fields(5), PersistClass::Coalesced);
    assert!(owner.is_dirty());

    let started = Instant::now();
    let landed = owner.flush(Duration::ZERO);
    assert!(
        !landed,
        "the write is held by the writer: it cannot have finished"
    );
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "a 0 ms flush must not wait for the write ({:?})",
        started.elapsed()
    );

    // Let the held write go: a second flush with room to spare sees it land.
    gate.release();
    assert!(owner.flush(Duration::from_secs(10)));
    assert!(!owner.is_dirty());
    assert!(fx
        .file_text("steam_library")
        .expect("file")
        .contains("Game5"));
}

#[tokio::test]
async fn a_failing_store_logs_once_per_kind_and_writes_on_the_next_success() {
    let gate = Gate::new();
    let fx = gated_fixture(&gate);
    let shutdown = Shutdown::new();
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    let owner = fx.open_with_shutdown(Handle::current(), shutdown.clone());
    gate.fail.store(true, Ordering::SeqCst);

    owner.install_set("1000", &fields(1), PersistClass::Coalesced);
    assert!(!owner.flush(Duration::from_secs(5)), "the write failed");
    assert!(owner.is_dirty(), "the entry stays dirty");
    assert!(!owner.flush(Duration::from_secs(5)), "and fails again");
    owner.install_set("1000", &fields(2), PersistClass::Coalesced);
    assert!(!owner.flush(Duration::from_secs(5)));
    let lines = fx.recording.log_lines();
    assert_eq!(lines.len(), 1, "one line for one error kind: {lines:?}");
    assert!(lines[0].contains("PermissionDenied"));
    assert!(!lines[0].contains("/fake"), "no path in a log line");
    assert_eq!(owner.persist_writes(), 0);
    // A store that cannot be written does not hold the exit open. (The mirror writer holds its own
    // registrant for the moment a frame is queued, so let it finish first.)
    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    assert!(
        shutdown.drain(Duration::ZERO).is_empty(),
        "no registrant is held after a failed write"
    );

    gate.fail.store(false, Ordering::SeqCst);
    assert!(
        owner.flush(Duration::from_secs(5)),
        "the next write lands what was dirty"
    );
    assert_eq!(owner.persist_writes(), 1);
    assert!(fx
        .file_text("steam_library")
        .expect("file")
        .contains("Game2"));

    // After a success the next failure is news again.
    gate.fail.store(true, Ordering::SeqCst);
    owner.install_set("1000", &fields(9), PersistClass::Coalesced);
    assert!(!owner.flush(Duration::from_secs(5)));
    assert_eq!(fx.recording.log_lines().len(), 2);
}

#[tokio::test]
async fn a_pending_write_holds_a_registrant_until_it_lands() {
    let fx = Fixture::new(HostPlatform::Mac);
    let shutdown = Shutdown::new();
    fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
    let owner = fx.open_with_shutdown(Handle::current(), shutdown.clone());
    owner.install_set("1000", &fields(4), PersistClass::Coalesced);

    // Draining cancels the token and reports what is still held at a zero deadline. The mirror writer
    // holds its own registrant while the frame is queued, so let it hand the frame over first.
    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    let held = shutdown.drain(Duration::ZERO);
    assert_eq!(held, vec!["steamlib-persist"]);

    // The cancelled coalescer writes what is pending and lets go.
    for _ in 0..200 {
        if !owner.is_dirty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(!owner.is_dirty(), "cancellation wrote the pending state");
    assert!(fx
        .file_text("steam_library")
        .expect("file")
        .contains("Game4"));
    assert!(
        shutdown.drain(Duration::ZERO).is_empty(),
        "and released the registrant"
    );
}

/// The coalescer ends when the shutdown token is cancelled, and the sidecar (a source of changes) lives
/// until the children stage of the exit. A change in between marks the store dirty and takes the
/// `steamlib-persist` registrant with nobody left to write it: the exit would wait for the whole drain
/// budget and still lose the bytes. So a coalesced change after the token writes itself.
#[tokio::test]
async fn a_coalesced_change_after_the_shutdown_token_is_written_before_its_op_returns() {
    let fx = Fixture::new(HostPlatform::Mac);
    let shutdown = Shutdown::new();
    let owner = {
        fx.seed(&[game("1000")], Some(PINNED_NOW_MS));
        fx.open_with_shutdown(Handle::current(), shutdown.clone())
    };
    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    // The drain cancels the token. Nothing is pending, so it holds nothing.
    assert!(shutdown.drain(Duration::ZERO).is_empty());
    // Let the coalescer see the token and end.
    tokio::time::sleep(Duration::from_millis(100)).await;

    owner.install_set("1000", &fields(6), PersistClass::Coalesced);
    assert!(
        fx.file_text("steam_library")
            .expect("file")
            .contains("Game6"),
        "the change is on disk when the op returns"
    );
    assert!(!owner.is_dirty());
    assert_eq!(owner.persist_writes(), 1);
    assert!(owner.wait_mirror_idle(Duration::from_secs(5)));
    assert!(
        shutdown.drain(Duration::ZERO).is_empty(),
        "and the exit has nothing to wait for"
    );
}

#[tokio::test]
async fn a_read_only_store_is_served_from_memory_and_never_written() {
    let fx = Fixture::new(HostPlatform::Mac);
    let dir = fx.user_data.join("store_cache");
    std::fs::create_dir_all(&dir).unwrap();
    // A schemaVersion newer than this build knows opens the store read-only.
    let newer = "{\n\t\"games\": [\n\t\t{\n\t\t\t\"runner\": \"steam\",\n\t\t\t\"app_name\": \"1000\",\n\t\t\t\"title\": \"Test Game 1000\",\n\t\t\t\"art_cover\": \"\",\n\t\t\t\"art_square\": \"\",\n\t\t\t\"is_installed\": false,\n\t\t\t\"install\": {},\n\t\t\t\"canRunOffline\": false\n\t\t}\n\t],\n\t\"__internal__\": {\n\t\t\"gamelib\": {\n\t\t\t\"schemaVersion\": 99\n\t\t}\n\t}\n}";
    std::fs::write(dir.join("steam_library.json"), newer).unwrap();
    let shutdown = Shutdown::new();
    let owner = fx.open_with_shutdown(Handle::current(), shutdown.clone());
    assert_eq!(owner.len(), 1, "the entries are read");

    let reply = owner.install_set("1000", &fields(6), PersistClass::Immediate);
    assert!(reply.entry.is_some(), "memory holds the change");
    owner.install_set("1000", &fields(8), PersistClass::Coalesced);
    assert!(
        owner.flush(Duration::from_secs(5)),
        "nothing is left waiting"
    );
    assert_eq!(owner.persist_writes(), 0);
    assert_eq!(
        std::fs::read_to_string(dir.join("steam_library.json")).unwrap(),
        newer
    );
    assert!(
        owner
            .get("1000")
            .and_then(|e| e.get("install").cloned())
            .is_some_and(|i| i.get("install_path").is_some()),
        "and the owner still serves the new state"
    );
    assert!(
        shutdown.drain(Duration::ZERO).is_empty(),
        "a read-only store holds no registrant"
    );
}

/// A 409-entry synthetic library near the real file's size (545,793 bytes), written ten times.
/// Measurement only (A4/A8 of the research): the median is printed, nothing asserts on speed.
#[test]
fn persist_546kb_timing() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("runtime");
    let fx = Fixture::new(HostPlatform::Mac);
    let filler = "x".repeat(1_000);
    let library: Vec<_> = (0..409)
        .map(|i| {
            let app_id = (1000 + i).to_string();
            parse_text(&format!(
                r#"{{"runner":"steam","app_name":"{app_id}","title":"Test Game {app_id}","art_cover":"https://example.invalid/{app_id}/cover.jpg","art_square":"","is_installed":false,"install":{{}},"description":"{filler}","canRunOffline":false}}"#
            ))
        })
        .collect();
    fx.seed(&library, Some(PINNED_NOW_MS));
    let owner = {
        let _guard = runtime.enter();
        fx.open(runtime.handle().clone())
    };
    let mut samples = Vec::new();
    for n in 0..10u64 {
        owner.install_set("1000", &fields(n), PersistClass::Coalesced);
        let started = Instant::now();
        assert!(owner.flush(Duration::from_secs(10)));
        samples.push(started.elapsed());
    }
    samples.sort();
    let bytes = fx.file_text("steam_library").expect("file").len();
    println!(
        "persist_546kb_timing: {} entries, {} bytes, median {:?} over {} writes (min {:?}, max {:?})",
        owner.len(),
        bytes,
        samples[samples.len() / 2],
        samples.len(),
        samples[0],
        samples[samples.len() - 1],
    );
}

#[tokio::test]
async fn a_string_over_the_bound_is_cut_never_rejected_and_logged_once_per_app_and_field() {
    let fx = Fixture::new(HostPlatform::Mac);
    fx.seed(&[game("1000"), game("2000")], Some(PINNED_NOW_MS));
    let owner = fx.open(Handle::current());
    let long = InstallFields {
        install_path: "p".repeat(5_000),
        ..fields(1)
    };

    let reply = owner.install_set("1000", &long, PersistClass::Coalesced);
    let entry = reply.entry.expect("the entry is kept, not rejected");
    let path = entry
        .get("install")
        .and_then(|i| i.get("install_path"))
        .and_then(gamelib_store::json::Json::as_str)
        .expect("install_path");
    assert_eq!(path.chars().count(), 4_096);
    assert_eq!(fx.recording.log_lines().len(), 1);
    // The same app and field again: no second line. Another app: one more.
    owner.install_set("1000", &long, PersistClass::Coalesced);
    assert_eq!(fx.recording.log_lines().len(), 1);
    owner.install_set("2000", &long, PersistClass::Coalesced);
    let lines = fx.recording.log_lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("1000") && lines[0].contains("install_path"));
    assert!(lines[1].contains("2000"));
    assert!(
        lines
            .iter()
            .all(|l| !l.contains("ppppp") && !l.contains("/fake")),
        "a log line carries the appId and the field, never a value"
    );
}
