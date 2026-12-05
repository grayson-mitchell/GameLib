//! Replays `golden/refresh_apply` against the owner.
//!
//! A TS case builds the Refresh's inputs from an ACF snapshot, moves state while "the Refresh runs", and
//! applies the result with an overlay that patches the snapshot's staleness. The owner has no overlay and
//! needs none: the polls keep its install group live, and `apply_refresh` writes no install, resume or
//! mac_arch key onto an entry it holds. So the replay feeds the move the way the polls would
//! (`install_set`, `install_clear`, a live entry), then applies the result and compares what the TS left
//! behind: the library entries, the pushes, the bytes of `steam_library.json` and `steam_sync.json`, and
//! how many writes reached each file.
//!
//! `steam_metadata` is the TS's until Phase 90, so its bytes and the `{written, staleSkipped}` reply are
//! not compared here.
//!
//! A case named in a slice's `deltas.json` is one the owner deliberately does not reproduce. Its
//! expectation is built independently of the code under test and the bytes must differ from the TS's.
//! `golden/enrichment` replays the same way: a reply the TS applied is one the owner applies through
//! `apply_enrichment`; whether a reply was stale is the TS's decision (it compares `steam_metadata`).

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use common::*;
use gamelib_steamlib::groups::{AcfSource, InstallFields, ResumeOp};
use gamelib_steamlib::owner::{HostPlatform, Owner};
use gamelib_steamlib::persist::PersistClass;
use gamelib_steamlib::refresh::RefreshInput;
use gamelib_store::atomic::write_atomic;
use gamelib_store::host::StoreHost;
use gamelib_store::json::Json;
use serde_json::Value;

/// The case that proves the point of the plan: the install landed while the Refresh ran.
const TRACER: &str = "refresh_apply--install-moved-during-refresh";

/// The enrichment cases whose ENTRY differs from the TS: the owner never fabricates an entry, and keeps the
/// live install group the TS reverted.
const ENTRY_DELTAS: [&str; 2] = [
    "enrichment--absent-entry",
    "enrichment--install-moved-during-fetch",
];

/// The enrichment cases the owner now WRITES: the TS pushed the enriched entry and left `steam_library`
/// alone, so a quit lost it; the owner writes it on the coalescing schedule (quick 261203-chy).
/// `absent-entry`, `fetch-failed`, `no-data` and `stale-twice` change nothing, so they write nothing.
const WRITTEN: [&str; 4] = [
    "enrichment--delisted",
    "enrichment--existing-entry",
    "enrichment--install-moved-during-fetch",
    "enrichment--metadata-written-during-fetch",
];

/// How many writes of each file reached the disk.
struct WriteCounts {
    library: AtomicUsize,
    sync: AtomicUsize,
}

fn counting_host(counts: &Arc<WriteCounts>) -> StoreHost {
    let counts = Arc::clone(counts);
    StoreHost::with_writer(Arc::new(move |path, bytes, durability| {
        match path.file_name().and_then(|n| n.to_str()) {
            Some("steam_library.json") => {
                counts.library.fetch_add(1, Ordering::SeqCst);
            }
            Some("steam_sync.json") => {
                counts.sync.fetch_add(1, Ordering::SeqCst);
            }
            _ => {}
        }
        write_atomic(path, bytes, durability)
    }))
}

/// One ACF the scan reports: the oracle's `AcfSpec`.
struct Acf<'a> {
    app_id: &'a str,
    installdir: &'a str,
    size_on_disk: &'a str,
    buildid: Option<&'a str>,
    state_flags: u64,
}

fn acf_of(v: &Json) -> Acf<'_> {
    Acf {
        app_id: jstr(v, "appId"),
        installdir: jstr(v, "installdir"),
        size_on_disk: jstr(v, "sizeOnDisk"),
        buildid: jopt_str(v, "buildid"),
        state_flags: as_u64(v.get("stateFlags").expect("stateFlags")),
    }
}

