//! The per-bottle shared-redist ledger (95.1-06): the round trip over every ledger the redist_run goldens
//! seed or record, the TypeScript reader's lenient decode, the version gate and backup, the byte-exact encode
//! and the contained atomic write (T-95.1-10, T-95.1-11).
//!
//! The round trip. Every ledger text a redist_run case seeds is read through `read_ledger` (it decodes, or is
//! a newer build's file the gate refuses, or is the one deliberately unreadable `{nope`). Every ledger text a
//! step records either is the case's own untouched seed or was written by the TypeScript writer, and then it
//! must decode and re-encode from its decoded form byte for byte.

mod common;

use std::fs;
use std::path::Path;

use common::{load_family, report};
#[cfg(unix)]
use gamelib_steambridge::redist::ledger::write_ledger_at;
use gamelib_steambridge::redist::ledger::{
    decode_ledger, encode_ledger, read_ledger, write_ledger, DisplayDriver, FailureRecord, Ledger,
    LedgerWriteError, Settled, LEDGER_FILE,
};

/// The lowest count of TypeScript-written ledger texts the redist_run family holds (measured 71 when this
/// plan was written): a replay that compared fewer would be passing vacuously.
const WRITTEN_LEDGER_FLOOR: usize = 70;

fn ledger_seed_texts(case: &common::Case) -> Vec<String> {
    case.seed_files()
        .into_iter()
        .filter(|(path, _)| path.ends_with(LEDGER_FILE))
        .map(|(_, text)| text)
        .collect()
}

fn seed_into_bottle(text: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join(LEDGER_FILE), text).expect("seed the ledger");
    dir
}

#[test]
fn every_recorded_ledger_decodes_and_re_encodes_byte_for_byte() {
    let (cases, _manifest) = load_family("redist_run").expect("the redist_run family loads");
    let mut seeds = 0usize;
    let mut written = 0usize;
    for case in &cases {
        let seed_texts = ledger_seed_texts(case);
        for text in &seed_texts {
            seeds += 1;
            let dir = seed_into_bottle(text);
            let read = read_ledger(dir.path());
            let newer = decode_ledger(text.as_bytes()).is_none()
                && serde_json::from_str::<serde_json::Value>(text)
                    .ok()
                    .and_then(|v| v["version"].as_u64())
                    .is_some_and(|v| v > 1);
            if text == "{nope" {
                // Unreadable: backed up, then an empty ledger.
                assert_eq!(read, Some(Ledger::empty()), "{}: {{nope", case.id);
            } else if newer {
                assert_eq!(read, None, "{}: a newer ledger is refused", case.id);
            } else {
                assert!(read.is_some(), "{}: the seeded ledger decodes", case.id);
            }
        }
        for step in case.steps() {
            let Some(text) = step.result().get("ledger").and_then(|v| v.as_str()) else {
                continue;
            };
            if seed_texts.iter().any(|seed| seed == text) {
                // An untouched seed: compact text the TypeScript did not write.
                continue;
            }
            let ledger = decode_ledger(text.as_bytes())
                .unwrap_or_else(|| panic!("{}: a recorded ledger decodes", case.id));
            assert_eq!(
                String::from_utf8(encode_ledger(&ledger)).expect("utf8"),
                text,
                "{}: the ledger re-encodes byte for byte",
                case.id
            );
            written += 1;
        }
    }
    assert!(
        written >= WRITTEN_LEDGER_FLOOR,
        "only {written} written ledgers compared, below the floor {WRITTEN_LEDGER_FLOOR}"
    );
    assert!(seeds > 0, "no seeded ledger was read");
    report("redist_ledger", written, WRITTEN_LEDGER_FLOOR);
}

// ---------------------------------------------------------------------------------------------
// Encode and decode
// ---------------------------------------------------------------------------------------------

fn full_ledger() -> Ledger {
    let mut l = Ledger::empty();
    l.done.insert("k|a", "gid-1".to_string());
    l.done.insert("k|b", "gid-2".to_string());
    l.timed_out
        .insert("k|t", "2026-11-29T12:00:00.000Z".to_string());
    l.failures.insert(
        "k|f",
        FailureRecord {
            gid: "gid-3".to_string(),
            count: 3,
            at: "2026-11-29T12:00:00.000Z".to_string(),
        },
    );
    l.rejected.insert("k|r", "gid-4".to_string());
    l.mark_pending.insert("k|m", "gid-5".to_string());
    l.display_driver = Some(DisplayDriver {
        prior: None,
        at: "2026-11-29T12:00:00.000Z".to_string(),
    });
    l.settled = Some(Settled {
        opt_in: vec!["229007".to_string()],
        depot_ids: vec!["228990".to_string()],
        skipped: vec![],
        rejected: Some(vec!["k|r".to_string()]),
        at: "2026-11-29T12:00:00.000Z".to_string(),
    });
    l
}

