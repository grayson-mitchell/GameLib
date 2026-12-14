//! The `clone` family (97.1-04) replayed through `gamelib_steambridge::clone`: the CrossOver detection, the runner
//! verification for both markers, the entitlement dump and signer, the xattr scrub, the in-use check, the safe remove and
//! the DRM runner's settings, held to the goldens `steamBridgeClone.oracle.test.ts` recorded from `runnerCrossover.ts`,
//! `runnerVerify.ts`, `runnerEntitlements.ts`, `overlayRunnerClone.ts` and `bridgeBottle.ts`.
//!
//! **What a recorded step is.** One call of the clone core over a fake HOME. The case's `seed` rebuilds the tree (`files`
//! plus `config.dirs`, `config.modes`, `config.links` and `config.mtimes`); the step's `spawns` are the tool runs the
//! TypeScript made, in order, as `{ argv, timeoutMs, reply }`, and a scripted [`RunToolPort`] answers the Rust's calls from
//! them. A call the recording does not name, one that differs in argv or timeout, and a recorded call the Rust never made
//! each fail the step. `files.created` and `files.removed` are compared against the fake HOME's listing before and after.
//!
//! **The detect stand-in.** The pinned ntdll row is keyed by the vendor's real clean ntdll, which a synthetic file cannot
//! have, so a detect case seeds a text ntdll and its `config.standIn.sha256` is mapped to the pinned clean hash by the
//! finder handed to `detect_crossover_with`, exactly as the recorder's `findRow` did.
//!
//! **The entitlements plist.** The signer writes a plist the signing call reads; the scripted port reads it at the moment
//! of that call (the file is gone after the step), so the recorded `plist` (its text and mode) is held to what the Rust
//! wrote.
//!
//! **The build** (97.1-05, op `ensure_runner`). The step's `input` names the policy, the app folder, the installed CrossOver,
//! the component directory, what the stand-in ntdll patch answers (a synthetic ntdll cannot earn the pinned row, so the row
//! the replay builds is the pinned one with the recorded patched hash) and the names `mkdtemp` handed out, in order; the
//! replay hands those to [`CloneCtx`]'s seams. The scripted `cp` does what the recorded reply's `effect` names to the disk
//! (a copy that keeps or does not keep modification times, or a half copy), so the build finds the clone it asked for. The
//! step's `tree` (every entry under the fake HOME's `Applications` and `Library`, with size and sha1) is recomputed and
//! compared. The recorded `pruned` lists are sorted; so are the Rust's.
//!
//! Every step of every case must be an op this file knows: an op it does not know fails the replay, so a recorded step can
//! never be skipped.
//!
//! **Deltas** (`clone/deltas.json`, [`DELTAS`]): where the Rust answers differently from a recording on purpose, the case
//! is named here and in the file with its reason, and the replay holds the Rust to the delta's own cause. A delta is never
//! a re-record.
//!
//! Unix only: the trees hold symlinks, modes and mtimes, and the clone is a macOS feature.
#![cfg(unix)]

mod common;

use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::{load_family_in, report, Case, FakeHome, Step};
use gamelib_core::clock::SystemClock;
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_engine::engines::NonCrossoverEngine;
use gamelib_steambridge::clone::build::{ensure_runner, runner_input, CloneOutcome};
use gamelib_steambridge::clone::detect::{
    detect_crossover_with, read_crossover_bundle_version, BundleVersion, CrossoverAllowed,
    DetectInput, DetectRefusal, NtdllFacts,
};
use gamelib_steambridge::clone::flights::RunnerFlights;
use gamelib_steambridge::clone::fs::{is_path_in_use, remove_inside, safe_remove, ABANDONED_AFTER};
use gamelib_steambridge::clone::ntdll_patch::{sha256_hex, NtdllPatchResult};
use gamelib_steambridge::clone::patch_table::{
    find_ntdll_patch_row, NtdllPatchRow, NTDLL_PATCH_ROWS,
};
use gamelib_steambridge::clone::ports::{ProdRunTool, RunToolPort, ToolRun};
use gamelib_steambridge::clone::runner_settings::{
    drm_runner_entry, drm_runner_wine_installation, is_valid_drm_runner, DrmBridgeRunner,
};
use gamelib_steambridge::clone::sign::{dump_loader_entitlements, scrub_clone_xattrs, Signer};
use gamelib_steambridge::clone::verify::{
    verify_runner, DrmExpect, OverlayExpect, RunnerReady, VerifyExpect,
};
use gamelib_steambridge::clone::{
    is_crossover_build, CloneCtx, Policy, RunnerInput, SignMode, RUNNER_TIMEOUTS,
};
use gamelib_steambridge::head::ports::SettingsSource;
use gamelib_steambridge::head::settings::RunnerKind;
use gamelib_store::host::StoreHost;
use serde_json::{json, Map, Value};
use sha1::{Digest, Sha1};
use tokio_util::sync::CancellationToken;

const FAMILY: &str = "clone";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const CLONE_FLOOR: usize = 268;

/// The date every recorded build ran at (`PINNED_NOW_MS` of the oracle's harness): the marker's `createdAt`.
const PINNED_NOW_MS: u64 = 1_795_953_600_000;

/// The cases the Rust answers differently from on purpose, each with the cause the Rust gives instead of the recorded one
/// (see `deltas.json`). A recorded cause that carries Node's own error text, and so a path, is a fixed word here (T-28-04).
const DELTAS: [(&str, &str); 3] = [
    (
        "clone--resign-the-stock-copy-already-exists",
        "cannot copy the stock loader",
    ),
    (
        "clone--build-drm-both-copies-fail",
        "clone failed (cp -c 1, cp -R 2)",
    ),
    (
        "clone--build-overlay-both-copies-fail",
        "clone failed (cp -c 1, cp -R 1)",
    ),
];

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(common::GOLDEN_ROOT)
}

fn differs(here: &str, what: &str, found: &Value, recorded: &Value) -> Vec<String> {
    if found == recorded {
        Vec::new()
    } else {
        vec![format!(
            "{here}: {what}: the Rust answers {found}, the recording holds {recorded}"
        )]
    }
}

fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .ok_or_else(|| format!("member `{key}` is not text"))
}

// ---------------------------------------------------------------------------------------------
// The scripted tool port
// ---------------------------------------------------------------------------------------------

