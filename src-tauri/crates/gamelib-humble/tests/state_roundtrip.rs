//! D-07 at the store layer (94-19): the Rust writer cannot rewrite a user's Humble state differently from
//! the TypeScript.
//!
//! Every expected byte here is a recorded TypeScript byte (94-08 `golden/state`, 94-09 `golden/user`),
//! never typed in this file:
//!
//! - `all-eleven-files-populated-by-real-flows` seeds all eleven files. For each, the typed read is
//!   written straight back (a no-op that leaves the bytes), then rewritten a minute later (the bytes must
//!   move, which proves the write really persisted through the host) and rewritten at the original clock
//!   (the bytes must equal the TypeScript's again, key order, number text and `__timestamp` and all).
//! - `noop-sync-within-a-second` and `noop-sync-a-minute-later` replay the sync's own store writes (the
//!   sync timestamp, and the library entries a minute later) over the `before` bytes and compare every
//!   file with the `after` bytes and the golden's `changed` set.
//! - `legacy-notified-expiration-is-backfilled-to-a-composite-key` runs the digest's backfill over the
//!   legacy bytes.
//! - the Rust-only corrupt case (FND-06, 85 D-05) and the disconnect clear set (94-09's
//!   `disconnect-wipes-credentials-and-keeps-the-user-state`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gamelib_core::clock::Clock;
use gamelib_core::shutdown::Shutdown;
use gamelib_humble::ctx::{HumbleCtx, Platform};
use gamelib_humble::expiration_alerts::{
    detect_and_notify_expiration_transitions, AlertKey, AlertOptions,
};
use gamelib_humble::http::NoHttp;
use gamelib_humble::stores::{
    append_audit, clear_on_disconnect, load_app_ids, load_audit, load_config, load_library,
    load_local_redeemed, load_notified_expirations, load_stamps, load_sync_state, patch_sync_state,
    put_app_id, put_audit, put_library_entry, put_local_redeemed, put_notified_expiration,
    put_stamp, set_config_flag, set_username, AuditRecord, ConfigFlag, HumbleStore, StampStore,
    StoreRead, SyncPatch, WriteError, CLEAR_ON_DISCONNECT,
};
use gamelib_store::host::StoreHost;
use gamelib_testutil::FakeHome;
use serde::Deserialize;
use serde_json::Value;

/// 2026-11-24T12:00:00Z, the instant the TypeScript harness pinned its clock to.
const BASE_MS: u64 = 1_795_521_600_000;

const SEVEN_USER_STATE: [HumbleStore; 7] = [
    HumbleStore::Revealed,
    HumbleStore::OwnershipOverride,
    HumbleStore::GiftedAt,
    HumbleStore::Audit,
    HumbleStore::LocalRedeemed,
    HumbleStore::NotifiedExpiration,
    HumbleStore::SettleDeclined,
];

struct PinnedClock(u64);

impl Clock for PinnedClock {
    fn now_ms(&self) -> u64 {
        self.0
    }
}

