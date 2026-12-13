//! The replay the `drm_stage` and `drm_restore` goldens (97.1-08) share: one fake HOME per case, the case's tree rebuilt from
//! its seed, the stage's and the restore's three effect ports answered from each step's recording, and the Rust held to the
//! recorded answer, the recorded tree and the recorded file changes.
//!
//! **What a recorded step is.**
//! - `stage_drm_bottle`: `input` is `{ appId, bottleName, exePath, installRoot, installdir, valveClientDir, componentDir,
//!   extraExeDirs, stageLogDir, aborted, regTimeoutMs }`; `result` is `{ status: "ok", .. }` or `{ status: "error", step,
//!   cause }`. `spawns` are the `reg add` calls ([`ScriptedReg`]); `rust` holds the process listing, the end of the stage's
//!   session ([`ScriptedProcs`]) and the depot select of a missing original ([`ScriptedDepot`]);
//! - `restore_drm_originals`: `input` is `{ appId, exePath, installRoot, installdir, defaultSteamPath }`; `result` is `{
//!   ok: true, restored }` or `{ ok: false, cause }`;
//! - `remove_tcp_bridge_artifacts`: `input` is `{ appId, exePath, installRoot, runtimeDllPaths, extraExeDirs }`; `result` is
//!   `{ ok: true, removed, foreignSteamClientLeft }` or `{ ok: false, cause }`;
//! - `edit_file`: `input` is `{ path, text }`; the replay writes `text` to the file, as the recorder did.
//!
//! A call a port gets that the recording does not hold, one that differs and a recorded one the Rust never made each fail the
//! case. Every step of every case must be an op this file knows, so a recorded step can never be skipped.
//!
//! The tree is the manifest of everything under the fake HOME, as the oracle's `bottlesManifest` lists it.
#![cfg(unix)]

use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::drm::mode::DrmStepError;
use gamelib_steambridge::drm::ports::{
    BottleProcPort, BottleTarget, DepotSelectPort, RegAddOutcome, WineRegPort,
};
use gamelib_steambridge::drm::restore::{
    remove_tcp_bridge_artifacts, restore_drm_originals, WalkCtx,
};
use gamelib_steambridge::drm::stage::{stage_drm_bottle, StageCtx, StageInput};
use gamelib_steaminstall::bridge_facts::bottle_dir;
use gamelib_steaminstall::bridge_ops::SelectFilesArgs;
use serde_json::{json, Value};
use sha1::{Digest as _, Sha1};
use tokio_util::sync::CancellationToken;

use super::tree::list_files;
use super::{Case, FakeHome, Step, BASE_MS};

/// One difference, worded for the case's report, or none when the two values are equal.
pub fn differs(here: &str, what: &str, found: &Value, recorded: &Value) -> Vec<String> {
    if found == recorded {
        Vec::new()
    } else {
        vec![format!(
            "{here}: {what}: the Rust answers {found}, the recording holds {recorded}"
        )]
    }
}

pub fn string_list(v: &[Value]) -> Vec<String> {
    v.iter()
        .filter_map(|s| s.as_str().map(str::to_string))
        .collect()
}

fn files_diff(before: &BTreeSet<String>, after: &BTreeSet<String>) -> (Vec<String>, Vec<String>) {
    (
        after.difference(before).cloned().collect(),
        before.difference(after).cloned().collect(),
    )
}

/// `text` as hex bytes.
fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).expect("a hex byte"))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// The tree
// ---------------------------------------------------------------------------------------------

/// The manifest of everything under the fake HOME, as the oracle's `bottlesManifest` lists it: directories, files with size
/// and sha1, and links with their target, sorted by path.
pub fn manifest_of(home: &Path) -> Value {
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
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    Value::Array(rows.into_iter().map(|(_, row)| row).collect())
}

/// Builds the case's tree beyond its seed files: the directories, links and binary files the recorder's seed made.
fn seed_tree(case: &Case, home: &FakeHome) {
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
    for (rel, target) in config["links"].as_object().into_iter().flatten() {
        let link = at(rel);
        fs::create_dir_all(link.parent().expect("a link has a parent")).expect("seed a link dir");
        symlink(
            home.expand_text(target.as_str().expect("a link target")),
            link,
        )
        .expect("seed a link");
    }
    for (rel, hex) in config["binary"].as_object().into_iter().flatten() {
        let file = at(rel);
        fs::create_dir_all(file.parent().expect("a file has a parent")).expect("seed a file dir");
        fs::write(file, unhex(hex.as_str().expect("hex bytes"))).expect("seed a binary file");
    }
}