/// A [`RunToolPort`] that answers from one step's recorded `spawns`, in order, and notes every way the Rust departs from
/// them. It also reads the entitlements plist the signer wrote, at the moment the signing call names it.
#[derive(Default)]
struct ScriptedTools {
    expected: Mutex<VecDeque<Value>>,
    problems: Mutex<Vec<String>>,
    plist: Mutex<Option<Value>>,
}

impl ScriptedTools {
    /// Loads the next step's recorded tool runs (`<HOME>` already expanded).
    fn expect(&self, spawns: Vec<Value>) {
        *self.expected.lock().unwrap() = spawns.into();
        *self.plist.lock().unwrap() = None;
    }

    /// What went wrong since [`expect`](Self::expect): departures and recorded runs the Rust never made.
    fn finish(&self) -> Vec<String> {
        let mut problems = std::mem::take(&mut *self.problems.lock().unwrap());
        for left in self.expected.lock().unwrap().drain(..) {
            problems.push(format!(
                "a recorded tool run the Rust never made: {}",
                left["argv"]
            ));
        }
        problems
    }

    fn note(&self, problem: String) {
        self.problems.lock().unwrap().push(problem);
    }

    /// The plist the last signing call found on disk, `{ text, mode }`.
    fn take_plist(&self) -> Value {
        self.plist.lock().unwrap().take().unwrap_or(Value::Null)
    }

    /// The signing call names its plist after `--entitlements`; read it while it still exists.
    fn read_plist(&self, argv: &[String]) {
        if argv.get(1).map(String::as_str) != Some("--force") {
            return;
        }
        let Some(path) = argv
            .iter()
            .position(|a| a == "--entitlements")
            .and_then(|i| argv.get(i + 1))
        else {
            return;
        };
        let read = fs::read_to_string(path).ok().zip(
            fs::metadata(path)
                .ok()
                .map(|m| u64::from(m.permissions().mode() & 0o777)),
        );
        if let Some((text, mode)) = read {
            *self.plist.lock().unwrap() = Some(json!({ "text": text, "mode": mode }));
        }
    }
}

/// The reply a recording holds, as the port answers it.
fn tool_run_of(reply: &Value) -> ToolRun {
    ToolRun {
        code: reply["code"].as_i64().map(|c| c as i32),
        stdout: reply["stdout"].as_str().unwrap_or_default().to_string(),
        stderr: reply["stderr"].as_str().unwrap_or_default().to_string(),
        timed_out: reply["timedOut"].as_bool().unwrap_or(false),
        aborted: reply["aborted"].as_bool().unwrap_or(false),
        refused: false,
    }
}

impl RunToolPort for ScriptedTools {
    fn run(
        &self,
        tool: &str,
        args: Vec<String>,
        timeout_ms: u64,
        _cancel_id: Option<String>,
    ) -> BoxFuture<ToolRun> {
        let mut argv = vec![tool.to_string()];
        argv.extend(args);
        self.read_plist(&argv);
        let next = self.expected.lock().unwrap().pop_front();
        let answer = match next {
            None => {
                self.note(format!("an unscripted tool run: {argv:?}"));
                ToolRun {
                    refused: true,
                    stderr: "unscripted tool run".to_string(),
                    ..ToolRun::default()
                }
            }
            Some(recorded) => {
                if recorded["argv"] != json!(argv) {
                    self.note(format!(
                        "a tool run differs: the Rust ran {argv:?}, the recording holds {}",
                        recorded["argv"]
                    ));
                }
                if recorded["timeoutMs"].as_u64() != Some(timeout_ms) {
                    self.note(format!(
                        "a tool run's timeout differs: the Rust used {timeout_ms}, the recording holds {}",
                        recorded["timeoutMs"]
                    ));
                }
                if tool == "/bin/cp" {
                    if let Some(effect) = recorded["reply"]["effect"].as_str() {
                        apply_cp_effect(effect, &argv);
                    }
                }
                tool_run_of(&recorded["reply"])
            }
        };
        Box::pin(async move { answer })
    }
}

/// What a scripted `cp` does to the disk, named on its recorded reply (`cpReply` of the oracle's rig): copies the tree the
/// way `cp -c -R` or `cp -R -p` does (`copy`, modification times kept; `copy-fresh-mtime`, not), or leaves a half copy.
/// A destination that already exists as a directory receives the copy as a child named for the source, as the real `cp`.
fn apply_cp_effect(effect: &str, argv: &[String]) {
    let [.., src, dest] = argv else {
        panic!("a cp without a source and a destination: {argv:?}");
    };
    let (src, dest) = (Path::new(src), Path::new(dest));
    if effect == "half-copy" {
        fs::create_dir_all(dest).expect("make the half-copied destination");
        fs::write(dest.join("half-copied"), "x").expect("write the half-copied file");
        return;
    }
    let target = if dest.is_dir() {
        dest.join(src.file_name().expect("a source name"))
    } else {
        dest.to_path_buf()
    };
    copy_tree(src, &target, effect == "copy").expect("copy the clone tree");
}

fn copy_tree(src: &Path, dest: &Path, keep_mtime: bool) -> std::io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        symlink(fs::read_link(src)?, dest)
    } else if meta.is_dir() {
        fs::create_dir(dest)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_tree(&entry.path(), &dest.join(entry.file_name()), keep_mtime)?;
        }
        fs::set_permissions(dest, meta.permissions())
    } else {
        fs::copy(src, dest)?;
        if keep_mtime {
            fs::File::options()
                .write(true)
                .open(dest)?
                .set_modified(meta.modified()?)?;
        }
        Ok(())
    }
}