fn golden(rel: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/golden")
        .join(rel);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn rel_of(store: HumbleStore) -> String {
    format!("{}/{}.json", store.dir(), store.name())
}

fn path_of(home: &FakeHome, rel: &str) -> PathBuf {
    let mut path = home.root().to_path_buf();
    for part in rel.split('/') {
        path.push(part);
    }
    path
}

fn seed(home: &FakeHome, rel: &str, bytes: &[u8]) {
    let path = path_of(home, rel);
    fs::create_dir_all(path.parent().expect("a state file has a parent")).unwrap();
    fs::write(path, bytes).unwrap();
}

fn read_bytes(home: &FakeHome, rel: &str) -> Option<Vec<u8>> {
    fs::read(path_of(home, rel)).ok()
}

fn read_text(home: &FakeHome, rel: &str) -> String {
    String::from_utf8(read_bytes(home, rel).unwrap_or_else(|| panic!("{rel} was not written")))
        .unwrap()
}

fn ctx_at(home: &FakeHome, now_ms: u64) -> HumbleCtx {
    HumbleCtx::new(
        Arc::new(StoreHost::new()),
        home.root().to_path_buf(),
        Arc::new(PinnedClock(now_ms)),
        Platform::Linux,
        Shutdown::new(),
        Arc::new(NoHttp),
    )
}

/// `{ "<rel>": {"utf8": "..."} }` as rel to text.
fn utf8_files(map: &Value) -> BTreeMap<String, String> {
    map.as_object()
        .expect("a map of files")
        .iter()
        .map(|(rel, v)| {
            (
                rel.clone(),
                v["utf8"].as_str().expect("a file text").to_string(),
            )
        })
        .collect()
}

fn seed_all(home: &FakeHome, files: &BTreeMap<String, String>) {
    for (rel, text) in files {
        seed(home, rel, text.as_bytes());
    }
}

fn ok<T>(read: StoreRead<T>, what: &str) -> T {
    match read {
        StoreRead::Ok(value) => value,
        other => panic!("{what} did not read: {:?}", other.ok().is_some()),
    }
}

fn whole(n: f64) -> u64 {
    assert!(
        n.fract() == 0.0 && n >= 0.0,
        "{n} is a whole millisecond count"
    );
    n as u64
}

/// The typed read of `which`, written straight back through the typed write at `now_ms`.
fn rewrite(ctx: &HumbleCtx, which: HumbleStore, now_ms: u64) {
    match which {
        HumbleStore::Config => {
            let config = ok(load_config(ctx), "config");
            set_config_flag(ctx, ConfigFlag::IsLoggedIn, config.is_logged_in).unwrap();
            if let Some(expired) = config.expired {
                set_config_flag(ctx, ConfigFlag::Expired, expired).unwrap();
            }
            if let Some(degraded) = config.encryption_degraded {
                set_config_flag(ctx, ConfigFlag::EncryptionDegraded, degraded).unwrap();
            }
            if let Some(name) = &config.username {
                set_username(ctx, name).unwrap();
            }
        }
        HumbleStore::Library => {
            for (key, entry) in ok(load_library(ctx), "library") {
                put_library_entry(ctx, &key, &entry, now_ms).unwrap();
            }
        }
        HumbleStore::Sync => {
            let state = ok(load_sync_state(ctx), "sync");
            let mut patch = SyncPatch::new()
                .synced_at(state.synced_at.map(whole))
                .sync_error(&state.sync_error);
            if let Some(until) = state.cooldown_until {
                patch = patch.cooldown_until(whole(until));
            }
            if let Some(version) = state.classifier_version {
                patch = patch.classifier_version(whole(version) as u32);
            }
            patch_sync_state(ctx, &patch, now_ms).unwrap();
        }
        HumbleStore::Revealed
        | HumbleStore::OwnershipOverride
        | HumbleStore::GiftedAt
        | HumbleStore::SettleDeclined => {
            let which = match which {
                HumbleStore::Revealed => StampStore::Revealed,
                HumbleStore::OwnershipOverride => StampStore::OwnershipOverride,
                HumbleStore::GiftedAt => StampStore::GiftedAt,
                _ => StampStore::SettleDeclined,
            };
            for (key, at) in ok(load_stamps(ctx, which), "stamps") {
                put_stamp(ctx, which, &key, whole(at), now_ms).unwrap();
            }
        }
        HumbleStore::LocalRedeemed => {
            for (key, record) in ok(load_local_redeemed(ctx), "local redeemed") {
                put_local_redeemed(ctx, &key, whole(record.redeemed_at), record.source, now_ms)
                    .unwrap();
            }
        }
        HumbleStore::NotifiedExpiration => {
            for (key, expiration) in ok(load_notified_expirations(ctx), "notified") {
                put_notified_expiration(ctx, &key, &expiration, now_ms).unwrap();
            }
        }
        HumbleStore::Audit => {
            for (key, records) in ok(load_audit(ctx), "audit") {
                put_audit(ctx, &key, &records, now_ms).unwrap();
            }
        }
        HumbleStore::SteamAppId => {
            for (key, entry) in ok(load_app_ids(ctx), "app ids") {
                put_app_id(ctx, &key, &entry, now_ms).unwrap();
            }
        }
    }
}

#[test]
fn every_humble_file_written_back_through_the_host_is_byte_identical() {
    let case = golden("state/all-eleven-files-populated-by-real-flows.json");
    let files = utf8_files(&case["stateAfter"]);
    assert_eq!(files.len(), 11, "the golden holds all eleven files");

    let mut identical = 0;
    let mut forced = 0;
    for which in HumbleStore::ALL {
        let rel = rel_of(which);
        let before = files
            .get(&rel)
            .unwrap_or_else(|| panic!("{rel} is not in the golden"));
        let home = FakeHome::new("humble-roundtrip-");
        seed(&home, &rel, before.as_bytes());
        let ctx = ctx_at(&home, BASE_MS);

        // The typed read, written straight back at the recorded clock: nothing changes.
        rewrite(&ctx, which, BASE_MS);
        assert_eq!(&read_text(&home, &rel), before, "{rel}: a no-op write-back");
        identical += 1;

        // A change that really persists, then the original again: the host's serializer reproduces the
        // TypeScript's bytes for the whole document.
        if which == HumbleStore::Config {
            let was = ok(load_config(&ctx), "config").is_logged_in;
            set_config_flag(&ctx, ConfigFlag::IsLoggedIn, !was).unwrap();
            assert_ne!(&read_text(&home, &rel), before, "{rel}: the flip persisted");
            set_config_flag(&ctx, ConfigFlag::IsLoggedIn, was).unwrap();
        } else {
            rewrite(&ctx, which, BASE_MS + 60_000);
            assert_ne!(
                &read_text(&home, &rel),
                before,
                "{rel}: a minute later moves the timestamps"
            );
            rewrite(&ctx, which, BASE_MS);
        }
        forced += 1;
        assert_eq!(
            &read_text(&home, &rel),
            before,
            "{rel}: written, changed and restored through the host"
        );
    }
    assert_eq!(identical, 11);
    assert_eq!(forced, 11);
}

#[test]
fn the_host_keeps_a_field_it_does_not_know() {
    // A record some other writer gave an extra field: the typed write patches its own field and leaves
    // the rest, in place.
    let home = FakeHome::new("humble-unknown-");
    seed(
        &home,
        "store_cache/humble_revealed.json",
        b"{\n\t\"portal_steam\": {\n\t\t\"revealedAt\": 5,\n\t\t\"note\": \"kept\"\n\t}\n}",
    );
    let ctx = ctx_at(&home, BASE_MS);
    put_stamp(&ctx, StampStore::Revealed, "portal_steam", 9, BASE_MS).unwrap();
    let text = read_text(&home, "store_cache/humble_revealed.json");
    assert!(
        text.contains("\"revealedAt\": 9,\n\t\t\"note\": \"kept\""),
        "{text}"
    );
}

#[test]
fn an_audit_line_is_appended_and_a_foreign_value_is_refused() {
    let home = FakeHome::new("humble-audit-");
    seed(
        &home,
        "store_cache/humble_audit.json",
        b"{\n\t\"a:b\": \"not an array\"\n}",
    );
    let ctx = ctx_at(&home, BASE_MS);
    let record = AuditRecord {
        event: "reveal".into(),
        at: BASE_MS,
        outcome: Some("ok".into()),
        title: "Fake Game One".into(),
        platform: "steam".into(),
    };
    match append_audit(&ctx, "a:b", &record, BASE_MS) {
        Err(WriteError::Io(e)) => assert_eq!(e.kind(), std::io::ErrorKind::InvalidData),
        other => panic!("a non-array audit entry must be refused, got {other:?}"),
    }
    assert!(read_text(&home, "store_cache/humble_audit.json").contains("not an array"));

    append_audit(&ctx, "fresh:key", &record, BASE_MS).unwrap();
    let audit = ok(load_audit(&ctx), "audit");
    let fresh = audit.iter().find(|(k, _)| k == "fresh:key").unwrap();
    assert_eq!(fresh.1.len(), 1);
    assert_eq!(fresh.1[0].str_field("event"), Some("reveal"));
}

/// The synced-at, error and classifier version of the last `humbleSyncStateChanged` a case pushed.
fn last_sync_state(case: &Value) -> Value {
    case["calls"]
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .flat_map(|call| call["events"].as_array().unwrap().iter().rev())
        .find(|event| event["channel"] == "humbleSyncStateChanged")
        .map(|event| event["payload"].clone())
        .expect("the case pushed a sync state")
}

/// One `{before, after}` pair per file of a no-op sync golden.
fn before_after(case: &Value) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let files = case["result"]["files"].as_object().expect("files");
    let pick = |side: &str| {
        files
            .iter()
            .map(|(rel, v)| {
                (
                    rel.clone(),
                    v[side]["utf8"].as_str().expect("file text").to_string(),
                )
            })
            .collect::<BTreeMap<_, _>>()
    };
    (pick("before"), pick("after"))
}

