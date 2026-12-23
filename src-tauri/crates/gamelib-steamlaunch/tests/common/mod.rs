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
//! `<family>--<slug>`, except `watch--` for `launch_watch` and `dl--` for `direct_launch`. `spawns[].class` is `helper` or `game` (D-19); `kills` is filled only by the stop
//! family. `atMs` is relative to [`BASE_MS`], the TS harness's `PINNED_NOW_MS`. A path under the profile
//! is spelled `<HOME>` in a recording.
//!
//! [`GoldenCase`] is a strict serde model of that shape: an unknown member anywhere in a case, a step
//! or an entry fails the load, so a recording that drifted from the contract cannot replay vacuously.
//!
//! [`Scripted`] answers every port in `ports.rs` from a case: it replays a step's `rust`, `spawns`,
//! `kills`, `opens`, `emits`, `bus` and `atMs`, and any call the recording does not hold is a problem
//! [`Scripted::finish`] reports (90.2-05). [`build_ctx`] bundles it into a `LaunchCtx` over a fresh
//! [`FakeHome`].
//!
//! Per-family helpers belong in each family's own test file, never here.
#![allow(dead_code)]

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_core::shutdown::Shutdown;
use gamelib_i18n::Catalog;
use gamelib_steamlaunch::ports::{
    AuthTrigger, Clock, EngineOps, FileStat, Files, FlightBegin, Flights, Frontend, GameExit,
    GameSpawn, GameStarted, InstallOps, LaunchCtx, LaunchOwner, LaunchPaths, LaunchStore,
    LaunchStoreName, NetworkState, Notifier, OnGameExit, Opener, PollOps, ProcSpawn, Recent,
    Signal, Signalled, SpawnClass, SpawnOutput, SpawnRequest, SpawnWait, StampedKill, SteamWindow,
    StoreEnrich,
};
use gamelib_steamlaunch::prod::StdFiles;
use serde::Deserialize;
use serde_json::{json, Map, Value};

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

/// The id of the `route` case [`derive_install_prescreen_x64_notice`] derives.
pub const INSTALL_PRESCREEN_X64_NOTICE: &str = "route--install-prescreen-x64-no-shim-notice";

/// D-12 (97-04), the one `install-route` case whose recording the win64-no-shim row changes: the notice an x64 title
/// without the 64-bit shim owes names the bridge, not the bottle, as its route, in the answer's `notice` and in the
/// frame sent. Both are the recorded notice with `route` patched, after asserting the recorded shape; nothing else
/// in the step differs. Shared by `golden_route.rs` and `golden_install_route.rs`, which both replay the case.
pub fn derive_install_prescreen_x64_notice(case: &mut GoldenCase) {
    let id = INSTALL_PRESCREEN_X64_NOTICE;
    assert_eq!(case.case, id, "the case this delta derives");
    assert_eq!(case.steps.len(), 1, "{id}: the steps this delta derives");
    let step = &mut case.steps[0];
    assert_eq!(step.op, "install-route", "{id}: the recorded op");
    let notice = &mut step.result["answer"]["notice"];
    assert_eq!(
        notice["reason"], "win64-no-shim",
        "{id}: the recorded reason"
    );
    assert_eq!(notice["route"], "bottle", "{id}: the recorded notice route");
    notice["route"] = json!("bridge");
    assert_eq!(step.emits.len(), 1, "{id}: the recorded frames");
    let frame = &mut step.emits[0];
    assert_eq!(frame.channel, "steamBridgeRouteNotice", "{id}: the frame");
    assert_eq!(
        frame.args[0]["route"], "bottle",
        "{id}: the recorded frame's route"
    );
    frame.args[0]["route"] = json!("bridge");
}

/// The id of the `route` case [`derive_install_setup_frame_resume`] derives.
pub const INSTALL_SETUP_FRAME_RESUME: &str = "route--install-bottle-not-ready-setup";