/// `bottlesManifest` over the fake HOME, kept to what is under `Applications` and `Library`: every entry as
/// `{ path, kind, size?, sha1?, target? }`, sorted by path, links never followed.
fn manifest_of(home: &Path) -> Value {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Value)>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let full = entry.path();
            let rel = full
                .strip_prefix(root)
                .unwrap_or(&full)
                .to_string_lossy()
                .into_owned();
            let meta = fs::symlink_metadata(&full).expect("stat a tree entry");
            if meta.file_type().is_symlink() {
                let target = fs::read_link(&full).expect("read a link");
                out.push((
                    rel.clone(),
                    json!({ "path": rel, "kind": "link", "target": target.to_string_lossy() }),
                ));
            } else if meta.is_dir() {
                out.push((rel.clone(), json!({ "path": rel, "kind": "dir" })));
                walk(root, &full, out);
            } else {
                let bytes = fs::read(&full).expect("read a tree file");
                let sha1: String = Sha1::digest(&bytes)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                out.push((
                    rel.clone(),
                    json!({ "path": rel, "kind": "file", "size": meta.len(), "sha1": sha1 }),
                ));
            }
        }
    }
    let mut rows = Vec::new();
    walk(home, home, &mut rows);
    rows.retain(|(rel, _)| {
        ["Applications", "Library"]
            .iter()
            .any(|top| rel == top || rel.starts_with(&format!("{top}/")))
    });
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    Value::Array(rows.into_iter().map(|(_, row)| row).collect())
}

// ---------------------------------------------------------------------------------------------
// The fake HOME
// ---------------------------------------------------------------------------------------------

/// Builds the case's tree: its seed files, then directories, modes, links and mtimes, then ages the seeded partials.
fn seed_tree(case: &Case, home: &FakeHome) {
    seed_tree_contents(case, home);
    // A recorded partial is a leftover of an earlier run, but it is created now. The prune leaves a partial that was
    // touched within the hour alone (WR-01: the TypeScript clone shares the runners root and these names), so the harness
    // ages what it seeds, as the recording's earlier run would have left it.
    fn age_partials(dir: &Path) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(".crossover-") && name.contains(".partial-") {
                fs::File::open(&path)
                    .expect("open a seeded partial")
                    .set_modified(SystemTime::now() - 2 * ABANDONED_AFTER)
                    .expect("age a seeded partial");
            } else {
                age_partials(&path);
            }
        }
    }
    age_partials(home.path());
}

fn seed_tree_contents(case: &Case, home: &FakeHome) {
    home.write_files(&case.seed_files());
    let Some(config) = case.seed_config() else {
        return;
    };
    let at = |rel: &str| {
        rel.split('/')
            .fold(home.path().to_path_buf(), |p, s| p.join(s))
    };
    for dir in config["dirs"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        fs::create_dir_all(at(dir.as_str().expect("a dir path"))).expect("seed a directory");
    }
    for (rel, mode) in config["modes"].as_object().into_iter().flatten() {
        let mode = mode.as_u64().expect("a mode") as u32;
        fs::set_permissions(at(rel), fs::Permissions::from_mode(mode)).expect("seed a mode");
    }
    for (rel, target) in config["links"].as_object().into_iter().flatten() {
        let link = at(rel);
        fs::create_dir_all(link.parent().expect("a link has a parent")).expect("seed a link dir");
        symlink(target.as_str().expect("a link target"), link).expect("seed a link");
    }
    for (rel, seconds) in config["mtimes"].as_object().into_iter().flatten() {
        let file = fs::File::options()
            .write(true)
            .open(at(rel))
            .or_else(|_| fs::File::open(at(rel)))
            .expect("open a file to set its mtime");
        file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds.as_u64().expect("an mtime")))
            .expect("seed an mtime");
    }
}

