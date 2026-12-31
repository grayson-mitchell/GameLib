//! The one golden loader and the scripted ports every Phase 95 bridge replay in this crate uses.
//!
//! A golden is `tests/fixtures/golden/<family>/<case>.json`, recorded by the TypeScript oracle retired in
//! 97.3-18 (no golden is re-recorded; a behaviour change is a named delta). The shape
//! is the steaminstall one plus two optional step members, `tree` and (95.2-01) `notifies`:
//!
//! ```text
//! { family, case, tag, platform, seed: { config, library, stores, files },
//!   steps: [ { op, input, result,
//!              rust:   [ { channel, args, reply | reject } ],
//!              emits:  [ { channel, args } ],
//!              bus:    [ { event, payload } ],
//!              opens:  [ url ],
//!              spawns: [ { argv, timeoutMs, reply } ],
//!              files:  { created, removed },
//!              atMs, notifies?, tree? } ] }
//! ```
//!
//! plus `MANIFEST.json { count, floor }` and an optional `deltas.json`. `atMs` is relative to
//! [`BASE_MS`]. `notifies` is the toasts the step sent (`[{ title, body }]`), omitted when it sent none
//! (95.2-01: the install flow sends exactly one, and no earlier family's golden carries the member).
//! `tree` is the oracle's manifest of the game folder as the case built it (a path, a size and
//! a sha1 each), compared by the family that wrote it. A path under the profile is spelled `<HOME>` in a
//! recording; [`FakeHome`] and [`Scripted`] put the temp directory's own path in its place.
//!
//! The loader is strict: a member nothing here knows fails the load (a typo in a recording, or a member
//! the oracle grew that no replay reads, must never pass silently), and a member that is missing fails it
//! too. What the TypeScript recorded is never typed in a test: [`Scripted`] asserts each call the Rust
//! makes against the next recorded entry (channel and arguments) and answers what the recording
//! answered. A call the TypeScript did not make, one that differs and a recorded one the Rust never made
//! each fail [`Scripted::finish`], naming the channel.
//!
//! Per-family helpers belong in each family's own test file, never here; the one shared exception is
//! [`tree`] (95-08), the game-tree seeding and manifests every family that walks or writes a game folder
//! needs. Nothing here reaches the network, the Keychain or a process: every port is scripted.
#![allow(dead_code)]

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

pub mod drm_setup;
pub mod drm_stage;
pub mod overlay_steps;
pub mod tree;

use gamelib_core::clock::Clock;
use gamelib_i18n::Catalog;
use gamelib_steambridge::bottle::BottleCtx;
use gamelib_steambridge::install::ports::{
    DepotInstall, FixReporter, InstallLibrary, InstallPollOps, InstallSteps, Notifier,
};
use gamelib_steambridge::install::InstallCtx;
use gamelib_steambridge::maintenance::ports::{Copies, MaintenanceDepot, MaintenanceLibrary};
use gamelib_steambridge::maintenance::MaintenanceCtx;
use gamelib_steambridge::place::PlaceArgs;
use gamelib_steambridge::ports::{
    BridgeCtx, BridgeEngine, BridgePaths, BridgeStore, PeScans, RedistDownload, RedistOptIn,
    WineOutcome, WineRunner,
};
use gamelib_steambridge::redist::run::REDIST_PROCESS_TIMEOUT;
use gamelib_steambridge::redist::{RedistCtx, RedistInstallArgs};
use gamelib_steaminstall::bridge_facts::bottle_dir;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::{Acquired, Frontend, InstallCm, SafetyOps};
use serde_json::{json, Map, Value};

/// The engine's cap on `cxbottle --create` when the request names none (`CX_CREATE_CAP_MS`, 96.1-04).
pub const CX_CREATE_CAP_MS: u64 = 120_000;

/// The engine's cap on the `wineserver -k` after a create (`KILL_TIMEOUT_MS`, 96.1-04).
pub const ENGINE_KILL_CAP_MS: u64 = 15_000;

/// `PINNED_NOW_MS` of the TypeScript harness. A recorded `atMs` is relative to it.
pub const BASE_MS: u64 = 1_795_953_600_000;

/// Where the families live, relative to the crate root.
pub const GOLDEN_ROOT: &str = "tests/fixtures/golden";

/// How a recording spells the profile root.
pub const HOME_TOKEN: &str = "<HOME>";

/// The store whose entries carry the `.bridge` record.
pub const METADATA_STORE: &str = "steam_metadata";

/// The members a case, its seed, a step, a step's `files`, a `rust` entry, a `spawns` entry and an `emits`
/// entry may hold. Anything else fails the load.
const CASE_MEMBERS: [&str; 6] = ["family", "case", "tag", "platform", "seed", "steps"];
const SEED_MEMBERS: [&str; 4] = ["config", "library", "stores", "files"];
const STEP_MEMBERS: [&str; 12] = [
    "op", "input", "result", "rust", "emits", "bus", "opens", "spawns", "files", "atMs",
    "notifies", "tree",
];
const STEP_REQUIRED: [&str; 10] = [
    "op", "input", "result", "rust", "emits", "bus", "opens", "spawns", "files", "atMs",
];
const FILES_MEMBERS: [&str; 2] = ["created", "removed"];
const RUST_MEMBERS: [&str; 4] = ["channel", "args", "reply", "reject"];
const SPAWN_MEMBERS: [&str; 3] = ["argv", "timeoutMs", "reply"];
const EMIT_MEMBERS: [&str; 2] = ["channel", "args"];
const BUS_MEMBERS: [&str; 2] = ["event", "payload"];
const NOTIFY_MEMBERS: [&str; 2] = ["title", "body"];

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

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn array_of(v: &Value, key: &str) -> Vec<Value> {
    v.get(key)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// The loader
// ---------------------------------------------------------------------------------------------

/// `MANIFEST.json`: the vacuous-pass guard. `count` is the case files on disk, `floor` the lowest count
/// the family may ever hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Manifest {
    pub count: usize,
    pub floor: usize,
}

/// One recorded case.
#[derive(Debug, Clone)]
pub struct Case {
    /// The file stem, which equals the case's own `case` member.
    pub id: String,
    pub value: Value,
    /// The file text as recorded: it keeps the member order of an object, which `value` does not.
    pub text: String,
}

/// One recorded step of a case.
#[derive(Debug, Clone)]
pub struct Step {
    pub value: Value,
}

impl Case {
    pub fn family(&self) -> &str {
        self.value["family"].as_str().unwrap_or_default()
    }
    pub fn tag(&self) -> &str {
        self.value["tag"].as_str().unwrap_or_default()
    }
    /// `darwin`, `linux` or `win32` (the TS `process.platform` the case ran as); `darwin` when absent.
    pub fn platform(&self) -> &'static str {
        match self.value["platform"].as_str() {
            Some("linux") => "linux",
            Some("win32") => "win32",
            _ => "darwin",
        }
    }
    fn seed(&self, key: &str) -> Option<&Value> {
        self.value["seed"].get(key).filter(|v| !v.is_null())
    }
    /// The case's config slice (`appId`, `installdir`, `tree`, ...), `None` when it has none.
    pub fn seed_config(&self) -> Option<&Value> {
        self.seed("config")
    }
    /// The Steam library the case starts from, `None` when it has none.
    pub fn seed_library(&self) -> Option<&Value> {
        self.seed("library")
    }
    /// The store documents the case starts from, by store name.
    pub fn seed_stores(&self) -> Map<String, Value> {
        self.seed("stores")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    }
    /// Files the case starts with, by `<HOME>`-relative path, content with `<HOME>` for the root.
    pub fn seed_files(&self) -> BTreeMap<String, String> {
        self.seed("files")
            .and_then(Value::as_object)
            .map(|files| {
                files
                    .iter()
                    .filter_map(|(path, text)| Some((path.clone(), text.as_str()?.to_string())))
                    .collect()
            })
            .unwrap_or_default()
    }
    /// `seed.config.tree`: the declarative game-tree spec the case builds (`treeSpec.ts`), `None` when it
    /// has none.
    pub fn seed_tree(&self) -> Option<&Value> {
        self.seed_config()?.get("tree").filter(|v| !v.is_null())
    }
    pub fn steps(&self) -> Vec<Step> {
        array_of(&self.value, "steps")
            .into_iter()
            .map(|value| Step { value })
            .collect()
    }
}

impl Step {
    pub fn op(&self) -> &str {
        self.value["op"].as_str().unwrap_or_default()
    }
    pub fn input(&self) -> &Value {
        &self.value["input"]
    }
    pub fn result(&self) -> &Value {
        &self.value["result"]
    }
    pub fn rust(&self) -> Vec<Value> {
        array_of(&self.value, "rust")
    }
    pub fn emits(&self) -> Vec<Value> {
        array_of(&self.value, "emits")
    }
    pub fn bus(&self) -> Vec<Value> {
        array_of(&self.value, "bus")
    }
    pub fn opens(&self) -> Vec<Value> {
        array_of(&self.value, "opens")
    }
    pub fn spawns(&self) -> Vec<Value> {
        array_of(&self.value, "spawns")
    }
    /// `files.created`, `<HOME>/`-relative.
    pub fn files_created(&self) -> Vec<Value> {
        array_of(&self.value["files"], "created")
    }
    /// `files.removed`, `<HOME>/`-relative.
    pub fn files_removed(&self) -> Vec<Value> {
        array_of(&self.value["files"], "removed")
    }
    /// The toasts the step sent, `{ title, body }` each, in order. An empty list when the step sent none
    /// (the member is optional, so a step that sent no toast omits it).
    pub fn notifies(&self) -> Vec<Value> {
        array_of(&self.value, "notifies")
    }
    /// The oracle's manifest of the game folder after the step, `None` when the step records none.
    pub fn tree(&self) -> Option<&Value> {
        self.value.get("tree")
    }
    pub fn at_ms(&self) -> u64 {
        self.value["atMs"].as_u64().unwrap_or(0)
    }
}

