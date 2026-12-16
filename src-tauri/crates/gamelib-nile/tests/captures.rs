//! The committed nile transcripts, checked as data (Phase 92.2-03, D-05, D-15): every case listed in
//! `tests/fixtures/transcripts/MANIFEST.json` is loaded and held to the chunk shape the Rust parsers and the runner
//! replay later read:
//!
//! - `chunks.json` is an array of `{ pipe, text, delayMs }` with `pipe` either `stdout` or `stderr`;
//! - `meta.json` records `nileVersion` (the nile build the output came from), `label` (`real` or `synthetic`), `os`,
//!   `exitCode` and `argv`;
//! - every real case has a `--win32` and a `--linux` twin, labelled `synthetic`, owed live, naming the case it was made
//!   from, and the directory holds no case the manifest does not list.
//!
//! The case count equals the manifest's `count` and meets its `floor`, so a loader that silently finds nothing, or a
//! manifest edited to lower the bar, fails.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use gamelib_nile::testing::assert_floor;
use serde_json::Value;

fn transcripts_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/transcripts")
}

fn read_json(path: &Path) -> Value {
    let text =
        fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: cannot read: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: not JSON: {e}", path.display()))
}

fn str_field<'a>(value: &'a Value, key: &str, what: &str) -> &'a str {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("{what}: `{key}` is missing or not a string"))
}

/// The chunk shape: an array of `{ pipe, text, delayMs }`. Returns the joined text of each pipe.
fn check_chunks(dir: &Path, id: &str) -> (String, String) {
    let chunks = read_json(&dir.join("chunks.json"));
    let list = chunks
        .as_array()
        .unwrap_or_else(|| panic!("{id}: chunks.json is not an array"));
    let (mut stdout, mut stderr) = (String::new(), String::new());
    for (index, chunk) in list.iter().enumerate() {
        let what = format!("{id}: chunk {index}");
        let text = str_field(chunk, "text", &what);
        assert!(
            chunk.get("delayMs").and_then(Value::as_u64).is_some(),
            "{what}: `delayMs` is missing or not a non-negative integer"
        );
        match str_field(chunk, "pipe", &what) {
            "stdout" => stdout.push_str(text),
            "stderr" => stderr.push_str(text),
            other => panic!("{what}: pipe `{other}` is neither stdout nor stderr"),
        }
    }
    (stdout, stderr)
}

/// The meta every case carries; returns (label, os).
fn check_meta(dir: &Path, id: &str) -> (String, String) {
    let meta = read_json(&dir.join("meta.json"));
    let what = format!("{id}: meta.json");
    assert!(
        !str_field(&meta, "nileVersion", &what).is_empty(),
        "{what}: `nileVersion` is empty"
    );
    let label = str_field(&meta, "label", &what).to_string();
    assert!(
        label == "real" || label == "synthetic",
        "{what}: label `{label}` is neither real nor synthetic"
    );
    let os = str_field(&meta, "os", &what).to_string();
    assert!(
        ["darwin", "win32", "linux"].contains(&os.as_str()),
        "{what}: os `{os}` is not darwin, win32 or linux"
    );
    assert!(
        meta.get("argv").is_some_and(Value::is_array),
        "{what}: `argv` is missing or not an array"
    );
    assert!(
        meta.get("exitCode")
            .is_some_and(|code| code.is_null() || code.is_i64()),
        "{what}: `exitCode` is missing or not an integer or null"
    );
    // The replays read `exit`, not `exitCode` (WR-12): both of its fields must be there, typed, and one of them set.
    let exit = meta
        .get("exit")
        .and_then(Value::as_object)
        .unwrap_or_else(|| panic!("{what}: `exit` is missing or not an object"));
    let code = exit
        .get("code")
        .unwrap_or_else(|| panic!("{what}: `exit.code` is missing"));
    let signal = exit
        .get("signal")
        .unwrap_or_else(|| panic!("{what}: `exit.signal` is missing"));
    assert!(
        code.is_null() || code.is_i64(),
        "{what}: `exit.code` is not an integer or null"
    );
    assert!(
        signal.is_null() || signal.is_string(),
        "{what}: `exit.signal` is not a string or null"
    );
    assert!(
        !(code.is_null() && signal.is_null()),
        "{what}: `exit` names neither a code nor a signal"
    );
    assert_eq!(
        meta.get("exitCode"),
        Some(code),
        "{what}: `exitCode` and `exit.code` differ"
    );
    (label, os)
}