/// Every non-directory entry under `root` (a symlink counts as a file) as `<HOME>/`-relative text, sorted: the oracle's
/// own listing.
fn list_files(root: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let full = entry.path();
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                walk(root, &full, out);
            } else {
                let rel = full.strip_prefix(root).unwrap_or(&full);
                out.push(format!("<HOME>/{}", rel.to_string_lossy()));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

/// The files a step created and removed, against the listing before it.
fn files_diff(before: &[String], after: &[String]) -> (Vec<String>, Vec<String>) {
    let was: BTreeSet<&String> = before.iter().collect();
    let now: BTreeSet<&String> = after.iter().collect();
    (
        after.iter().filter(|f| !was.contains(f)).cloned().collect(),
        before
            .iter()
            .filter(|f| !now.contains(f))
            .cloned()
            .collect(),
    )
}

fn string_list(v: &[Value]) -> Vec<String> {
    v.iter()
        .filter_map(|s| s.as_str().map(str::to_string))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The ops
// ---------------------------------------------------------------------------------------------

/// The `detect_crossover` answer as the recorder shaped it.
fn detect_json(answer: &Result<CrossoverAllowed, DetectRefusal>) -> Value {
    match answer {
        Ok(found) => {
            let mut out = json!({
                "status": "ok",
                "appPath": found.app_path,
                "cxRoot": found.cx_root,
                "binDir": found.bin_dir,
                "crossoverBuild": found.crossover_build,
            });
            if let Some(ntdll) = &found.ntdll {
                out["cleanNtdllSha256"] = json!(ntdll.clean_sha256);
                out["rowBuild"] = json!(ntdll.row.crossover_build);
                out["patchedSha256"] = json!(ntdll.row.patched_sha256);
                out["supportedBuilds"] = json!(found.supported_builds);
            }
            out
        }
        Err(refusal) => json!({ "status": "error", "step": refusal.step, "cause": refusal.cause }),
    }
}

fn policy_of(word: &str) -> Result<Policy, String> {
    match word {
        "drm" => Ok(Policy::Drm),
        "overlay" => Ok(Policy::Overlay),
        other => Err(format!("`{other}` is not a clone policy")),
    }
}

fn kind_of(word: &str) -> Result<RunnerKind, String> {
    match word {
        "drm" => Ok(RunnerKind::Drm),
        "overlay" => Ok(RunnerKind::Overlay),
        other => Err(format!("`{other}` is not a runner kind")),
    }
}

/// The ready shape of a verified clone as the recorder shaped it.
fn ready_json(ready: &RunnerReady) -> Value {
    let mut out = json!({
        "crossoverBuild": ready.crossover_build,
        "runnerDir": ready.runner_dir,
        "cxRoot": ready.cx_root,
        "wrapperBin": ready.wrapper_bin,
        "wineloaderBin": ready.wineloader_bin,
        "wineserverBin": ready.wineserver_bin,
        "windowsDllDir": ready.windows_dll_dir,
        "unixDllDir": ready.unix_dll_dir,
        "source": match ready.source {
            gamelib_steambridge::clone::verify::RunnerSource::Cache => "cache",
            gamelib_steambridge::clone::verify::RunnerSource::Clone => "clone",
        },
    });
    if let Some(resigned) = ready.wineloader_resigned {
        out["wineloaderResigned"] = json!(resigned);
    }
    out
}

/// A runner as the recorder wrote it.
fn runner_of(v: &Value) -> Result<DrmBridgeRunner, String> {
    let field = |key: &str| text(v, key).map(str::to_string);
    Ok(DrmBridgeRunner {
        crossover_build: field("crossoverBuild")?,
        runner_dir: field("runnerDir")?,
        cx_root: field("cxRoot")?,
        wrapper_bin: field("wrapperBin")?,
        wineloader_bin: field("wineloaderBin")?,
        wineserver_bin: field("wineserverBin")?,
        windows_dll_dir: field("windowsDllDir")?,
        unix_dll_dir: field("unixDllDir")?,
    })
}

/// The settings source a `drm_runner_settings` step recorded: the global settings and CrossOver's wine, as given.
struct Fixed {
    global: Value,
    crossover: Option<Value>,
}

impl SettingsSource for Fixed {
    fn global_settings(&self) -> Value {
        self.global.clone()
    }
    fn crossover_wine(&self, _label: &str) -> Option<Value> {
        self.crossover.clone()
    }
    fn engine_selection(&self, _app_id: &str) -> Option<NonCrossoverEngine> {
        None
    }
    fn fallback_settings(
        &self,
        _bottle: &str,
        _engine: &NonCrossoverEngine,
        base: &Value,
    ) -> Value {
        base.clone()
    }
}

fn wine_json(wine: &gamelib_steambridge::clone::runner_settings::RunnerWine) -> Value {
    json!({ "bin": wine.bin, "wineserver": wine.wineserver, "type": "crossover", "name": wine.name })
}

/// Everything one step needs from its case.
struct Replay<'a> {
    case: &'a Case,
    home: &'a FakeHome,
    tools: &'a ScriptedTools,
    signer: &'a Signer,
    rt: &'a tokio::runtime::Runtime,
}

/// The pinned row with the hash a synthetic patched ntdll earns: the replay's stand-in for the vendor's file.
fn synthetic_row(patched_sha256: &str) -> &'static NtdllPatchRow<'static> {
    let patched: &'static str = Box::leak(patched_sha256.to_string().into_boxed_str());
    let row = NtdllPatchRow {
        patched_sha256: patched,
        ..NTDLL_PATCH_ROWS[0].clone()
    };
    Box::leak(Box::new(row))
}

/// The ready shape of a build as the recorder shaped it: the DRM front also carried the pruned lists.
fn build_ready_json(policy: Policy, ready: &RunnerReady) -> Value {
    let mut out = ready_json(ready);
    if let Some(method) = &ready.clone_method {
        out["cloneMethod"] = json!(method);
    }
    if let Some(remaining) = ready.provenance_remaining {
        out["provenanceRemaining"] = json!(remaining);
    }
    if policy == Policy::Drm {
        out["pruned"] = json!(ready.pruned);
        out["pruneSkipped"] = json!(ready.prune_skipped);
    }
    out
}

/// The policy and the runner input a recorded `ensure_runner` step names; the input is the refusal itself when the app
/// folder is not one a runners root can be made under.
fn runner_of_input(input: &Value) -> Result<(Policy, Result<RunnerInput, CloneOutcome>), String> {
    let policy = policy_of(text(input, "policy")?)?;
    let c = &input["crossover"];
    let ntdll = match policy {
        Policy::Drm => Some(NtdllFacts {
            clean_sha256: text(c, "cleanNtdllSha256")?.to_string(),
            row: synthetic_row(text(c, "patchedSha256")?),
        }),
        Policy::Overlay => None,
    };
    let crossover = CrossoverAllowed {
        app_path: text(c, "appPath")?.to_string(),
        cx_root: text(c, "cxRoot")?.to_string(),
        bin_dir: text(c, "binDir")?.to_string(),
        crossover_build: text(c, "crossoverBuild")?.to_string(),
        ntdll,
        supported_builds: Vec::new(),
    };
    let component_dir = input["componentDir"].as_str().map(PathBuf::from);
    Ok((
        policy,
        runner_input(
            policy,
            Path::new(text(input, "appFolder")?),
            crossover,
            component_dir,
        ),
    ))
}

impl Replay<'_> {
    /// The `ensure_runner` op: one build of a runner over the replay's scripted tools.
    fn ensure_runner(&self, input: &Value) -> Result<Value, String> {
        let (policy, runner) = runner_of_input(input)?;
        let patch_call: Mutex<Option<Value>> = Mutex::new(None);
        let outcome = match runner {
            Err(refused) => refused,
            Ok(runner) => {
                let patch = input["patch"].clone();
                let apply = |clean: &[u8], payload: &[u8], row: &NtdllPatchRow<'_>| {
                    *patch_call.lock().unwrap() = Some(json!({
                        "cleanSha256": sha256_hex(clean),
                        "payloadSha256": sha256_hex(payload),
                        "rowPatchedSha256": row.patched_sha256,
                    }));
                    match patch["status"].as_str() {
                        Some("patched") => {
                            let bytes = patch["text"].as_str().unwrap_or_default().as_bytes();
                            NtdllPatchResult::Patched {
                                bytes: bytes.to_vec(),
                                sha256: sha256_hex(bytes),
                            }
                        }
                        _ => NtdllPatchResult::Refused(Box::leak(
                            patch["reason"]
                                .as_str()
                                .unwrap_or("refused")
                                .to_string()
                                .into_boxed_str(),
                        )),
                    }
                };
                let names: Mutex<VecDeque<String>> = Mutex::new(
                    input["suffixes"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|s| s.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default(),
                );
                let suffix = || {
                    names
                        .lock()
                        .unwrap()
                        .pop_front()
                        .unwrap_or_else(|| "ZzZzZz".to_string())
                };
                let clock = || PINNED_NOW_MS;
                let flights = RunnerFlights::new();
                let token = CancellationToken::new();
                let mut ctx = CloneCtx::new(self.tools, &flights, &token, &clock);
                ctx.apply_patch = &apply;
                ctx.partial_suffix = &suffix;
                self.rt.block_on(ensure_runner(&ctx, policy, &runner))
            }
        };
        let call = patch_call.lock().unwrap().clone().unwrap_or(Value::Null);
        Ok(match outcome {
            CloneOutcome::Ready(ready) => {
                let mut out = json!({
                    "status": "ok",
                    "ready": build_ready_json(policy, &ready),
                    "patchCall": call,
                });
                if ready.source == gamelib_steambridge::clone::verify::RunnerSource::Clone {
                    let marker = format!("{}/gamelib-runner.json", ready.runner_dir);
                    if let Ok(meta) = fs::metadata(marker) {
                        out["markerMode"] = json!(u64::from(meta.permissions().mode() & 0o777));
                    }
                }
                out
            }
            CloneOutcome::Failed { step, cause } => {
                json!({ "status": "error", "step": step, "cause": cause, "patchCall": call })
            }
            CloneOutcome::Cancelled => return Err("the build was cancelled".to_string()),
        })
    }

    /// The answer of one step, in the recording's spelling (`<HOME>`), or the reason it cannot be asked.
    fn answer(&self, step: &Step) -> Result<Value, String> {
        let input = self.home.expand(step.input());
        let tools = self.tools;
        let found = match step.op() {
            "detect_crossover" => {
                let policy = policy_of(text(&input, "policy")?)?;
                let app_folder = input["appFolder"].as_str().map(PathBuf::from);
                let stand_in = self
                    .case
                    .seed_config()
                    .and_then(|c| c["standIn"]["sha256"].as_str())
                    .map(str::to_string);
                let pinned = NTDLL_PATCH_ROWS
                    .first()
                    .ok_or("the pinned table is empty")?
                    .clean_sha256;
                let find_row = move |build: &str, sha: &str| {
                    let looked_up = if stand_in.as_deref() == Some(sha) {
                        pinned
                    } else {
                        sha
                    };
                    find_ntdll_patch_row(build, looked_up)
                };
                let answer = self.rt.block_on(detect_crossover_with(
                    tools,
                    policy,
                    DetectInput {
                        bin_dir: input["binDir"].as_str(),
                        app_folder: app_folder.as_deref(),
                        is_mac: text(&input, "platform")? == "darwin",
                    },
                    &find_row,
                ));
                detect_json(&answer)
            }
            "read_crossover_bundle_version" => {
                let got = self.rt.block_on(read_crossover_bundle_version(
                    tools,
                    text(&input, "appPath")?,
                    RUNNER_TIMEOUTS.plutil,
                ));
                match got {
                    BundleVersion::Ok(v) => json!({ "status": "ok", "value": v }),
                    BundleVersion::Invalid(v) => json!({ "status": "invalid", "value": v }),
                    BundleVersion::Unreadable => json!({ "status": "unreadable", "value": "" }),
                }
            }
            "crossover_build_pattern" => json!(is_crossover_build(text(&input, "value")?)),
            "verify_runner" => {
                let policy = policy_of(text(&input, "policy")?)?;
                let e = &input["expect"];
                let expect = match policy {
                    Policy::Drm => VerifyExpect::Drm(DrmExpect {
                        crossover_build: text(e, "crossoverBuild")?.to_string(),
                        clean_ntdll_sha256: text(e, "cleanNtdllSha256")?.to_string(),
                        patched_ntdll_sha256: text(e, "patchedNtdllSha256")?.to_string(),
                        cx_root: text(e, "cxRoot")?.to_string(),
                        component_id: text(e, "componentId")?.to_string(),
                        lsteamclient_dll: text(e, "lsteamclientDll")?.to_string(),
                        lsteamclient_so: text(e, "lsteamclientSo")?.to_string(),
                    }),
                    Policy::Overlay => VerifyExpect::Overlay(OverlayExpect {
                        crossover_build: text(e, "crossoverBuild")?.to_string(),
                        cx_root: text(e, "cxRoot")?.to_string(),
                    }),
                };
                assert_eq!(expect.policy(), policy);
                match self
                    .rt
                    .block_on(verify_runner(tools, text(&input, "runnerDir")?, &expect))
                {
                    Ok(ready) => json!({ "ok": true, "ready": ready_json(&ready) }),
                    Err(refusal) => json!({ "ok": false, "reason": refusal.0 }),
                }
            }
            "dump_loader_entitlements" => {
                let got = self.rt.block_on(dump_loader_entitlements(
                    tools,
                    text(&input, "loader")?,
                    RUNNER_TIMEOUTS.codesign,
                ));
                got.map_or(Value::Null, |keys| json!(keys))
            }
            "resign_loader" => {
                let mode = match text(&input, "mode")? {
                    "strict" => SignMode::Strict,
                    "derived" => SignMode::Derived,
                    other => return Err(format!("`{other}` is not a sign mode")),
                };
                let got = self.rt.block_on(self.signer.resign(
                    tools,
                    text(&input, "loader")?,
                    text(&input, "partial")?,
                    RUNNER_TIMEOUTS.codesign,
                    mode,
                ));
                match got {
                    Ok(keys) => json!({ "ok": true, "keys": keys, "plist": tools.take_plist() }),
                    Err(cause) => json!({ "ok": false, "cause": cause }),
                }
            }
            "scrub_clone_xattrs" => {
                let got = self.rt.block_on(scrub_clone_xattrs(
                    tools,
                    text(&input, "dest")?,
                    RUNNER_TIMEOUTS.xattr,
                ));
                match got {
                    Ok(remaining) => json!({ "ok": true, "provenanceRemaining": remaining }),
                    Err(cause) => json!({ "ok": false, "cause": cause }),
                }
            }
            "is_path_in_use" => json!(self
                .rt
                .block_on(is_path_in_use(tools, text(&input, "dir")?))),
            "safe_remove" => json!(safe_remove(text(&input, "root")?, text(&input, "target")?)),
            "remove_inside" => {
                remove_inside(text(&input, "root")?, text(&input, "target")?);
                Value::Null
            }
            "ensure_runner" => self.ensure_runner(&input)?,
            "drm_runner_wine_installation" => {
                let runner = runner_of(&input["runner"])?;
                let kind = kind_of(text(&input, "kind")?)?;
                let wine = drm_runner_wine_installation(&runner, kind);
                // The validity check and the installation agree: a runner earns a wine exactly when it is valid.
                assert_eq!(is_valid_drm_runner(&runner, kind), wine.is_some());
                wine.map_or(Value::Null, |w| wine_json(&w))
            }
            "drm_runner_settings" => {
                let source = Fixed {
                    global: input["global"].clone(),
                    crossover: input["crossoverWine"]
                        .as_object()
                        .map(|o| Value::Object(o.clone())),
                };
                let runner = runner_of(&input["runner"])?;
                let kind = kind_of(text(&input, "kind")?)?;
                match drm_runner_entry(&source, text(&input, "appId")?, &runner, kind) {
                    Err(_) => json!({ "status": "refused" }),
                    Ok(entry) => {
                        assert_eq!(entry.kind, kind);
                        let s = &entry.settings;
                        let env: Vec<Value> = s
                            .environment_options
                            .iter()
                            .map(|e| json!({ "key": e.key, "value": e.value }))
                            .collect();
                        json!({
                            "status": "ok",
                            "wineVersion": serde_json::to_value(&s.wine_version)
                                .map_err(|e| e.to_string())?,
                            "wineCrossoverBottle": s.wine_crossover_bottle,
                            "enviromentOptions": env,
                            "winePrefix": s.wine_prefix,
                        })
                    }
                }
            }
            other => return Err(format!("op `{other}` is not one this replay knows")),
        };
        Ok(self.home.normalise(&found))
    }
}

