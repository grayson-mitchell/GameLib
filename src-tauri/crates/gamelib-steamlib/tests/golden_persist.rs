//! Replays `golden/persist` against the owner: the bytes of `steam_library.json` and
//! `steam_sync.json` the TS wrote, for every case, except the one named delta (D-08: Rust truncates a
//! string over the entry bound, the TS drops it on a Refresh and writes it as it came on an install
//! event).
//!
//! The persist goldens drive three TS ops. `pollInstalled` is replayed through the real
//! `install_set`. `refreshApply` is the Refresh apply of a later plan: its entries are rebuilt here from
//! the recorded input (truncate, then strip, as D-08 orders them) and handed to `replace_entries`.
//! `markNativeInstallStarted` is the resume group's op, also a later plan: the recorded post-state is
//! handed to `replace_entries` with the `Immediate` class, which is the persistence behaviour this
//! file pins. What is compared is always the owner's entries and the bytes on disk.

mod common;

use std::time::Duration;

use common::*;
use gamelib_steamlib::entry::{clamp_entry, strip_invalid_optional, STRING_MAX_CODE_POINTS};
use gamelib_steamlib::groups::{AcfSource, InstallFields};
use gamelib_steamlib::owner::HostPlatform;
use gamelib_steamlib::persist::PersistClass;
use gamelib_store::json::{Json, Obj};

/// The cases the TS oracle ran with `freshStores`: the library Map was seeded but no store file
/// existed, so the first write is the file's first write (envelope and timestamp arrive with it).
const FRESH_STORES: [&str; 2] = [
    "persist--envelope-and-timestamp",
    "persist--steam-sync-synced-at",
];

/// An independent reference for the D-08 truncation, so the delta is checked against something that is
/// not the code under test.
fn truncated(value: &Json) -> Json {
    match value {
        Json::Str(s) => Json::Str(s.chars().take(STRING_MAX_CODE_POINTS).collect()),
        Json::Arr(items) => Json::Arr(items.iter().map(truncated).collect()),
        Json::Obj(o) => {
            let mut out = Obj::new();
            for (k, v) in o.iter() {
                out.insert_js(k.clone(), truncated(v));
            }
            Json::Obj(out)
        }
        other => other.clone(),
    }
}

fn games_of(file: &Json) -> Vec<Json> {
    jarr(file, "games").to_vec()
}

fn written_games(fx: &Fixture) -> Vec<Json> {
    let text = fx.file_text("steam_library").expect("steam_library.json");
    games_of(&gamelib_store::json::parse(text.as_bytes()).expect("parse written file"))
}