/// Quick 261223-ujg: the setup frame an install sends names the install to resume once the bottle is ready, so the
/// recorded `{ appName }` frame gains `resumeInstall: { forceWindowsViaBottle, optInDlc }`. The recorded install
/// forced nothing and ticked no DLC, so the expected member is `{ false, [] }`. Only that one member of the frame
/// differs; the answer, the metadata and every owner call are the recording. Shared by `golden_route.rs` and
/// `golden_install_route.rs`, which both replay the case.
pub fn derive_install_setup_frame_resume(case: &mut GoldenCase) {
    let id = INSTALL_SETUP_FRAME_RESUME;
    assert_eq!(case.case, id, "the case this delta derives");
    assert_eq!(case.steps.len(), 1, "{id}: the steps this delta derives");
    let step = &mut case.steps[0];
    assert_eq!(step.op, "install-route", "{id}: the recorded op");
    assert_eq!(step.emits.len(), 1, "{id}: the recorded frames");
    let frame = &mut step.emits[0];
    assert_eq!(
        frame.channel,
        gamelib_steamlaunch::route::SETUP_CHANNEL,
        "{id}: the frame"
    );
    assert_eq!(
        frame.args[0].as_object().map(Map::len),
        Some(1),
        "{id}: the recorded frame carries the appName only"
    );
    frame.args[0]["resumeInstall"] = json!({ "forceWindowsViaBottle": false, "optInDlc": [] });
}

/// The id of the `route` case [`derive_uninstall_no_install_path`] derives.
pub const UNINSTALL_NO_INSTALL_PATH: &str = "route--uninstall-refused-no-install-path";

/// 90.5-09 (todo 2026-12-05 steam-uninstall-missing-install-path-uses-outside-known-roots-text): an uninstall of an
/// entry that records no install folder refuses with its own text, not the out-of-known-roots one the recording
/// holds. The expected stderr is the Rust default with the recorded appId substituted; the replay's catalog holds
/// none of the key, so the default is what renders. Nothing else in the step differs. Shared by `golden_route.rs`
/// and `golden_install_route.rs`, which both replay the case.
pub fn derive_uninstall_no_install_path(case: &mut GoldenCase) {
    let id = UNINSTALL_NO_INSTALL_PATH;
    assert_eq!(case.case, id, "the case this delta derives");
    assert_eq!(case.steps.len(), 1, "{id}: the steps this delta derives");
    let step = &mut case.steps[0];
    assert_eq!(step.op, "uninstall-route", "{id}: the recorded op");
    let app_id = step.input["appId"]
        .as_str()
        .unwrap_or_else(|| panic!("{id}: the recorded appId"))
        .to_string();
    assert_eq!(
        step.result["answer"]["stderr"],
        format!(
            "Refused to uninstall: install_path does not resolve inside any known root for appId {app_id}"
        ),
        "{id}: the recorded refusal"
    );
    step.result["answer"]["stderr"] =
        json!(gamelib_steamlaunch::route::NO_INSTALL_PATH_DEFAULT.replace("{{appId}}", &app_id));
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
        let dir = tempfile::Builder::new()
            .prefix("gamelib-steamlaunch-")
            .tempdir()
            .expect("create the fake HOME");
        // macOS hands out `/var/...`, a link to `/private/var/...`; a path the code canonicalises must
        // compare equal, so the root is the real path. Windows keeps the path as given: canonicalize
        // would add a `\\?\` prefix.
        #[cfg(unix)]
        let root = fs::canonicalize(dir.path()).expect("canonicalise the fake HOME");
        #[cfg(not(unix))]
        let root = dir.path().to_path_buf();
        FakeHome { dir, root }
    }

    /// A fresh profile with the case's `seed.files` written into it.
    pub fn for_case(case: &GoldenCase) -> FakeHome {
        let home = FakeHome::new();
        home.write_files(&case.seed.files);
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

    /// Every string in `value` with this profile's path replaced by `<HOME>` (see [`home_relative`]).
    pub fn normalise(&self, value: &Value) -> Value {
        let home = self.text();
        map_strings(value, &|s| home_relative(s, &home))
    }

    /// The temp directory's handle, alive as long as the profile is used.
    pub fn handle(&self) -> &tempfile::TempDir {
        &self.dir
    }
}

impl Default for FakeHome {
    fn default() -> Self {
        FakeHome::new()
    }
}