/// The delta a case names: the cause the Rust gives instead of the recorded one.
fn delta_cause(case: &str) -> Option<&'static str> {
    DELTAS
        .iter()
        .find(|(id, _)| *id == case)
        .map(|(_, cause)| *cause)
}

/// One case's differences from its recording (none when it replays), and its step count.
fn replay_case(case: &Case) -> Result<usize, Vec<String>> {
    let steps = case.steps();
    let mut problems = Vec::new();
    if steps.is_empty() {
        problems.push(format!("{}: the case records no step", case.id));
    }
    let home = FakeHome::new();
    seed_tree(case, &home);
    let tools = ScriptedTools::default();
    let signer = Signer::new();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let replay = Replay {
        case,
        home: &home,
        tools: &tools,
        signer: &signer,
        rt: &rt,
    };
    let mut baseline = list_files(home.path());
    for (index, step) in steps.iter().enumerate() {
        let here = format!("{} step {index} ({})", case.id, step.op());
        tools.expect(
            step.spawns()
                .iter()
                .map(|s| home.expand(s))
                .collect::<Vec<_>>(),
        );
        match replay.answer(step) {
            Err(why) => problems.push(format!("{here}: {why}")),
            Ok(found) => {
                let mut expected = step.result().clone();
                if let Some(cause) = delta_cause(&case.id) {
                    expected["cause"] = json!(cause);
                }
                problems.extend(differs(&here, "the answer", &found, &expected));
            }
        }
        problems.extend(tools.finish().into_iter().map(|p| format!("{here}: {p}")));
        if let Some(want) = step.tree() {
            problems.extend(differs(&here, "the tree", &manifest_of(home.path()), want));
        }
        let after = list_files(home.path());
        let (created, removed) = files_diff(&baseline, &after);
        baseline = after;
        problems.extend(differs(
            &here,
            "the files created",
            &json!(created),
            &json!(string_list(&step.files_created())),
        ));
        problems.extend(differs(
            &here,
            "the files removed",
            &json!(removed),
            &json!(string_list(&step.files_removed())),
        ));
    }
    if problems.is_empty() {
        Ok(steps.len())
    } else {
        Err(problems)
    }
}