/// The sync's own writes: the sync state, and the library entries when the clock moved a minute.
fn replay_sync_writes(ctx: &HumbleCtx, state: &Value, with_library: bool) {
    let synced_at = state["syncedAt"].as_u64().expect("syncedAt");
    let mut patch = SyncPatch::new()
        .synced_at(Some(synced_at))
        .sync_error(state["syncError"].as_str().expect("syncError"));
    if let Some(version) = state["classifierVersion"].as_u64() {
        patch = patch.classifier_version(version as u32);
    }
    if with_library {
        for (key, entry) in ok(load_library(ctx), "library") {
            put_library_entry(ctx, &key, &entry, synced_at).unwrap();
        }
    }
    patch_sync_state(ctx, &patch, synced_at).unwrap();
}

fn compare_to_after(
    case_name: &str,
    home: &FakeHome,
    after: &BTreeMap<String, String>,
    changed: &BTreeSet<String>,
    before: &BTreeMap<String, String>,
) {
    let mut moved = BTreeSet::new();
    for (rel, want) in after {
        let got = read_text(home, rel);
        assert_eq!(&got, want, "{case_name}: {rel}");
        if got != before[rel] {
            moved.insert(rel.clone());
        }
    }
    assert_eq!(&moved, changed, "{case_name}: the files that changed");
}