impl Acf<'_> {
    fn same_as(&self, other: &Acf<'_>) -> bool {
        self.app_id == other.app_id
            && self.installdir == other.installdir
            && self.size_on_disk == other.size_on_disk
            && self.buildid == other.buildid
            && self.state_flags == other.state_flags
    }

    /// StateFlags bit 4: fully installed.
    fn fully_installed(&self) -> bool {
        self.state_flags & 4 != 0
    }

    /// The facts an install poll sends for this ACF. The oracle's library folder is `<HOME>/steam-lib`,
    /// and the digests were taken with the profile root rewritten to `<HOME>`.
    fn fields(&self) -> InstallFields {
        InstallFields {
            install_path: format!("<HOME>/steam-lib/steamapps/common/{}", self.installdir),
            size_on_disk: self.size_on_disk.to_string(),
            buildid: self.buildid.map(str::to_string),
            source: AcfSource::Native,
        }
    }
}

/// Writes `entry` into the owner as the TS writes its live Map (a breadcrumb, an install that has no op
/// of its own in the oracle): the owner's entries with that one replaced, nothing pushed or persisted.
fn live_set(owner: &Owner, entry: &Json) {
    let app_id = entry
        .get("app_name")
        .and_then(Json::as_str)
        .expect("app_name")
        .to_string();
    let mut games = owner.snapshot().games;
    match games
        .iter_mut()
        .find(|g| g.get("app_name").and_then(Json::as_str) == Some(app_id.as_str()))
    {
        Some(slot) => *slot = entry.clone(),
        None => games.push(entry.clone()),
    }
    owner.replace_entries(games, PersistClass::Skip);
}

