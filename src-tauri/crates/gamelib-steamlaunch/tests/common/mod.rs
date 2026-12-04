//! The one golden loader and the scripted ports every Phase 90.2 replay in this crate uses.
//!
//! A golden is `tests/fixtures/golden/<family>/<case>.json`, written by the TypeScript oracle
//! (`src/backend/testUtils/steamLaunchOracle/harness.ts`); the shape is the shared contract with it
//! (90.2-01):
//!
//! ```text
//! { family, case, tag, platform, seed: { config, library, stores, files, metadata, bridge },
//!   steps: [ { op, input, result,
//!              rust:   [ { channel, args, reply | reject } ],
//!              emits:  [ { channel, args } ],
//!              bus:    [ { event, payload } ],
//!              opens:  [ url ],
//!              spawns: [ { argv, class, timeoutMs, reply } ],
//!              kills:  [ { pid, signal, stamp } ],
//!              files:  { created, removed },
//!              atMs } ] }
//! ```
//!
//! plus `MANIFEST.json { count, floor }` and an optional `deltas.json`. Case ids are
//! `<family>--<slug>`. `spawns[].class` is `helper` or `game` (D-19); `kills` is filled only by the stop
//! family. `atMs` is relative to [`BASE_MS`], the TS harness's `PINNED_NOW_MS`. A path under the profile
//! is spelled `<HOME>` in a recording.
//!
//! [`GoldenCase`] is a strict serde model of that shape: an unknown member anywhere in a case, a step
//! or an entry fails the load, so a recording that drifted from the contract cannot replay vacuously.
//!
//! Per-family helpers belong in each family's own test file, never here.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Map, Value};

/// `PINNED_NOW_MS` of the TypeScript harness (`Date.UTC(2026, 10, 29, 12, 0, 0)`). A recorded `atMs`
/// is relative to it. The 90.1 crate's constant (`1_795_521_600_000`) is five days earlier than its
/// own harness's pin; nothing absolute is recorded there either, and this crate takes the TS value.
pub const BASE_MS: u64 = 1_795_953_600_000;

/// Where the families live, relative to the crate root.
pub const GOLDEN_ROOT: &str = "tests/fixtures/golden";

/// How a recording spells the profile root.
pub const HOME_TOKEN: &str = "<HOME>";

/// Prints a line past libtest's capture: `println!` is captured for a passing test, and the plans'
/// verify commands grep for these lines in a plain `cargo test` run.
pub fn print_line(line: &str) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

/// `golden <family>: compared N floor N`, past libtest's capture.
pub fn report(family: &str, compared: usize, floor: usize) {
    print_line(&format!(
        "golden {family}: compared {compared} floor {floor}"
    ));
}

/// The absolute path of this crate's golden root.
pub fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN_ROOT)
}

// ---------------------------------------------------------------------------------------------
// The model
// ---------------------------------------------------------------------------------------------

/// `MANIFEST.json`: the vacuous-pass guard. `count` is the case files on disk, `floor` the lowest count
/// the family may ever hold (at least 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub count: usize,
    pub floor: usize,
}

/// One recorded case.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoldenCase {
    pub family: String,
    /// `<family>--<slug>`, equal to the file stem.
    pub case: String,
    /// One word of the shared gate-tag vocabulary (`tests/gate_tags.rs`).
    pub tag: String,
    /// `darwin`, `linux` or `win32`: the TS `process.platform` the case ran as.
    pub platform: String,
    pub seed: Seed,
    pub steps: Vec<GoldenStep>,
}

/// What a case starts from.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seed {
    /// The settings and harness facts the case starts from (self pids, poll and grace periods, ...).
    #[serde(default)]
    pub config: Value,
    /// The Steam library the case starts from; `null` when it has none.
    #[serde(default)]
    pub library: Value,
    /// Store documents by store name.
    #[serde(default)]
    pub stores: Map<String, Value>,
    /// Files by `<HOME>`-relative path, content with `<HOME>` for the root.
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    /// `steam_metadata` entries by appId.
    #[serde(default)]
    pub metadata: Value,
    /// The bridge world the oracle seeded (libraries, processes, cascades, scripted spawn answers).
    #[serde(default)]
    pub bridge: Value,
}

/// One recorded step of a case.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoldenStep {
    pub op: String,
    #[serde(default)]
    pub input: Value,
    #[serde(default)]
    pub result: Value,
    pub rust: Vec<RustCall>,
    pub emits: Vec<Emit>,
    pub bus: Vec<BusEvent>,
    pub opens: Vec<String>,
    pub spawns: Vec<SpawnRecord>,
    pub kills: Vec<KillRecord>,
    pub files: FilesDelta,
    /// Milliseconds after [`BASE_MS`].
    #[serde(rename = "atMs")]
    pub at_ms: u64,
}

/// A rustInvoke call the TS made and what it answered: `reply`, or `reject` when it rejected.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RustCall {
    pub channel: String,
    pub args: Vec<Value>,
    #[serde(default)]
    pub reply: Value,
    #[serde(default)]
    pub reject: Option<Value>,
}