#[test]
fn the_clone_goldens_replay_through_the_rust_clone_core() {
    let (cases, manifest) = load_family_in(&golden_root(), FAMILY).expect("the clone family loads");
    assert!(
        cases.len() >= CLONE_FLOOR && manifest.floor >= CLONE_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {CLONE_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let mut failures: Vec<String> = Vec::new();
    let mut steps = 0;
    for case in &cases {
        match replay_case(case) {
            Ok(n) => steps += n,
            Err(found) => failures.extend(found),
        }
    }
    assert!(
        failures.is_empty(),
        "{} difference(s) from the recording:\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
    report(FAMILY, cases.len(), manifest.floor);
    common::print_line(&format!(
        "golden {FAMILY}: replayed {} of {} cases ({steps} steps)",
        cases.len(),
        cases.len()
    ));
}

/// Every op the recorder writes is one a case holds, so none of the replay's arms is dead.
#[test]
fn every_op_the_replay_knows_is_recorded() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let ops: BTreeSet<String> = cases
        .iter()
        .flat_map(|c| c.steps())
        .map(|s| s.op().to_string())
        .collect();
    for op in [
        "detect_crossover",
        "read_crossover_bundle_version",
        "crossover_build_pattern",
        "verify_runner",
        "dump_loader_entitlements",
        "resign_loader",
        "scrub_clone_xattrs",
        "is_path_in_use",
        "safe_remove",
        "remove_inside",
        "drm_runner_wine_installation",
        "drm_runner_settings",
        "ensure_runner",
    ] {
        assert!(ops.contains(op), "no case records the op `{op}`");
    }
    assert_eq!(ops.len(), 13, "{ops:?}");
}

/// The replay can fail (82 D-05): a recording with one result tampered with is reported naming the case.
#[test]
fn a_tampered_recording_fails_the_replay_naming_the_case() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let mut case = cases
        .into_iter()
        .find(|c| c.value["steps"][0]["op"] == "detect_crossover")
        .expect("a recorded detect case");
    case.value["steps"][0]["result"]["crossoverBuild"] = json!("0.0.0");
    let problems = replay_case(&case).expect_err("a tampered recording must fail the replay");
    assert!(
        problems.iter().all(|m| m.contains(&case.id)),
        "{problems:?}"
    );
}

/// A tampered verify refusal fails too, and so does a tampered plist: the replay holds the text and the mode.
#[test]
fn a_tampered_refusal_or_plist_fails_the_replay() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let mut refusal = cases
        .iter()
        .find(|c| c.id == "clone--verify-drm-ntdll-rehash-mismatch")
        .expect("a recorded verify refusal")
        .clone();
    refusal.value["steps"][0]["result"]["reason"] = json!("something else");
    assert!(replay_case(&refusal).is_err());

    let mut plist = cases
        .iter()
        .find(|c| c.id == "clone--resign-strict-stock-keys")
        .expect("a recorded signing")
        .clone();
    plist.value["steps"][0]["result"]["plist"]["mode"] = json!(0o644);
    assert!(replay_case(&plist).is_err());
    let mut text_changed = plist;
    text_changed.value["steps"][0]["result"]["plist"]["text"] = json!("nothing");
    assert!(replay_case(&text_changed).is_err());
}