/// The one `launch_head` case [`with_bottle_busy_delta`] applies to.
pub const BOTTLE_BUSY_CASE: &str = "launch_head--engine-prepare-bottle-busy";

/// The named delta of [`BOTTLE_BUSY_CASE`] (95 IN-05, quick 261223-ib9). The TypeScript told the player of a busy
/// bottle to reinstall the game; the Rust says that another game is running in it. This answers a clone of the recorded
/// step with the new key in the `showDialog` frame and the toast body, and the new tag in the `[engine-notice]` line.
/// It panics unless all three are there, so a changed recording cannot pass unseen.
pub fn with_bottle_busy_delta(step: &Step) -> Step {
    const OLD_KEY: &str = "gamelib:steam.engine.sharedBottle";
    const NEW_KEY: &str = "gamelib:engine.bottleBusy";
    const OLD_TAG: &str = "tag=engine-shared-bottle ";
    const NEW_TAG: &str = "tag=engine-bottle-busy ";
    let mut value = step.value.clone();
    let (mut frames, mut toasts, mut lines) = (0, 0, 0);
    for frame in value["emits"].as_array_mut().into_iter().flatten() {
        if frame["channel"] == "showDialog" && frame["args"][1] == OLD_KEY {
            frame["args"][1] = json!(NEW_KEY);
            frames += 1;
        }
    }
    for toast in value["notifies"].as_array_mut().into_iter().flatten() {
        if toast["body"] == OLD_KEY {
            toast["body"] = json!(NEW_KEY);
            toasts += 1;
        }
    }
    for log in value["result"]["logs"].as_array_mut().into_iter().flatten() {
        let message = log["message"].as_str().unwrap_or_default().to_string();
        if message.starts_with("[engine-notice]") && message.contains(OLD_TAG) {
            log["message"] = json!(message.replace(OLD_TAG, NEW_TAG));
            lines += 1;
        }
    }
    assert_eq!(
        (frames, toasts, lines),
        (1, 1, 1),
        "{BOTTLE_BUSY_CASE}: the recording no longer holds what this delta changes"
    );
    Step { value }
}

/// An object's members that are not in `allowed`, sorted.
fn unknown_members(value: &Value, allowed: &[&str]) -> Vec<String> {
    let mut extra: Vec<String> = value
        .as_object()
        .map(|map| {
            map.keys()
                .filter(|k| !allowed.contains(&k.as_str()))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    extra.sort();
    extra
}

/// Checks one case's shape: every member known, every required member present, every step's lists lists.
/// `at` names the case in the error.
pub fn validate_case(at: &str, value: &Value) -> Result<(), String> {
    let known = |path: &str, v: &Value, allowed: &[&str]| -> Result<(), String> {
        if !v.is_object() {
            return Err(format!("golden `{at}`: {path} is not an object"));
        }
        let extra = unknown_members(v, allowed);
        if extra.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "golden `{at}`: {path} has the unknown member(s) {extra:?}"
            ))
        }
    };
    known("the case", value, &CASE_MEMBERS)?;
    for key in CASE_MEMBERS {
        if value.get(key).is_none() {
            return Err(format!("golden `{at}`: the case has no `{key}`"));
        }
    }
    known("`seed`", &value["seed"], &SEED_MEMBERS)?;
    let steps = value["steps"]
        .as_array()
        .ok_or_else(|| format!("golden `{at}`: `steps` is not a list"))?;
    for (i, step) in steps.iter().enumerate() {
        let here = format!("step {i}");
        known(&here, step, &STEP_MEMBERS)?;
        for key in STEP_REQUIRED {
            if step.get(key).is_none() {
                return Err(format!("golden `{at}`: {here} has no `{key}`"));
            }
        }
        known(&format!("{here} `files`"), &step["files"], &FILES_MEMBERS)?;
        for (list, allowed) in [
            ("rust", &RUST_MEMBERS[..]),
            ("spawns", &SPAWN_MEMBERS[..]),
            ("emits", &EMIT_MEMBERS[..]),
            ("bus", &BUS_MEMBERS[..]),
        ] {
            let entries = step[list]
                .as_array()
                .ok_or_else(|| format!("golden `{at}`: {here} `{list}` is not a list"))?;
            for entry in entries {
                known(&format!("{here} `{list}` entry"), entry, allowed)?;
            }
        }
        if !step["opens"].is_array() {
            return Err(format!("golden `{at}`: {here} `opens` is not a list"));
        }
        if let Some(notifies) = step.get("notifies") {
            let entries = notifies
                .as_array()
                .ok_or_else(|| format!("golden `{at}`: {here} `notifies` is not a list"))?;
            for entry in entries {
                known(&format!("{here} `notifies` entry"), entry, &NOTIFY_MEMBERS)?;
            }
        }
    }
    Ok(())
}

/// Loads one family from `root`. A family directory that does not exist is an explicit "not recorded"
/// error, never an empty list: a replay that found nothing would pass vacuously. The manifest's `count`
/// must equal the case files on disk and must not be below its `floor`, and every case must pass
/// [`validate_case`].
pub fn load_family_in(root: &Path, family: &str) -> Result<(Vec<Case>, Manifest), String> {
    let dir = root.join(family);
    if !dir.is_dir() {
        return Err(format!(
            "golden family `{family}` is not recorded: no directory at {}",
            dir.display()
        ));
    }
    let manifest_text = fs::read_to_string(dir.join("MANIFEST.json"))
        .map_err(|_| format!("golden family `{family}` has no MANIFEST.json"))?;
    let manifest_value: Value = serde_json::from_str(&manifest_text)
        .map_err(|e| format!("golden family `{family}`: MANIFEST.json is not JSON: {e}"))?;
    let extra = unknown_members(&manifest_value, &["count", "floor"]);
    if !extra.is_empty() {
        return Err(format!(
            "golden family `{family}`: MANIFEST.json has the unknown member(s) {extra:?}"
        ));
    }
    let count = manifest_value["count"]
        .as_u64()
        .ok_or_else(|| format!("golden family `{family}`: MANIFEST.json has no count"))?
        as usize;
    let floor = manifest_value["floor"]
        .as_u64()
        .ok_or_else(|| format!("golden family `{family}`: MANIFEST.json has no floor"))?
        as usize;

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
    names.sort();

    let mut cases = Vec::with_capacity(names.len());
    for name in names {
        let text = fs::read_to_string(dir.join(&name))
            .map_err(|e| format!("golden `{family}/{name}`: cannot read: {e}"))?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| format!("golden `{family}/{name}`: not JSON: {e}"))?;
        let id = name.trim_end_matches(".json").to_string();
        if value["case"].as_str() != Some(id.as_str()) {
            return Err(format!(
                "golden `{family}/{name}`: its `case` member is not `{id}`"
            ));
        }
        if value["family"].as_str() != Some(family) {
            return Err(format!(
                "golden `{family}/{name}`: its `family` member is not `{family}`"
            ));
        }
        validate_case(&format!("{family}/{name}"), &value)?;
        cases.push(Case { id, value, text });
    }
    if cases.len() != count {
        return Err(format!(
            "golden family `{family}`: MANIFEST.json says {count} cases, {} case files on disk",
            cases.len()
        ));
    }
    if count < floor {
        return Err(format!(
            "golden family `{family}`: {count} cases is below the manifest floor {floor}"
        ));
    }
    Ok((cases, Manifest { count, floor }))
}

/// [`load_family_in`] over this crate's own fixtures.
pub fn load_family(family: &str) -> Result<(Vec<Case>, Manifest), String> {
    load_family_in(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN_ROOT),
        family,
    )
}

// ---------------------------------------------------------------------------------------------
// The fake HOME
// ---------------------------------------------------------------------------------------------

/// A fresh, disposable profile root per case, removed on drop. Never reused (the two-profile rule).
pub struct FakeHome {
    dir: tempfile::TempDir,
    root: PathBuf,
}

impl FakeHome {
    pub fn new() -> FakeHome {
        FakeHome::with_prefix("gamelib-steambridge-")
    }

    /// A fresh profile whose directory name starts with `prefix`: a hygiene test plants a marker word in the path, so a line
    /// that carries the home is caught by the marker alone (97.2-09).
    pub fn with_prefix(prefix: &str) -> FakeHome {
        let dir = tempfile::Builder::new()
            .prefix(prefix)
            .tempdir()
            .expect("create the fake HOME");
        // macOS hands out `/var/...`, a link to `/private/var/...`; the TS recorded either spelling as
        // `<HOME>`, and a path the code canonicalises must compare equal, so the root is the real path.
        // Windows keeps the path as given: canonicalize would add a `\\?\` prefix.
        #[cfg(unix)]
        let root = fs::canonicalize(dir.path()).expect("canonicalise the fake HOME");
        #[cfg(not(unix))]
        let root = dir.path().to_path_buf();
        FakeHome { dir, root }
    }

    /// A fresh profile with the case's `seed.files` written into it.
    pub fn for_case(case: &Case) -> FakeHome {
        let home = FakeHome::new();
        home.write_files(&case.seed_files());
        home
    }

    pub fn path(&self) -> &Path {
        &self.root
    }

    /// `<HOME>` as this profile's path text.
    pub fn text(&self) -> String {
        self.root.to_string_lossy().into_owned()
    }