// ---------------------------------------------------------------------------------------------
// The scripted ports
// ---------------------------------------------------------------------------------------------

/// The shared bookkeeping of a scripted port: the recorded calls still to come, and every way the Rust departed from them.
#[derive(Default)]
struct Script {
    expected: Mutex<VecDeque<Value>>,
    problems: Mutex<Vec<String>>,
}

impl Script {
    fn expect(&self, entries: Vec<Value>) {
        *self.expected.lock().unwrap() = entries.into();
    }

    fn take(&self) -> Option<Value> {
        self.expected.lock().unwrap().pop_front()
    }

    fn note(&self, problem: String) {
        self.problems.lock().unwrap().push(problem);
    }

    /// What is left unmade and every problem noted, drained.
    fn finish(&self, what: &str) -> Vec<String> {
        let mut problems = std::mem::take(&mut *self.problems.lock().unwrap());
        for left in self.expected.lock().unwrap().drain(..) {
            problems.push(format!("a recorded {what} the Rust never made: {left}"));
        }
        problems
    }
}

/// A [`WineRegPort`] that answers from one step's recorded `spawns`, in order.
pub struct ScriptedReg {
    script: Script,
}

impl ScriptedReg {
    pub fn new() -> ScriptedReg {
        ScriptedReg {
            script: Script::default(),
        }
    }

    pub fn expect(&self, step: &Step) {
        self.script.expect(step.spawns());
    }

    pub fn finish(&self) -> Vec<String> {
        self.script.finish("reg add")
    }
}

impl Default for ScriptedReg {
    fn default() -> Self {
        ScriptedReg::new()
    }
}

impl WineRegPort for ScriptedReg {
    fn reg_add(
        &self,
        target: BottleTarget,
        argv: Vec<String>,
        timeout_ms: u64,
    ) -> BoxFuture<RegAddOutcome> {
        let own = format!("GameLibSteamBridge-{}", target.app_id);
        if target.bottle_name != own {
            self.script.note(format!(
                "a reg add for the bottle {} of app {}, not its own",
                target.bottle_name, target.app_id
            ));
        }
        let answer = match self.script.take() {
            None => {
                self.script.note(format!("an unscripted reg add: {argv:?}"));
                RegAddOutcome::Done {
                    code: None,
                    stderr: String::new(),
                    output: String::new(),
                }
            }
            Some(recorded) => {
                if recorded["argv"] != json!(argv) {
                    self.script.note(format!(
                        "a reg add differs: the Rust ran {argv:?}, the recording holds {}",
                        recorded["argv"]
                    ));
                }
                if recorded["timeoutMs"].as_u64() != Some(timeout_ms) {
                    self.script.note(format!(
                        "a reg add's bound differs: the Rust used {timeout_ms}, the recording holds {}",
                        recorded["timeoutMs"]
                    ));
                }
                let reply = &recorded["reply"];
                if reply["timedOut"].as_bool() == Some(true) {
                    RegAddOutcome::TimedOut
                } else {
                    RegAddOutcome::Done {
                        code: reply["code"].as_i64().map(|c| c as i32),
                        stderr: reply["stderr"].as_str().unwrap_or_default().to_string(),
                        output: String::new(),
                    }
                }
            }
        };
        Box::pin(async move { answer })
    }
}

/// A [`BottleProcPort`] that answers from one step's recorded `rust` entries of the two stage channels, in order.
pub struct ScriptedProcs {
    home: String,
    script: Script,
}

impl ScriptedProcs {
    pub fn new(home: &FakeHome) -> ScriptedProcs {
        ScriptedProcs {
            home: home.text(),
            script: Script::default(),
        }
    }

    /// `path` in the recording's spelling (`<HOME>` for the profile).
    fn spelled(&self, path: &Path) -> String {
        path.to_string_lossy().replace(&self.home, "<HOME>")
    }

    pub fn expect(&self, step: &Step) {
        self.script.expect(
            step.rust()
                .into_iter()
                .filter(|e| {
                    matches!(
                        e["channel"].as_str(),
                        Some("stage_list_bottle_processes" | "stage_end_session")
                    )
                })
                .collect(),
        );
    }

    pub fn finish(&self) -> Vec<String> {
        self.script.finish("bottle process call")
    }
}

