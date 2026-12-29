//! The one golden loader and the scripted ports every Phase 90.1 replay in this crate uses.
//!
//! A golden is `tests/fixtures/golden/<family>/<case>.json`, written by the TypeScript oracle
//! (`src/backend/testUtils/steamInstallOracle/harness.ts`); the shape is the shared contract with it:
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
//!              atMs } ] }
//! ```
//!
//! plus `MANIFEST.json { count, floor }` and an optional `deltas.json`. `atMs` is relative to
//! [`BASE_MS`]. `rust` never holds `steamfiles_*`: the replay reads the files [`FakeHome`] seeds. A path
//! under the profile is spelled `<HOME>` in a recording; [`FakeHome`] and [`Scripted`] put the temp
//! directory's own path in its place.
//!
//! What the TypeScript recorded is never typed in a test: [`Scripted`] asserts each call the Rust makes
//! against the next recorded entry (channel and arguments) and answers what the recording answered. A
//! call the TypeScript did not make, one that differs and a recorded one the Rust never made each fail
//! [`Scripted::finish`], naming the channel.
//!
//! Per-family helpers belong in each family's own test file, never here: this file is edited only by
//! 90.1-02. Nothing here reaches the network, the Keychain or a process: every port is scripted.
#![allow(dead_code)]

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gamelib_core::clock::Clock;
use gamelib_core::shutdown::Shutdown;
use gamelib_depot::{JobEvent, JobHost};
use gamelib_i18n::Catalog;
use gamelib_steaminstall::ports::{
    Acquired, Frontend, HelperOutput, HelperRun, InstallCm, InstallCtx, InstallPaths, JobRunner,
    LibOwner, Opener, PollOps, PromptAcks, SafetyOps, Sleeper,
};
use serde_json::{json, Map, Value};

/// `PINNED_NOW_MS` of the TypeScript harness. A recorded `atMs` is relative to it.
pub const BASE_MS: u64 = 1_795_521_600_000;

/// Where the families live, relative to the crate root.
pub const GOLDEN_ROOT: &str = "tests/fixtures/golden";

/// How a recording spells the profile root.
pub const HOME_TOKEN: &str = "<HOME>";

/// The store family that holds each app's acknowledged update-prompt build.
pub const PROMPT_ACK_STORE: &str = "steam_update_prompt_ack";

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
    /// The global settings slice the case starts from, `None` when it has none.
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
    pub fn at_ms(&self) -> u64 {
        self.value["atMs"].as_u64().unwrap_or(0)
    }
}

/// Loads one family from `root`. A family directory that does not exist is an explicit "not recorded"
/// error, never an empty list: a replay that found nothing would pass vacuously. The manifest's `count`
/// must equal the case files on disk and must not be below its `floor`.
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
        cases.push(Case { id, value });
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
        let dir = tempfile::Builder::new()
            .prefix("gamelib-steaminstall-")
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

    /// `<HOME>/Library/Application Support/GameLib`, the TS harness's `userData`.
    pub fn user_data(&self) -> PathBuf {
        self.root
            .join("Library")
            .join("Application Support")
            .join("GameLib")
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
    /// The step's recorded helper runs not yet made, `<HOME>` expanded.
    spawns: VecDeque<Value>,
    want_emits: Vec<Value>,
    want_bus: Vec<Value>,
    want_opens: Vec<Value>,
    emits: Vec<Value>,
    bus: Vec<Value>,
    opens: Vec<Value>,
    sleeps: Vec<Duration>,
    now_ms: u64,
    problems: Vec<String>,
}

/// Every port in `ports.rs`, answered from a recording. One queue of the current step's `rust` entries
/// is shared by every port that maps to a channel ([`InstallCm`], [`LibOwner`], [`PollOps`],
/// [`SafetyOps`], [`JobRunner`]), so the order across ports is checked too. [`Frontend`] and [`Opener`]
/// record and are compared at [`Scripted::finish`]; [`HelperRun`] asserts each run against the next
/// recorded `spawns` entry; [`PromptAcks`] is an in-memory document seeded from
/// `seed.stores.steam_update_prompt_ack`; [`Sleeper`] records and advances the scripted clock, never
/// waits.
pub struct Scripted {
    home: PathBuf,
    home_text: String,
    library: Option<Value>,
    stores: Map<String, Value>,
    config: Option<Value>,
    acks: Mutex<Map<String, Value>>,
    state: Mutex<StepState>,
}