    /// Writes `files` (paths relative to `<HOME>`, content with `<HOME>` for the root).
    pub fn write_files(&self, files: &BTreeMap<String, String>) {
        for (relative, text) in files {
            assert!(
                !relative.starts_with('/') && !relative.split('/').any(|part| part == ".."),
                "seed file {relative} is not a path inside the profile"
            );
            let path = relative
                .split('/')
                .fold(self.root.clone(), |path, part| path.join(part));
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create a seed file's directory");
            }
            fs::write(&path, self.expand_text(text)).expect("write a seed file");
        }
    }

    /// `text` with `<HOME>` replaced by this profile's path.
    pub fn expand_text(&self, text: &str) -> String {
        text.replace(HOME_TOKEN, &self.text())
    }

    /// Every string in `value` with `<HOME>` replaced by this profile's path.
    pub fn expand(&self, value: &Value) -> Value {
        map_strings(value, &|s| self.expand_text(s))
    }

    /// Every string in `value` with this profile's path replaced by `<HOME>`: an observed value in the
    /// recording's spelling.
    pub fn normalise(&self, value: &Value) -> Value {
        let home = self.text();
        map_strings(value, &|s| s.replace(&home, HOME_TOKEN))
    }

    /// Keeps the temp directory's handle alive for as long as the profile is used.
    pub fn handle(&self) -> &tempfile::TempDir {
        &self.dir
    }
}

impl Default for FakeHome {
    fn default() -> Self {
        FakeHome::new()
    }
}

fn map_strings(value: &Value, f: &dyn Fn(&str) -> String) -> Value {
    match value {
        Value::String(s) => Value::String(f(s)),
        Value::Array(items) => Value::Array(items.iter().map(|v| map_strings(v, f)).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), map_strings(v, f)))
                .collect(),
        ),
        other => other.clone(),
    }
}

// ---------------------------------------------------------------------------------------------
// The scripted ports
// ---------------------------------------------------------------------------------------------

/// What one step expects and what the Rust did during it.
#[derive(Default)]
struct StepState {
    /// The step's recorded `rust` entries not yet called, `<HOME>` expanded.
    rust: VecDeque<Value>,
    want_emits: Vec<Value>,
    want_bus: Vec<Value>,
    want_opens: Vec<Value>,
    emits: Vec<Value>,
    bus: Vec<Value>,
    opens: Vec<Value>,
    now_ms: u64,
    problems: Vec<String>,
    /// The step's recorded `spawns` not yet taken, `<HOME>` expanded (only when [`Scripted::expect_spawns`]).
    spawns: VecDeque<Value>,
    /// The toasts the step recorded (`[{ title, body }]`), and the ones the Rust sent (95.2-05).
    want_notifies: Vec<Value>,
    notifies: Vec<Value>,
    /// The step's recorded `files.created`, `<HOME>` expanded: what a good `cxbottle --create` leaves (96.1-04).
    files_created: Vec<String>,
}

