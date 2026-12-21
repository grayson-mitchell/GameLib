//! `Store::set_if_unchanged` (Phase 90 P-05): the compare-and-set the `steam_metadata` Refresh apply
//! uses in place of the TypeScript `withPlatformCaptureLock` stale skip (T-79-127).
//!
//! The compare reads the value, decides, and writes under the store's one lock, so a `set` from another
//! thread cannot land between the compare and the write. A write that applies persists and queues a
//! change exactly as `set` does; a stale or absent answer writes nothing and queues nothing.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use gamelib_store::engine::ReadOnlyReason;
use gamelib_store::host::{ApplyError, CasOutcome, Origin, Store, StoreChange, StoreHost};
use gamelib_store::json::{parse, Json, Num, Obj};
use gamelib_testutil::FakeHome;

fn num(n: u64) -> Json {
    Json::Num(Num::U(n))
}

fn text(s: &str) -> Json {
    Json::Str(s.to_string())
}

fn object(pairs: &[(&str, Json)]) -> Json {
    let mut o = Obj::new();
    for (k, v) in pairs {
        o.insert_js(*k, v.clone());
    }
    Json::Obj(o)
}

fn dir_of(home: &FakeHome) -> PathBuf {
    home.root().join("store_cache")
}

fn open(home: &FakeHome) -> (StoreHost, Arc<Store>) {
    let host = StoreHost::new();
    let store = host
        .open_cache(&dir_of(home), "steam_metadata")
        .expect("open the cache store");
    (host, store)
}

/// A listener that records every change it hears.
fn listen(store: &Store) -> Arc<Mutex<Vec<StoreChange>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    store.on_change(Box::new(move |c| sink.lock().unwrap().push(c.clone())));
    seen
}

fn wait_for(what: &str, mut cond: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !cond() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn file_text(home: &FakeHome) -> String {
    fs::read_to_string(dir_of(home).join("steam_metadata.json")).expect("the store file")
}

#[test]
fn an_unchanged_value_is_written_persisted_and_queued_as_one_change() {
    let home = FakeHome::new("gamelib-store-cas-");
    let (_host, store) = open(&home);
    let seen = listen(&store);
    let before = object(&[("score", num(1))]);
    store.set("10", before.clone()).unwrap();
    wait_for("the seed change", || seen.lock().unwrap().len() == 1);

    let after = object(&[("score", num(2))]);
    let outcome = store
        .set_if_unchanged("10", &before, after.clone(), Origin::Rust)
        .unwrap();
    assert_eq!(outcome, CasOutcome::Applied(2));
    assert_eq!(store.get("10"), Some(after.clone()));
    assert_eq!(store.rev(), 2);
    // On disk, not only in memory.
    let written = parse(file_text(&home).as_bytes()).unwrap();
    assert_eq!(written.get("10"), Some(&after));
    // Exactly one change for the write, the same one `set` queues.
    wait_for("the cas change", || seen.lock().unwrap().len() == 2);
    std::thread::sleep(Duration::from_millis(50));
    let changes = seen.lock().unwrap().clone();
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[1].rev, 2);
    assert_eq!(changes[1].origin, Origin::Rust);
    assert_eq!(changes[1].value.as_deref(), Some(&after));
}