#[test]
fn a_sync_inside_a_second_changes_only_the_sync_timestamp() {
    let case = golden("state/noop-sync-within-a-second-changes-only-humble-sync.json");
    let (before, after) = before_after(&case);
    assert_eq!(before.len(), 11);
    let changed: BTreeSet<String> = case["result"]["changed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(changed.len(), 1, "the golden changes one file");

    let home = FakeHome::new("humble-sync-ts-");
    seed_all(&home, &before);
    let state = last_sync_state(&case);
    let ctx = ctx_at(&home, state["syncedAt"].as_u64().unwrap());
    replay_sync_writes(&ctx, &state, false);
    compare_to_after(
        "noop-sync-within-a-second",
        &home,
        &after,
        &changed,
        &before,
    );
}

#[test]
fn a_sync_a_minute_later_rewrites_the_library_and_sync_timestamps_only() {
    let case = golden("state/noop-sync-a-minute-later-rewrites-the-timestamps.json");
    let (before, after) = before_after(&case);
    assert_eq!(before.len(), 11);
    let changed: BTreeSet<String> = case["result"]["changed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_string())
        .collect();
    assert_eq!(changed.len(), 2, "the golden changes two files");

    let home = FakeHome::new("humble-sync-min-");
    seed_all(&home, &before);
    let state = last_sync_state(&case);
    let ctx = ctx_at(&home, state["syncedAt"].as_u64().unwrap());
    replay_sync_writes(&ctx, &state, true);
    compare_to_after("noop-sync-a-minute-later", &home, &after, &changed, &before);
}

#[derive(Deserialize)]
struct RecordedKey {
    gamekey: String,
    #[serde(rename = "machineName")]
    machine_name: String,
    title: String,
    expiration: Option<String>,
}

#[test]
fn the_legacy_notified_record_is_backfilled_to_the_recorded_bytes() {
    let case = golden("state/legacy-notified-expiration-is-backfilled-to-a-composite-key.json");
    let result = &case["result"];
    let rel = result["path"].as_str().expect("the golden names its file");
    let before = result["before"]["utf8"].as_str().expect("before");
    let after = result["after"]["utf8"].as_str().expect("after");
    assert_ne!(before, after);

    let last = case["calls"].as_array().unwrap().last().unwrap();
    let keys: Vec<RecordedKey> = serde_json::from_value(
        last["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["channel"] == "humbleKeysUpdated")
            .expect("the second sync published its keys")["payload"]
            .clone(),
    )
    .unwrap();
    let synced_at = last_sync_state(&case)["syncedAt"].as_u64().unwrap();

    let home = FakeHome::new("humble-legacy-");
    seed(&home, rel, before.as_bytes());
    let ctx = ctx_at(&home, synced_at);
    let keys: Vec<AlertKey> = keys
        .into_iter()
        .map(|k| AlertKey {
            gamekey: k.gamekey,
            machine_name: k.machine_name,
            title: k.title,
            expiration: k.expiration,
        })
        .collect();
    let opts = AlertOptions {
        suppress_notifications: false,
        notify_humble_expirations: true,
        steam_deck_game_mode: false,
    };
    let outcome = detect_and_notify_expiration_transitions(&ctx, &keys, &opts);
    assert_eq!(outcome.write_failures, 0);
    assert!(!outcome.store_unavailable);
    assert_eq!(read_text(&home, rel), after, "the after-backfill bytes");
}

/// The floor: the state golden directory is what its manifest says, and this file replays the ones that
/// have a byte comparison (the unrecorded ones are the digest's own, replayed by `golden_alerts`).
#[test]
fn the_state_golden_set_is_the_manifest_set() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/golden/state");
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("MANIFEST.json")).unwrap()).unwrap();
    let count = fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter(|e| e.file_name() != "MANIFEST.json")
        .count();
    assert_eq!(count as u64, manifest["count"].as_u64().unwrap());
    assert!(count as u64 >= manifest["floor"].as_u64().unwrap());
    for name in [
        "all-eleven-files-populated-by-real-flows",
        "noop-sync-within-a-second-changes-only-humble-sync",
        "noop-sync-a-minute-later-rewrites-the-timestamps",
        "legacy-notified-expiration-is-backfilled-to-a-composite-key",
        "corrupt-state-file-is-a-rust-only-case",
    ] {
        assert!(dir.join(format!("{name}.json")).is_file(), "{name}");
    }
}