/// Every port the bridge crate fills against, answered from a recording. One queue of the current step's
/// `rust` entries is shared by every port that maps to a channel ([`InstallCm`] and [`PeScans`]), so the
/// order across ports is checked too. [`BridgeStore`] is an in-memory
/// `steam_metadata` document seeded from `seed.stores.steam_metadata`: it makes no recorded call, and the
/// family reads it back to compare a write.
pub struct Scripted {
    home: PathBuf,
    home_text: String,
    config: Option<Value>,
    stores: Map<String, Value>,
    metadata: Mutex<Map<String, Value>>,
    state: Mutex<StepState>,
    /// Whether the family replays the TypeScript's direct `spawns` (the redist session end): a recorded spawn
    /// the Rust never ran is then a problem.
    expect_spawns: AtomicBool,
    /// Cancels the step's app from inside the opt-in read (a recorded abort before the call).
    cancel_on_opt_in: AtomicBool,
    /// A recorded abort inside the pass: `(when, app id)`, fired once (see [`Scripted::abort_during`]).
    abort: Mutex<Option<(String, String)>>,
    /// A gate the next download waits on after taking its recorded reply (see [`Scripted::hold_download`]).
    download_gate: Mutex<Option<mpsc::Receiver<()>>>,
    /// The seed's Steam library, for [`InstallLibrary::title`] (95.2-05).
    library: Option<Value>,
    /// The title the case's own recorded toast carried: the oracle knew the title from its game info, which
    /// the seed does not hold, so the toast is the one place a recording names it.
    toast_title: Option<String>,
    /// Whether a `engine_bottle_kill_wineserver` that omits `timeoutMs` is held to a recorded `null` bound
    /// (96.1-03: the TypeScript Stop spawned `wineserver -k` unbounded, the engine caps an omitted bound).
    omitted_kill_bound_is_null: AtomicBool,
    /// Whether an `engine_cx_resolve_bin_dir` the recording holds no entry for is answered here, outside the
    /// recording (96.4-15, D-964-07): the launch resolves the quit's `wineserver -k` through the engine, a call the
    /// TypeScript never made. Opt-in, so a family that records the op is still held to it.
    answers_unrecorded_cx_resolve: AtomicBool,
    /// Every `engine_*` op the Rust made, in order, with its arguments as made (96.1-03): the bottle replay
    /// holds the kill/reap order and the bottle names to this, not to the recording.
    engine_log: Mutex<Vec<(String, Value)>>,
    /// Whether the engine's own caps stand where the recording spawned with no bound (96.1-04, named deltas): a
    /// `cxbottle --create` the request left unbounded runs under the engine's 120 s cap, and the kill after a good
    /// create under its 15 s cap, where the TypeScript passed none. A replay turns this on only for a step whose
    /// recorded spawn carries a `null` bound.
    engine_caps_unbounded: AtomicBool,
    /// What a replay runs from inside the engine's create (a recorded abort during it): see
    /// [`Scripted::on_create`].
    create_hook: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl Scripted {
    /// Scripted ports for `case` over `home`. No step is loaded until [`Scripted::begin`].
    pub fn new(case: &Case, home: &FakeHome) -> Arc<Scripted> {
        let stores = home.expand(&Value::Object(case.seed_stores()));
        let stores = stores.as_object().cloned().unwrap_or_default();
        let metadata = stores
            .get(METADATA_STORE)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        Arc::new(Scripted {
            home: home.path().to_path_buf(),
            home_text: home.text(),
            config: case.seed_config().map(|v| home.expand(v)),
            stores,
            metadata: Mutex::new(metadata),
            state: Mutex::new(StepState {
                now_ms: BASE_MS,
                ..StepState::default()
            }),
            expect_spawns: AtomicBool::new(false),
            cancel_on_opt_in: AtomicBool::new(false),
            abort: Mutex::new(None),
            download_gate: Mutex::new(None),
            library: case.seed_library().map(|v| home.expand(v)),
            toast_title: case
                .steps()
                .iter()
                .flat_map(Step::notifies)
                .find_map(|n| n["title"].as_str().map(str::to_string)),
            omitted_kill_bound_is_null: AtomicBool::new(false),
            answers_unrecorded_cx_resolve: AtomicBool::new(false),
            engine_log: Mutex::new(Vec::new()),
            engine_caps_unbounded: AtomicBool::new(false),
            create_hook: Mutex::new(None),
        })
    }

    /// `<HOME>` as the profile's path. A bottle path is `Z:` plus the host path with its `/` turned to `\`,
    /// and the recorder spelled the profile inside one as `<HOME>` in its backslash form (`Z:<HOME>\engine`).
    fn expand(&self, value: &Value) -> Value {
        let bottle_home = format!("Z:{}", self.home_text.replace('/', "\\"));
        map_strings(value, &|s| {
            s.replace(&format!("Z:{HOME_TOKEN}"), &bottle_home)
                .replace(HOME_TOKEN, &self.home_text)
        })
    }

    fn normalise(&self, value: &Value) -> Value {
        let bottle_home = format!("Z:{}", self.home_text.replace('/', "\\"));
        map_strings(value, &|s| {
            s.replace(&bottle_home, &format!("Z:{HOME_TOKEN}"))
                .replace(&self.home_text, HOME_TOKEN)
        })
    }

    /// Loads `step`'s recorded calls and sets the clock to its `atMs`. A step left unfinished is
    /// reported by the next [`Scripted::finish`], so call that first.
    pub fn begin(&self, step: &Step) {
        let mut st = locked(&self.state);
        st.rust = step.rust().iter().map(|e| self.expand(e)).collect();
        st.spawns = if self.expect_spawns.load(Ordering::SeqCst) {
            step.spawns().iter().map(|e| self.expand(e)).collect()
        } else {
            VecDeque::new()
        };
        st.want_emits = step.emits();
        st.want_bus = step.bus();
        st.want_opens = step.opens();
        st.want_notifies = step.notifies();
        st.files_created = step
            .files_created()
            .iter()
            .filter_map(Value::as_str)
            .map(|p| {
                self.expand(&json!(p))
                    .as_str()
                    .unwrap_or_default()
                    .to_string()
            })
            .collect();
        st.emits.clear();
        st.bus.clear();
        st.opens.clear();
        st.notifies.clear();
        st.now_ms = BASE_MS + step.at_ms();
    }

    /// Asserts `channel` and `args` against the next recorded entry and answers its `reply`, or an
    /// `Err` of its `reject`. A call the recording does not hold, or one that differs, is a problem
    /// naming the channel and answers an `Err`.
    pub fn take(&self, channel: &str, args: Vec<Value>) -> Result<Value, String> {
        let mut st = locked(&self.state);
        let Some(next) = st.rust.pop_front() else {
            st.problems.push(format!(
                "{channel}: the recording holds no further call, but the Rust made one with {}",
                self.normalise(&Value::Array(args))
            ));
            return Err(format!("scripted:{channel}:unrecorded"));
        };
        let want_channel = next["channel"].as_str().unwrap_or_default();
        let args = Value::Array(args);
        // The recordings are the TypeScript's: its redist call carried `wineserverBinDir`, which Rust now reads from its own
        // runner registry (97.3-11), so the member is no part of what the Rust sends and is dropped from the recording.
        let mut recorded = next["args"].clone();
        if channel == "steambridge_redist_install" {
            if let Some(first) = recorded.get_mut(0).and_then(Value::as_object_mut) {
                first.remove("wineserverBinDir");
            }
        }
        if want_channel != channel || recorded != args {
            st.problems.push(format!(
                "{channel}: the next recorded call is {want_channel} with {}, the Rust made {channel} with {}",
                self.normalise(&next["args"]),
                self.normalise(&args)
            ));
            return Err(format!("scripted:{channel}:mismatch"));
        }
        answer(&next)
    }

    /// The arguments of the next recorded `rust` entry not yet taken, `<HOME>` expanded: for a replay that holds a call to a
    /// recorded value by its own rule (97-10: the launch input, whose off flags the recording keeps) before it
    /// [`Scripted::take`]s the entry with those same arguments.
    pub fn next_args(&self) -> Option<Value> {
        locked(&self.state).rust.front().map(|e| e["args"].clone())
    }

    /// Records a problem the replay found for itself (see [`Scripted::finish`]).
    pub fn note_problem(&self, problem: String) {
        locked(&self.state).problems.push(problem);
    }

    /// Gives `app_id` an empty `steam_metadata` entry when it has none. The TypeScript's writers fabricated a minimal one
    /// (`getOrCreateEntryForWrite`); the Rust never creates an entry (the library owner does), so a replay of a head step
    /// that records a `.bridge` write seeds the entry the owner would hold (97-10, named delta).
    pub fn seed_metadata_entry(&self, app_id: &str) {
        locked(&self.metadata)
            .entry(app_id.to_string())
            .or_insert_with(|| json!({}));
    }

    /// The channel of the next recorded `rust` entry not yet taken.
    pub fn next_channel(&self) -> Option<String> {
        locked(&self.state)
            .rust
            .front()
            .and_then(|e| e["channel"].as_str().map(str::to_string))
    }

    /// Drops the first `head` and the last `tail` recorded `rust` entries of the step just begun, answering their
    /// channels (head first, then tail). A launch step records the TypeScript head's own calls before the Rust op's
    /// first channel and the TypeScript gate's after its last (96.2-07): the op is held to what is between. A step with
    /// fewer than `head + tail` entries drops what is there.
    pub fn trim_recorded(&self, head: usize, tail: usize) -> (Vec<String>, Vec<String>) {
        let mut st = locked(&self.state);
        let channel = |e: Value| e["channel"].as_str().unwrap_or_default().to_string();
        let head = head.min(st.rust.len());
        let dropped_head: Vec<String> = st.rust.drain(..head).map(channel).collect();
        let tail = tail.min(st.rust.len());
        let keep = st.rust.len() - tail;
        let dropped_tail: Vec<String> = st.rust.drain(keep..).map(channel).collect();
        (dropped_head, dropped_tail)
    }

    /// Makes the recorded `spawns` part of what a step must do (see [`Scripted::take_spawn`]). Call before
    /// the first [`Scripted::begin`].
    pub fn expect_spawns(&self) {
        self.expect_spawns.store(true, Ordering::SeqCst);
    }

    /// Asserts `argv` and `timeout_ms` against the next recorded `spawns` entry (the TypeScript spawned a
    /// helper directly where the Rust goes through an engine op: a seam translation, never a behaviour delta)
    /// and answers its `reply`. A spawn the recording does not hold, or one that differs, is a problem.
    pub fn take_spawn(&self, argv: &[String], timeout_ms: u64) -> Result<Value, String> {
        self.take_spawn_bound(argv, Some(timeout_ms))
    }

    /// [`Scripted::take_spawn`] with the bound as the recording spells it: `None` is a recorded `null` (no bound).
    pub fn take_spawn_bound(
        &self,
        argv: &[String],
        timeout_ms: Option<u64>,
    ) -> Result<Value, String> {
        let timeout = timeout_ms.map_or(Value::Null, |ms| json!(ms));
        let mut st = locked(&self.state);
        let Some(next) = st.spawns.pop_front() else {
            st.problems.push(format!(
                "spawn {argv:?}: the recording holds no further spawn"
            ));
            return Err("scripted:spawn:unrecorded".to_string());
        };
        if next["argv"] != json!(argv) || next["timeoutMs"] != timeout {
            st.problems.push(format!(
                "spawn: the next recorded spawn is {} within {}, the Rust ran {argv:?} within {timeout}",
                next["argv"], next["timeoutMs"]
            ));
            return Err("scripted:spawn:mismatch".to_string());
        }
        Ok(next["reply"].clone())
    }

    /// Holds a `engine_bottle_kill_wineserver` that leaves `timeoutMs` out to a recorded spawn with a `null`
    /// bound (96.1-03, T-96.1-07). The TypeScript Stop spawned `wineserver -k` with no bound at all; the Rust leaves
    /// the bound out and the engine caps it at 15 s. That is a named delta, so a replay turns this on only for a
    /// step it has named.
    pub fn omitted_kill_bound_is_null(&self, on: bool) {
        self.omitted_kill_bound_is_null.store(on, Ordering::SeqCst);
    }

    /// Answers an `engine_cx_resolve_bin_dir` that the recording holds no next entry for with a CrossOver bin
    /// directory, outside the recording and the engine log (96.4-15, D-964-07: the launch's quit-kill resolution, which
    /// the TypeScript never made). A resolve the recording does hold is still replayed from it.
    pub fn answer_unrecorded_cx_resolve(&self, on: bool) {
        self.answers_unrecorded_cx_resolve
            .store(on, Ordering::SeqCst);
    }

    /// Every engine op the Rust made since the last call, in order, with its arguments as made. Clears the log.
    pub fn take_engine_calls(&self) -> Vec<(String, Value)> {
        std::mem::take(&mut *locked(&self.engine_log))
    }

    /// Lets the engine's own caps stand where the recording spawned with no bound (96.1-04): see
    /// [`Scripted::engine_caps_unbounded`]. A named delta, so a replay turns it on only for a step it has named.
    pub fn engine_caps_unbounded_spawns(&self, on: bool) {
        self.engine_caps_unbounded.store(on, Ordering::SeqCst);
    }

    /// Sets (or clears) what runs from inside the engine's create, once the create has been called: a recorded
    /// abort that lands during it (96.1-04). A built-in engine create runs it after taking its recorded answer; a
    /// CrossOver create before its spawn, so the engine sees the cancel as `cxbottle` ran.
    pub fn on_create(&self, hook: Option<Arc<dyn Fn() + Send + Sync>>) {
        *locked(&self.create_hook) = hook;
    }

    fn fire_create_hook(&self) -> bool {
        let hook = locked(&self.create_hook).clone();
        hook.map(|h| h()).is_some()
    }

    /// Takes the first recorded call of `channel` out of the queue, wherever it stands, and answers its reply:
    /// work the Rust no longer makes as a call of its own because the engine does it inside another op (96.1-04:
    /// the CrossOver create removes what it created, where the TypeScript made a call after its reap).
    pub fn take_internal(&self, channel: &str) -> Option<Value> {
        let mut st = locked(&self.state);
        let at = st
            .rust
            .iter()
            .position(|e| e["channel"] == json!(channel))?;
        st.rust.remove(at).map(|e| e["reply"].clone())
    }

    /// Writes the step's recorded `files.created` under the profile: what a good create leaves behind (96.1-04).
    fn write_created_files(&self) -> Result<(), String> {
        let files = locked(&self.state).files_created.clone();
        for file in files {
            let path = Path::new(&file);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let body = if file.ends_with("cxbottle.conf") {
                "[Bottle]\n"
            } else {
                "fixture\n"
            };
            fs::write(path, body).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// The engine's `engine_bottle_create_crossover`, answered from the recorded `cxbottle --create` spawn (a seam
    /// translation: the TypeScript spawned it itself, the Rust asks the engine to). The spawn is held to its argv
    /// and bound; what a good create leaves (`files.created`) is written under the profile; the answer is the
    /// engine's `CreateBottleResult` the recorded outcome stands for, cleanup spawns included.
    fn crossover_create(&self, args: &Value) -> Result<Value, String> {
        let name = args["bottleName"].as_str().unwrap_or_default();
        let bin_dir = args["binDir"].as_str().unwrap_or_default();
        let dir = bottle_dir(&self.home, name);
        let created_here = !dir.exists();
        let unbounded = self.engine_caps_unbounded.load(Ordering::SeqCst);
        let cancelled = self.fire_create_hook();

        let argv = [
            format!("{bin_dir}/cxbottle"),
            "--create".to_string(),
            "--bottle".to_string(),
            name.to_string(),
            "--template".to_string(),
            "win10_64".to_string(),
        ];
        let create_bound = match args["createTimeoutMs"].as_u64() {
            None if unbounded => None,
            None => Some(CX_CREATE_CAP_MS),
            some => some,
        };
        let reply = self.take_spawn_bound(&argv, create_bound)?;
        let wineserver = [format!("{bin_dir}/wineserver"), "-k".to_string()];
        let failed = |code: &str, message: String| {
            // The engine kills the wineserver, then removes only what it created: the removal is its own, not a call.
            let _ = self.take_spawn_bound(&wineserver, Some(ENGINE_KILL_CAP_MS));
            if created_here {
                self.take_internal("engine_bottle_remove_created");
            }
            Ok(json!({ "status": "error", "errorCode": code, "error": message }))
        };

        if let Some(thrown) = reply["reject"].as_str() {
            return failed(
                "crossover-create-failed",
                format!("Failed to create CrossOver bottle \"{name}\": {thrown}"),
            );
        }
        if reply["code"].is_null() {
            return if reply["timedOut"] == json!(true) {
                failed(
                    "crossover-create-timeout",
                    "CrossOver did not finish creating the bottle".to_string(),
                )
            } else if cancelled {
                failed("provision-aborted", "bottle creation cancelled".to_string())
            } else {
                failed(
                    "crossover-create-failed",
                    format!("Failed to create CrossOver bottle \"{name}\": "),
                )
            };
        }
        self.write_created_files()?;
        if !dir.join("cxbottle.conf").exists() {
            return failed(
                "crossover-create-failed",
                format!("Failed to create CrossOver bottle \"{name}\""),
            );
        }
        let kill_bound = if unbounded {
            None
        } else {
            Some(ENGINE_KILL_CAP_MS)
        };
        let _ = self.take_spawn_bound(&wineserver, kill_bound);
        Ok(json!({ "status": "done", "createdHere": created_here }))
    }

    /// Makes the next opt-in read cancel the running op of the app it was asked about.
    pub fn cancel_on_opt_in(&self, on: bool) {
        self.cancel_on_opt_in.store(on, Ordering::SeqCst);
    }

    /// Arms a recorded abort that lands inside the pass, cancelling `app_id`'s run once: `when` is the
    /// recording's own words, `while the download is in flight` (from the download port; the TypeScript's
    /// `steaminstall_cancel` call is consumed there, the Rust's cancel reaching the run's token directly) or
    /// `when the first installer runs` (from the first wine step under the installer bound, which then
    /// completes as the recorded one did: a running installer is not killed). Any other `when` arms nothing.
    pub fn abort_during(&self, when: Option<&str>, app_id: &str) {
        *locked(&self.abort) = when
            .filter(|w| {
                matches!(
                    *w,
                    "while the download is in flight" | "when the first installer runs"
                )
            })
            .map(|w| (w.to_string(), app_id.to_string()));
    }

    /// Holds the next shared-redist download, after it has taken its recorded reply, until the returned sender
    /// sends (or is dropped, or 30 s pass). The replay of a recorded join uses it to keep a run in flight while
    /// a second call arrives.
    pub fn hold_download(&self) -> mpsc::Sender<()> {
        let (release, gate) = mpsc::channel();
        *locked(&self.download_gate) = Some(gate);
        release
    }

    /// Takes the armed abort when it is `when`'s, answering the app to cancel.
    fn take_abort(&self, when: &str) -> Option<String> {
        let mut armed = locked(&self.abort);
        if armed.as_ref().is_some_and(|(w, _)| w == when) {
            return armed.take().map(|(_, app)| app);
        }
        None
    }

    /// How many frames, bus events, opens and toasts the Rust has sent in the current step (97-11: the head's quit test holds
    /// that none follows the cancel).
    pub fn sent_count(&self) -> usize {
        let st = locked(&self.state);
        st.emits.len() + st.bus.len() + st.opens.len() + st.notifies.len()
    }

    /// How many of the step's recorded `rust` entries are still waiting for their call (97-11: a head that made a port
    /// call after the cancel would have taken one, or recorded a problem).
    pub fn recorded_left(&self) -> usize {
        locked(&self.state).rust.len()
    }

    /// What went wrong so far in this step, one line per problem.
    pub fn problems(&self) -> Vec<String> {
        locked(&self.state).problems.clone()
    }

    /// The end of a step: every problem, one for each recorded call the Rust never made (naming its
    /// channel), and one for each of `emits`, `bus` and `opens` that differs from the recording. `Ok` only
    /// when the Rust did exactly what the TypeScript did. Clears the step.
    pub fn finish(&self) -> Result<(), Vec<String>> {
        let mut st = locked(&self.state);
        let mut out = std::mem::take(&mut st.problems);
        for left in std::mem::take(&mut st.spawns) {
            out.push(format!(
                "spawn {}: recorded, but the Rust never ran it",
                left["argv"]
            ));
        }
        for left in st.rust.drain(..) {
            out.push(format!(
                "{}: recorded, but the Rust never made it",
                left["channel"].as_str().unwrap_or("<no channel>")
            ));
        }
        let observed = [
            ("emits", &st.want_emits, &st.emits),
            ("bus", &st.want_bus, &st.bus),
            ("opens", &st.want_opens, &st.opens),
            ("notifies", &st.want_notifies, &st.notifies),
        ];
        for (name, want, got) in observed {
            let got = self.normalise(&Value::Array(got.clone()));
            let want = Value::Array(want.clone());
            if got != want {
                out.push(format!("{name}: recorded {want}, the Rust made {got}"));
            }
        }
        st.emits.clear();
        st.bus.clear();
        st.opens.clear();
        st.notifies.clear();
        if out.is_empty() {
            Ok(())
        } else {
            Err(out)
        }
    }

    /// The toasts the Rust sent in the current step, `{ title, body }` each, in order (95.2-05).
    pub fn notifies(&self) -> Vec<Value> {
        locked(&self.state).notifies.clone()
    }

    /// Records one toast as the session replay saw it, `title` and `body` as the recording spells them (the catalogue
    /// keys, the recorder's stand-in for rendered copy) (96.2-05).
    pub fn record_notify(&self, title: &str, body: &str) {
        locked(&self.state)
            .notifies
            .push(json!({ "title": title, "body": body }));
    }

    /// The profile this script expands `<HOME>` to.
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// A seeded store document, `<HOME>` expanded.
    pub fn store(&self, name: &str) -> Option<&Value> {
        self.stores.get(name)
    }

    /// The `steam_metadata` entry of `app_id` as it is now (after any write).
    pub fn metadata_entry(&self, app_id: &str) -> Option<Value> {
        locked(&self.metadata).get(app_id).cloned()
    }
}

/// A recorded entry's answer: its `reply`, or an `Err` of its `reject`.
fn answer(entry: &Value) -> Result<Value, String> {
    match entry.get("reject") {
        Some(Value::String(reject)) => Err(reject.clone()),
        Some(other) if !other.is_null() => Err(other.to_string()),
        _ => Ok(entry.get("reply").cloned().unwrap_or(Value::Null)),
    }
}

impl BridgeStore for Scripted {
    fn bridge_record(&self, app_id: &str) -> Option<Value> {
        locked(&self.metadata)
            .get(app_id)?
            .get("bridge")
            .filter(|v| !v.is_null())
            .cloned()
    }

    fn replace_bridge_record(&self, app_id: &str, record: Option<Value>) -> Result<bool, String> {
        let mut metadata = locked(&self.metadata);
        let Some(Value::Object(entry)) = metadata.get_mut(app_id) else {
            return Ok(false);
        };
        match record {
            Some(record) => {
                entry.insert("bridge".to_string(), record);
            }
            None => {
                entry.remove("bridge");
            }
        }
        Ok(true)
    }
}

/// A [`BridgeCtx`] over `scripted` for `home`: every port the scripted one. The built shims are named
/// under the fake profile (`<HOME>/built/`); a family that places a shim writes or reads them there.
pub fn build_ctx(scripted: &Arc<Scripted>, home: &FakeHome) -> BridgeCtx {
    BridgeCtx {
        store: scripted.clone(),
        paths: BridgePaths {
            user_home: home.path().to_path_buf(),
            built_shim86: home.path().join("built").join("steam_api.dll"),
            built_shim64: home.path().join("built").join("steam_api64.dll"),
        },
        scans: scripted.clone(),
        cm: scripted.clone(),
        shutdown: gamelib_core::shutdown::Shutdown::new(),
    }
}

impl PeScans for Scripted {
    fn steam_api_imports(&self, exe: &Path, app_id: &str) -> Result<Value, String> {
        self.take(
            "scan_steam_api_imports",
            vec![json!({ "exePath": exe.to_string_lossy(), "appId": app_id })],
        )
    }

    fn pe_imported_dlls(&self, exe: &Path) -> Result<Value, String> {
        self.take(
            "scan_pe_imported_dlls",
            vec![json!({ "exePath": exe.to_string_lossy() })],
        )
    }

    fn contained_real(&self, path: &Path, root: &Path) -> Result<Value, String> {
        self.take(
            "scan_contained_real",
            vec![json!({ "path": path.to_string_lossy(), "rootDir": root.to_string_lossy() })],
        )
    }

    fn steam_drm(&self, exe: &Path) -> Result<Value, String> {
        self.take(
            "scan_steam_drm",
            vec![json!({ "exePath": exe.to_string_lossy() })],
        )
    }

    fn steamstub_section(&self, exe: &Path) -> Result<Value, String> {
        self.take(
            "scan_steamstub_section",
            vec![json!({ "exePath": exe.to_string_lossy() })],
        )
    }
}

impl InstallCm for Scripted {
    fn acquire(&self, reason: &str, app_name: Option<&str>) -> Acquired {
        let mut opts = json!({ "reason": reason });
        if let Some(app_name) = app_name {
            opts["appName"] = json!(app_name);
        }
        match self.take("steamsvc_session_acquire", vec![opts]) {
            Ok(reply) if reply["ok"] == json!(true) => Acquired::Granted {
                lease_id: reply["leaseId"].as_u64().unwrap_or(0) as u32,
                steam_id: reply["steamId"].as_str().unwrap_or_default().to_string(),
                // An absent or null list is an unreadable one (the TS `licenses ?? null`).
                licenses: reply.get("licenses").filter(|l| !l.is_null()).cloned(),
            },
            Ok(reply) => Acquired::Refused {
                refusal: reply["refusal"]
                    .as_str()
                    .unwrap_or("client-not-ready")
                    .to_string(),
            },
            Err(reject) => Acquired::Refused { refusal: reject },
        }
    }

    fn acquire_open(&self, reason: &str) -> Option<u32> {
        let reply = self
            .take(
                "steamsvc_session_acquire_open",
                vec![json!({ "reason": reason })],
            )
            .ok()?;
        (reply["ok"] == json!(true))
            .then(|| reply["leaseId"].as_u64())
            .flatten()
            .map(|id| id as u32)
    }

    fn acquire_open_licensed(&self, reason: &str) -> Option<(u32, Option<Value>)> {
        let reply = self
            .take(
                "steamsvc_session_acquire_open",
                vec![json!({ "reason": reason })],
            )
            .ok()?;
        (reply["ok"] == json!(true)).then(|| {
            (
                reply["leaseId"].as_u64().unwrap_or(0) as u32,
                reply.get("licenses").filter(|l| !l.is_null()).cloned(),
            )
        })
    }

    fn release(&self, lease_id: u32) {
        let _ = self.take(
            "steamcm_session_release",
            vec![json!({ "leaseId": lease_id })],
        );
    }

    fn licenses(&self, lease_id: u32) -> Result<Value, String> {
        self.take("steamcm_licenses", vec![json!({ "leaseId": lease_id })])
    }

    fn product_info(
        &self,
        lease_id: u32,
        apps: Vec<u32>,
        packages: Vec<u32>,
        incl_tokens: bool,
        _timeout: Option<Duration>,
    ) -> Result<Value, String> {
        // A timeout is a recorded `reject: "timeout"`; the scripted port never waits.
        self.take(
            "steamcm_product_info",
            vec![json!({
                "leaseId": lease_id,
                "apps": apps,
                "packages": packages,
                "inclTokens": incl_tokens,
            })],
        )
    }

    fn depot_key(&self, lease_id: u32, app_id: u32, depot_id: u32) -> Result<Value, String> {
        self.take(
            "steamcm_depot_key",
            vec![json!({ "leaseId": lease_id, "appId": app_id, "depotId": depot_id })],
        )
    }

    fn manifest_request_code(
        &self,
        lease_id: u32,
        app_id: u32,
        depot_id: u32,
        manifest_id: String,
        branch: String,
    ) -> Result<Value, String> {
        self.take(
            "steamcm_manifest_request_code",
            vec![json!({
                "leaseId": lease_id,
                "appId": app_id,
                "depotId": depot_id,
                "manifestId": manifest_id,
                "branch": branch,
            })],
        )
    }

    fn content_servers(&self, lease_id: u32, app_id: Option<u32>) -> Result<Value, String> {
        // An absent appId is an omitted key on the wire (`undefined`), never `null`.
        let mut args = json!({ "leaseId": lease_id });
        if let Some(app_id) = app_id {
            args["appId"] = json!(app_id);
        }
        self.take("steamcm_content_servers", vec![args])
    }

    fn anon_product_info(
        &self,
        apps: Vec<u32>,
        packages: Vec<u32>,
        incl_tokens: bool,
        _timeout: Option<Duration>,
    ) -> Result<Value, String> {
        self.take(
            "steamcm_anon_product_info",
            vec![json!({ "apps": apps, "packages": packages, "inclTokens": incl_tokens })],
        )
    }

    fn ensure_client_ready(&self, app_id: &str) -> Value {
        match self.take("steamsvc_ensure_client_ready", vec![json!(app_id)]) {
            Ok(reply) => reply,
            Err(reject) => json!({ "status": "needs-install", "ready": false, "error": reject }),
        }
    }

    fn persisted_steam_id64(&self) -> Option<String> {
        // The `steam_store` document's `userData.steamId`, from `seed.stores` or, failing that, the
        // seeded config slice.
        let from = |doc: Option<&Value>| {
            doc?.get("userData")?
                .get("steamId")?
                .as_str()
                .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
                .map(str::to_string)
        };
        from(self.stores.get("steam_store")).or_else(|| from(self.config.as_ref()))
    }
}

// ---------------------------------------------------------------------------------------------
// The shared-redist runner's ports (95.1-08)
// ---------------------------------------------------------------------------------------------

/// The clock a redist step runs on: pinned at [`BASE_MS`] plus the step's `atMs`.
struct ScriptedClock(Arc<Scripted>);

impl Clock for ScriptedClock {
    fn now_ms(&self) -> u64 {
        locked(&self.0.state).now_ms
    }
}

impl WineRunner for Scripted {
    /// One wine step: `command` and the bound are asserted against the recording (`wine_run_command` with
    /// `{ command, timeoutMs }`). A recorded `hangs` is a step that ran to its bound; a recorded `reject` is a
    /// step the TypeScript saw throw, which the port answers as nothing having run.
    fn run(&self, command: &Value, bound: Duration, _cancel: &CancelToken) -> WineOutcome {
        let args = vec![json!({ "command": command, "timeoutMs": bound.as_millis() as u64 })];
        if bound == REDIST_PROCESS_TIMEOUT {
            if let Some(app) = self.take_abort("when the first installer runs") {
                gamelib_steaminstall::ops::cancel_tracked_app(&app);
            }
        }
        match self.take("wine_run_command", args) {
            Ok(reply) if reply["hangs"] == json!(true) => WineOutcome {
                timed_out: true,
                ..WineOutcome::default()
            },
            Ok(reply) => WineOutcome {
                code: reply["code"].as_i64().map(|c| c as i32),
                stdout: reply["stdout"].as_str().unwrap_or_default().to_string(),
                ..WineOutcome::default()
            },
            Err(_) => WineOutcome::default(),
        }
    }
}

impl BridgeEngine for Scripted {
    /// Every `engine_*` channel is answered from the recording. One seam translation: where the TypeScript's
    /// stock-CrossOver session end spawned `<bin>/wineserver -k` itself (a recorded `spawns` entry), the Rust
    /// asks `engine_bottle_kill_wineserver`. The call is held to that spawn (the binary, `-k`, the bound) and
    /// answers as the TypeScript read the spawn: it ran to an exit unless its code was null.
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        if op == "engine_cx_resolve_bin_dir"
            && self.answers_unrecorded_cx_resolve.load(Ordering::SeqCst)
            && self.next_channel().as_deref() != Some(op)
        {
            return Ok(json!("/cx/bin"));
        }
        locked(&self.engine_log).push((op.to_string(), args.clone()));
        if op == "engine_bottle_kill_wineserver" && self.next_channel().as_deref() != Some(op) {
            let bin = args["wineserverBin"].as_str().unwrap_or_default();
            let timeout = match args["timeoutMs"].as_u64() {
                None if self.omitted_kill_bound_is_null.load(Ordering::SeqCst) => None,
                other => Some(other.unwrap_or(0)),
            };
            let reply = self.take_spawn_bound(&[bin.to_string(), "-k".to_string()], timeout)?;
            return Ok(json!(!reply["code"].is_null()));
        }
        if op == "engine_cx_resolve_bin_dir"
            && args["hintWineBins"]
                .as_array()
                .is_some_and(|h| !h.is_empty())
        {
            // The TypeScript hinted CrossOver's location from the Steam bottle's persisted engine (none is
            // seeded here); the Rust hints from the game's own bottle settings, and only for a CrossOver
            // engine. A recorded empty hint takes any hint the Rust built.
            let recorded_empty = locked(&self.state)
                .rust
                .front()
                .is_some_and(|e| e["args"] == json!([{ "hintWineBins": [] }]));
            if recorded_empty {
                return self.take(op, vec![json!({ "hintWineBins": [] })]);
            }
        }
        if op == "engine_bottle_create_crossover" && self.next_channel().as_deref() != Some(op) {
            return self.crossover_create(&args);
        }
        if op == "engine_bottle_create_fallback" {
            let reply = self.take(op, vec![args]);
            // What a good built-in engine create leaves behind is the step's recorded `files.created`.
            if reply.as_ref().is_ok_and(|r| r["status"] == json!("done")) {
                self.write_created_files()?;
            }
            // A recorded abort during the built-in engine's creation lands after the create took its answer.
            self.fire_create_hook();
            return reply;
        }
        self.take(op, vec![args])
    }
}

impl RedistDownload for Scripted {
    fn download(
        &self,
        args: &Value,
        _cancel: &CancelToken,
        _on_component: &dyn Fn(&str),
    ) -> Result<Value, String> {
        let reply = self.take("steaminstall_shared_redist", vec![args.clone()]);
        let gate = locked(&self.download_gate).take();
        if let Some(gate) = gate {
            let _ = gate.recv_timeout(Duration::from_secs(30));
        }
        if let Some(app) = self.take_abort("while the download is in flight") {
            gamelib_steaminstall::ops::cancel_tracked_app(&app);
            // The TypeScript's abort listener sent `steaminstall_cancel`; the Rust's cancel is the token.
            let _ = self.take("steaminstall_cancel", vec![json!({ "appId": app })]);
        }
        reply
    }
}

impl RedistOptIn for Scripted {
    /// The `steamSharedRedists` member of the game's local known-fix profile, in the fake profile (the file
    /// a step's `before` writes), `None` when there is none.
    fn steam_shared_redists(&self, app_id: &str) -> Option<Value> {
        if self.cancel_on_opt_in.load(Ordering::SeqCst) {
            gamelib_steaminstall::ops::cancel_tracked_app(app_id);
        }
        let path = self
            .home
            .join("Library/Application Support/GameLib/fixes/local")
            .join(format!("{app_id}-steam.profile.json"));
        let text = fs::read_to_string(path).ok()?;
        serde_json::from_str::<Value>(&text)
            .ok()?
            .get("steamSharedRedists")
            .cloned()
    }
}

impl Frontend for Scripted {
    fn emit(&self, channel: &str, payload: Value) {
        let args = if payload.is_array() {
            payload
        } else {
            json!([payload])
        };
        locked(&self.state)
            .emits
            .push(json!({ "channel": channel, "args": args }));
    }

    fn bus(&self, event: &str, payload: Value) {
        locked(&self.state)
            .bus
            .push(json!({ "event": event, "payload": payload }));
    }
}

/// A [`RedistCtx`] over `scripted` for `home` (macOS, the platform the recordings were made on): the wine
/// step, every engine channel, the shared-redist download, the known-fix opt-in and the frontend all answered
/// from the recording, the clock pinned at [`BASE_MS`] plus the step's `atMs`, and the cache where the
/// recordings put it (`<HOME>/Library/Application Support/GameLib/steam_store/sharedRedist/steamapps`).
/// Also makes the recorded `spawns` part of each step ([`Scripted::expect_spawns`]).
pub fn build_redist_ctx(scripted: &Arc<Scripted>, home: &FakeHome) -> RedistCtx {
    scripted.expect_spawns();
    RedistCtx {
        wine: scripted.clone(),
        engine: scripted.clone(),
        download: scripted.clone(),
        opt_in: scripted.clone(),
        frontend: scripted.clone(),
        clock: Arc::new(ScriptedClock(scripted.clone())),
        cache_steamapps_dir: home
            .path()
            .join("Library/Application Support/GameLib/steam_store/sharedRedist/steamapps"),
        user_home: home.path().to_path_buf(),
        platform: "darwin",
        shutdown: gamelib_core::shutdown::Shutdown::new(),
    }
}

/// The settle timer of a replay (96.1-05): a clock that only moves when [`VirtualSettleTimer::advance`] moves it.
///
/// A callback runs synchronously inside `advance`, in order of due time and then of the order it was scheduled (the
/// rule `RuntimeSettleTimer` keeps on the real clock), with no lock held, so a recorded reap of a firing settle is
/// consumed by [`Scripted`] inside the `advance` step that fired it.
#[derive(Default)]
pub struct VirtualSettleTimer {
    state: Arc<Mutex<VirtualClock>>,
}

type Fire = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct VirtualClock {
    now: u64,
    next_seq: u64,
    due: BTreeMap<(u64, u64), Fire>,
}

struct VirtualHandle {
    state: Arc<Mutex<VirtualClock>>,
    key: (u64, u64),
}

impl gamelib_steambridge::bottle::settle::TimerHandle for VirtualHandle {
    fn cancel(&self) {
        locked(&self.state).due.remove(&self.key);
    }
}

impl gamelib_steambridge::bottle::settle::SettleTimer for VirtualSettleTimer {
    fn after(
        &self,
        delay_ms: u64,
        fire: Fire,
    ) -> Box<dyn gamelib_steambridge::bottle::settle::TimerHandle> {
        let mut clock = locked(&self.state);
        let key = (clock.now + delay_ms, clock.next_seq);
        clock.next_seq += 1;
        clock.due.insert(key, fire);
        Box::new(VirtualHandle {
            state: self.state.clone(),
            key,
        })
    }
}

impl VirtualSettleTimer {
    pub fn new() -> Arc<VirtualSettleTimer> {
        Arc::new(VirtualSettleTimer::default())
    }

    /// Moves the clock `ms` forward, running every callback that falls due on the way, each with the clock at its
    /// own due time.
    pub fn advance(&self, ms: u64) {
        let target = locked(&self.state).now + ms;
        loop {
            let next = {
                let mut clock = locked(&self.state);
                let due = clock.due.keys().next().copied();
                match due {
                    Some(key) if key.0 <= target => {
                        clock.now = key.0;
                        clock.due.remove(&key)
                    }
                    _ => None,
                }
            };
            match next {
                Some(fire) => fire(),
                None => break,
            }
        }
        locked(&self.state).now = target;
    }

    /// The callbacks waiting to fire.
    pub fn pending(&self) -> usize {
        locked(&self.state).due.len()
    }
}

/// The context a bottle lifecycle op runs against (96.1-03): the scripted engine, the fake profile, a fresh
/// shutdown and the virtual settle clock (96.1-05). One per case, shared by the case's steps: the created set
/// (96.1-04) and the settle registry (96.1-05) are case state. The recorded `spawns` are part of what a step must
/// do, as for the redist session end.
pub fn build_bottle_ctx(
    scripted: &Arc<Scripted>,
    home: &FakeHome,
) -> (BottleCtx, Arc<VirtualSettleTimer>) {
    scripted.expect_spawns();
    let timer = VirtualSettleTimer::new();
    let ctx = BottleCtx::new(
        scripted.clone(),
        home.path().to_path_buf(),
        gamelib_core::shutdown::Shutdown::new(),
    )
    .with_settle_timer(timer.clone());
    (ctx, timer)
}

/// A sorted, path-and-size listing of `dir` (a directory is `path/`, a file `path size`): the Rust port of the
/// TypeScript oracle's `treeDigest` (`bottleRig.ts`), so a bottle can be proved unchanged against a recording.
/// A missing directory lists as `[]`.
pub fn tree_digest(dir: &Path) -> Vec<String> {
    fn walk(root: &Path, current: &Path, out: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(current) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let full = entry.path();
            let rel = full
                .strip_prefix(root)
                .unwrap_or(&full)
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/");
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                out.push(format!("{rel}/"));
                walk(root, &full, out);
            } else {
                let size = fs::metadata(&full).map_or(0, |m| m.len());
                out.push(format!("{rel} {size}"));
            }
        }
    }
    let mut out = Vec::new();
    if dir.exists() {
        walk(dir, dir, &mut out);
    }
    out.sort();
    out
}