#[test]
fn every_committed_transcript_has_the_chunk_shape_and_its_twins() {
    let root = transcripts_root();
    let manifest = read_json(&root.join("MANIFEST.json"));
    let ids: Vec<String> = manifest["ids"]
        .as_array()
        .expect("MANIFEST.json `ids` is not an array")
        .iter()
        .map(|id| {
            id.as_str()
                .expect("a manifest id is not a string")
                .to_string()
        })
        .collect();
    let count = manifest["count"].as_u64().expect("`count` missing") as usize;
    let floor = manifest["floor"].as_u64().expect("`floor` missing") as usize;
    assert_eq!(
        ids.len(),
        count,
        "MANIFEST.json `count` differs from its `ids`"
    );
    assert!(
        ids.iter().all(|id| !id.contains("--")),
        "MANIFEST.json lists a twin: it names real cases only"
    );

    // The directory holds exactly the listed cases and their twins.
    let mut on_disk = BTreeSet::new();
    for entry in fs::read_dir(&root).expect("transcripts dir") {
        let entry = entry.expect("dir entry");
        if entry.file_type().expect("file type").is_dir() {
            on_disk.insert(entry.file_name().to_string_lossy().into_owned());
        }
    }
    let mut expected = BTreeSet::new();
    for id in &ids {
        expected.insert(id.clone());
        expected.insert(format!("{id}--win32"));
        expected.insert(format!("{id}--linux"));
    }
    assert_eq!(
        on_disk, expected,
        "the transcript directories differ from MANIFEST.json (an unlisted case, or a missing twin)"
    );

    let mut compared = 0usize;
    for id in &ids {
        let dir = root.join(id);
        check_chunks(&dir, id);
        let (label, os) = check_meta(&dir, id);
        // A real case is a darwin capture; the only synthetic base case is a network-down fallback.
        assert_eq!(os, "darwin", "{id}: a base case is a darwin capture");
        if label == "synthetic" {
            let meta = read_json(&dir.join("meta.json"));
            assert_eq!(
                meta["owedLive"], true,
                "{id}: a synthetic case must be owed a live capture"
            );
        }

        for twin_os in ["win32", "linux"] {
            let twin_id = format!("{id}--{twin_os}");
            let twin = root.join(&twin_id);
            check_chunks(&twin, &twin_id);
            let (twin_label, os) = check_meta(&twin, &twin_id);
            assert_eq!(twin_label, "synthetic", "{twin_id}: a twin is synthetic");
            assert_eq!(os, twin_os, "{twin_id}: its os names another system");
            let meta = read_json(&twin.join("meta.json"));
            assert_eq!(meta["owedLive"], true, "{twin_id}: a twin is owed live");
            assert_eq!(
                meta["twinOf"].as_str(),
                Some(id.as_str()),
                "{twin_id}: it names another case as its source"
            );
        }
        compared += 1;
    }
    assert_floor("nile transcripts", compared, floor);
    assert_eq!(compared, count);
}

#[test]
fn the_version_transcript_is_what_nile_prints() {
    // The tracer case: `nile --version` prints the build, then the release name, on stdout alone.
    let dir = transcripts_root().join("version");
    let (stdout, stderr) = check_chunks(&dir, "version");
    assert!(stderr.is_empty(), "version printed on stderr");
    let meta = read_json(&dir.join("meta.json"));
    let version = str_field(&meta, "nileVersion", "version meta");
    assert!(
        stdout.starts_with(version),
        "the version transcript does not start with the recorded nileVersion"
    );
}