impl BottleProcPort for ScriptedProcs {
    fn list_bottle_processes(&self, bottle_dir: PathBuf) -> BoxFuture<Vec<String>> {
        let answer = match self.script.take() {
            Some(recorded) if recorded["channel"] == "stage_list_bottle_processes" => {
                if recorded["args"][0].as_str() != Some(&self.spelled(&bottle_dir)) {
                    self.script.note(format!(
                        "the process listing named a bottle that differs: {} against {}",
                        bottle_dir.display(),
                        recorded["args"][0]
                    ));
                }
                string_list(recorded["reply"].as_array().map_or(&[], Vec::as_slice))
            }
            other => {
                self.script.note(format!(
                    "the Rust listed the bottle's processes, the recording holds {other:?}"
                ));
                Vec::new()
            }
        };
        Box::pin(async move { answer })
    }

    fn end_stage_session(&self, target: BottleTarget) -> BoxFuture<()> {
        match self.script.take() {
            Some(recorded) if recorded["channel"] == "stage_end_session" => {
                let args = &recorded["args"][0];
                let same = args["appId"].as_str() == Some(&target.app_id)
                    && args["bottleName"].as_str() == Some(&target.bottle_name)
                    && args["bottleDir"].as_str() == Some(&self.spelled(&target.bottle_dir));
                if !same {
                    self.script.note(format!(
                        "the stage's session end named {} / {}, the recording holds {args}",
                        target.app_id, target.bottle_name
                    ));
                }
            }
            other => self.script.note(format!(
                "the Rust ended the stage's session, the recording holds {other:?}"
            )),
        }
        Box::pin(async {})
    }
}

/// A [`DepotSelectPort`] that answers from one step's recorded `steaminstall_select_files` entries, in order. A recorded
/// reply may carry an `effect: { writes: [{ path, text }] }`, files the recorder's scripted download put under the staged
/// install (`<targetSteamappsDir>/common/<installdir>/<path>`); the replay writes the same before it answers.
pub struct ScriptedDepot {
    home: String,
    script: Script,
}

impl ScriptedDepot {
    pub fn new(home: &FakeHome) -> ScriptedDepot {
        ScriptedDepot {
            home: home.text(),
            script: Script::default(),
        }
    }

    pub fn expect(&self, step: &Step) {
        self.script.expect(
            step.rust()
                .into_iter()
                .filter(|e| e["channel"] == "steaminstall_select_files")
                .collect(),
        );
    }

    pub fn finish(&self) -> Vec<String> {
        self.script.finish("depot select")
    }
}

impl DepotSelectPort for ScriptedDepot {
    fn select_files(&self, args: SelectFilesArgs, cancel: CancellationToken) -> BoxFuture<Value> {
        let spelled = |p: &str| p.replace(&self.home, "<HOME>");
        let target = spelled(&args.opts.target_steamapps_dir.to_string_lossy());
        let answer = match self.script.take() {
            None => {
                self.script
                    .note(format!("an unscripted depot select for {}", args.app_id));
                json!({ "status": "error", "files": [], "error": "unscripted" })
            }
            Some(recorded) => {
                let want = &recorded["args"][0];
                let found = json!({
                    "appId": args.app_id,
                    "os": args.opts.os,
                    "targetSteamappsDir": target,
                    "installdir": args.opts.installdir,
                    "defaultSteamPath": args.opts.default_steam_path,
                    "selectPaths": args.select_paths,
                });
                let recorded_args = json!({
                    "appId": want["appId"],
                    "os": want["opts"]["os"],
                    "targetSteamappsDir": want["opts"]["targetSteamappsDir"],
                    "installdir": want["opts"]["installdir"],
                    "defaultSteamPath": want["opts"]["defaultSteamPath"].as_str(),
                    "selectPaths": want["selectPaths"],
                });
                if found != recorded_args {
                    self.script.note(format!(
                        "the depot select differs: the Rust asked {found}, the recording holds {recorded_args}"
                    ));
                }
                if cancel.is_cancelled() {
                    self.script
                        .note("the depot select was asked with a cancelled token".to_string());
                }
                if let Some(reject) = recorded["reject"].as_str() {
                    json!({ "status": "error", "files": [], "error": reject })
                } else {
                    let reply = recorded["reply"].clone();
                    let root = args.opts.target_steamapps_dir.join("common");
                    let root = root.join(&args.opts.installdir);
                    for write in reply["effect"]["writes"].as_array().into_iter().flatten() {
                        let file = write["path"]
                            .as_str()
                            .unwrap_or_default()
                            .split('/')
                            .fold(root.clone(), |p, s| p.join(s));
                        // `..` in a depot path is resolved as the recorder's `join` did, so a path that climbs out of
                        // the install folder lands where the recording's did.
                        let file = gamelib_steambridge::walk::lexical_resolve(&file);
                        fs::create_dir_all(file.parent().expect("a staged file has a parent"))
                            .expect("create a staged folder");
                        fs::write(file, write["text"].as_str().unwrap_or_default())
                            .expect("write a staged file");
                    }
                    reply
                }
            }
        };
        Box::pin(async move { answer })
    }
}

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

