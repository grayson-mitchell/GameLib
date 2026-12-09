//! The install-root vectors (95.2-03) replayed through `gamelib_steambridge::install::root`: what the live
//! TypeScript `resolveBridgeGameInstallRoot` answered for each exe, recorded by
//! `src/backend/__tests__/oracle/steamBridgeInstallRoot.oracle.test.ts` into
//! `tests/fixtures/install_root/vectors.json` (`rootVectors`, `modeVectors`, `deltas`, `count`, `floor`),
//! and the bridge-mode vectors the live `resolveBridgeMode` answered, through `resolve_bridge_mode`.
//!
//! `<HOME>` in a recording is a fixed absolute root here. Every vector is replayed; the recorded answer is
//! the expected one and is never typed in this file. A vector named in `deltas` is the one place the Rust
//! answers differently on purpose (a relative exe: the TypeScript resolved it against the sidecar's working
//! directory, which the Rust refuses). The delta's Rust answer comes from the file too, the file must hold
//! exactly one, and a delta whose recorded answer already equals the Rust answer fails (a stale delta).
//!
//! Unix only: a recorded path is `/`-separated.
#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};

use gamelib_steambridge::drm_stamp::Wrapper;
use gamelib_steambridge::install::root::{resolve_bridge_game_install_root, resolve_bridge_mode};
use gamelib_steambridge::verdict::BridgeMode;
use serde_json::Value;

/// The vectors the recorder holds the file to (`INSTALL_ROOT_VECTOR_FLOOR` in the TypeScript oracle). The
/// replay compares at least this many; lowering the file's `floor` cannot weaken it.
const INSTALL_ROOT_VECTOR_FLOOR: usize = 18;

/// The mode vectors (`BRIDGE_MODE_VECTOR_FLOOR` in the TypeScript oracle), held the same way.
const BRIDGE_MODE_VECTOR_FLOOR: usize = 12;

/// The fixed absolute root `<HOME>` stands for in a replay.
const HOME: &str = "/replay/home";

fn load() -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("install_root")
        .join("vectors.json");
    let text = fs::read_to_string(&path).expect("the install_root vectors file reads");
    serde_json::from_str(&text).expect("the install_root vectors file parses")
}

fn expand(text: &str) -> String {
    text.replace("<HOME>", HOME)
}

fn as_str(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("not a string: {v}"))
}

/// The recorded answer, `null` as `None`, with `<HOME>` expanded.
fn recorded(v: &Value) -> Option<String> {
    (!v.is_null()).then(|| expand(as_str(v)))
}

fn rust_answer(vector: &Value) -> Option<String> {
    resolve_bridge_game_install_root(
        Path::new(HOME),
        as_str(&vector["bottleName"]),
        Path::new(&expand(as_str(&vector["exe"]))),
    )
    .map(|p| p.to_string_lossy().into_owned())
}

#[test]
fn the_file_holds_at_least_the_floor_and_its_own_count() {
    let file = load();
    let vectors = file["rootVectors"].as_array().expect("rootVectors");
    assert!(
        vectors.len() >= INSTALL_ROOT_VECTOR_FLOOR,
        "{} install-root vectors, below the floor of {INSTALL_ROOT_VECTOR_FLOOR}",
        vectors.len()
    );
    let modes = file["modeVectors"].as_array().expect("modeVectors");
    assert!(
        modes.len() >= BRIDGE_MODE_VECTOR_FLOOR,
        "{} bridge-mode vectors, below the floor of {BRIDGE_MODE_VECTOR_FLOOR}",
        modes.len()
    );
    let total = (vectors.len() + modes.len()) as u64;
    assert_eq!(file["count"].as_u64(), Some(total));
    assert!(
        file["floor"].as_u64().unwrap_or(0) as usize
            >= INSTALL_ROOT_VECTOR_FLOOR + BRIDGE_MODE_VECTOR_FLOOR,
        "the file's floor was lowered below the floors this test carries"
    );
    assert_eq!(
        file["floor"], file["count"],
        "the file's count equals its floor"
    );
}

fn mode_word(mode: BridgeMode) -> &'static str {
    match mode {
        BridgeMode::SteamclientLayer => "steamclient-layer",
        BridgeMode::Tcp => "tcp",
    }
}

#[test]
fn every_mode_vector_is_answered_as_recorded() {
    let file = load();
    let modes = file["modeVectors"].as_array().expect("modeVectors");
    let mut failures = Vec::new();
    for vector in modes {
        let wrapper = match vector["drmWrapper"].as_str() {
            Some("steamstub") => Some(Wrapper::Steamstub),
            Some("none") => Some(Wrapper::None),
            None if vector["drmWrapper"].is_null() => None,
            other => panic!("an unknown recorded wrapper: {other:?}"),
        };
        // `null` is the TypeScript's `undefined` (no list passed): the same as an empty one.
        let markers: Vec<String> = vector["cegMarkers"]
            .as_array()
            .map(|a| a.iter().map(|m| as_str(m).to_string()).collect())
            .unwrap_or_default();
        let got = mode_word(resolve_bridge_mode(wrapper, &markers));
        let expected = as_str(&vector["answer"]);
        if got != expected {
            failures.push(format!("{vector}: expected {expected}, got {got}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(
        modes.len() >= BRIDGE_MODE_VECTOR_FLOOR,
        "replayed {}, below the floor of {BRIDGE_MODE_VECTOR_FLOOR}",
        modes.len()
    );
}

#[test]
fn every_root_vector_is_answered_as_recorded_except_the_one_delta() {
    let file = load();
    let vectors = file["rootVectors"].as_array().expect("rootVectors");
    let deltas = file["deltas"].as_array().expect("deltas");
    assert_eq!(deltas.len(), 1, "exactly one documented delta");

    let mut replayed = 0;
    let mut failures = Vec::new();
    for vector in vectors {
        let name = as_str(&vector["name"]);
        let delta = deltas.iter().find(|d| as_str(&d["name"]) == name);
        let expected = match delta {
            Some(d) => recorded(&d["rustAnswer"]),
            None => recorded(&vector["answer"]),
        };
        let got = rust_answer(vector);
        if got != expected {
            failures.push(format!("{name}: expected {expected:?}, got {got:?}"));
        }
        if let Some(d) = delta {
            // A delta that agrees with the recording is stale: the quirk it documents is gone.
            assert_ne!(
                recorded(&vector["answer"]),
                got,
                "{name}: the delta no longer differs from the recording"
            );
            assert!(
                !as_str(&d["reason"]).is_empty(),
                "{name}: a delta carries its reason"
            );
        }
        replayed += 1;
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(
        replayed >= INSTALL_ROOT_VECTOR_FLOOR,
        "replayed {replayed}, below the floor of {INSTALL_ROOT_VECTOR_FLOOR}"
    );
    assert!(
        deltas
            .iter()
            .all(|d| vectors.iter().any(|v| v["name"] == d["name"])),
        "a delta names a vector the file does not hold"
    );
}