// ---------------------------------------------------------------------------------------------
// The install op's ports (95.2-05)
// ---------------------------------------------------------------------------------------------

/// `args` as the JSON object the TypeScript sent `steambridge_place_shim`: a member the caller left absent is
/// absent, as `JSON.stringify` drops an `undefined` one.
fn place_args_json(args: &PlaceArgs) -> Value {
    let mut out = Map::new();
    out.insert("appId".to_string(), json!(args.app_id));
    out.insert("gameExePath".to_string(), json!(args.game_exe_path));
    if let Some(bottle) = &args.bottle_name {
        out.insert("bottleName".to_string(), json!(bottle));
    }
    if let Some(versions) = &args.persisted_interface_versions {
        out.insert("persistedInterfaceVersions".to_string(), json!(versions));
    }
    if let Some(prints) = &args.persisted_original_fingerprints {
        let prints: Map<String, Value> = prints
            .iter()
            .map(|(path, f)| (path.clone(), json!({ "size": f.size, "sha1": f.sha1 })))
            .collect();
        out.insert(
            "persistedOriginalFingerprints".to_string(),
            Value::Object(prints),
        );
    }
    if let Some(root) = &args.game_install_root {
        out.insert("gameInstallRoot".to_string(), json!(root));
    }
    Value::Object(out)
}

