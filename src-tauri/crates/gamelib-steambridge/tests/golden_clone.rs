//! The `clone` family (97.1-04) replayed through `gamelib_steambridge::clone`: the CrossOver detection and, from the second
//! task, the runner verification, the entitlement dump and signer, the safe remove and in-use helpers and the DRM runner's
//! settings, held to the goldens `steamBridgeClone.oracle.test.ts` recorded from `runnerCrossover.ts`, `runnerVerify.ts`,
//! `runnerEntitlements.ts`, `overlayRunnerClone.ts` and `bridgeBottle.ts`.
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
//! Every step of every case must be an op this file knows: an op it does not know fails the replay, so a recorded step can
//! never be skipped.
//!
//! **Deltas** (`clone/deltas.json`, [`DELTAS`]): where the Rust answers differently from a recording on purpose, the case
//! is named here and in the file with its reason. A delta is never a re-record.
//!
//! Unix only: the trees hold symlinks, modes and mtimes, and the clone is a macOS feature.
#![cfg(unix)]

mod common;

use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, UNIX_EPOCH};

use common::{load_family_in, report, Case, FakeHome, Step};
use gamelib_core::process::BoxFuture;
use gamelib_steambridge::clone::detect::{detect_crossover_with, CrossoverAllowed, DetectInput};
use gamelib_steambridge::clone::patch_table::{find_ntdll_patch_row, NTDLL_PATCH_ROWS};
use gamelib_steambridge::clone::ports::{RunToolPort, ToolRun};
use gamelib_steambridge::clone::Policy;
use serde_json::{json, Value};

const FAMILY: &str = "clone";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const CLONE_FLOOR: usize = 1;

/// The cases the Rust answers differently from on purpose, each with the reason (see `deltas.json`). None yet.
const DELTAS: [(&str, &str); 0] = [];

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
/// them.
#[derive(Default)]
struct ScriptedTools {
    expected: Mutex<VecDeque<Value>>,
    problems: Mutex<Vec<String>>,
}

impl ScriptedTools {
    /// Loads the next step's recorded tool runs (`<HOME>` already expanded).
    fn expect(&self, spawns: Vec<Value>) {
        *self.expected.lock().unwrap() = spawns.into();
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

fn string_list(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|l| {
            l.iter()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// The ops
// ---------------------------------------------------------------------------------------------

/// The `detect_crossover` answer as the recorder shaped it.
fn detect_json(
    answer: &Result<CrossoverAllowed, gamelib_steambridge::clone::detect::DetectRefusal>,
) -> Value {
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

/// Everything one step needs from its case.
struct Replay<'a> {
    case: &'a Case,
    home: &'a FakeHome,
    tools: &'a ScriptedTools,
    rt: &'a tokio::runtime::Runtime,
}

impl Replay<'_> {
    /// The answer of one step, in the recording's spelling (`<HOME>`), or the reason it cannot be asked.
    fn answer(&self, step: &Step) -> Result<Value, String> {
        let input = self.home.expand(step.input());
        match step.op() {
            "detect_crossover" => {
                let policy = policy_of(text(&input, "policy")?)?;
                let bin_dir = input["binDir"].as_str();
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
                    self.tools,
                    policy,
                    DetectInput {
                        bin_dir,
                        app_folder: app_folder.as_deref(),
                        is_mac: text(&input, "platform")? == "darwin",
                    },
                    &find_row,
                ));
                Ok(self.home.normalise(&detect_json(&answer)))
            }
            other => Err(format!("op `{other}` is not one this replay knows")),
        }
    }
}

fn delta_names(case: &str) -> bool {
    DELTAS.iter().any(|(id, _)| *id == case)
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
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let replay = Replay {
        case,
        home: &home,
        tools: &tools,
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
                if !delta_names(&case.id) {
                    problems.extend(differs(&here, "the answer", &found, step.result()));
                }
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
            &json!(string_list(&json!(step.files_created()))),
        ));
        problems.extend(differs(
            &here,
            "the files removed",
            &json!(removed),
            &json!(string_list(&json!(step.files_removed()))),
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

/// `deltas.json` (absent when there is none) names exactly the cases [`DELTAS`] answers differently.
#[test]
fn deltas_json_names_exactly_the_documented_deltas() {
    let path = golden_root().join(FAMILY).join("deltas.json");
    let named: BTreeSet<String> = match fs::read_to_string(&path) {
        Ok(text) => {
            let v: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
            let map = v.as_object().expect("deltas.json is an object");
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