// ------------------------------------------------------------------------------------------------
// Task 2: a corrupt file is kept, and disconnect clears exactly what the TypeScript cleared
// ------------------------------------------------------------------------------------------------

/// The `.corrupt.` copies the host left beside `rel`, as bytes.
fn aside_copies(home: &FakeHome, rel: &str) -> Vec<Vec<u8>> {
    let dir = path_of(home, rel);
    let dir = dir.parent().unwrap();
    let stem = Path::new(rel).file_stem().unwrap().to_string_lossy();
    let prefix = format!("{stem}.corrupt.");
    let mut copies: Vec<Vec<u8>> = fs::read_dir(dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix))
        .map(|e| fs::read(e.path()).unwrap())
        .collect();
    copies.sort();
    copies
}

fn corrupt_inputs() -> BTreeMap<String, Vec<u8>> {
    let case = golden("state/corrupt-state-file-is-a-rust-only-case.json");
    assert_eq!(case["rustOnly"], "FND-06 copy-aside, 85 D-05");
    case["corruptInputs"]
        .as_object()
        .expect("corrupt inputs")
        .iter()
        .map(|(rel, v)| (rel.clone(), v.as_str().unwrap().as_bytes().to_vec()))
        .collect()
}

/// Every typed way of writing `which`, each of which must refuse an unreadable file.
fn write_attempts(ctx: &HumbleCtx, which: HumbleStore) -> Vec<Result<(), WriteError>> {
    match which {
        HumbleStore::Config => vec![
            set_config_flag(ctx, ConfigFlag::IsLoggedIn, true),
            set_username(ctx, "someone"),
        ],
        HumbleStore::Library => {
            vec![put_library_entry(
                ctx,
                "fake-gamekey-0001",
                &gamelib_humble::stores::Entry::default(),
                BASE_MS,
            )]
        }
        HumbleStore::Revealed => vec![put_stamp(ctx, StampStore::Revealed, "k", 1, BASE_MS)],
        HumbleStore::Audit => vec![append_audit(
            ctx,
            "k",
            &AuditRecord {
                event: "reveal".into(),
                at: 1,
                outcome: None,
                title: "t".into(),
                platform: "steam".into(),
            },
            BASE_MS,
        )],
        _ => unreachable!("only the stores this test names"),
    }
}

