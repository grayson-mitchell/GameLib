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
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use common::{load_family_in, report, Case, FakeHome, Step};
use gamelib_core::clock::SystemClock;
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_engine::engines::NonCrossoverEngine;
use gamelib_steambridge::clone::detect::{
    detect_crossover_with, read_crossover_bundle_version, BundleVersion, CrossoverAllowed,
    DetectInput, DetectRefusal,
};
use gamelib_steambridge::clone::fs::{is_path_in_use, remove_inside, safe_remove};
use gamelib_steambridge::clone::patch_table::{find_ntdll_patch_row, NTDLL_PATCH_ROWS};
use gamelib_steambridge::clone::ports::{ProdRunTool, RunToolPort, ToolRun};
use gamelib_steambridge::clone::runner_settings::{
    drm_runner_entry, drm_runner_wine_installation, is_valid_drm_runner, DrmBridgeRunner,
};
use gamelib_steambridge::clone::sign::{dump_loader_entitlements, scrub_clone_xattrs, Signer};
use gamelib_steambridge::clone::verify::{
    verify_runner, DrmExpect, OverlayExpect, RunnerReady, VerifyExpect,
};
use gamelib_steambridge::clone::{is_crossover_build, Policy, SignMode, RUNNER_TIMEOUTS};
use gamelib_steambridge::head::ports::SettingsSource;
use gamelib_steambridge::head::settings::RunnerKind;
use gamelib_store::host::StoreHost;
use serde_json::{json, Map, Value};

const FAMILY: &str = "clone";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const CLONE_FLOOR: usize = 211;

/// The cases the Rust answers differently from on purpose, each with the cause the Rust gives instead of the recorded one
/// (see `deltas.json`). A recorded cause that carries Node's own error text, and so a path, is a fixed word here (T-28-04).
const DELTAS: [(&str, &str); 1] = [(
    "clone--resign-the-stock-copy-already-exists",
    "cannot copy the stock loader",
)];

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
                tool_run_of(&recorded["reply"])
            }
        };
        Box::pin(async move { answer })
    }
}

// ---------------------------------------------------------------------------------------------
// The fake HOME
// ---------------------------------------------------------------------------------------------

/// Builds the case's tree: its seed files, then directories, modes, links and mtimes.
fn seed_tree(case: &Case, home: &FakeHome) {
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

impl Replay<'_> {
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
    ] {
        assert!(ops.contains(op), "no case records the op `{op}`");
    }
    assert_eq!(ops.len(), 12, "{ops:?}");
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
}