/// A build's answer, the tree it left and the marker's mode are each held: a recording tampered in any of them fails.
#[test]
fn a_tampered_build_fails_the_replay() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let fresh = cases
        .iter()
        .find(|c| c.id == "clone--build-drm-fresh")
        .expect("a recorded DRM build")
        .clone();
    assert!(replay_case(&fresh).is_ok(), "the untouched build replays");

    let mut method = fresh.clone();
    method.value["steps"][0]["result"]["ready"]["cloneMethod"] = json!("cp -R");
    assert!(replay_case(&method).is_err());

    let mut mode = fresh.clone();
    mode.value["steps"][0]["result"]["markerMode"] = json!(0o644);
    assert!(replay_case(&mode).is_err());

    let mut tree = fresh.clone();
    tree.value["steps"][0]["tree"][0]["path"] = json!("Elsewhere");
    let problems = replay_case(&tree).expect_err("a tampered tree must fail the replay");
    assert!(
        problems.iter().any(|m| m.contains("the tree")),
        "{problems:?}"
    );

    let mut patch = fresh;
    patch.value["steps"][0]["result"]["patchCall"]["rowPatchedSha256"] = json!("00");
    assert!(replay_case(&patch).is_err());
}

/// A tool run the recording does not name, and one it names that the Rust never makes, each fail the step.
#[test]
fn a_departure_from_the_recorded_tool_runs_fails_the_replay() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let case = cases
        .into_iter()
        .find(|c| c.value["steps"][0]["op"] == "detect_crossover")
        .expect("a recorded detect case");

    let mut changed = case.clone();
    changed.value["steps"][0]["spawns"][0]["argv"][1] = json!("-print");
    let problems = replay_case(&changed).expect_err("a changed argv must fail the replay");
    assert!(
        problems.iter().any(|m| m.contains("a tool run differs")),
        "{problems:?}"
    );

    let mut late = case.clone();
    late.value["steps"][0]["spawns"][0]["timeoutMs"] = json!(1);
    let problems = replay_case(&late).expect_err("a changed timeout must fail the replay");
    assert!(
        problems.iter().any(|m| m.contains("timeout differs")),
        "{problems:?}"
    );

    let mut extra = case.clone();
    let first = extra.value["steps"][0]["spawns"][0].clone();
    extra.value["steps"][0]["spawns"]
        .as_array_mut()
        .expect("spawns")
        .push(first);
    let problems = replay_case(&extra).expect_err("a recorded run never made must fail the replay");
    assert!(
        problems.iter().any(|m| m.contains("never made")),
        "{problems:?}"
    );

    let mut none = case;
    none.value["steps"][0]["spawns"] = json!([]);
    let problems = replay_case(&none).expect_err("an unscripted run must fail the replay");
    assert!(
        problems.iter().any(|m| m.contains("unscripted")),
        "{problems:?}"
    );
}

/// An op the replay does not know is a failure, not a skip.
#[test]
fn an_unknown_op_fails_the_replay() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let mut case = cases.into_iter().next().expect("a recorded case");
    case.value["steps"][0]["op"] = json!("something_else");
    let problems = replay_case(&case).expect_err("an unknown op must fail the replay");
    assert!(problems
        .iter()
        .any(|m| m.contains("not one this replay knows")));
}

/// `deltas.json` names exactly the cases [`DELTAS`] answers differently, each with a reason.
#[test]
fn deltas_json_names_exactly_the_documented_deltas() {
    let path = golden_root().join(FAMILY).join("deltas.json");
    let named: BTreeSet<String> = match fs::read_to_string(&path) {
        Ok(text) => {
            let v: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
            let map: &Map<String, Value> = v.as_object().expect("deltas.json is an object");
            for (id, reason) in map {
                assert!(
                    reason.as_str().is_some_and(|r| !r.trim().is_empty()),
                    "delta {id} has no reason"
                );
            }
            map.keys().cloned().collect()
        }
        Err(_) => BTreeSet::new(),
    };
    let table: BTreeSet<String> = DELTAS.iter().map(|(id, _)| (*id).to_string()).collect();
    assert_eq!(named, table, "deltas.json and DELTAS name different cases");
}

/// The production tool port runs through gamelib-engine's `run_tool`: a program off its five-tool allowlist is refused,
/// and nothing is spawned for it (T-97.1-12). `pgrep` is the program the clone core must never be able to run.
#[test]
fn the_production_tool_port_refuses_a_program_off_the_allowlist() {
    let root = tempfile::tempdir().expect("a scratch folder");
    let ctx = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        Platform::Mac,
        EnginePaths {
            app_folder: root.path().to_path_buf(),
            user_data: root.path().to_path_buf(),
            tools_path: root.path().join("tools"),
            user_home: root.path().join("home"),
            temp: root.path().join("temp"),
        },
        Shutdown::new(),
    );
    let port = ProdRunTool::new(Arc::new(ctx));
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    for program in ["/usr/bin/pgrep", "/bin/sh", "/bin/rm", "/usr/bin/env"] {
        let run = rt.block_on(port.run(program, vec!["-x".to_string()], 1_000, None));
        assert!(run.refused, "{program} must be refused: {run:?}");
        assert_eq!(run.code, None);
        assert!(run.stderr.starts_with("tool not allowed: "), "{run:?}");
    }
    let bad_cancel = rt.block_on(port.run(
        "/bin/ps",
        Vec::new(),
        1_000,
        Some("not a valid id!".to_string()),
    ));
    assert!(bad_cancel.refused, "{bad_cancel:?}");
    // The clone core's own ids (`drm-runner-clone:<build>`) are not refused: their `:` and `.` read as `_`.
    let clone_id = rt.block_on(port.run(
        "/bin/ps",
        vec!["-p".to_string(), "1".to_string()],
        5_000,
        Some("drm-runner-clone:26.3.0.39832".to_string()),
    ));
    assert!(!clone_id.refused, "{clone_id:?}");
}

// ---------------------------------------------------------------------------------------------
// Single flight (STM-05): a Rust-only test over a scripted `cp` that waits on a gate
// ---------------------------------------------------------------------------------------------