#[test]
fn a_corrupt_user_state_file_is_copied_aside_and_never_reset() {
    let inputs = corrupt_inputs();
    assert!(inputs.len() >= 2, "the golden names a library and a config");

    // The golden's two files, plus `humble_revealed` fed the library's corrupt bytes (the plan's case).
    let mut cases: Vec<(HumbleStore, String, Vec<u8>)> = Vec::new();
    for (rel, bytes) in &inputs {
        let which = HumbleStore::ALL
            .into_iter()
            .find(|s| &rel_of(*s) == rel)
            .unwrap_or_else(|| panic!("{rel} is not a Humble file"));
        cases.push((which, rel.clone(), bytes.clone()));
    }
    let library_bytes = inputs["store_cache/humble_library.json"].clone();
    cases.push((
        HumbleStore::Revealed,
        rel_of(HumbleStore::Revealed),
        library_bytes.clone(),
    ));
    cases.push((
        HumbleStore::Audit,
        rel_of(HumbleStore::Audit),
        library_bytes,
    ));

    for (which, rel, corrupt) in &cases {
        let home = FakeHome::new("humble-corrupt-");
        seed(&home, rel, corrupt);
        let ctx = ctx_at(&home, BASE_MS);

        // The read says unreadable: it is not "empty".
        match which.open_checked(&ctx) {
            StoreRead::Unreadable(un) => assert_eq!(un.store, *which, "{rel}"),
            other => panic!(
                "{rel}: expected Unreadable, got ok={}",
                other.ok().is_some()
            ),
        }
        let unreadable = match which {
            HumbleStore::Config => load_config(&ctx).is_unreadable(),
            HumbleStore::Library => load_library(&ctx).is_unreadable(),
            HumbleStore::Revealed => load_stamps(&ctx, StampStore::Revealed).is_unreadable(),
            HumbleStore::Audit => load_audit(&ctx).is_unreadable(),
            _ => unreachable!(),
        };
        assert!(unreadable, "{rel}: the typed read reports unreadable");

        // Every typed write is refused, as unreadable.
        for attempt in write_attempts(&ctx, *which) {
            match attempt {
                Err(WriteError::Unreadable(un)) => assert_eq!(un.store, *which),
                other => panic!("{rel}: a write over a corrupt file must be refused: {other:?}"),
            }
        }

        // The file is exactly what it was, and the host's aside copy holds the same bytes.
        assert_eq!(
            read_bytes(&home, rel).as_deref(),
            Some(corrupt.as_slice()),
            "{rel}: never reset"
        );
        assert_eq!(
            aside_copies(&home, rel),
            vec![corrupt.clone()],
            "{rel}: one aside copy with the original bytes"
        );
    }
}

#[test]
fn a_corrupt_cache_is_copied_aside_and_restarts_empty() {
    // `humble_sync` is a rebuildable cache: the host's cache rule (copy aside, start empty) applies,
    // and the aside copy keeps the original bytes.
    let inputs = corrupt_inputs();
    let corrupt = inputs["store_cache/humble_library.json"].clone();
    let rel = rel_of(HumbleStore::Sync);
    let home = FakeHome::new("humble-corrupt-cache-");
    seed(&home, &rel, &corrupt);
    let ctx = ctx_at(&home, BASE_MS);

    let state = ok(load_sync_state(&ctx), "sync");
    assert_eq!(
        state.synced_at, None,
        "an unreadable cache reads as never synced"
    );
    assert_eq!(aside_copies(&home, &rel), vec![corrupt.clone()]);

    patch_sync_state(&ctx, &SyncPatch::new().synced_at(Some(BASE_MS)), BASE_MS).unwrap();
    assert!(read_text(&home, &rel).contains("\"syncedAt\": 1795521600000"));
    assert_eq!(
        aside_copies(&home, &rel),
        vec![corrupt],
        "the original bytes survive in the copy"
    );
}

#[test]
fn disconnect_clears_the_config_library_and_sync_and_leaves_the_rest_byte_identical() {
    let case = golden("user/disconnect-wipes-credentials-and-keeps-the-user-state.json");
    let before = utf8_files(&case["stateBefore"]);
    let after = utf8_files(&case["stateAfter"]);
    assert_eq!(before.len(), 11);
    assert_eq!(after.len(), 11);

    let home = FakeHome::new("humble-disconnect-");
    seed_all(&home, &before);
    let ctx = ctx_at(&home, BASE_MS);
    let report = clear_on_disconnect(&ctx);
    assert!(report.is_complete(), "{:?}", report.failed);
    assert_eq!(report.cleared, CLEAR_ON_DISCONNECT);

    for (rel, want) in &after {
        assert_eq!(&read_text(&home, rel), want, "{rel}");
    }
    // The set that is cleared is the three the TypeScript cleared, and nothing else moved.
    let cleared: BTreeSet<String> = CLEAR_ON_DISCONNECT.iter().map(|s| rel_of(*s)).collect();
    for which in HumbleStore::ALL {
        let rel = rel_of(which);
        let moved = read_text(&home, &rel) != before[&rel];
        assert_eq!(moved, cleared.contains(&rel), "{rel}");
    }
    for which in SEVEN_USER_STATE
        .into_iter()
        .chain([HumbleStore::SteamAppId])
    {
        let rel = rel_of(which);
        assert_eq!(read_text(&home, &rel), before[&rel], "{rel} survives");
    }
}