/// The cases the Rust answers differently from on purpose, each with the cause the Rust answers instead (the recorded
/// `result.cause` of an error answer, or the step is skipped when the Rust answers with a different status).
pub type Deltas = [(&'static str, &'static str)];

/// The stage cases whose recorded cause carried wine's stderr (`... failed code=1 stderr=boom`), each with the bare cause
/// the Rust answers instead: `reg add {name} failed code={n}` (WR-04, T-97.1-49, 97.1-13). Wine prints bottle and prefix
/// paths on stderr, and the cause is logged at warn twice and emitted as the `[bridge-notice]` cause token, so the stderr
/// goes to the private stage wine log only. A delta is never a re-record: no fixture holds these causes.
///
/// The stage golden and the log-hygiene test replay the recorded cases through this one table, so they hold the Rust to
/// the same answer.
pub const STAGE_CASE_DELTAS: [(&str, &str); 3] = [
    (
        "drm_stage--a-failing-reg-add-is-a-bottle-stage-error",
        "reg add SteamClientDll64 failed code=1",
    ),
    // Its 200-character stderr never appears in the cause now, which makes the case a regression pin.
    (
        "drm_stage--a-failing-reg-add-reports-only-the-first-hundred-and-twenty-characters",
        "reg add SteamClientDll64 failed code=5",
    ),
    (
        "drm_stage--a-failing-second-value-is-not-retried-and-ends-no-session",
        "reg add Universe failed code=1",
    ),
];

fn delta_cause(deltas: &Deltas, case: &str) -> Option<&'static str> {
    deltas
        .iter()
        .find(|(id, _)| *id == case)
        .map(|(_, cause)| *cause)
}

fn path_of(home: &FakeHome, text: &Value) -> PathBuf {
    PathBuf::from(home.expand_text(text.as_str().unwrap_or_default()))
}

fn paths_of(home: &FakeHome, list: &Value) -> Vec<PathBuf> {
    list.as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|p| path_of(home, p))
        .collect()
}

/// The Rust's answer to a stage step, in the recorder's shape, with `<HOME>` for the profile.
fn stage_answer_json(
    home: &FakeHome,
    answer: &Result<gamelib_steambridge::drm::stage::StageOk, DrmStepError>,
) -> Value {
    match answer {
        Ok(ok) => home.normalise(&ok.to_json()),
        Err(error) => json!({
            "status": "error",
            "step": error.step.as_str(),
            "cause": error.cause,
        }),
    }
}

/// The Rust's answer to a restore or a cleanup step, in the recorder's shape.
fn ok_cause_json(answer: Result<Value, String>) -> Value {
    match answer {
        Ok(mut fields) => {
            fields["ok"] = json!(true);
            fields
        }
        Err(cause) => json!({ "ok": false, "cause": cause }),
    }
}