impl Scripted {
    /// Scripted ports for `case` over `home`. No step is loaded until [`Scripted::begin`].
    pub fn new(case: &Case, home: &FakeHome) -> Arc<Scripted> {
        let stores = home.expand(&Value::Object(case.seed_stores()));
        let stores = stores.as_object().cloned().unwrap_or_default();
        let acks = stores
            .get(PROMPT_ACK_STORE)
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        Arc::new(Scripted {
            home: home.path().to_path_buf(),
            home_text: home.text(),
            library: case.seed_library().map(|v| home.expand(v)),
            stores,
            config: case.seed_config().map(|v| home.expand(v)),
            acks: Mutex::new(acks),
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
        map_strings(value, &|s| s.replace(&self.home_text, HOME_TOKEN))
    }

    /// Loads `step`'s recorded calls and sets the clock to its `atMs`. A step left unfinished is
    /// reported by the next [`Scripted::finish`], so call that first.
    pub fn begin(&self, step: &Step) {
        let mut st = locked(&self.state);
        st.rust = step.rust().iter().map(|e| self.expand(e)).collect();
        st.spawns = step.spawns().iter().map(|e| self.expand(e)).collect();
        st.want_emits = step.emits();
        st.want_bus = step.bus();
        st.want_opens = step.opens();
        st.emits.clear();
        st.bus.clear();
        st.opens.clear();
        st.sleeps.clear();
        st.now_ms = BASE_MS + step.at_ms();
    }

    /// Asserts `channel` and `args` against the next recorded entry and answers its `reply`, or an
    /// `Err` of its `reject`. A call the recording does not hold, or one that differs, is a problem
    /// naming the channel and answers an `Err`.
    fn take(&self, channel: &str, args: Vec<Value>) -> Result<Value, String> {
        self.take_entry(channel, args)
            .and_then(|entry| answer(&entry))
    }

    fn take_entry(&self, channel: &str, args: Vec<Value>) -> Result<Value, String> {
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
        if want_channel != channel || next["args"] != args {
            st.problems.push(format!(
                "{channel}: the next recorded call is {want_channel} with {}, the Rust made {channel} with {}",
                self.normalise(&next["args"]),
                self.normalise(&args)
            ));
            return Err(format!("scripted:{channel}:mismatch"));
        }
        Ok(next)
    }

    /// Every helper sleep so far in this step.
    pub fn sleeps(&self) -> Vec<Duration> {
        locked(&self.state).sleeps.clone()
    }

    /// What went wrong so far in this step, one line per problem.
    pub fn problems(&self) -> Vec<String> {
        locked(&self.state).problems.clone()
    }

    /// The end of a step: every problem, one for each recorded call or helper run the Rust never made
    /// (naming its channel), and one for each of `emits`, `bus` and `opens` that differs from the
    /// recording. `Ok` only when the Rust did exactly what the TypeScript did. Clears the step.
    pub fn finish(&self) -> Result<(), Vec<String>> {
        let mut st = locked(&self.state);
        let mut out = std::mem::take(&mut st.problems);
        for left in st.rust.drain(..) {
            out.push(format!(
                "{}: recorded, but the Rust never made it",
                left["channel"].as_str().unwrap_or("<no channel>")
            ));
        }
        for left in st.spawns.drain(..) {
            out.push(format!(
                "spawn {}: recorded, but the Rust never ran it",
                self.normalise(&left["argv"])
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

    /// The profile this script expands `<HOME>` to.
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// A seeded store document, `<HOME>` expanded.
    pub fn store(&self, name: &str) -> Option<&Value> {
        self.stores.get(name)
    }

    /// The prompt-ack document as it is now.
    pub fn acks(&self) -> Map<String, Value> {
        locked(&self.acks).clone()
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

/// A port's one argument object as the wire's argument list: `Null` is no argument.
fn wire_args(args: Value) -> Vec<Value> {
    if args.is_null() {
        Vec::new()
    } else {
        vec![args]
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

impl LibOwner for Scripted {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.take(op, wire_args(args))
    }

    fn entry(&self, app_id: &str) -> Option<Value> {
        // `seed.library` is the entry list, or an object keyed by appId.
        match self.library.as_ref()? {
            Value::Array(entries) => entries
                .iter()
                .find(|e| e.get("app_name").and_then(Value::as_str) == Some(app_id))
                .cloned(),
            Value::Object(by_id) => by_id.get(app_id).cloned(),
            _ => None,
        }
    }
}

impl PollOps for Scripted {
    fn op(&self, op: &str, mut args: Value) -> Result<Value, String> {
        // The recorded TypeScript did not say which app it asked about.
        if op == "steampoll_read_running_app_id" {
            if let Some(args) = args.as_object_mut() {
                args.remove("appId");
            }
        }
        self.take(op, wire_args(args))
    }
}

impl SafetyOps for Scripted {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.take(op, wire_args(args))
    }
}

impl JobRunner for Scripted {
    fn run(&self, op: &str, request: &Value, host: Arc<dyn JobHost>) -> Result<Value, String> {
        let entry = self.take_entry(op, vec![request.clone()])?;
        // The job's events reach the host before the job answers, as a running job's would.
        for event in array_of(&entry, "events") {
            match serde_json::from_value::<JobEvent>(event) {
                Ok(event) => host.emit(event),
                Err(e) => locked(&self.state)
                    .problems
                    .push(format!("{op}: a recorded event is not a JobEvent: {e}")),
            }
        }
        answer(&entry)
    }

    fn cancel(&self, job_id: &str) -> bool {
        self.take("depot_job_cancel", vec![json!({ "jobId": job_id })])
            .map(|reply| reply["cancelled"] == json!(true))
            .unwrap_or(false)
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

impl HelperRun for Scripted {
    fn run(&self, argv: Vec<String>, timeout: Duration) -> HelperOutput {
        let mut st = locked(&self.state);
        let got = json!(argv);
        let Some(next) = st.spawns.pop_front() else {
            let line = format!(
                "spawn {}: the recording holds no further helper run, but the Rust made one",
                self.normalise(&got)
            );
            st.problems.push(line);
            return HelperOutput {
                stderr: "scripted:spawn:unrecorded".to_string(),
                ..HelperOutput::default()
            };
        };
        let timeout_ms = timeout.as_millis() as u64;
        let want_timeout = next["timeoutMs"].as_u64();
        if next["argv"] != got || want_timeout.is_some_and(|ms| ms != timeout_ms) {
            let line = format!(
                "spawn: the next recorded run is {} within {:?} ms, the Rust ran {} within {timeout_ms} ms",
                self.normalise(&next["argv"]),
                want_timeout,
                self.normalise(&got)
            );
            st.problems.push(line);
            return HelperOutput {
                stderr: "scripted:spawn:mismatch".to_string(),
                ..HelperOutput::default()
            };
        }
        let reply = &next["reply"];
        if let Some(reject) = reply.get("reject") {
            return HelperOutput {
                stderr: reject
                    .as_str()
                    .map_or_else(|| reject.to_string(), str::to_string),
                ..HelperOutput::default()
            };
        }
        HelperOutput {
            stdout: reply["stdout"].as_str().unwrap_or_default().to_string(),
            stderr: reply["stderr"].as_str().unwrap_or_default().to_string(),
            code: reply["code"].as_i64().map(|c| c as i32),
        }
    }
}

impl PromptAcks for Scripted {
    fn get(&self, app_id: &str) -> Option<String> {
        match locked(&self.acks).get(app_id)? {
            Value::String(build) => Some(build.clone()),
            Value::Number(build) => Some(build.to_string()),
            _ => None,
        }
    }

    fn set(&self, app_id: &str, target_build: &str) -> Result<(), String> {
        locked(&self.acks).insert(app_id.to_string(), json!(target_build));
        Ok(())
    }
}

impl Sleeper for Scripted {
    fn sleep(&self, duration: Duration) {
        let mut st = locked(&self.state);
        st.sleeps.push(duration);
        st.now_ms += duration.as_millis() as u64;
    }
}

impl Clock for Scripted {
    fn now_ms(&self) -> u64 {
        locked(&self.state).now_ms
    }
}

/// An [`InstallCtx`] over `scripted` for `case`: every port the scripted one, an empty [`Catalog`]
/// (each lookup answers its inline default), the case's platform and a fresh [`Shutdown`], so a test
/// that cancels never cancels the process-wide token.
pub fn build_ctx(case: &Case, scripted: &Arc<Scripted>, home: &FakeHome) -> InstallCtx {
    let user_data = home.user_data();
    InstallCtx {
        cm: scripted.clone(),
        owner: scripted.clone(),
        poll: scripted.clone(),
        safety: scripted.clone(),
        jobs: scripted.clone(),
        frontend: scripted.clone(),
        opener: scripted.clone(),
        helper: scripted.clone(),
        acks: scripted.clone(),
        sleeper: scripted.clone(),
        clock: scripted.clone(),
        paths: InstallPaths {
            home: home.path().to_path_buf(),
            manifest_cache_dir: user_data.join("depot-manifests"),
            locales_dir: home.path().join("locales"),
            user_data,
        },
        catalog: Arc::new(Catalog::default()),
        platform: case.platform(),
        shutdown: Shutdown::new(),
    }
}