#[test]
fn a_changed_value_is_stale_and_writes_and_queues_nothing() {
    let home = FakeHome::new("gamelib-store-cas-");
    let (_host, store) = open(&home);
    let sent = object(&[("score", num(1))]);
    store.set("10", sent.clone()).unwrap();
    // A TypeScript mirror write lands before the apply.
    let theirs = object(&[("score", num(1)), ("mac_arch", text("64"))]);
    store.set("10", theirs.clone()).unwrap();
    let seen = listen(&store);
    let bytes = file_text(&home);

    let outcome = store
        .set_if_unchanged("10", &sent, object(&[("score", num(9))]), Origin::Rust)
        .unwrap();
    assert_eq!(outcome, CasOutcome::Stale);
    assert_eq!(store.get("10"), Some(theirs));
    assert_eq!(store.rev(), 2);
    assert_eq!(file_text(&home), bytes);
    std::thread::sleep(Duration::from_millis(50));
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn a_missing_value_is_absent_and_writes_nothing() {
    let home = FakeHome::new("gamelib-store-cas-");
    let (_host, store) = open(&home);
    let seen = listen(&store);

    let outcome = store
        .set_if_unchanged("10", &num(1), num(2), Origin::Rust)
        .unwrap();
    assert_eq!(outcome, CasOutcome::Absent);
    assert_eq!(store.get("10"), None);
    assert_eq!(store.rev(), 0);
    // Nothing was written, so the file does not exist yet.
    assert!(!dir_of(&home).join("steam_metadata.json").exists());
    std::thread::sleep(Duration::from_millis(50));
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn a_set_from_another_thread_between_two_compare_and_sets_makes_the_second_stale() {
    let home = FakeHome::new("gamelib-store-cas-");
    let (_host, store) = open(&home);
    let first = object(&[("n", num(1))]);
    store.set("10", first.clone()).unwrap();

    // The first compare-and-set reads `first` and writes `second`.
    let second = object(&[("n", num(2))]);
    assert_eq!(
        store
            .set_if_unchanged("10", &first, second.clone(), Origin::Rust)
            .unwrap(),
        CasOutcome::Applied(2)
    );

    // Another writer sets the key, on its own thread, after the first call and before the second.
    let writer = Arc::clone(&store);
    let theirs = object(&[("n", num(3))]);
    let their_value = theirs.clone();
    std::thread::spawn(move || writer.set("10", their_value).unwrap())
        .join()
        .unwrap();

    // The second compare-and-set still holds the value it read after the first, so it is stale.
    assert_eq!(
        store
            .set_if_unchanged("10", &second, object(&[("n", num(4))]), Origin::Rust)
            .unwrap(),
        CasOutcome::Stale
    );
    assert_eq!(store.get("10"), Some(theirs));
}

#[test]
fn concurrent_compare_and_sets_over_one_read_apply_exactly_once() {
    let home = FakeHome::new("gamelib-store-cas-");
    let (_host, store) = open(&home);
    let read = object(&[("n", num(0))]);
    store.set("10", read.clone()).unwrap();

    let applied = Arc::new(AtomicUsize::new(0));
    let stale = Arc::new(AtomicUsize::new(0));
    let threads: Vec<_> = (1..=8u64)
        .map(|i| {
            let store = Arc::clone(&store);
            let read = read.clone();
            let applied = Arc::clone(&applied);
            let stale = Arc::clone(&stale);
            std::thread::spawn(move || {
                match store
                    .set_if_unchanged("10", &read, object(&[("n", num(i))]), Origin::Rust)
                    .unwrap()
                {
                    CasOutcome::Applied(_) => applied.fetch_add(1, Ordering::SeqCst),
                    CasOutcome::Stale => stale.fetch_add(1, Ordering::SeqCst),
                    CasOutcome::Absent => panic!("the value is there"),
                };
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }
    // The compare and the write are one critical section: of eight callers that read the same value,
    // one wins and the other seven find it changed.
    assert_eq!(applied.load(Ordering::SeqCst), 1);
    assert_eq!(stale.load(Ordering::SeqCst), 7);
}

#[test]
fn object_key_order_does_not_make_a_value_stale_but_array_order_does() {
    let home = FakeHome::new("gamelib-store-cas-");
    let (_host, store) = open(&home);
    store
        .set(
            "10",
            object(&[
                ("a", num(1)),
                ("b", Json::Arr(vec![num(1), num(2)])),
                ("c", object(&[("x", num(1)), ("y", num(2))])),
            ]),
        )
        .unwrap();

    // The same content with the keys in another order is deep-equal (isDeepStrictEqual), and 1 equals 1.0.
    let reordered = object(&[
        ("c", object(&[("y", num(2)), ("x", Json::Num(Num::F(1.0)))])),
        ("b", Json::Arr(vec![num(1), num(2)])),
        ("a", num(1)),
    ]);
    assert!(matches!(
        store
            .set_if_unchanged("10", &reordered, num(5), Origin::Rust)
            .unwrap(),
        CasOutcome::Applied(_)
    ));

    store
        .set("11", object(&[("b", Json::Arr(vec![num(1), num(2)]))]))
        .unwrap();
    let swapped = object(&[("b", Json::Arr(vec![num(2), num(1)]))]);
    assert_eq!(
        store
            .set_if_unchanged("11", &swapped, num(5), Origin::Rust)
            .unwrap(),
        CasOutcome::Stale
    );
}

#[test]
fn a_value_that_was_absent_is_written_only_while_it_is_still_absent() {
    let home = FakeHome::new("gamelib-store-cas-");
    let (_host, store) = open(&home);

    assert_eq!(
        store
            .set_if_still_absent("20", object(&[("n", num(1))]), Origin::Rust)
            .unwrap(),
        CasOutcome::Applied(1)
    );
    // It is there now: a second caller that read it as absent is stale.
    assert_eq!(
        store
            .set_if_still_absent("20", object(&[("n", num(2))]), Origin::Rust)
            .unwrap(),
        CasOutcome::Stale
    );
    assert_eq!(store.get("20"), Some(object(&[("n", num(1))])));
}

#[test]
fn a_read_only_store_refuses_as_set_does_and_writes_nothing() {
    let home = FakeHome::new("gamelib-store-cas-");
    fs::create_dir_all(dir_of(&home)).unwrap();
    let newer = "{\n\t\"10\": 1,\n\t\"__internal__\": {\n\t\t\"gamelib\": {\n\t\t\t\"schemaVersion\": 9\n\t\t}\n\t}\n}";
    let file = dir_of(&home).join("steam_metadata.json");
    fs::write(&file, newer).unwrap();
    let (_host, store) = open(&home);
    assert_eq!(store.read_only(), Some(ReadOnlyReason::Newer));

    assert_eq!(
        store.set_if_unchanged("10", &num(1), num(2), Origin::Rust),
        Err(ApplyError::ReadOnly(ReadOnlyReason::Newer))
    );
    assert_eq!(
        store.set_if_still_absent("20", num(2), Origin::Rust),
        Err(ApplyError::ReadOnly(ReadOnlyReason::Newer))
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), newer);
}

#[test]
fn an_evicted_store_refuses_as_set_does() {
    let home = FakeHome::new("gamelib-store-cas-");
    let (host, store) = open(&home);
    store.set("10", num(1)).unwrap();
    assert_eq!(host.evict_path(&dir_of(&home)), 1);

    assert_eq!(
        store.set_if_unchanged("10", &num(1), num(2), Origin::Rust),
        Err(ApplyError::Evicted)
    );
    assert_eq!(
        store.set_if_still_absent("20", num(2), Origin::Rust),
        Err(ApplyError::Evicted)
    );
}

#[test]
fn a_dot_path_key_compares_and_writes_the_nested_value() {
    let home = FakeHome::new("gamelib-store-cas-");
    let (_host, store) = open(&home);
    store.set("__timestamp.10", text("then")).unwrap();

    assert_eq!(
        store
            .set_if_unchanged("__timestamp.10", &text("then"), text("now"), Origin::Rust)
            .unwrap(),
        CasOutcome::Applied(2)
    );
    assert_eq!(store.get("__timestamp.10"), Some(text("now")));
    assert_eq!(
        store
            .set_if_unchanged("__timestamp.10", &text("then"), text("later"), Origin::Rust)
            .unwrap(),
        CasOutcome::Stale
    );
}

// ---------------------------------------------------------------------------------------------
// The queued-writes fence (quick 261205-3bv)
// ---------------------------------------------------------------------------------------------

#[test]
fn with_no_fence_waiting_for_queued_writes_answers_true_at_once() {
    let home = FakeHome::new("gamelib-store-cas-");
    let (_host, store) = open(&home);
    let started = Instant::now();
    assert!(store.wait_queued_writes(Duration::from_secs(10)));
    assert!(started.elapsed() < Duration::from_millis(100));
}

#[test]
fn the_fence_is_asked_with_the_bound_and_its_answer_returned_and_a_second_replaces_the_first() {
    let home = FakeHome::new("gamelib-store-cas-");
    let (host, store) = open(&home);
    let asked = Arc::new(Mutex::new(Vec::new()));
    let first = Arc::clone(&asked);
    host.set_queued_writes_fence(Arc::new(move |bound| {
        first.lock().unwrap().push(("first", bound));
        false
    }));
    assert!(!store.wait_queued_writes(Duration::from_millis(1234)));

    let second = Arc::clone(&asked);
    host.set_queued_writes_fence(Arc::new(move |bound| {
        second.lock().unwrap().push(("second", bound));
        true
    }));
    assert!(store.wait_queued_writes(Duration::from_millis(77)));
    assert_eq!(
        *asked.lock().unwrap(),
        vec![
            ("first", Duration::from_millis(1234)),
            ("second", Duration::from_millis(77))
        ]
    );
}

#[test]
fn a_fence_registered_after_the_store_was_opened_still_reaches_it() {
    // The production order: steamsvc opens steam_metadata before the shell's dispatcher registers.
    let home = FakeHome::new("gamelib-store-cas-");
    let (host, store) = open(&home);
    assert!(store.wait_queued_writes(Duration::from_secs(1)));
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    host.set_queued_writes_fence(Arc::new(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        false
    }));
    assert!(!store.wait_queued_writes(Duration::from_secs(1)));
    assert_eq!(asked.load(Ordering::SeqCst), 1);
}

#[test]
fn a_fence_that_writes_the_store_returns_because_no_lock_is_held_while_it_runs() {
    // As the frame worker does: the fence applies a queued write to the very store that asked.
    let home = FakeHome::new("gamelib-store-cas-");
    let (host, store) = open(&home);
    let weak: Weak<Store> = Arc::downgrade(&store);
    host.set_queued_writes_fence(Arc::new(move |_| {
        let store = weak.upgrade().expect("the store is open");
        store.set("10", num(5)).expect("the fence's write");
        true
    }));
    let (tx, rx) = std::sync::mpsc::channel();
    let asking = Arc::clone(&store);
    std::thread::spawn(move || {
        let _ = tx.send(asking.wait_queued_writes(Duration::from_secs(1)));
    });
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(10)),
        Ok(true),
        "the fence deadlocked on a lock held around it"
    );
    assert_eq!(store.get("10"), Some(num(5)));
}

#[test]
fn remove_if_unchanged_deletes_an_equal_value() {
    let home = FakeHome::new("gamelib-store-cas-");
    let (_host, store) = open(&home);
    let mine = object(&[("score", num(1)), ("name", text("a"))]);
    store.set("10", mine.clone()).unwrap();
    let seen = listen(&store);

    // Key order is not significant, as in the other compares.
    let same = object(&[("name", text("a")), ("score", num(1))]);
    let outcome = store
        .remove_if_unchanged("10", &same, Origin::Rust)
        .unwrap();
    assert_eq!(outcome, CasOutcome::Applied(2));
    assert_eq!(store.get("10"), None);
    let written = parse(file_text(&home).as_bytes()).unwrap();
    assert_eq!(written.get("10"), None);
    wait_for("the delete change", || seen.lock().unwrap().len() == 1);
    assert_eq!(seen.lock().unwrap()[0].rev, 2);
}

#[test]
fn remove_if_unchanged_leaves_a_changed_value() {
    let home = FakeHome::new("gamelib-store-cas-");
    let (_host, store) = open(&home);
    let mine = object(&[("score", num(1))]);
    let theirs = object(&[("score", num(2))]);
    store.set("10", theirs.clone()).unwrap();
    let seen = listen(&store);
    let bytes = file_text(&home);

    let outcome = store
        .remove_if_unchanged("10", &mine, Origin::Rust)
        .unwrap();
    assert_eq!(outcome, CasOutcome::Stale);
    assert_eq!(store.get("10"), Some(theirs));
    assert_eq!(store.rev(), 1);
    assert_eq!(file_text(&home), bytes);
    std::thread::sleep(Duration::from_millis(50));
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn remove_if_unchanged_on_an_absent_key_is_absent() {
    let home = FakeHome::new("gamelib-store-cas-");
    let (_host, store) = open(&home);
    let seen = listen(&store);

    let outcome = store
        .remove_if_unchanged("10", &num(1), Origin::Rust)
        .unwrap();
    assert_eq!(outcome, CasOutcome::Absent);
    assert_eq!(store.rev(), 0);
    assert!(!dir_of(&home).join("steam_metadata.json").exists());
    std::thread::sleep(Duration::from_millis(50));
    assert!(seen.lock().unwrap().is_empty());
}