#[test]
fn the_encoding_is_json_stringify_with_two_spaces_member_order_included() {
    let expected = "{\n  \"version\": 1,\n  \"done\": {\n    \"k|a\": \"gid-1\",\n    \"k|b\": \"gid-2\"\n  },\n  \"timedOut\": {\n    \"k|t\": \"2026-11-29T12:00:00.000Z\"\n  },\n  \"failures\": {\n    \"k|f\": {\n      \"gid\": \"gid-3\",\n      \"count\": 3,\n      \"at\": \"2026-11-29T12:00:00.000Z\"\n    }\n  },\n  \"rejected\": {\n    \"k|r\": \"gid-4\"\n  },\n  \"markPending\": {\n    \"k|m\": \"gid-5\"\n  },\n  \"displayDriver\": {\n    \"prior\": null,\n    \"at\": \"2026-11-29T12:00:00.000Z\"\n  },\n  \"settled\": {\n    \"optIn\": [\n      \"229007\"\n    ],\n    \"depotIds\": [\n      \"228990\"\n    ],\n    \"skipped\": [],\n    \"rejected\": [\n      \"k|r\"\n    ],\n    \"at\": \"2026-11-29T12:00:00.000Z\"\n  }\n}";
    let ledger = full_ledger();
    let bytes = encode_ledger(&ledger);
    assert_eq!(String::from_utf8(bytes.clone()).expect("utf8"), expected);
    assert_eq!(decode_ledger(&bytes), Some(ledger));
    assert_eq!(
        String::from_utf8(encode_ledger(&Ledger::empty())).expect("utf8"),
        "{\n  \"version\": 1,\n  \"done\": {},\n  \"timedOut\": {},\n  \"failures\": {},\n  \"rejected\": {},\n  \"markPending\": {}\n}"
    );
}

#[test]
fn a_key_assigned_twice_keeps_its_place_and_a_deleted_key_leaves_the_rest_in_order() {
    let mut l = Ledger::empty();
    l.done.insert("k|a", "1".to_string());
    l.done.insert("k|b", "2".to_string());
    l.done.insert("k|a", "3".to_string());
    assert_eq!(
        l.done
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect::<Vec<_>>(),
        vec![("k|a", "3"), ("k|b", "2")]
    );
    assert_eq!(l.done.remove("k|a"), Some("3".to_string()));
    assert_eq!(l.done.len(), 1);
}

