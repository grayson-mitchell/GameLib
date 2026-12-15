//! Replays the reader vectors recorded from the TS (95-03): `interface_versions.json` and
//! `managed.json` under `tests/fixtures/readers/`, written by
//! `src/backend/__tests__/oracle/steamBridgeScanReaders.oracle.test.ts` over synthetic inputs only
//! (`GAMELIB_WRITE_STEAMBRIDGE_GOLDEN=1`; there is no write mode here, so a hand edit fails the
//! oracle's compare run). Each case rebuilds its input, runs the Rust reader and must answer what the
//! TS answered. `include_str!` makes a missing vector file a compile error, and a count below the
//! floor (the recorded count) fails the run, so an emptied file cannot pass.

use gamelib_scan::interface_versions as iv;
use serde_json::{json, Value};
use std::path::Path;

const INTERFACE_VERSIONS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/readers/interface_versions.json"
));
/// The count recorded by the oracle; the file must hold at least this many cases.
const INTERFACE_VERSIONS_FLOOR: usize = 61;

fn base64_decode(text: &str) -> Vec<u8> {
    fn value(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some(u32::from(c - b'A')),
            b'a'..=b'z' => Some(u32::from(c - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(c - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0;
    for c in text.bytes() {
        let Some(v) = value(c) else { continue };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    out
}

/// The bytes of a `segments` input: base64 runs and fill runs, in order.
fn input_bytes(input: &Value) -> Vec<u8> {
    assert_eq!(input["kind"], "segments", "not a byte input: {input}");
    let mut out = Vec::new();
    for segment in input["segments"].as_array().expect("segments") {
        if let Some(b64) = segment["base64"].as_str() {
            out.extend(base64_decode(b64));
        } else {
            let fill = segment["fill"].as_u64().expect("fill") as u8;
            let count = segment["count"].as_u64().expect("count") as usize;
            out.resize(out.len() + count, fill);
        }
    }
    out
}

fn load(text: &str, floor: usize) -> Vec<Value> {
    let cases: Vec<Value> = serde_json::from_str(text).expect("vector file parses");
    assert!(
        cases.len() >= floor,
        "{} cases recorded, the floor is {floor}",
        cases.len()
    );
    cases
}

fn max_bytes(case: &Value) -> u64 {
    case["maxBytes"].as_u64().unwrap_or(iv::DEFAULT_MAX_BYTES)
}

/// The path a `readAscii` / `readManaged` case reads: the input written under `dir`, or a path
/// that does not exist.
fn file_for(case: &Value, dir: &Path) -> std::path::PathBuf {
    let path = dir.join("input.bin");
    let _ = std::fs::remove_file(&path);
    if case["input"]["kind"] != "missing" {
        std::fs::write(&path, input_bytes(&case["input"])).expect("write input");
    }
    path
}

fn read_error_answer(error: &iv::ReadError) -> Value {
    match error {
        iv::ReadError::Stat(_) => json!({ "status": "error", "kind": "stat" }),
        iv::ReadError::Cap { size, max } => {
            json!({ "status": "error", "kind": "cap", "size": size, "max": max })
        }
        iv::ReadError::Open(_) => json!({ "status": "error", "kind": "open" }),
        iv::ReadError::Read(_) => json!({ "status": "error", "kind": "read" }),
    }
}

#[test]
fn interface_version_vectors_replay() {
    let cases = load(INTERFACE_VERSIONS, INTERFACE_VERSIONS_FLOOR);
    let dir = tempfile::tempdir().expect("tempdir");
    let mut replayed = 0;
    for case in &cases {
        let name = case["case"].as_str().expect("case name");
        let actual = match case["reader"].as_str().expect("reader") {
            "parseAscii" => json!(iv::parse_interface_version_strings(&input_bytes(
                &case["input"]
            ))),
            "parseUtf16" => json!(iv::parse_interface_version_strings_utf16(&input_bytes(
                &case["input"]
            ))),
            "readAscii" => {
                let path = file_for(case, dir.path());
                match iv::read_interface_version_strings(&path, max_bytes(case)) {
                    Ok(versions) => json!({ "status": "ok", "versions": versions }),
                    Err(error) => read_error_answer(&error),
                }
            }
            "readManaged" => {
                let path = file_for(case, dir.path());
                json!(iv::read_managed_interface_version_strings(
                    &path,
                    max_bytes(case)
                ))
            }
            other => panic!("{name}: unknown reader {other}"),
        };
        assert_eq!(actual, case["answer"], "case {name}");
        replayed += 1;
    }
    assert_eq!(replayed, cases.len());
}

#[test]
fn a_version_straddling_the_chunk_boundary_is_recorded_and_found() {
    let cases = load(INTERFACE_VERSIONS, INTERFACE_VERSIONS_FLOOR);
    let case = cases
        .iter()
        .find(|c| c["case"] == "read-ascii-straddles-the-chunk-boundary")
        .expect("the straddling case is recorded");
    // The token starts 5 bytes before the first 1 MiB boundary and ends 7 bytes after it.
    let bytes = input_bytes(&case["input"]);
    let at = bytes
        .windows(12)
        .position(|w| w == b"SteamUser016")
        .expect("token in the input");
    assert!(at < iv::CHUNK_SIZE && at + 12 > iv::CHUNK_SIZE);
    assert_eq!(
        case["answer"],
        json!({ "status": "ok", "versions": ["SteamUser016"] })
    );
}

// @@MANAGED-START
use gamelib_scan::managed::{self, Arch};
use gamelib_scan::reader::{FileReader, SliceReader};

const MANAGED: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/readers/managed.json"
));
/// The count recorded by the oracle; the file must hold at least this many cases.
const MANAGED_FLOOR: usize = 117;

fn arch_of(value: &Value) -> Option<Arch> {
    match value.as_str() {
        Some("x86") => Some(Arch::X86),
        Some("x64") => Some(Arch::X64),
        _ => None,
    }
}

/// Runs `read` over the bytes twice, through a slice reader and through a ranged file reader, and
/// asserts the two answers agree.
fn over_both_readers<T: PartialEq + std::fmt::Debug>(
    bytes: &[u8],
    dir: &Path,
    read: impl Fn(&mut dyn gamelib_scan::reader::RangeRead) -> T,
) -> T {
    let from_slice = read(&mut SliceReader::new(bytes));
    let path = dir.join("pe.bin");
    std::fs::write(&path, bytes).expect("write pe");
    let mut file = FileReader::open(&path).expect("open pe");
    let from_file = read(&mut file);
    assert_eq!(from_slice, from_file, "slice and file readers disagree");
    from_slice
}

#[test]
fn managed_vectors_replay() {
    let cases = load(MANAGED, MANAGED_FLOOR);
    let dir = tempfile::tempdir().expect("tempdir");
    let mut replayed = 0;
    for case in &cases {
        let name = case["case"].as_str().expect("case name");
        let reader = case["reader"].as_str().expect("reader");
        let actual = if reader == "effectiveLaunchArch" {
            let input = &case["input"];
            let flags = input["clrFlags"].as_u64().map(|f| f as u32);
            serde_json::to_value(managed::effective_launch_arch(
                arch_of(&input["machine"]),
                flags,
            ))
            .expect("serialise")
        } else {
            let bytes = input_bytes(&case["input"]);
            match reader {
                "clrHeader" => serde_json::to_value(over_both_readers(&bytes, dir.path(), |r| {
                    managed::read_pe_clr_header(r)
                }))
                .expect("serialise"),
                "effectiveArch" => {
                    serde_json::to_value(over_both_readers(&bytes, dir.path(), |r| {
                        managed::read_pe_effective_arch(r)
                    }))
                    .expect("serialise")
                }
                "imports" => serde_json::to_value(over_both_readers(&bytes, dir.path(), |r| {
                    managed::read_managed_steam_api_imports(r)
                }))
                .expect("serialise"),
                other => panic!("{name}: unknown reader {other}"),
            }
        };
        assert_eq!(actual, case["answer"], "case {name}");
        replayed += 1;
    }
    assert_eq!(replayed, cases.len());
}

#[test]
fn hostile_vectors_are_recorded_and_answer_not_parsed() {
    let cases = load(MANAGED, MANAGED_FLOOR);
    for name in [
        "imports-hostile-truncated-in-the-tilde-stream",
        "imports-hostile-row-count-above-the-cap",
        "imports-hostile-row-count-past-the-stream",
        "imports-hostile-not-a-pe",
    ] {
        let case = cases
            .iter()
            .find(|c| c["case"] == name)
            .unwrap_or_else(|| panic!("{name} is recorded"));
        assert_eq!(case["answer"]["parsed"], json!(false), "case {name}");
    }
}
// @@MANAGED-END