/// `s` with the profile's path `home` replaced by `<HOME>`. The recordings were made on a POSIX host,
/// so a path under the profile is spelled with `/`; on Windows the Rust joins with `\`, so there a
/// string holding the profile's path (in either spelling) has every separator turned to `/` first. A
/// string that does not hold the profile's path is left as it is.
fn home_relative(s: &str, home: &str) -> String {
    if !cfg!(windows) {
        return s.replace(home, HOME_TOKEN);
    }
    let slashed = home.replace('\\', "/");
    if !s.contains(home) && !s.contains(&slashed) {
        return s.to_string();
    }
    s.replace('\\', "/").replace(&slashed, HOME_TOKEN)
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

/// The seed store holding pending Mac Steam adoptions.
pub const PENDING_ADOPTION_STORE: &str = "steamPendingAdoption";
/// The seed store holding the direct-launch verdict cache.
pub const DIRECT_LAUNCH_VERDICT_STORE: &str = "steamDirectLaunchVerdictStore";
/// The pid a scripted game spawn answers (no recording carries one).
pub const SCRIPTED_GAME_PID: u32 = 4_000;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// What one step expects and what the Rust did during it.
#[derive(Default)]
struct StepState {
    rust: VecDeque<RustCall>,
    spawns: VecDeque<SpawnRecord>,
    kills: VecDeque<KillRecord>,
    want_emits: Vec<Value>,
    want_bus: Vec<Value>,
    want_opens: Vec<Value>,
    emits: Vec<Value>,
    bus: Vec<Value>,
    opens: Vec<Value>,
    sleeps: Vec<Duration>,
    enrich_bounds: Vec<Duration>,
    now_ms: u64,
    problems: Vec<String>,
}

/// Every port in `ports.rs`, answered from a recording. One queue of the current step's `rust`
/// entries is shared by every port that maps to a channel, so the order across ports is checked too.
/// [`ProcSpawn`] asserts each run against the next `spawns` entry and [`StampedKill::signal`] each
/// signal against the next `kills` entry. [`Frontend`] and [`Opener`] record and are compared at
/// [`Scripted::finish`]. [`LaunchStore`] is in memory, seeded from `seed.stores`, `seed.config` and
/// `seed.metadata`. [`Clock`] starts each step at its `atMs` and a sleep advances it, never waits.
/// [`Files`] reads the fake HOME the case's `seed.files` were written into.
pub struct Scripted {
    home_text: String,
    library: Value,
    config: Value,
    bridge: Value,
    offline: bool,
    metadata: Mutex<Map<String, Value>>,
    stores: Mutex<HashMap<&'static str, Map<String, Value>>>,
    stamps: Mutex<HashMap<u32, u64>>,
    games: Mutex<Vec<OnGameExit>>,
    cancelled: Mutex<bool>,
    state: Mutex<StepState>,
}

fn store_seed_name(store: LaunchStoreName) -> &'static str {
    match store {
        LaunchStoreName::PendingAdoption => PENDING_ADOPTION_STORE,
        LaunchStoreName::DirectLaunchVerdict => DIRECT_LAUNCH_VERDICT_STORE,
    }
}

impl Scripted {
    /// Scripted ports for `case` over `home`. No step is loaded until [`Scripted::begin`].
    pub fn new(case: &GoldenCase, home: &FakeHome) -> Arc<Scripted> {
        let seed = &case.seed;
        let stores_seed = home.expand(&Value::Object(seed.stores.clone()));
        let mut stores = HashMap::new();
        for name in [PENDING_ADOPTION_STORE, DIRECT_LAUNCH_VERDICT_STORE] {
            let doc = stores_seed
                .get(name)
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            stores.insert(name, doc);
        }
        let bridge = home.expand(&seed.bridge);
        // `bridge.world.procs` is `{pid: {where, stamp}}`: the start stamps a scan finds.
        let stamps = bridge
            .pointer("/world/procs")
            .and_then(Value::as_object)
            .map(|procs| {
                procs
                    .iter()
                    .filter_map(|(pid, p)| Some((pid.parse().ok()?, p.get("stamp")?.as_u64()?)))
                    .collect()
            })
            .unwrap_or_default();
        let config = home.expand(&seed.config);
        Arc::new(Scripted {
            home_text: home.text(),
            library: home.expand(&seed.library),
            offline: config.get("offline") == Some(&Value::Bool(true)),
            config,
            bridge,
            metadata: Mutex::new(
                home.expand(&seed.metadata)
                    .as_object()
                    .cloned()
                    .unwrap_or_default(),
            ),
            stores: Mutex::new(stores),
            stamps: Mutex::new(stamps),
            games: Mutex::new(Vec::new()),
            cancelled: Mutex::new(false),
            state: Mutex::new(StepState {
                now_ms: BASE_MS,
                ..StepState::default()
            }),
        })
    }