/// A tool port that answers like [`ScriptedTools`] but holds each `cp` until the gate gives a permit, and counts the `cp`
/// runs it was asked for.
struct GatedTools {
    inner: ScriptedTools,
    gate: Arc<tokio::sync::Semaphore>,
    cp_runs: AtomicUsize,
}

impl GatedTools {
    fn for_step(home: &FakeHome, step: &Step) -> GatedTools {
        let inner = ScriptedTools::default();
        inner.expect(
            step.spawns()
                .iter()
                .map(|s| home.expand(s))
                .collect::<Vec<_>>(),
        );
        GatedTools {
            inner,
            gate: Arc::new(tokio::sync::Semaphore::new(0)),
            cp_runs: AtomicUsize::new(0),
        }
    }
}

impl RunToolPort for GatedTools {
    fn run(
        &self,
        tool: &str,
        args: Vec<String>,
        timeout_ms: u64,
        cancel_id: Option<String>,
    ) -> BoxFuture<ToolRun> {
        let answer = self.inner.run(tool, args, timeout_ms, cancel_id);
        if tool != "/bin/cp" {
            return answer;
        }
        self.cp_runs.fetch_add(1, Ordering::SeqCst);
        let gate = Arc::clone(&self.gate);
        Box::pin(async move {
            gate.acquire().await.expect("the gate stays open").forget();
            answer.await
        })
    }
}

/// The recorded case `id`, seeded into a fresh fake HOME, and its one step.
fn seeded(id: &str) -> (FakeHome, Step) {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let case = cases
        .into_iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("no recorded case {id}"));
    let home = FakeHome::new();
    seed_tree(&case, &home);
    let step = case.steps().remove(0);
    (home, step)
}

/// Lets the other tasks of the test's single-threaded runtime run until `done` holds (bounded).
async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("{what} never happened");
}

#[tokio::test]
async fn two_concurrent_builds_of_one_runner_share_one_cp_and_one_answer() {
    let (home, step) = seeded("clone--build-overlay-fresh");
    let input = home.expand(step.input());
    let (policy, runner) = runner_of_input(&input).expect("a recorded input");
    let runner = runner.expect("a runner input");
    let tools = GatedTools::for_step(&home, &step);
    let flights = RunnerFlights::new();
    let token = CancellationToken::new();
    let clock = || PINNED_NOW_MS;
    let suffix = || "AbC123".to_string();
    let mut ctx = CloneCtx::new(&tools, &flights, &token, &clock);
    ctx.partial_suffix = &suffix;

    let first = ensure_runner(&ctx, policy, &runner);
    let second = ensure_runner(&ctx, policy, &runner);
    let release = async {
        until("the clone's cp", || {
            tools.cp_runs.load(Ordering::SeqCst) == 1
        })
        .await;
        // The second call joined the first one's flight: no second cp is asked for however long it is given.
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert_eq!(tools.cp_runs.load(Ordering::SeqCst), 1);
        assert_eq!(flights.in_flight_keys().len(), 1);
        tools.gate.add_permits(2);
    };
    let (a, b, ()) = tokio::join!(first, second, release);

    assert_eq!(a, b, "both calls answer the same value");
    let CloneOutcome::Ready(ready) = a else {
        panic!("the shared build did not finish: {a:?}");
    };
    assert_eq!(
        ready.source,
        gamelib_steambridge::clone::verify::RunnerSource::Clone
    );
    assert_eq!(tools.cp_runs.load(Ordering::SeqCst), 1, "one cp for both");
    assert!(
        tools.inner.finish().is_empty(),
        "every recorded run was made"
    );
    assert!(flights.in_flight_keys().is_empty(), "the flight is over");
}

#[tokio::test]
async fn a_build_for_the_other_policy_runs_its_own_flight() {
    // One HOME holds both builds: the DRM seed holds the installed CrossOver the overlay build clones too, and both
    // recordings spell their paths with `<HOME>`.
    let (home, drm_step) = seeded("clone--build-drm-fresh");
    let (_, overlay_step) = seeded("clone--build-overlay-fresh");
    let drm_tools = GatedTools::for_step(&home, &drm_step);
    let overlay_tools = GatedTools::for_step(&home, &overlay_step);
    let drm_input = home.expand(drm_step.input());
    let overlay_input = home.expand(overlay_step.input());
    let (drm_policy, drm_runner) = runner_of_input(&drm_input).expect("a DRM input");
    let (overlay_policy, overlay_runner) =
        runner_of_input(&overlay_input).expect("an overlay input");
    let (drm_runner, overlay_runner) = (
        drm_runner.expect("a DRM runner input"),
        overlay_runner.expect("an overlay runner input"),
    );
    let flights = RunnerFlights::new();
    let token = CancellationToken::new();
    let clock = || PINNED_NOW_MS;
    let suffix = || "AbC123".to_string();
    let patch = |_: &[u8], _: &[u8], row: &NtdllPatchRow<'_>| {
        let bytes = b"patched ntdll bytes".to_vec();
        assert_eq!(row.patched_sha256, sha256_hex(&bytes));
        NtdllPatchResult::Patched {
            sha256: sha256_hex(&bytes),
            bytes,
        }
    };
    let mut drm_ctx = CloneCtx::new(&drm_tools, &flights, &token, &clock);
    drm_ctx.partial_suffix = &suffix;
    drm_ctx.apply_patch = &patch;
    let mut overlay_ctx = CloneCtx::new(&overlay_tools, &flights, &token, &clock);
    overlay_ctx.partial_suffix = &suffix;

    let first = ensure_runner(&drm_ctx, drm_policy, &drm_runner);
    let second = ensure_runner(&overlay_ctx, overlay_policy, &overlay_runner);
    let release = async {
        until("both clones' cp", || {
            drm_tools.cp_runs.load(Ordering::SeqCst) == 1
                && overlay_tools.cp_runs.load(Ordering::SeqCst) == 1
        })
        .await;
        assert_eq!(flights.in_flight_keys().len(), 2, "one flight each");
        drm_tools.gate.add_permits(1);
        overlay_tools.gate.add_permits(1);
    };
    let (a, b, ()) = tokio::join!(first, second, release);
    assert!(matches!(a, CloneOutcome::Ready(_)), "{a:?}");
    assert!(matches!(b, CloneOutcome::Ready(_)), "{b:?}");
    assert!(flights.in_flight_keys().is_empty());
}