/// Replays one case; returns whether it was a delta case.
fn replay(id: &str, case: &Json, handle: tokio::runtime::Handle, deltas: &[String]) -> bool {
    let is_delta = deltas.iter().any(|d| d == id);
    let fx = Fixture::new(HostPlatform::Mac);
    let (library, synced_at) = seed_of(case);
    let owner = if FRESH_STORES.contains(&id) {
        let owner = fx.open(handle);
        owner.replace_entries(library.clone(), PersistClass::Skip);
        assert!(!owner.is_dirty(), "{id}: a Skip op leaves nothing to write");
        owner
    } else {
        fx.seed(&library, synced_at);
        fx.open(handle)
    };
    let steps = jarr(case, "steps");
    assert_eq!(steps.len(), 1, "{id}: every persist case has one step");
    let step = &steps[0];
    let input = step.get("input").expect("input");
    let golden_lib = step
        .get("fileText")
        .and_then(|t| jopt_str(t, "steam_library"));
    // What the owner must hold afterwards when the case is a delta: the TS state, truncated.
    let mut expected_games: Option<Vec<Json>> = None;

    match jstr(input, "op") {
        "markNativeInstallStarted" => {
            let post = step
                .get("files")
                .and_then(|f| f.get("steam_library"))
                .expect("files");
            owner.replace_entries(games_of(post), PersistClass::Immediate);
            // Immediate: the bytes are on disk before anything flushes.
            assert_eq!(
                owner.persist_writes(),
                1,
                "{id}: written before the op returned"
            );
            assert_eq!(
                fx.file_text("steam_library").as_deref(),
                golden_lib,
                "{id}: bytes on disk right after an Immediate op"
            );
        }
        "refreshApply" => {
            let games: Vec<Json> = jarr(input, "games")
                .iter()
                .map(|g| {
                    let mut g = g.clone();
                    clamp_entry(&mut g);
                    strip_invalid_optional(&g)
                })
                .collect();
            expected_games = Some(jarr(input, "games").iter().map(truncated).collect());
            owner.replace_entries(games, PersistClass::Coalesced);
            owner.set_synced_at(PINNED_NOW_MS);
        }
        "pollInstalled" => {
            let event = input.get("event").expect("event");
            owner.install_set(
                jstr(event, "appId"),
                &InstallFields {
                    install_path: jstr(event, "installPath").to_string(),
                    size_on_disk: jstr(event, "sizeOnDisk").to_string(),
                    buildid: jopt_str(event, "buildid").map(str::to_string),
                    source: AcfSource::parse(jstr(event, "source")),
                },
                PersistClass::Coalesced,
            );
            let after = step.get("entryAfter").expect("entryAfter");
            expected_games = Some(vec![truncated(after)]);
        }
        other => panic!("{id}: unknown op `{other}`"),
    }
    assert!(owner.flush(Duration::from_secs(10)), "{id}: flush");

    // The sync file is never a delta.
    let want_sync = step.get("fileText").and_then(|t| jopt_str(t, "steam_sync"));
    assert_eq!(
        fx.file_text("steam_sync").as_deref(),
        want_sync,
        "{id}: bytes of steam_sync"
    );

    if is_delta {
        let expected = expected_games.expect("a delta case names its expected state");
        let (held, _) = owner.snapshot();
        assert_eq!(held, expected, "{id}: entries are the TS state, truncated");
        assert_eq!(
            written_games(&fx),
            expected,
            "{id}: the file holds the truncated entries"
        );
        assert_ne!(
            fx.file_text("steam_library").as_deref(),
            golden_lib,
            "{id}: a named delta must differ from the TS bytes (else it is not a delta)"
        );
    } else {
        assert_eq!(
            fx.file_text("steam_library").as_deref(),
            golden_lib,
            "{id}: bytes of steam_library"
        );
        let sha = step.get("fileSha256").expect("fileSha256");
        let got = fx.file_text("steam_library").map(|t| sha256_hex(&t));
        assert_eq!(
            got.as_deref(),
            jopt_str(sha, "steam_library"),
            "{id}: sha256"
        );
    }
    is_delta
}

#[tokio::test]
async fn golden_persist_replays_every_case_byte_for_byte_except_the_named_delta() {
    let cases = slice_cases("persist");
    let (count, floor) = manifest("persist");
    let delta_keys: Vec<String> = delta_ids("persist").into_iter().collect();
    assert!(
        delta_keys
            .iter()
            .any(|k| k == "string-over-bound-truncated"),
        "deltas.json names string-over-bound-truncated"
    );
    let case_deltas: Vec<String> = delta_keys
        .iter()
        .filter(|k| k.starts_with("persist--"))
        .cloned()
        .collect();
    for id in &case_deltas {
        assert!(
            cases.iter().any(|(c, _)| c == id),
            "deltas.json names a case that does not exist: {id}"
        );
    }

    let mut compared = 0u64;
    let mut deltas_seen = 0usize;
    for (id, case) in &cases {
        if replay(id, case, tokio::runtime::Handle::current(), &case_deltas) {
            deltas_seen += 1;
        }
        compared += 1;
    }
    assert_eq!(
        deltas_seen,
        case_deltas.len(),
        "every named delta case was replayed as a delta"
    );
    assert_eq!(compared, count, "every case in the manifest was replayed");
    assert!(
        compared >= floor,
        "the replay compared fewer cases than the floor"
    );
    report(&format!(
        "golden persist: compared {compared} floor {floor}"
    ));
}