    fn expand(&self, value: &Value) -> Value {
        map_strings(value, &|s| s.replace(HOME_TOKEN, &self.home_text))
    }

    fn normalise(&self, value: &Value) -> Value {
        map_strings(value, &|s| home_relative(s, &self.home_text))
    }

    /// Loads `step`'s recorded calls and sets the clock to its `atMs`. Call [`Scripted::finish`] for
    /// the previous step first.
    pub fn begin(&self, step: &GoldenStep) {
        let mut st = locked(&self.state);
        st.rust = step
            .rust
            .iter()
            .map(|call| RustCall {
                args: call.args.iter().map(|a| self.expand(a)).collect(),
                reply: self.expand(&call.reply),
                ..call.clone()
            })
            .collect();
        st.spawns = step
            .spawns
            .iter()
            .map(|spawn| SpawnRecord {
                argv: spawn.argv.iter().map(|a| self.expand_text(a)).collect(),
                reply: self.expand(&spawn.reply),
                ..spawn.clone()
            })
            .collect();
        st.kills = step.kills.iter().cloned().collect();
        st.want_emits = step
            .emits
            .iter()
            .map(|e| json!({ "channel": e.channel, "args": e.args }))
            .collect();
        st.want_bus = step
            .bus
            .iter()
            .map(|b| json!({ "event": b.event, "payload": b.payload }))
            .collect();
        st.want_opens = step.opens.iter().map(|u| json!(u)).collect();
        st.emits.clear();
        st.bus.clear();
        st.opens.clear();
        st.sleeps.clear();
        st.enrich_bounds.clear();
        st.now_ms = BASE_MS + step.at_ms;
    }

    fn expand_text(&self, text: &str) -> String {
        text.replace(HOME_TOKEN, &self.home_text)
    }

    fn problem(&self, line: String) {
        locked(&self.state).problems.push(line);
    }

    /// Asserts `channel` and `args` against the next recorded `rust` entry and answers it. A call the
    /// recording does not hold, or one that differs, is a problem naming the channel and an `Err`.
    fn take(&self, channel: &str, args: Vec<Value>) -> Result<Value, String> {
        let mut st = locked(&self.state);
        let args = Value::Array(args);
        let Some(next) = st.rust.pop_front() else {
            let line = format!(
                "{channel}: the recording holds no further call, but the Rust made one with {}",
                self.normalise(&args)
            );
            st.problems.push(line);
            return Err(format!("scripted:{channel}:unrecorded"));
        };
        let want = Value::Array(next.args.clone());
        // On Windows a profile path's separators differ from the recording's (see [`home_relative`]).
        let differs = if cfg!(windows) {
            self.normalise(&want) != self.normalise(&args)
        } else {
            want != args
        };
        if next.channel != channel || differs {
            let line = format!(
                "{channel}: the next recorded call is {} with {}, the Rust made {channel} with {}",
                next.channel,
                self.normalise(&want),
                self.normalise(&args)
            );
            st.problems.push(line);
            return Err(format!("scripted:{channel}:mismatch"));
        }
        next.answer()
    }

    /// Every sleep so far in this step.
    pub fn sleeps(&self) -> Vec<Duration> {
        locked(&self.state).sleeps.clone()
    }

    /// The bounds every [`StoreEnrich::enrich`] call in this step was given.
    pub fn enrich_bounds(&self) -> Vec<Duration> {
        locked(&self.state).enrich_bounds.clone()
    }

    /// What went wrong so far in this step, one line per problem.
    pub fn problems(&self) -> Vec<String> {
        locked(&self.state).problems.clone()
    }