#[test]
fn disconnect_reports_a_file_it_could_not_read_and_still_clears_the_rest() {
    let case = golden("user/disconnect-wipes-credentials-and-keeps-the-user-state.json");
    let before = utf8_files(&case["stateBefore"]);
    let after = utf8_files(&case["stateAfter"]);
    let corrupt = corrupt_inputs()["store_cache/humble_library.json"].clone();

    let home = FakeHome::new("humble-disconnect-corrupt-");
    seed_all(&home, &before);
    seed(&home, "store_cache/humble_library.json", &corrupt);
    let ctx = ctx_at(&home, BASE_MS);
    let report = clear_on_disconnect(&ctx);

    assert!(!report.is_complete());
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].0, HumbleStore::Library);
    assert!(matches!(report.failed[0].1, WriteError::Unreadable(_)));
    assert_eq!(report.cleared, [HumbleStore::Config, HumbleStore::Sync]);
    assert_eq!(
        read_bytes(&home, "store_cache/humble_library.json").as_deref(),
        Some(corrupt.as_slice()),
        "the unreadable library is kept as it was"
    );
    for rel in ["humble_store/config.json", "store_cache/humble_sync.json"] {
        assert_eq!(read_text(&home, rel), after[rel], "{rel}");
    }
}

// ---- a whole Rust sync over the recorded state (94-25) -------------------------------------------

/// A secret source holding one session cookie.
struct SessionCookie;