/// One case's differences from its recording (none when it replays), and its step count.
pub fn replay_case(case: &Case, deltas: &Deltas) -> Result<usize, Vec<String>> {
    let steps = case.steps();
    let mut problems = Vec::new();
    if steps.is_empty() {
        problems.push(format!("{}: the case records no step", case.id));
    }
    let home = FakeHome::for_case(case);
    // The oracle's profile starts with the app's own folder (`<HOME>/Library/Application Support/GameLib`).
    fs::create_dir_all(home.path().join("Library/Application Support/GameLib"))
        .expect("create the app folder");
    seed_tree(case, &home);
    let reg = ScriptedReg::new();
    let procs = ScriptedProcs::new(&home);
    let depot = ScriptedDepot::new(&home);
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let mut baseline = list_files(home.path());
    for (index, step) in steps.iter().enumerate() {
        let here = format!("{} step {index} ({})", case.id, step.op());
        let mut compare_effects = true;
        match step.op() {
            "stage_drm_bottle" => {
                reg.expect(step);
                procs.expect(step);
                depot.expect(step);
                let input = step.input();
                let app_id = input["appId"].as_str().unwrap_or_default().to_string();
                let bottle_name = input["bottleName"].as_str().unwrap_or_default().to_string();
                let stage_input = StageInput {
                    app_id: app_id.clone(),
                    bottle_dir: bottle_dir(home.path(), &bottle_name),
                    bottle_name,
                    settings: json!({ "wineVersion": { "name": "clone" } }),
                    runner_bin_dir: None,
                    exe_path: path_of(&home, &input["exePath"]),
                    install_root: path_of(&home, &input["installRoot"]),
                    installdir: input["installdir"].as_str().unwrap_or_default().to_string(),
                    valve_client_dir: path_of(&home, &input["valveClientDir"]),
                    component_dir: path_of(&home, &input["componentDir"]),
                    extra_exe_dirs: paths_of(&home, &input["extraExeDirs"]),
                    stage_log_dir: input["stageLogDir"]
                        .as_str()
                        .map(|p| PathBuf::from(home.expand_text(p))),
                    default_steam_path: None,
                };
                let cancel = CancellationToken::new();
                if input["aborted"].as_bool() == Some(true) {
                    cancel.cancel();
                }
                let shutdown = Shutdown::new();
                let now = BASE_MS + step.at_ms();
                let clock = move || now;
                let mut ctx = StageCtx::new(&reg, &procs, &depot, &cancel, &shutdown, &clock);
                ctx.reg_timeout_ms = input["regTimeoutMs"].as_u64().unwrap_or(ctx.reg_timeout_ms);
                let answer = rt.block_on(stage_drm_bottle(&ctx, &stage_input));
                let found = stage_answer_json(&home, &answer);
                let mut expected = step.result().clone();
                if let Some(cause) = delta_cause(deltas, &case.id) {
                    expected["cause"] = json!(cause);
                }
                problems.extend(differs(&here, "the answer", &found, &expected));
                for list in [reg.finish(), procs.finish(), depot.finish()] {
                    problems.extend(list.into_iter().map(|p| format!("{here}: {p}")));
                }
            }
            "restore_drm_originals" | "remove_tcp_bridge_artifacts" => {
                depot.expect(step);
                let input = step.input();
                let app_id = input["appId"].as_str().unwrap_or_default().to_string();
                let exe = path_of(&home, &input["exePath"]);
                let root = path_of(&home, &input["installRoot"]);
                let installdir = input["installdir"].as_str().unwrap_or_default().to_string();
                let bottle = bottle_dir(home.path(), &format!("GameLibSteamBridge-{app_id}"));
                let cancel = CancellationToken::new();
                let walk = WalkCtx {
                    app_id: &app_id,
                    bottle_dir: &bottle,
                    exe_path: &exe,
                    install_root: &root,
                    installdir: &installdir,
                    default_steam_path: input["defaultSteamPath"].as_str(),
                    depot: &depot,
                    cancel: &cancel,
                };
                let found = if step.op() == "restore_drm_originals" {
                    ok_cause_json(
                        rt.block_on(restore_drm_originals(&walk))
                            .map(|restored| json!({ "restored": restored })),
                    )
                } else {
                    let dlls = paths_of(&home, &input["runtimeDllPaths"]);
                    let extra = paths_of(&home, &input["extraExeDirs"]);
                    ok_cause_json(remove_tcp_bridge_artifacts(&walk, &dlls, &extra).map(
                        |cleaned| {
                            json!({
                                "removed": cleaned.removed,
                                "foreignSteamClientLeft": cleaned.foreign_steam_client_left,
                            })
                        },
                    ))
                };
                problems.extend(differs(&here, "the answer", &found, step.result()));
                problems.extend(depot.finish().into_iter().map(|p| format!("{here}: {p}")));
            }
            "edit_file" => {
                let input = step.input();
                let rel = input["path"]
                    .as_str()
                    .and_then(|p| p.strip_prefix("<HOME>/"))
                    .unwrap_or_default();
                let text = input["text"].as_str().unwrap_or_default();
                fs::write(home.path().join(rel), text).expect("write the edited file");
            }
            other => {
                problems.push(format!("{here}: no replay for the op `{other}`"));
                compare_effects = false;
            }
        }
        if compare_effects {
            if let Some(want) = step.tree() {
                problems.extend(differs(
                    &here,
                    "the tree",
                    &home.normalise(&manifest_of(home.path())),
                    want,
                ));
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
    }
    if problems.is_empty() {
        Ok(steps.len())
    } else {
        Err(problems)
    }
}