    /// The end of a step: every problem, one for each recorded call, spawn or kill the Rust never
    /// made, and one for each of `emits`, `bus` and `opens` that differs from the recording. `Ok` only
    /// when the Rust did exactly what the TypeScript did. Clears the step.
    pub fn finish(&self) -> Result<(), Vec<String>> {
        let mut st = locked(&self.state);
        let mut out = std::mem::take(&mut st.problems);
        for left in st.rust.drain(..) {
            out.push(format!(
                "{}: recorded, but the Rust never made it",
                left.channel
            ));
        }
        for left in st.spawns.drain(..) {
            out.push(format!(
                "spawn {}: recorded, but the Rust never ran it",
                self.normalise(&json!(left.argv))
            ));
        }
        for left in st.kills.drain(..) {
            out.push(format!(
                "kill {} {}: recorded, but the Rust never sent it",
                left.signal, left.pid
            ));
        }
        let observed = [
            ("emits", &st.want_emits, &st.emits),
            ("bus", &st.want_bus, &st.bus),
            ("opens", &st.want_opens, &st.opens),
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
        if out.is_empty() {
            Ok(())
        } else {
            Err(out)
        }
    }

    /// One seeded or written store document as it is now.
    pub fn store(&self, store: LaunchStoreName) -> Map<String, Value> {
        locked(&self.stores)
            .get(store_seed_name(store))
            .cloned()
            .unwrap_or_default()
    }

    /// The `steam_metadata` entries as they are now.
    pub fn metadata_now(&self) -> Map<String, Value> {
        locked(&self.metadata).clone()
    }

    /// Sets the start stamp a scan finds for `pid` (`None` removes it: the pid is gone).
    pub fn set_stamp(&self, pid: u32, stamp: Option<u64>) {
        let mut stamps = locked(&self.stamps);
        match stamp {
            Some(stamp) => stamps.insert(pid, stamp),
            None => stamps.remove(&pid),
        };
    }

    /// Ends the oldest scripted game still running, with `code`: its exit callback runs here.
    /// `false` when no game is running.
    pub fn exit_game(&self, code: Option<i32>) -> bool {
        let next = {
            let mut games = locked(&self.games);
            (!games.is_empty()).then(|| games.remove(0))
        };
        match next {
            Some(on_exit) => {
                on_exit(GameExit { code });
                true
            }
            None => false,
        }
    }

    /// Makes every later [`Clock::sleep`] answer cancelled (exit has begun).
    pub fn cancel(&self) {
        *locked(&self.cancelled) = true;
    }

    /// The seeded `bridge` world.
    pub fn bridge(&self) -> &Value {
        &self.bridge
    }

    /// The seeded `config`.
    pub fn config(&self) -> &Value {
        &self.config
    }
}

/// A port's one argument object as the wire's argument list: `Null` is no argument.
fn wire_args(args: Value) -> Vec<Value> {
    if args.is_null() {
        Vec::new()
    } else {
        vec![args]
    }
}

impl LaunchOwner for Scripted {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.take(op, wire_args(args))
    }

    fn entry(&self, app_id: &str) -> Option<Value> {
        // `seed.library` is an object keyed by appId, or the entry list.
        match &self.library {
            Value::Object(by_id) => by_id.get(app_id).cloned(),
            Value::Array(entries) => entries
                .iter()
                .find(|e| e.get("app_name").and_then(Value::as_str) == Some(app_id))
                .cloned(),
            _ => None,
        }
    }

    fn metadata(&self, app_id: &str) -> Option<Value> {
        locked(&self.metadata).get(app_id).cloned()
    }

    fn bridge_failed(&self, app_id: &str) -> bool {
        self.bridge
            .get("failedThisSession")
            .and_then(Value::as_array)
            .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(app_id)))
    }

    fn running_bridged_app_id(&self) -> Result<u32, String> {
        Ok(self
            .bridge
            .get("runningAppId")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32)
    }
}

impl PollOps for Scripted {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.take(op, wire_args(args))
    }
}

impl InstallOps for Scripted {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.take(op, wire_args(args))
    }
}

impl EngineOps for Scripted {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.take(op, wire_args(args))
    }
}

impl StoreEnrich for Scripted {
    fn enrich(&self, args: Value, bound: Duration) -> Result<Value, String> {
        locked(&self.state).enrich_bounds.push(bound);
        self.take("steamcm_store_enrich", vec![args])
    }
}