impl gamelib_humble::secrets::HumbleSecretSource for SessionCookie {
    fn get(&self, slot: gamelib_humble::secrets::HumbleSlot) -> Result<Option<String>, String> {
        Ok(match slot {
            gamelib_humble::secrets::HumbleSlot::Session => {
                Some("ory_session_fake=LIVE-SECRET-COOKIE-VALUE".to_string())
            }
            _ => None,
        })
    }
    fn set(&self, _: gamelib_humble::secrets::HumbleSlot, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn delete(&self, _: gamelib_humble::secrets::HumbleSlot) -> Result<(), String> {
        Ok(())
    }
    fn available(&self) -> Result<bool, String> {
        Ok(true)
    }
}

/// Counts the digest calls without running the digest (the TypeScript's goldens did the same).
struct CountingHooks(std::sync::atomic::AtomicUsize);

impl gamelib_humble::library::sync::SyncHooks for CountingHooks {
    fn digest(&self, _ctx: &HumbleCtx, _keys: &[AlertKey], _suppress: bool) {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// The recorded case's final sync alone: its two library posts (ids 16 and 17), copied beside their bodies
/// into a directory of their own. The earlier exchanges belong to the syncs, the Steam lookups and the
/// reveal that built the `before` state.
fn final_sync_recording(case: &str) -> (tempfile::TempDir, String) {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/recorded/state")
        .join(case);
    let all: Value =
        serde_json::from_str(&fs::read_to_string(source.join("exchanges.json")).unwrap()).unwrap();
    let last_two: Vec<Value> = {
        let items = all.as_array().unwrap();
        items[items.len() - 2..].to_vec()
    };
    assert!(
        last_two.iter().all(|e| e["request"]["method"] == "POST"
            && e["request"]["target"]
                .as_str()
                .unwrap()
                .starts_with("/home/library")),
        "the last two exchanges are the final sync's library posts"
    );
    let action_id = last_two[0]["request"]["headers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h[0].as_str().unwrap().eq_ignore_ascii_case("next-action"))
        .map(|h| h[1].as_str().unwrap().to_string())
        .expect("the post carries its action id");
    let dir = tempfile::tempdir().expect("a temp dir");
    for entry in fs::read_dir(&source).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name().to_string_lossy().starts_with("body-") {
            fs::copy(entry.path(), dir.path().join(entry.file_name())).unwrap();
        }
    }
    fs::write(
        dir.path().join("exchanges.json"),
        serde_json::to_string(&Value::Array(last_two)).unwrap(),
    )
    .unwrap();
    (dir, action_id)
}

/// Seeds the case's `before` bytes, signs Steam in from the case's input, runs ONE Rust sync over the
/// recorded final-sync posts at the case's last `syncedAt`, and compares every Humble file with the golden
/// `after`, and the set of files that moved with the golden's `changed`.
#[tokio::test(start_paused = true)]
async fn a_whole_rust_sync_over_the_recorded_state_moves_only_what_the_typescript_moved() {
    use gamelib_humble::action::split_recorded;
    use gamelib_humble::adapter::action_ids::{ActionIdEntry, ServerAction};
    use gamelib_humble::library::sync::{run_app_id_pass, sync_with};

    for case_name in [
        "noop-sync-within-a-second-changes-only-humble-sync",
        "noop-sync-a-minute-later-rewrites-the-timestamps",
    ] {
        let case = golden(&format!("state/{case_name}.json"));
        let (before, after) = before_after(&case);
        assert_eq!(before.len(), 11);
        let changed: BTreeSet<String> = case["result"]["changed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();

        let home = FakeHome::new("humble-sync-rust-");
        seed_all(&home, &before);
        let state = last_sync_state(&case);
        let (dir, action_id) = final_sync_recording(case_name);
        let (replay, action) = split_recorded(dir.path()).expect("the recording loads");
        let action = action
            .with_library_part_zero(&gamelib_humble::adapter::library_action::library_part_zero());
        let (replay, action) = (Arc::new(replay), Arc::new(action));
        let ctx = HumbleCtx::new(
            Arc::new(StoreHost::new()),
            home.root().to_path_buf(),
            Arc::new(PinnedClock(state["syncedAt"].as_u64().unwrap())),
            Platform::Mac,
            Shutdown::new(),
            replay.clone(),
        )
        .with_action(action.clone())
        .with_secrets(Arc::new(SessionCookie));
        // The TypeScript's final sync reused the action id an earlier sync had discovered.
        ctx.action_ids.set(
            ServerAction::Library,
            Some(ActionIdEntry {
                id: action_id,
                chunk: "/_next/static/chunks/bbb.js".to_string(),
            }),
        );

        // Steam as the case signed it in (the games are the TypeScript harness's `OWNED`).
        let steam_config = ctx
            .host
            .open_row(
                gamelib_store::table::row_for_key("steam_store/config").unwrap(),
                home.root().join("steam_store").join("config.json"),
            )
            .unwrap();
        steam_config
            .set("isLoggedIn", gamelib_store::json::Json::Bool(true))
            .unwrap();
        let library = ctx
            .host
            .open_row(
                gamelib_store::table::row_for_key("store_cache/steam_library").unwrap(),
                home.root().join("store_cache").join("steam_library.json"),
            )
            .unwrap();
        let games: Vec<gamelib_store::json::Json> = case["input"]["steam"]["games"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| {
                let mut obj = gamelib_store::json::Obj::new();
                obj.insert_js(
                    "app_name",
                    gamelib_store::json::Json::Str(g["app_name"].as_str().unwrap().to_string()),
                );
                obj.insert_js(
                    "title",
                    gamelib_store::json::Json::Str(g["title"].as_str().unwrap().to_string()),
                );
                gamelib_store::json::Json::Obj(obj)
            })
            .collect();
        library
            .set("games", gamelib_store::json::Json::Arr(games))
            .unwrap();

        let hooks = CountingHooks(std::sync::atomic::AtomicUsize::new(0));
        let outcome = sync_with(&ctx, &hooks).await;
        assert_eq!(outcome.status.word(), "ok", "{case_name}");
        if let Some(pass) = outcome.app_id_pass {
            run_app_id_pass(&ctx, pass).await;
        }
        assert_eq!(
            hooks.0.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "{case_name}: the digest ran once"
        );
        replay.finish().expect("no unrecorded GET");
        action
            .finish()
            .expect("the two recorded posts, one session");

        // The ten files a sync does not own are byte-identical; the golden says which moved.
        compare_to_after(case_name, &home, &after, &changed, &before);
    }
}