/// What lands while the Refresh runs, fed through the ops the polls call.
fn move_state_mid_refresh(owner: &Owner, input: &Json) {
    let snapshot: Vec<Acf> = jarr(input, "snapshot").iter().map(acf_of).collect();
    let live: Vec<Acf> = jarr(input, "live").iter().map(acf_of).collect();
    let mut ids: Vec<&str> = snapshot
        .iter()
        .chain(live.iter())
        .map(|a| a.app_id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    for id in ids {
        let before = snapshot.iter().find(|a| a.app_id == id);
        let after = live.iter().find(|a| a.app_id == id);
        match (before, after) {
            (Some(b), Some(a)) if b.same_as(a) => {}
            (_, Some(a)) if a.fully_installed() => {
                owner.install_set(id, &a.fields(), PersistClass::Coalesced);
            }
            (_, Some(_)) => {
                // An install that stopped halfway: the entry is resumable, not installed.
                owner.resume(id, ResumeOp::MarkIncomplete);
            }
            (Some(_), None) => {
                owner.install_clear(id, PersistClass::Coalesced);
            }
            (None, None) => {}
        }
    }
    if let Some(Json::Arr(entries)) = input.get("liveEntries") {
        for entry in entries {
            live_set(owner, entry);
        }
    }
}

fn games_of(files: &Json) -> Vec<Json> {
    files
        .get("steam_library")
        .map(|f| jarr(f, "games").to_vec())
        .unwrap_or_default()
}

/// How many value writes the TS made to `store`. Its `__timestamp.<key>` bookkeeping frames are the same
/// logical write: the shell's `CacheView::set` stamps the key in the one file write, and the counting
/// writer below sees one file write per `set`.
fn ts_writes_to(step: &Json, store: &str) -> usize {
    jarr(step, "storeWrites")
        .iter()
        .filter(|w| jstr(w, "store") == store && !jstr(w, "key").starts_with("__timestamp."))
        .count()
}

/// Replays one case. Returns the number of steps compared.
async fn replay_case(id: &str, case: &Json, is_delta: bool) -> usize {
    let counts = Arc::new(WriteCounts {
        library: AtomicUsize::new(0),
        sync: AtomicUsize::new(0),
    });
    let fx = Fixture::with_host(counting_host(&counts), HostPlatform::Mac);
    let (library, synced_at) = seed_of(case);
    fx.seed(&library, synced_at);
    let owner = fx.open(tokio::runtime::Handle::current());
    let mut compared = 0;
    for (n, step) in jarr(case, "steps").iter().enumerate() {
        let input = step.get("input").expect("input");
        move_state_mid_refresh(&owner, input);
        let held_before = owner.snapshot().games;
        // What the polls pushed meanwhile is not the Refresh's. Settle what they wrote, too.
        assert!(
            owner.flush(std::time::Duration::from_secs(10)),
            "{id}: step {n}: poll flush"
        );
        let text_before: std::collections::HashMap<&str, Option<String>> =
            ["steam_library", "steam_sync"]
                .into_iter()
                .map(|name| (name, fx.file_text(name)))
                .collect();
        fx.recording.take_emits();
        counts.library.store(0, Ordering::SeqCst);
        counts.sync.store(0, Ordering::SeqCst);

        let result = input.get("result").expect("result");
        let reply = owner.apply_refresh(RefreshInput {
            entries: jarr(result, "games").to_vec(),
            synced_at_ms: PINNED_NOW_MS,
        });
        assert!(
            owner.flush(std::time::Duration::from_secs(10)),
            "{id}: step {n}: flush"
        );

        let files = step.get("files").expect("files");
        let mut want_games = games_of(files);
        if is_delta {
            // D-10: an entry the owner holds keeps its own install object; the TS took Rust's. The
            // reference takes it from what the owner held before the Refresh, not from the code under
            // test.
            for want in want_games.iter_mut() {
                let app_id = jstr(want, "app_name").to_string();
                let held = held_before
                    .iter()
                    .find(|g| g.get("app_name").and_then(Json::as_str) == Some(app_id.as_str()))
                    .and_then(|g| g.get("install"));
                if let (Json::Obj(w), Some(install)) = (&mut *want, held) {
                    w.insert_js("install", install.clone());
                }
            }
        }
        let got_games = owner.snapshot().games;
        assert_eq!(got_games, want_games, "{id}: step {n}: the library");

        let want_entry = step.get("entryAfter").expect("entryAfter");
        match want_entry {
            Json::Null => {}
            Json::Obj(_) => {
                let app_id = jstr(want_entry, "app_name");
                let got = owner
                    .get(app_id)
                    .unwrap_or_else(|| panic!("{id}: no {app_id}"));
                let want = want_games
                    .iter()
                    .find(|g| g.get("app_name").and_then(Json::as_str) == Some(app_id))
                    .expect("entryAfter is in the library file");
                assert_eq!(&got, want, "{id}: step {n}: entry");
            }
            other => panic!("{id}: entryAfter is {other:?}"),
        }

        // One push per result entry, in result order, and nothing else.
        let want_emits: Vec<(String, Vec<Value>)> = want_games
            .iter()
            .map(|g| ("pushGameToLibrary".to_string(), vec![g.to_value()]))
            .collect();
        assert_eq!(
            fx.recording.take_emits(),
            want_emits,
            "{id}: step {n}: pushes"
        );
        assert_eq!(
            reply.upserts, want_games,
            "{id}: step {n}: the reply's upserts are the pushed entries"
        );
        let golden_pushes: Vec<Value> = jarr(step, "emits")
            .iter()
            .map(|e| jarr(e, "args")[0].to_value())
            .collect();
        if !is_delta {
            let sent: Vec<Value> = want_emits.iter().map(|(_, a)| a[0].clone()).collect();
            assert_eq!(sent, golden_pushes, "{id}: step {n}: the TS pushes");
        }

        // One coalesced write of each file. The store skips a write that would leave the bytes as they
        // are (the same result applied twice), so a file whose bytes did not move saw none, where the TS
        // wrote it again.
        for (name, store, seen) in [
            (
                "steam_library",
                "store_cache/steam_library",
                &counts.library,
            ),
            ("steam_sync", "store_cache/steam_sync", &counts.sync),
        ] {
            let want = if fx.file_text(name) == text_before[name] {
                0
            } else {
                ts_writes_to(step, store)
            };
            assert_eq!(
                seen.load(Ordering::SeqCst),
                want,
                "{id}: step {n}: writes of {name}"
            );
        }

        let sha = step.get("fileSha256").expect("fileSha256");
        for name in ["steam_library", "steam_sync"] {
            let want = jopt_str(sha, name).map(str::to_string);
            let got = fx.file_text(name).map(|t| sha256_hex(&t));
            if is_delta && name == "steam_library" {
                assert_ne!(
                    got, want,
                    "{id}: step {n}: a named delta must differ in bytes"
                );
            } else {
                assert_eq!(got, want, "{id}: step {n}: bytes of {name}");
            }
        }
        compared += 1;
    }
    compared
}

/// The tracer on its own, so a failure names the point of the plan before the corpus runs.
#[tokio::test]
async fn the_tracer_keeps_the_install_that_landed_during_the_refresh() {
    let cases = slice_cases("refresh_apply");
    let (id, case) = cases
        .iter()
        .find(|(id, _)| id == TRACER)
        .expect("the tracer case is recorded");
    let compared = replay_case(id, case, false).await;
    assert_eq!(compared, jarr(case, "steps").len());
    // The merged entry keeps the live install the overlay patched in.
    let step = &jarr(case, "steps")[0];
    let after = step.get("entryAfter").expect("entryAfter");
    assert_eq!(after.get("is_installed"), Some(&Json::Bool(true)));
}

#[tokio::test]
async fn golden_refresh_apply_replays_every_recorded_case() {
    let cases = slice_cases("refresh_apply");
    let (count, floor) = manifest("refresh_apply");
    assert_eq!(cases.len() as u64, count, "every recorded case is a file");
    assert!(
        cases.len() as u64 >= floor,
        "{} cases, the floor is {floor}",
        cases.len()
    );
    let deltas = delta_ids("refresh_apply");
    for id in &deltas {
        assert!(
            cases.iter().any(|(c, _)| c == id),
            "deltas.json names a case that does not exist: {id}"
        );
    }
    let mut compared = 0;
    for (id, case) in &cases {
        let steps = replay_case(id, case, deltas.contains(id)).await;
        assert_eq!(
            steps,
            jarr(case, "steps").len(),
            "{id}: every step compared"
        );
        compared += 1;
    }
    report(&format!(
        "golden refresh_apply: compared {compared} floor {floor}"
    ));
}

/// The last scripted reply that carries a game: the one the TS wrote when it did write.
fn applied_game(input: &Json) -> Option<&Json> {
    jarr(input, "replies")
        .iter()
        .rev()
        .filter_map(|r| r.get("reply")?.get("result"))
        .find(|r| matches!(jopt_str(r, "kind"), Some("enriched" | "delisted")))
        .and_then(|r| r.get("game"))
}

/// Replays one enrichment case. Every case has one step.
async fn replay_enrichment(id: &str, case: &Json, is_delta: bool) {
    let fx = Fixture::new(HostPlatform::Mac);
    let (library, synced_at) = seed_of(case);
    fx.seed(&library, synced_at);
    let owner = fx.open(tokio::runtime::Handle::current());
    let steps = jarr(case, "steps");
    assert_eq!(steps.len(), 1, "{id}: one step");
    let step = &steps[0];
    let input = step.get("input").expect("input");
    let app_id = jstr(input, "appId");

    // What landed while the fetch ran: an install poll writing the live entry.
    let mut live_entry: Option<Json> = None;
    for reply in jarr(input, "replies") {
        if let Some(Json::Arr(entries)) = reply.get("liveEntries") {
            for entry in entries {
                live_set(&owner, entry);
                live_entry = Some(entry.clone());
            }
        }
    }
    fx.recording.take_emits();

    let golden_pushes: Vec<Value> = jarr(step, "emits")
        .iter()
        .filter(|e| jstr(e, "channel") == "pushGameToLibrary")
        .map(|e| jarr(e, "args")[0].clone().to_value())
        .collect();
    if !golden_pushes.is_empty() {
        let game = applied_game(input).expect("a push means the TS applied a game");
        owner.apply_enrichment(app_id, game.clone());
    }
    let written = WRITTEN.contains(&id);
    assert_eq!(
        owner.is_dirty(),
        written,
        "{id}: an enriched entry waits for a write, and nothing else does"
    );
    assert_eq!(owner.persist_writes(), 0, "{id}: not written yet");
    if written {
        assert!(
            owner.flush(std::time::Duration::from_secs(10)),
            "{id}: flush"
        );
        assert_eq!(owner.persist_writes(), 1, "{id}: one flush is one write");
    }

    let golden_after = step.get("entryAfter").expect("entryAfter");
    let (want_after, want_pushes): (Option<Json>, Vec<Value>) = if !is_delta {
        let after = match golden_after {
            Json::Null => None,
            other => Some(other.clone()),
        };
        (after, golden_pushes.clone())
    } else if id.ends_with("absent-entry") {
        // The TS creates the entry from the caller's copy; the owner never fabricates one.
        (None, Vec::new())
    } else if id.ends_with("install-moved-during-fetch") {
        // The TS writes the game built before the fetch over the live entry and reverts the install;
        // the owner keeps the live install group. The reference is the TS entry with the live entry's
        // install keys.
        let live = live_entry.expect("the case moves the install during the fetch");
        let mut want = golden_after.clone();
        if let (Json::Obj(w), Json::Obj(l)) = (&mut want, &live) {
            for key in ["is_installed", "install"] {
                w.insert_js(key, l.get(key).expect("live install key").clone());
            }
        }
        let push = vec![want.to_value()];
        (Some(want), push)
    } else {
        panic!("{id}: a delta without a reference");
    };
    assert_eq!(owner.get(app_id), want_after, "{id}: entry");
    let got_pushes: Vec<Value> = fx
        .recording
        .take_emits()
        .into_iter()
        .map(|(channel, args)| {
            assert_eq!(
                channel, "pushGameToLibrary",
                "{id}: only the entry is pushed"
            );
            args[0].clone()
        })
        .collect();
    assert_eq!(got_pushes, want_pushes, "{id}: pushes");
    if is_delta {
        assert_ne!(
            Some(owner.get(app_id)),
            Some(match golden_after {
                Json::Null => None,
                other => Some(other.clone()),
            }),
            "{id}: a named delta must differ from the TS"
        );
    }

    // The TS persisted no library bytes for enrichment. The owner writes an enriched entry: the file is the
    // recorded one with its game replaced by the entry the owner holds (which, for `install-moved-during-
    // fetch`, carries the LIVE install group, so the bytes prove an install that landed during the fetch is
    // kept on disk). Every case that is not written keeps the recorded digest, and an absent app never
    // reaches the file.
    let sha = step.get("fileSha256").expect("fileSha256");
    let recorded_library = jopt_str(sha, "steam_library").map(str::to_string);
    let want_library = if written {
        let held = want_after.clone().expect("a written case holds its entry");
        let games: Vec<Json> = library
            .iter()
            .map(|g| {
                if g.get("app_name") == held.get("app_name") {
                    held.clone()
                } else {
                    g.clone()
                }
            })
            .collect();
        let built = Some(sha256_hex(&library_text_after(step, &games)));
        assert_ne!(
            built, recorded_library,
            "{id}: a written case differs from the recording"
        );
        built
    } else {
        recorded_library
    };
    assert_eq!(
        fx.file_text("steam_library").map(|t| sha256_hex(&t)),
        want_library,
        "{id}: bytes of steam_library"
    );
    assert_eq!(
        fx.file_text("steam_sync").map(|t| sha256_hex(&t)),
        jopt_str(sha, "steam_sync").map(str::to_string),
        "{id}: bytes of steam_sync"
    );
}

#[tokio::test]
async fn golden_enrichment_replays_every_recorded_case() {
    let cases = slice_cases("enrichment");
    let (count, floor) = manifest("enrichment");
    assert_eq!(cases.len() as u64, count, "every recorded case is a file");
    assert!(
        cases.len() as u64 >= floor,
        "{} cases, the floor is {floor}",
        cases.len()
    );
    let deltas = delta_ids("enrichment");
    for id in &deltas {
        assert!(
            cases.iter().any(|(c, _)| c == id),
            "deltas.json names a case that does not exist: {id}"
        );
    }
    // Two named lists: the cases whose entry differs from the TS and the cases the owner writes. Together
    // they are exactly the keys of deltas.json.
    let named: std::collections::BTreeSet<String> = ENTRY_DELTAS
        .iter()
        .chain(WRITTEN.iter())
        .map(|id| id.to_string())
        .collect();
    assert_eq!(named, deltas, "the two lists are the keys of deltas.json");
    let mut compared = 0;
    for (id, case) in &cases {
        replay_enrichment(id, case, ENTRY_DELTAS.contains(&id.as_str())).await;
        compared += 1;
    }
    report(&format!(
        "golden enrichment: compared {compared} floor {floor}"
    ));
}