impl RustCall {
    /// `reply`, or an `Err` of `reject` (a string reject as itself, any other as its JSON text).
    pub fn answer(&self) -> Result<Value, String> {
        match &self.reject {
            Some(Value::String(reject)) => Err(reject.clone()),
            Some(other) if !other.is_null() => Err(other.to_string()),
            _ => Ok(self.reply.clone()),
        }
    }
}

/// A frame sent to the frontend.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Emit {
    pub channel: String,
    pub args: Value,
}

/// An in-process bus event.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BusEvent {
    pub event: String,
    #[serde(default)]
    pub payload: Value,
}

/// A process the TS spawned and what it answered. `class` is `helper` or `game` (D-19); a `null`
/// `timeoutMs` is a spawn with no timeout; a `null` `reply` is one whose output nobody read.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpawnRecord {
    pub argv: Vec<String>,
    pub class: String,
    #[serde(rename = "timeoutMs")]
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub reply: Value,
}

/// A signal the TS sent to one pid, with the start stamp it found that pid with.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KillRecord {
    pub pid: u32,
    pub signal: String,
    pub stamp: u64,
}

/// Files the step created and removed, `<HOME>`-relative.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilesDelta {
    pub created: Vec<String>,
    pub removed: Vec<String>,
}

// ---------------------------------------------------------------------------------------------
// The loader
// ---------------------------------------------------------------------------------------------

/// Loads one family from `root`, or says why it cannot. A family directory that does not exist, or
/// holds no case file, is an error, never an empty list: a replay that found nothing would pass
/// vacuously (82 D-05). The manifest's `count` must equal the case files on disk, its `floor` must be at
/// least 1 and `count` must not be below it. `MANIFEST.json` and `deltas.json` are not cases. Cases come
/// back sorted by case id.
pub fn try_load_family_in(
    root: &Path,
    family: &str,
) -> Result<(Vec<GoldenCase>, Manifest), String> {
    let dir = root.join(family);
    if !dir.is_dir() {
        return Err(format!(
            "golden family `{family}` is not recorded: no directory at {}",
            dir.display()
        ));
    }
    let mut names: Vec<String> = fs::read_dir(&dir)
        .map_err(|e| {
            format!(
                "golden family `{family}`: cannot list {}: {e}",
                dir.display()
            )
        })?
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.ends_with(".json") && name != "MANIFEST.json" && name != "deltas.json")
        .collect();
    if names.is_empty() {
        return Err(format!(
            "golden family `{family}` is empty: no case file in {}",
            dir.display()
        ));
    }
    names.sort();

    let manifest_text = fs::read_to_string(dir.join("MANIFEST.json"))
        .map_err(|_| format!("golden family `{family}` has no MANIFEST.json"))?;
    let manifest: Manifest = serde_json::from_str(&manifest_text).map_err(|e| {
        format!("golden family `{family}`: MANIFEST.json is not {{count, floor}}: {e}")
    })?;
    if manifest.floor < 1 {
        return Err(format!(
            "golden family `{family}`: the manifest floor is {}, below 1",
            manifest.floor
        ));
    }

    let mut cases = Vec::with_capacity(names.len());
    for name in names {
        let text = fs::read_to_string(dir.join(&name))
            .map_err(|e| format!("golden `{family}/{name}`: cannot read: {e}"))?;
        let case: GoldenCase = serde_json::from_str(&text)
            .map_err(|e| format!("golden `{family}/{name}`: not the 90.2-01 case shape: {e}"))?;
        let id = name.trim_end_matches(".json");
        if case.case != id {
            return Err(format!(
                "golden `{family}/{name}`: its `case` member is `{}`, not `{id}`",
                case.case
            ));
        }
        if case.family != family {
            return Err(format!(
                "golden `{family}/{name}`: its `family` member is `{}`",
                case.family
            ));
        }
        cases.push(case);
    }
    cases.sort_by(|a, b| a.case.cmp(&b.case));
    if cases.len() != manifest.count {
        return Err(format!(
            "golden family `{family}`: MANIFEST.json says {} cases, {} case files on disk",
            manifest.count,
            cases.len()
        ));
    }
    if manifest.count < manifest.floor {
        return Err(format!(
            "golden family `{family}`: {} cases is below the manifest floor {}",
            manifest.count, manifest.floor
        ));
    }
    Ok((cases, manifest))
}

/// [`try_load_family_in`], panicking with its reason.
pub fn load_family_in(root: &Path, family: &str) -> (Vec<GoldenCase>, Manifest) {
    try_load_family_in(root, family).unwrap_or_else(|e| panic!("{e}"))
}

/// One family of this crate's own fixtures. Panics on a missing or empty family directory, a manifest
/// count that differs from the case files, a floor below 1 or a case that is not the 90.2-01 shape.
pub fn load_family(family: &str) -> Vec<GoldenCase> {
    load_family_in(&golden_root(), family).0
}