/// `args` as the JSON object the TypeScript sent `steambridge_redist_install`.
fn redist_args_json(args: &RedistInstallArgs) -> Value {
    let mut out = Map::new();
    out.insert("appId".to_string(), json!(args.app_id));
    out.insert("bottleSettings".to_string(), args.bottle_settings.clone());
    if let Some(allow) = args.allow_logon {
        out.insert("allowLogon".to_string(), json!(allow));
    }
    Value::Object(out)
}

impl DepotInstall for Scripted {
    /// `steaminstall_install`, answered from the recording.
    fn install(&self, args: Value) -> Result<Value, String> {
        self.take("steaminstall_install", vec![args])
    }
}

impl InstallPollOps for Scripted {
    /// A steampoll op by the name it is given (`steampoll_bridge_finalized`, `steampoll_install_stop`).
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.take(op, vec![args])
    }
}

impl InstallLibrary for Scripted {
    fn bridge_installed(&self, app_id: &str, install_path: &str) -> Result<(), String> {
        self.take(
            "steamlib_bridge_installed",
            vec![json!({ "appId": app_id, "installPath": install_path })],
        )
        .map(|_| ())
    }

    fn bridge_failed(&self, app_id: &str, mark: bool) -> Result<(), String> {
        self.take(
            "steamlib_bridge_failed",
            vec![json!({ "appId": app_id, "op": if mark { "mark" } else { "clear" } })],
        )
        .map(|_| ())
    }