#[test]
fn the_decode_is_the_typescript_readers_member_for_member() {
    let base = |extra: &str| {
        format!("{{\"version\":1,\"done\":{{}},\"timedOut\":{{}}{extra}}}").into_bytes()
    };
    // The two required members and the version.
    assert!(decode_ledger(&base("")).is_some());
    assert!(decode_ledger(br#"{"version":1.0,"done":{},"timedOut":{}}"#).is_some());
    assert!(decode_ledger(br#"{"version":2,"done":{},"timedOut":{}}"#).is_none());
    assert!(decode_ledger(br#"{"version":"1","done":{},"timedOut":{}}"#).is_none());
    assert!(decode_ledger(br#"{"version":1,"done":{}}"#).is_none());
    assert!(decode_ledger(br#"{"version":1,"done":[],"timedOut":{}}"#).is_none());
    assert!(decode_ledger(br#"{"version":1,"done":{"a":1},"timedOut":{}}"#).is_none());
    assert!(decode_ledger(br#"{"version":1,"done":null,"timedOut":{}}"#).is_none());
    assert!(decode_ledger(b"[]").is_none());
    assert!(decode_ledger(b"null").is_none());
    assert!(decode_ledger(b"{nope").is_none());
    // The optional members read as empty or absent unless well formed.
    let l = decode_ledger(&base(
        ",\"rejected\":[],\"markPending\":{\"x\":2},\"displayDriver\":{\"prior\":3,\"at\":\"t\"},\"settled\":{\"optIn\":[],\"depotIds\":[],\"skipped\":[]}",
    ))
    .expect("decodes");
    assert!(l.rejected.is_empty() && l.mark_pending.is_empty());
    assert_eq!((l.display_driver, l.settled), (None, None));
    // A failure bucket keeps its well-formed entries only.
    let l = decode_ledger(&base(
        ",\"failures\":{\"a\":{\"gid\":\"g\",\"count\":2,\"at\":\"t\"},\"b\":{\"gid\":\"g\",\"count\":0,\"at\":\"t\"},\"c\":{\"gid\":\"g\",\"count\":1.5,\"at\":\"t\"},\"d\":{\"gid\":1,\"count\":1,\"at\":\"t\"},\"e\":7}",
    ))
    .expect("decodes");
    assert_eq!(l.failures.len(), 1);
    assert_eq!(l.failures.get("a").map(|f| f.count), Some(2));
    assert!(decode_ledger(&base(",\"failures\":[1]"))
        .expect("decodes")
        .failures
        .is_empty());
    // A displayDriver with a null prior is well formed.
    let l =
        decode_ledger(&base(",\"displayDriver\":{\"prior\":null,\"at\":\"t\"}")).expect("decodes");
    assert_eq!(
        l.display_driver,
        Some(DisplayDriver {
            prior: None,
            at: "t".to_string()
        })
    );
}

// ---------------------------------------------------------------------------------------------
// The gate, the backup and the read
// ---------------------------------------------------------------------------------------------

fn backups(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .expect("list")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".bak.json"))
        .collect()
}

#[test]
fn a_missing_ledger_is_an_empty_one_and_nothing_is_created() {
    let dir = tempfile::tempdir().expect("tempdir");
    assert_eq!(read_ledger(dir.path()), Some(Ledger::empty()));
    assert!(!dir.path().join(LEDGER_FILE).exists());
}

#[test]
fn a_newer_ledger_skips_the_pass_and_is_never_written_over() {
    let text = r#"{"version":2,"done":{},"timedOut":{}}"#;
    let dir = seed_into_bottle(text);
    assert_eq!(read_ledger(dir.path()), None);
    assert_eq!(
        write_ledger(dir.path(), &Ledger::empty()),
        Err(LedgerWriteError::Newer)
    );
    assert_eq!(
        fs::read_to_string(dir.path().join(LEDGER_FILE)).expect("read"),
        text
    );
    assert!(backups(dir.path()).is_empty());
}

#[test]
fn an_unreadable_ledger_is_backed_up_then_the_pass_starts_empty() {
    let dir = seed_into_bottle("{nope");
    assert_eq!(read_ledger(dir.path()), Some(Ledger::empty()));
    let found = backups(dir.path());
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("gamelib-shared-redists.v0."),
        "{found:?}"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join(&found[0])).expect("read"),
        "{nope"
    );
    // A valid object of the wrong shape is unreadable too, and its version names the backup.
    let dir = seed_into_bottle(r#"{"version":1,"done":[]}"#);
    assert_eq!(read_ledger(dir.path()), Some(Ledger::empty()));
    assert!(backups(dir.path())[0].contains(".v1."));
}

/// 95.1-07: the call site logs an app-scoped warning, so the read says which of its four outcomes it was.
#[test]
fn the_noted_read_says_what_it_found_beside_the_ledger() {
    use gamelib_steambridge::redist::ledger::{read_ledger_noted, ReadNote};
    let dir = tempfile::tempdir().expect("tempdir");
    assert_eq!(
        read_ledger_noted(dir.path()),
        (Some(Ledger::empty()), ReadNote::Clean)
    );
    let dir = seed_into_bottle(r#"{"version":2,"done":{},"timedOut":{}}"#);
    assert_eq!(read_ledger_noted(dir.path()), (None, ReadNote::Newer));
    let dir = seed_into_bottle("{nope");
    assert_eq!(
        read_ledger_noted(dir.path()),
        (Some(Ledger::empty()), ReadNote::UnreadableBackedUp)
    );
    let dir = seed_into_bottle(r#"{"version":1,"done":{},"timedOut":{}}"#);
    assert_eq!(read_ledger_noted(dir.path()).1, ReadNote::Clean);
}

#[cfg(unix)]
#[test]
fn a_backup_that_cannot_be_written_skips_the_pass_and_leaves_the_ledger() {
    use std::os::unix::fs::PermissionsExt;
    let dir = seed_into_bottle("{nope");
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o555)).expect("chmod");
    // A process that can write anyway (root) cannot show a refusal.
    let can_write = fs::write(dir.path().join("probe"), b"x").is_ok();
    let read = read_ledger(dir.path());
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).expect("chmod back");
    if can_write {
        return;
    }
    assert_eq!(read, None);
    assert_eq!(
        fs::read_to_string(dir.path().join(LEDGER_FILE)).expect("read"),
        "{nope"
    );
}

#[test]
fn a_ledger_that_cannot_be_read_at_all_skips_the_pass() {
    // A directory at the ledger path: not "not found", and not something to start empty over.
    let dir = tempfile::tempdir().expect("tempdir");
    fs::create_dir(dir.path().join(LEDGER_FILE)).expect("mkdir");
    assert_eq!(read_ledger(dir.path()), None);
}

// ---------------------------------------------------------------------------------------------
// The contained atomic write
// ---------------------------------------------------------------------------------------------

#[test]
fn a_written_ledger_reads_back_and_leaves_no_temp() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bottle = dir.path().join("bottle");
    fs::create_dir(&bottle).expect("mkdir");
    let ledger = full_ledger();
    write_ledger(&bottle, &ledger).expect("write");
    assert_eq!(read_ledger(&bottle), Some(ledger.clone()));
    assert_eq!(
        fs::read(bottle.join(LEDGER_FILE)).expect("read"),
        encode_ledger(&ledger)
    );
    assert!(!bottle.join(format!("{LEDGER_FILE}.gamelib-tmp")).exists());
    // A second write replaces it.
    write_ledger(&bottle, &Ledger::empty()).expect("write");
    assert_eq!(read_ledger(&bottle), Some(Ledger::empty()));
}

/// 95.1 IN-05: a removal can take the bottle while a pass still runs over it, and the pass's next write must
/// not bring the folder back.
#[test]
fn a_write_into_a_bottle_that_is_gone_is_refused_and_recreates_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let bottle = dir.path().join("bottle");
    assert_eq!(
        write_ledger(&bottle, &full_ledger()),
        Err(LedgerWriteError::BottleGone)
    );
    assert!(!bottle.exists(), "the bottle folder was recreated");
}

#[cfg(unix)]
#[test]
fn a_directory_link_inside_the_bottle_cannot_redirect_the_write() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = fs::canonicalize(dir.path()).expect("canonical");
    let bottle = root.join("bottle");
    let outside = root.join("outside");
    fs::create_dir_all(&bottle).expect("mkdir");
    fs::create_dir_all(&outside).expect("mkdir");
    std::os::unix::fs::symlink(&outside, bottle.join("sub")).expect("symlink");
    let target = bottle.join("sub").join(LEDGER_FILE);
    assert_eq!(
        write_ledger_at(&bottle, &target, &full_ledger()),
        Err(LedgerWriteError::OutsideBottle)
    );
    assert_eq!(fs::read_dir(&outside).expect("list").count(), 0);
    // A parent that does not exist is refused, never created.
    assert_eq!(
        write_ledger_at(
            &bottle,
            &bottle.join("nope").join(LEDGER_FILE),
            &Ledger::empty()
        ),
        Err(LedgerWriteError::OutsideBottle)
    );
    // A real subdirectory inside the bottle is fine.
    fs::create_dir(bottle.join("real")).expect("mkdir");
    write_ledger_at(
        &bottle,
        &bottle.join("real").join(LEDGER_FILE),
        &Ledger::empty(),
    )
    .expect("a contained write");
}

#[cfg(unix)]
#[test]
fn a_bottle_directory_that_is_itself_a_link_is_the_users_own_layout() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = fs::canonicalize(dir.path()).expect("canonical");
    let real = root.join("real-bottle");
    fs::create_dir_all(&real).expect("mkdir");
    let linked = root.join("linked-bottle");
    std::os::unix::fs::symlink(&real, &linked).expect("symlink");
    write_ledger(&linked, &Ledger::empty()).expect("write through the bottle link");
    assert!(real.join(LEDGER_FILE).is_file());
}

#[cfg(unix)]
#[test]
fn a_stale_temp_link_is_removed_as_a_link_and_never_followed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = fs::canonicalize(dir.path()).expect("canonical");
    let bottle = root.join("bottle");
    fs::create_dir_all(&bottle).expect("mkdir");
    let outside = root.join("outside.txt");
    fs::write(&outside, b"someone else's file").expect("write");
    std::os::unix::fs::symlink(&outside, bottle.join(format!("{LEDGER_FILE}.gamelib-tmp")))
        .expect("symlink");
    write_ledger(&bottle, &full_ledger()).expect("write");
    assert_eq!(fs::read(&outside).expect("read"), b"someone else's file");
    assert_eq!(read_ledger(&bottle), Some(full_ledger()));
    assert!(!bottle.join(format!("{LEDGER_FILE}.gamelib-tmp")).exists());
}

#[cfg(unix)]
#[test]
fn a_link_at_the_ledger_path_is_replaced_not_followed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = fs::canonicalize(dir.path()).expect("canonical");
    let bottle = root.join("bottle");
    fs::create_dir_all(&bottle).expect("mkdir");
    let outside = root.join("outside.json");
    fs::write(&outside, b"someone else's file").expect("write");
    std::os::unix::fs::symlink(&outside, bottle.join(LEDGER_FILE)).expect("symlink");
    // The link's target is not a JSON object, so the gate calls it unreadable, which allows the write.
    write_ledger(&bottle, &Ledger::empty()).expect("write");
    assert_eq!(fs::read(&outside).expect("read"), b"someone else's file");
    assert!(!fs::symlink_metadata(bottle.join(LEDGER_FILE))
        .expect("meta")
        .file_type()
        .is_symlink());
}