impl AuthTrigger for Scripted {
    fn note(&self, trigger: &str) -> Result<(), String> {
        self.take(
            "steamsvc_note_auth_trigger",
            vec![json!({ "trigger": trigger })],
        )
        .map(|_| ())
    }
}

impl Flights for Scripted {
    fn begin(&self, runner: &str, app_name: &str) -> Result<FlightBegin, String> {
        let reply = self.take(
            "launch_flight_begin",
            vec![json!({ "runner": runner, "appName": app_name })],
        )?;
        if let Some(id) = reply.get("lead").and_then(Value::as_str) {
            Ok(FlightBegin::Lead(id.to_string()))
        } else if let Some(id) = reply.get("join").and_then(Value::as_str) {
            Ok(FlightBegin::Join(id.to_string()))
        } else {
            self.problem(format!(
                "launch_flight_begin: the recorded reply {reply} is neither lead nor join"
            ));
            Err("scripted:launch_flight_begin:reply".to_string())
        }
    }

    fn wait(&self, join_id: &str) -> Result<Value, String> {
        self.take("launch_flight_wait", vec![json!({ "joinId": join_id })])
    }

    fn end(&self, flight_id: &str, result: Value) -> bool {
        self.take(
            "launch_flight_end",
            vec![json!({ "flightId": flight_id, "result": result })],
        )
        .map(|reply| reply == Value::Bool(true))
        .unwrap_or(false)
    }
}

impl Recent for Scripted {
    fn add(&self, args: Value) -> Result<(), String> {
        self.take("info_recent_add", vec![args]).map(|_| ())
    }
}

impl Notifier for Scripted {
    fn show(&self, title: &str, body: &str) -> Result<Value, String> {
        self.take(
            "notification_show",
            vec![json!({ "title": title, "body": body })],
        )
    }
}

impl SteamWindow for Scripted {
    fn raise(&self) -> Result<Value, String> {
        self.take("steam_window_raise", Vec::new())
    }
}