    /// The seed library's entry for the app (an array of entries, or an object keyed by app id); when the seed
    /// holds none, the title the case's own recorded toast carried (the oracle knew it from its game info).
    fn title(&self, app_id: &str) -> Option<String> {
        let from_seed = self.library.as_ref().and_then(|library| {
            let entry = match library {
                Value::Array(entries) => entries.iter().find(|e| {
                    e["app_name"].as_str() == Some(app_id) || e["appId"].as_str() == Some(app_id)
                }),
                Value::Object(map) => map.get(app_id),
                _ => None,
            }?;
            entry["title"].as_str().map(str::to_string)
        });
        from_seed.or_else(|| self.toast_title.clone())
    }
}

impl InstallSteps for Scripted {
    /// `steambridge_resolve_launch_exe` with `offline: false`, answering the recorded `exe`.
    fn resolve_launch_exe(&self, app_id: &str) -> Option<String> {
        let reply = self
            .take(
                "steambridge_resolve_launch_exe",
                vec![json!({ "appId": app_id, "offline": false })],
            )
            .ok()?;
        reply["exe"].as_str().map(str::to_string)
    }

    /// `steambridge_place_shim`; a recorded `reject` answers the typed `error` result a refusing op would.
    fn place_shim(&self, args: &PlaceArgs) -> Value {
        self.take("steambridge_place_shim", vec![place_args_json(args)])
            .unwrap_or_else(|e| json!({ "status": "error", "error": e }))
    }

    /// `steambridge_redist_install`.
    fn redist(&self, args: &RedistInstallArgs) -> Result<Value, String> {
        self.take("steambridge_redist_install", vec![redist_args_json(args)])
    }
}

impl FixReporter for Scripted {
    /// The known-fix report the TypeScript sent (`knownfix_report_detected`), compared on `appId`, `key`, `op`
    /// and `detector` only: its `enabled` flag was the TypeScript's own setting check, which is the shell's now
    /// (95.2-07 notes it as a delta). The recorded flag is echoed so the comparison ignores it.
    fn report_ceg(&self, app_id: &str) {
        let enabled = locked(&self.state)
            .rust
            .front()
            .filter(|e| e["channel"] == "knownfix_report_detected")
            .and_then(|e| e["args"][0]["enabled"].as_bool())
            .unwrap_or(false);
        let _ = self.take(
            "knownfix_report_detected",
            vec![json!({
                "appId": app_id,
                "key": "drm",
                "op": "add",
                "detector": "ceg",
                "enabled": enabled,
            })],
        );
    }
}

impl Notifier for Scripted {
    /// The toast, recorded as the oracle recorded it: the title and the body's English default.
    fn notify(&self, title: Option<&str>, _body_key: &'static str, body_default: &'static str) {
        locked(&self.state)
            .notifies
            .push(json!({ "title": title, "body": body_default }));
    }
}

/// An [`InstallCtx`] over `scripted` for `home` (macOS, the platform the recordings were made on): every port
/// answered from the recording, the engine's removal and the frontend included, and the global shutdown.
pub fn build_install_ctx(scripted: &Arc<Scripted>, home: &FakeHome) -> InstallCtx {
    InstallCtx {
        depot: scripted.clone(),
        poll: scripted.clone(),
        library: scripted.clone(),
        steps: scripted.clone(),
        engine: scripted.clone(),
        fixes: scripted.clone(),
        notifier: scripted.clone(),
        frontend: scripted.clone(),
        user_home: home.path().to_path_buf(),
        platform: "darwin",
        shutdown: gamelib_core::shutdown::global().clone(),
    }
}

// ---------------------------------------------------------------------------------------------
// The maintenance ops' ports (95.3-05)
// ---------------------------------------------------------------------------------------------

/// What the oracle's `defaultSteamPath` setting was for every maintenance recording: the macOS Steam folder in the
/// profile. No case seeds it (`seed.config` holds `appId`, `installdir`, `title`, `tree`, `bottle` only), so a
/// case that does seed `defaultSteamPath` wins and this is the fallback.
const DEFAULT_STEAM_PATH_IN_HOME: &str = "Library/Application Support/Steam";

impl MaintenanceDepot for Scripted {
    /// `steaminstall_bridge_update_context` `[{ appId }]`; a recorded `reject` answers `{ error }`, as the op
    /// would for a context it could not resolve.
    fn update_context(&self, app_id: &str) -> Value {
        self.take(
            "steaminstall_bridge_update_context",
            vec![json!({ "appId": app_id })],
        )
        .unwrap_or_else(|e| json!({ "error": e }))
    }

    /// `steaminstall_estimate_update`, with the argument object the shell sent.
    fn estimate(&self, args: Value, _cancel: &CancelToken) -> Value {
        self.take("steaminstall_estimate_update", vec![args])
            .unwrap_or_else(|e| json!({ "error": e }))
    }

    /// `steaminstall_download_depots`; a recorded `reject` answers the error outcome a refusing op would.
    fn download_depots(&self, args: Value, _cancel: &CancelToken) -> Value {
        self.take("steaminstall_download_depots", vec![args])
            .unwrap_or_else(|e| json!({ "status": "error", "error": e }))
    }

    /// `steaminstall_verify`; a recorded `reject` answers the error outcome a refusing op would.
    fn verify(&self, args: Value, _cancel: &CancelToken) -> Value {
        self.take("steaminstall_verify", vec![args])
            .unwrap_or_else(|e| json!({ "status": "error", "error": e }))
    }

    /// `steaminstall_read_acf_installed_depots` `[{ steamappsDir, appId }]`; a recorded `null` or `reject` is no read.
    fn installed_depots(&self, steamapps_dir: &str, app_id: &str) -> Option<Value> {
        self.take(
            "steaminstall_read_acf_installed_depots",
            vec![json!({ "steamappsDir": steamapps_dir, "appId": app_id })],
        )
        .ok()
        .filter(|reply| !reply.is_null())
    }

    /// The `disk_free` pseudo entry `[{ path }]`, answering its `freeBytes` (the TypeScript's `df` read, recorded
    /// so its order against `steaminstall_cancel` survives into the golden).
    fn disk_free_bytes(&self, path: &str) -> Option<f64> {
        self.take("disk_free", vec![json!({ "path": path })])
            .ok()?
            .get("freeBytes")?
            .as_f64()
    }

    fn default_steam_path(&self) -> String {
        self.config
            .as_ref()
            .and_then(|c| c["defaultSteamPath"].as_str())
            .map(str::to_string)
            .unwrap_or_else(|| format!("{}/{DEFAULT_STEAM_PATH_IN_HOME}", self.home_text))
    }
}

impl SafetyOps for Scripted {
    /// `safety_check_removal`, answered from the recording (the remove-all-copies sweep's pre-check, 96.3-12).
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.take(op, vec![args])
    }
}

impl MaintenanceLibrary for Scripted {
    /// The owner's cached state for the app: `seed.stores.steamUpdateOwner.<appId>.state` (the update_native
    /// convention), `None` when the seed holds none.
    fn update_state(&self, app_id: &str) -> Option<Value> {
        self.stores
            .get("steamUpdateOwner")?
            .get(app_id)?
            .get("state")
            .filter(|state| state.is_object())
            .cloned()
    }

    /// `steamlib_update_invalidate` `[{ appId }]`.
    fn update_invalidate(&self, app_id: &str) -> Result<(), String> {
        self.take(
            "steamlib_update_invalidate",
            vec![json!({ "appId": app_id })],
        )
        .map(|_| ())
    }

    /// `steamlib_uninstall_observe` `[{ appId, source, roots, bridgeAuthoritative }]`.
    fn uninstall_observe(
        &self,
        app_id: &str,
        source: &str,
        roots: &Value,
        bridge_authoritative: bool,
    ) -> Result<(), String> {
        self.take(
            "steamlib_uninstall_observe",
            vec![json!({
                "appId": app_id,
                "source": source,
                "roots": roots,
                "bridgeAuthoritative": bridge_authoritative,
            })],
        )
        .map(|_| ())
    }
}

/// The shipped English catalogue, loaded once: the recordings hold real i18next English, so every copy the
/// maintenance ops render in a replay comes from `public/locales/en`.
fn english_catalog() -> &'static Catalog {
    static EN: OnceLock<Catalog> = OnceLock::new();
    EN.get_or_init(|| {
        Catalog::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../public/locales"),
            "en",
        )
    })
}

impl Copies for Scripted {
    fn t(&self, key: &str, default: &str, params: &Map<String, Value>) -> String {
        english_catalog().t(key, default, params)
    }

    fn t_unescaped(&self, key: &str, default: &str, params: &Map<String, Value>) -> String {
        english_catalog().t_unescaped(key, default, params)
    }
}

/// A [`MaintenanceCtx`] over `scripted` (macOS, the platform the recordings were made on): the depot ports, the
/// owner's library, the English catalogue and the clock pinned at [`BASE_MS`] plus the step's `atMs`. Nothing
/// else is needed: the update, verify and uninstall replays add no harness edit.
pub fn build_maintenance_ctx(scripted: &Arc<Scripted>, _home: &FakeHome) -> MaintenanceCtx {
    MaintenanceCtx {
        depot: scripted.clone(),
        library: scripted.clone(),
        copies: scripted.clone(),
        clock: Arc::new(ScriptedClock(scripted.clone())),
        safety: scripted.clone(),
    }
}

// ---------------------------------------------------------------------------------------------
// The place family's seeding (95-10, moved here in 95.2-09)
// ---------------------------------------------------------------------------------------------
//
// `golden_place.rs` replays the placement op on its own; `install_layout.rs` runs the same trees through the
// install op. Both seed the fake built shims the case says exist, name them in the context and build the
// placement's argument object from the recorded input, so the helpers live here once.

/// The marker the oracle's fake built shims carry (`SHIM_MARKER` of `fixtureTrees.ts`).
pub const SHIM_MARKER: &str = "GameLibSteamBridgeShim/2";

/// The bytes `writeBuiltShims` writes for `arch`.
pub fn built_shim_bytes(arch: &str) -> Vec<u8> {
    format!("MZ\0\0{SHIM_MARKER} {arch} fake built shim\0").into_bytes()
}

/// Writes the fake built shims the case says exist, before the seed's baseline is taken (the oracle wrote
/// them before its own baseline).
pub fn write_built_shims(case: &Case, home: &FakeHome) {
    let dir = home.path().join("built-shims");
    fs::create_dir_all(&dir).expect("create the built shims folder");
    let built = &case.seed_config().expect("a place case has a seed config")["builtShims"];
    if built["x86"].as_bool() == Some(true) {
        fs::write(dir.join("steam_api.dll"), built_shim_bytes("x86")).expect("write the x86 shim");
    }
    if built["x64"].as_bool() == Some(true) {
        fs::write(dir.join("steam_api64.dll"), built_shim_bytes("x64"))
            .expect("write the x64 shim");
    }
}

/// The context the oracle's `paths` named (the built shims under `<HOME>/built-shims`), over `scans`.
pub fn place_ctx(scans: Arc<dyn PeScans>, scripted: &Arc<Scripted>, home: &FakeHome) -> BridgeCtx {
    BridgeCtx {
        paths: BridgePaths {
            user_home: home.path().to_path_buf(),
            built_shim86: home.path().join("built-shims").join("steam_api.dll"),
            built_shim64: home.path().join("built-shims").join("steam_api64.dll"),
        },
        scans,
        ..build_ctx(scripted, home)
    }
}

/// `placeShimForGame`'s `(appId, gameExePath, opts)` as the placement op's one argument object. The two shim
/// source paths of `opts` are asserted to be the ones the context carries, then dropped: the shell names the
/// built shims, never an argument (T-95-28).
pub fn place_args_of(step: &Step, home: &FakeHome) -> Value {
    let input = home.expand(step.input());
    let opts = input["opts"].as_object().cloned().unwrap_or_default();
    let built = home.path().join("built-shims");
    assert_eq!(
        opts["shimSourcePath"],
        json!(built.join("steam_api.dll").to_string_lossy()),
        "the oracle's x86 source is the context's"
    );
    assert_eq!(
        opts["shim64SourcePath"],
        json!(built.join("steam_api64.dll").to_string_lossy()),
        "the oracle's x64 source is the context's"
    );
    let mut args = json!({ "appId": input["appId"], "gameExePath": input["gameExePath"] });
    for key in [
        "bottleName",
        "persistedInterfaceVersions",
        "persistedOriginalFingerprints",
        "gameInstallRoot",
    ] {
        if let Some(value) = opts.get(key) {
            args[key] = value.clone();
        }
    }
    args
}