impl Frontend for Scripted {
    fn emit(&self, channel: &str, payload: Value) {
        let args = match payload {
            Value::Array(args) => Value::Array(args),
            one => json!([one]),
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

impl Opener for Scripted {
    fn open(&self, url: &str) -> Result<(), String> {
        locked(&self.state).opens.push(json!(url));
        Ok(())
    }
}

impl NetworkState for Scripted {
    fn offline(&self) -> bool {
        self.offline
    }
}

/// A recorded spawn reply as a [`SpawnOutput`]: `null` (a detached start) is the default.
fn spawn_output(reply: &Value) -> SpawnOutput {
    SpawnOutput {
        code: reply
            .get("code")
            .and_then(Value::as_i64)
            .map(|code| code as i32),
        stdout: reply
            .get("stdout")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        stderr: reply
            .get("stderr")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        timed_out: reply.get("timedOut") == Some(&Value::Bool(true)),
    }
}

impl Scripted {
    /// The next recorded spawn, asserted against `class`, `argv` and `timeout_ms`.
    fn take_spawn(
        &self,
        class: &str,
        argv: &[String],
        timeout_ms: Option<u64>,
    ) -> Option<SpawnRecord> {
        let mut st = locked(&self.state);
        let shown = self.normalise(&json!(argv));
        let Some(next) = st.spawns.pop_front() else {
            st.problems.push(format!(
                "spawn {shown}: the recording holds no further spawn, but the Rust ran one"
            ));
            return None;
        };
        // On Windows a profile path's separators differ from the recording's (see [`home_relative`]).
        let argv_differs = if cfg!(windows) {
            self.normalise(&json!(next.argv)) != shown
        } else {
            next.argv != argv
        };
        if next.class != class || argv_differs || next.timeout_ms != timeout_ms {
            let want = self.normalise(&json!(next.argv));
            st.problems.push(format!(
                "spawn {shown}: the next recorded spawn is {} {want} (timeout {:?}), the Rust ran {class} {shown} (timeout {timeout_ms:?})",
                next.class, next.timeout_ms
            ));
            return None;
        }
        Some(next)
    }
}

impl ProcSpawn for Scripted {
    fn spawn(&self, req: SpawnRequest) -> SpawnOutput {
        let class = match req.class {
            SpawnClass::Helper => "helper",
            SpawnClass::Game => "game",
        };
        let timeout_ms = match req.wait {
            SpawnWait::Output(bound) => Some(bound.as_millis() as u64),
            SpawnWait::Detached => None,
        };
        match self.take_spawn(class, &req.argv, timeout_ms) {
            Some(next) => spawn_output(&next.reply),
            None => SpawnOutput {
                stderr: "scripted:spawn:unrecorded".to_string(),
                ..SpawnOutput::default()
            },
        }
    }

    fn spawn_game(&self, game: GameSpawn, on_exit: OnGameExit) -> Result<GameStarted, String> {
        let Some(next) = self.take_spawn("game", &game.argv, None) else {
            return Err("scripted:spawn:unrecorded".to_string());
        };
        match next.reply.get("spawn").and_then(Value::as_str) {
            Some("ok") => {
                let mut games = locked(&self.games);
                games.push(on_exit);
                Ok(GameStarted {
                    pid: SCRIPTED_GAME_PID + games.len() as u32 - 1,
                    stamp: Some(BASE_MS),
                })
            }
            _ => Err(next
                .reply
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("spawn error")
                .to_string()),
        }
    }
}

impl StampedKill for Scripted {
    fn stamp_of(&self, pid: u32) -> Option<u64> {
        locked(&self.stamps).get(&pid).copied()
    }

    fn signal(&self, pid: u32, stamp: u64, sig: Signal) -> Result<Signalled, String> {
        let mut st = locked(&self.state);
        let Some(next) = st.kills.pop_front() else {
            st.problems.push(format!(
                "kill {} {pid}: the recording holds no further kill, but the Rust sent one",
                sig.as_str()
            ));
            return Err("scripted:kill:unrecorded".to_string());
        };
        if next.pid != pid || next.stamp != stamp || next.signal != sig.as_str() {
            st.problems.push(format!(
                "kill {} {pid} (stamp {stamp}): the next recorded kill is {} {} (stamp {})",
                sig.as_str(),
                next.signal,
                next.pid,
                next.stamp
            ));
            return Err("scripted:kill:mismatch".to_string());
        }
        Ok(Signalled::Sent)
    }
}

impl LaunchStore for Scripted {
    fn get(&self, store: LaunchStoreName, key: &str) -> Option<Value> {
        locked(&self.stores)
            .get(store_seed_name(store))?
            .get(key)
            .cloned()
    }

    fn set(&self, store: LaunchStoreName, key: &str, value: Value) -> Result<(), String> {
        locked(&self.stores)
            .entry(store_seed_name(store))
            .or_default()
            .insert(key.to_string(), value);
        Ok(())
    }

    fn remove(&self, store: LaunchStoreName, key: &str) -> Result<bool, String> {
        Ok(locked(&self.stores)
            .get_mut(store_seed_name(store))
            .and_then(|doc| doc.remove(key))
            .is_some())
    }

    fn keys(&self, store: LaunchStoreName) -> Vec<String> {
        locked(&self.stores)
            .get(store_seed_name(store))
            .map(|doc| doc.keys().cloned().collect())
            .unwrap_or_default()
    }

    fn global_settings(&self) -> Option<Value> {
        self.config.get("settings").cloned()
    }

    fn game_settings(&self, _app_id: &str) -> Option<Value> {
        // `seed.config.gameSettings` is the one game's settings a case runs against.
        self.config.get("gameSettings").cloned()
    }

    fn bridge_record(&self, app_id: &str) -> Option<Value> {
        locked(&self.metadata).get(app_id)?.get("bridge").cloned()
    }

    fn replace_bridge_record(&self, app_id: &str, record: Option<Value>) -> Result<bool, String> {
        let mut metadata = locked(&self.metadata);
        let Some(entry) = metadata.get_mut(app_id).and_then(Value::as_object_mut) else {
            return Ok(false);
        };
        match record {
            Some(record) => entry.insert("bridge".to_string(), record),
            None => entry.remove("bridge"),
        };
        Ok(true)
    }

    fn set_metadata_subkey(&self, app_id: &str, key: &str, value: Value) -> Result<bool, String> {
        let mut metadata = locked(&self.metadata);
        let Some(entry) = metadata.get_mut(app_id).and_then(Value::as_object_mut) else {
            return Ok(false);
        };
        entry.insert(key.to_string(), value);
        Ok(true)
    }
}

impl Clock for Scripted {
    fn now_ms(&self) -> u64 {
        locked(&self.state).now_ms
    }

    fn sleep(&self, duration: Duration) -> bool {
        if *locked(&self.cancelled) {
            return false;
        }
        let mut st = locked(&self.state);
        st.sleeps.push(duration);
        st.now_ms += duration.as_millis() as u64;
        true
    }
}

impl Files for Scripted {
    fn stat(&self, path: &Path) -> Option<FileStat> {
        StdFiles.stat(path)
    }

    fn read(&self, path: &Path, max_len: u64) -> Result<Vec<u8>, String> {
        StdFiles.read(path, max_len)
    }

    fn read_range(&self, path: &Path, offset: u64, len: u64) -> Result<Vec<u8>, String> {
        StdFiles.read_range(path, offset, len)
    }

    fn list_dir(&self, path: &Path, max_entries: usize) -> Result<Vec<String>, String> {
        StdFiles.list_dir(path, max_entries)
    }
}

/// `seed.config.paths[key]`, `<HOME>` expanded, or `fallback`.
fn seeded_path(config: &Value, key: &str, fallback: PathBuf) -> PathBuf {
    config
        .pointer(&format!("/paths/{key}"))
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or(fallback)
}

/// A [`LaunchCtx`] over `scripted` for `case`: every port the scripted one, an empty [`Catalog`]
/// (each lookup answers its inline default), the case's platform and arch, its self pids and a fresh
/// [`Shutdown`], so a test that cancels never cancels the process-wide token.
pub fn build_ctx(case: &GoldenCase, scripted: &Arc<Scripted>, home: &FakeHome) -> LaunchCtx {
    let config = scripted.config();
    let app_folder = seeded_path(
        config,
        "appFolder",
        home.path()
            .join("Library")
            .join("Application Support")
            .join("GameLib"),
    );
    let fixes = seeded_path(config, "fixesPath", app_folder.join("fixes"));
    let paths = LaunchPaths {
        home: seeded_path(config, "userHome", home.path().to_path_buf()),
        user_data: app_folder.clone(),
        local_fixes: seeded_path(config, "localFixesPath", fixes.join("local")),
        bundled_fixes: seeded_path(
            config,
            "bundledFixesPath",
            home.path().join("bundled-fixes"),
        ),
        built_bridge_shim64: seeded_path(
            config,
            "builtBridgeShim64Path",
            home.path().join("steam_api64.dll"),
        ),
        fixes,
        app_folder,
    };
    let platform = match case.platform.as_str() {
        "darwin" => "darwin",
        "linux" => "linux",
        "win32" => "win32",
        other => panic!(
            "case {}: platform {other} is not darwin, linux or win32",
            case.case
        ),
    };
    let arch = match config.get("arch").and_then(Value::as_str) {
        Some("x64") => "x64",
        _ => "arm64",
    };
    let self_pids = config
        .get("selfPids")
        .and_then(Value::as_array)
        .map(|pids| {
            pids.iter()
                .filter_map(|p| p.as_u64().map(|p| p as u32))
                .collect()
        })
        .unwrap_or_default();
    LaunchCtx {
        owner: scripted.clone(),
        poll: scripted.clone(),
        install: scripted.clone(),
        enrich: scripted.clone(),
        auth: scripted.clone(),
        engine: scripted.clone(),
        flights: scripted.clone(),
        recent: scripted.clone(),
        notifier: scripted.clone(),
        steam_window: scripted.clone(),
        frontend: scripted.clone(),
        opener: scripted.clone(),
        network: scripted.clone(),
        spawner: scripted.clone(),
        kill: scripted.clone(),
        store: scripted.clone(),
        clock: scripted.clone(),
        files: scripted.clone(),
        paths,
        catalog: Arc::new(Catalog::default()),
        platform,
        arch,
        self_pids,
        shutdown: Shutdown::new(),
    }
}
