//! The `drm_component` family (97.1-07) replayed through `gamelib_steambridge::drm::component`: the `lsteamclient` component
//! installer (`ensure_for_app_folder`), held to the goldens `steamBridgeDrmComponent.oracle.test.ts` recorded from
//! `steamclientLayerInstall.ts` (record before port, 95 D-03). The replay runs the real Rust over a fake HOME with the two
//! effect seams answered from each step's recording: the archive's network ([`ComponentFetch`]) and the one `codesign` run
//! ([`RunToolPort`]).
//!
//! **What a recorded step is.**
//! - `ensure_component`: `input` is `{ appFolder, crossoverBuild, entry }` (`entry` is the synthetic catalogue entry the case
//!   injected, parsed as the catalogue's own shape, or `null` for a build the catalogue does not pin); `result` is
//!   `{ status: "ok", componentId, componentDir, crossoverBuild, files, source }` or `{ status: "error", step, cause }`.
//!   `rust` is the archive fetch (`component_fetch`, `[url, maxBytes]`); the replay's [`ScriptedFetch`] checks each call the
//!   Rust makes against the next recorded entry and answers it: an `archive` reply is the committed fixture
//!   (`tests/fixtures/component/<name>`, the bytes the recorder read too), a `reject` is the fixed word. `spawns` is the
//!   `codesign` run; the install's random `.partial-<mkdtemp>` directory is `.partial-<RANDOM>` in the recording and in the
//!   Rust's argv here, and a recorded `effect` of `append-so` appends a byte to the `.so` before the run answers, as the
//!   recorder's rig did. A call the recording does not hold, one that differs and a recorded one the Rust never made each fail
//!   the case. `tree` is the manifest of what is under the fake HOME's `Library`, and `files` the files created and removed
//!   since the step before;
//! - `edit_file`: `input` is `{ path, text }`; the replay writes `text` to the file, as the recorder did.
//!
//! Every step of every case must be an op this file knows, so a recorded step can never be skipped.
//!
//! **Deltas** ([`DELTAS`]): where the Rust answers differently from a recording on purpose, the case is named here with the
//! cause the Rust gives instead, and the replay holds the Rust to it. A delta is never a re-record. None today: the causes the
//! TypeScript recorded are the fixed phrases the Rust words the same.
//!
//! Unix only: the layout is POSIX text and the case that links the component root needs the unix API.
#![cfg(unix)]

mod common;

use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use common::tree::list_files;
use common::{load_family_in, report, Case, FakeHome, Step};
use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::clone::ports::{RunToolPort, ToolRun};
use gamelib_steambridge::drm::catalogue::SteamclientLayerEntry;
use gamelib_steambridge::drm::component::{
    ensure_for_app_folder, ComponentCtx, ComponentFetch, ComponentFlights, ComponentReady,
};
use gamelib_steambridge::drm::mode::DrmStepError;
use serde_json::{json, Value};
use sha1::{Digest as _, Sha1};

const FAMILY: &str = "drm_component";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const DRM_COMPONENT_FLOOR: usize = 25;

/// The cases the Rust answers differently from on purpose, each with the cause the Rust answers instead (none today).
const DELTAS: [(&str, &str); 0] = [];

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(common::GOLDEN_ROOT)
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/component")
}

fn delta_cause(case: &str) -> Option<&'static str> {
    DELTAS
        .iter()
        .find(|(id, _)| *id == case)
        .map(|(_, cause)| *cause)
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

// ---------------------------------------------------------------------------------------------
// The scripted fetch
// ---------------------------------------------------------------------------------------------

/// One recorded archive fetch.
#[derive(Debug, Clone)]
struct RecordedFetch {
    url: String,
    max_bytes: u64,
    reply: Value,
    reject: Option<String>,
}

/// A [`ComponentFetch`] that answers from one step's recorded `rust` list, in order, and notes every way the Rust departs
/// from it.
#[derive(Default)]
struct ScriptedFetch {
    queue: Mutex<VecDeque<RecordedFetch>>,
    problems: Mutex<Vec<String>>,
}

impl ScriptedFetch {
    fn expect(&self, step: &Step) {
        let entries = step
            .rust()
            .iter()
            .map(|entry| RecordedFetch {
                url: entry["args"][0].as_str().unwrap_or_default().to_string(),
                max_bytes: entry["args"][1].as_u64().unwrap_or_default(),
                reply: entry["reply"].clone(),
                reject: entry["reject"].as_str().map(str::to_string),
            })
            .collect();
        *self.queue.lock().expect("the queue") = entries;
    }

    fn note(&self, problem: String) {
        self.problems.lock().expect("the problems").push(problem);
    }

    /// What is left unmade and every problem noted, drained.
    fn finish(&self) -> Vec<String> {
        let mut problems = std::mem::take(&mut *self.problems.lock().expect("the problems"));
        let left = self.queue.lock().expect("the queue").len();
        if left > 0 {
            problems.push(format!("{left} recorded fetch(es) were never made"));
        }
        problems
    }
}

/// The fixed word a recording rejects with, as the port answers it (`&'static str`).
fn word_of(recorded: &str) -> &'static str {
    ["status", "network", "oversize", "timeout", "aborted"]
        .into_iter()
        .find(|known| *known == recorded)
        .unwrap_or_else(|| {
            panic!("the recording rejects with `{recorded}`, a word this replay does not know")
        })
}

impl ComponentFetch for ScriptedFetch {
    fn get(&self, url: &str, max_bytes: u64) -> BoxFuture<Result<Vec<u8>, &'static str>> {
        let next = self.queue.lock().expect("the queue").pop_front();
        let answer = match next {
            None => {
                self.note("the Rust made a fetch the recording does not hold".to_string());
                Err("network")
            }
            Some(recorded) if recorded.url != url || recorded.max_bytes != max_bytes => {
                self.note(format!(
                    "the Rust fetched {url} (cap {max_bytes}), the recording holds {} (cap {})",
                    recorded.url, recorded.max_bytes
                ));
                Err("network")
            }
            Some(recorded) => match recorded.reject.as_deref() {
                Some(word) => Err(word_of(word)),
                None => {
                    let name = recorded.reply["archive"].as_str().unwrap_or_default();
                    Ok(fs::read(fixtures_dir().join(name))
                        .unwrap_or_else(|e| panic!("fixture {name}: {e}")))
                }
            },
        };
        Box::pin(async move { answer })
    }
}

// ---------------------------------------------------------------------------------------------
// The scripted tool port
// ---------------------------------------------------------------------------------------------

/// A [`RunToolPort`] that answers from one step's recorded `spawns`, in order, and notes every way the Rust departs from them.
struct ScriptedTools {
    home: String,
    expected: Mutex<VecDeque<Value>>,
    problems: Mutex<Vec<String>>,
}

impl ScriptedTools {
    fn new(home: &FakeHome) -> ScriptedTools {
        ScriptedTools {
            home: home.text(),
            expected: Mutex::default(),
            problems: Mutex::default(),
        }
    }

    fn expect(&self, step: &Step) {
        *self.expected.lock().unwrap() = step.spawns().into();
    }

    fn note(&self, problem: String) {
        self.problems.lock().unwrap().push(problem);
    }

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
}

/// `text` as the recording spells it: the profile root is `<HOME>` and the install's random partial directory is
/// `.partial-<RANDOM>`.
fn recorded_spelling(text: &str, home: &str) -> String {
    let text = text.replace(home, "<HOME>");
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(at) = rest.find(".partial-") {
        let (head, tail) = rest.split_at(at + ".partial-".len());
        out.push_str(head);
        let name: usize = tail
            .bytes()
            .take_while(u8::is_ascii_alphanumeric)
            .count()
            .min(6);
        out.push_str("<RANDOM>");
        rest = &tail[name..];
    }
    out.push_str(rest);
    out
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
        let spelled: Vec<String> = argv
            .iter()
            .map(|a| recorded_spelling(a, &self.home))
            .collect();
        let answer = match self.expected.lock().unwrap().pop_front() {
            None => {
                self.note(format!("an unscripted tool run: {spelled:?}"));
                ToolRun {
                    refused: true,
                    ..ToolRun::default()
                }
            }
            Some(recorded) => {
                if recorded["argv"] != json!(spelled) {
                    self.note(format!(
                        "a tool run differs: the Rust ran {spelled:?}, the recording holds {}",
                        recorded["argv"]
                    ));
                }
                if recorded["timeoutMs"].as_u64() != Some(timeout_ms) {
                    self.note(format!(
                        "a tool run's timeout differs: the Rust used {timeout_ms}, the recording holds {}",
                        recorded["timeoutMs"]
                    ));
                }
                let reply = &recorded["reply"];
                if reply["effect"].as_str() == Some("append-so") {
                    if let Some(so) = argv.last() {
                        let mut file = fs::OpenOptions::new()
                            .append(true)
                            .open(so)
                            .unwrap_or_else(|e| panic!("open the .so to change it: {e}"));
                        std::io::Write::write_all(&mut file, b"X").expect("change the .so");
                    }
                }
                ToolRun {
                    code: reply["code"].as_i64().map(|c| c as i32),
                    stdout: reply["stdout"].as_str().unwrap_or_default().to_string(),
                    stderr: reply["stderr"].as_str().unwrap_or_default().to_string(),
                    timed_out: reply["timedOut"].as_bool().unwrap_or(false),
                    aborted: reply["aborted"].as_bool().unwrap_or(false),
                    refused: false,
                }
            }
        };
        Box::pin(async move { answer })
    }
}

// ---------------------------------------------------------------------------------------------
// The tree
// ---------------------------------------------------------------------------------------------

/// The manifest of what is under the fake HOME's `Library`, as the oracle's `bottlesManifest` lists it.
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
    rows.retain(|(rel, _)| rel == "Library" || rel.starts_with("Library/"));
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    Value::Array(rows.into_iter().map(|(_, row)| row).collect())
}

fn files_diff(before: &BTreeSet<String>, after: &BTreeSet<String>) -> (Vec<String>, Vec<String>) {
    (
        after.difference(before).cloned().collect(),
        before.difference(after).cloned().collect(),
    )
}

fn string_list(v: &[Value]) -> Vec<String> {
    v.iter()
        .filter_map(|s| s.as_str().map(str::to_string))
        .collect()
}

/// Builds the case's tree beyond its seed files: the directories and links the recorder's `seedCloneTree` made.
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
}

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

/// The Rust's answer to one `ensure_component` step, in the recorder's shape, with `<HOME>` for the profile.
fn answer_json(home: &FakeHome, answer: &Result<ComponentReady, DrmStepError>) -> Value {
    match answer {
        Ok(ready) => home.normalise(&json!({
            "status": "ok",
            "componentId": ready.id,
            "componentDir": ready.dir,
            "crossoverBuild": ready.crossover_build,
            "files": {
                "lsteamclientDll": ready.files.lsteamclient_dll,
                "lsteamclientSo": ready.files.lsteamclient_so,
                "detourPayload": ready.files.detour_payload,
                "helperExe": ready.files.helper_exe,
                "licence": ready.files.licence,
                "notice": ready.files.notice,
            },
            "source": ready.source.as_str(),
        })),
        Err(error) => json!({
            "status": "error",
            "step": error.step.as_str(),
            "cause": error.cause,
        }),
    }
}

/// One case's differences from its recording (none when it replays), and its step count.
fn replay_case(case: &Case) -> Result<usize, Vec<String>> {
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
    let fetch = ScriptedFetch::default();
    let tools = ScriptedTools::new(&home);
    let flights = ComponentFlights::new();
    let shutdown = Shutdown::new();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let mut baseline = list_files(home.path());
    for (index, step) in steps.iter().enumerate() {
        let here = format!("{} step {index} ({})", case.id, step.op());
        match step.op() {
            "ensure_component" => {
                fetch.expect(step);
                tools.expect(step);
                let input = step.input();
                let app_folder = PathBuf::from(
                    home.expand_text(input["appFolder"].as_str().unwrap_or_default()),
                );
                let build = input["crossoverBuild"].as_str().unwrap_or_default();
                let entry: Option<SteamclientLayerEntry> = if input["entry"].is_null() {
                    None
                } else {
                    Some(
                        serde_json::from_value(input["entry"].clone())
                            .expect("the recorded entry is the catalogue's own shape"),
                    )
                };
                let lookup = |_: &str| entry.clone();
                let mut ctx = ComponentCtx::new(&fetch, &tools, &flights, &shutdown);
                ctx.lookup = &lookup;
                let answer = rt.block_on(ensure_for_app_folder(&ctx, build, &app_folder));
                let found = answer_json(&home, &answer);
                let mut expected = step.result().clone();
                if let Some(cause) = delta_cause(&case.id) {
                    expected["cause"] = json!(cause);
                }
                problems.extend(differs(&here, "the answer", &found, &expected));
                problems.extend(fetch.finish().into_iter().map(|p| format!("{here}: {p}")));
                problems.extend(tools.finish().into_iter().map(|p| format!("{here}: {p}")));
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
            other => problems.push(format!("{here}: no replay for the op `{other}`")),
        }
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
    if problems.is_empty() {
        Ok(steps.len())
    } else {
        Err(problems)
    }
}

#[test]
fn the_drm_component_goldens_replay_through_the_rust_component_installer() {
    let (cases, manifest) =
        load_family_in(&golden_root(), FAMILY).expect("the drm_component family loads");
    assert!(
        cases.len() >= DRM_COMPONENT_FLOOR && manifest.floor >= DRM_COMPONENT_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {DRM_COMPONENT_FLOOR}",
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
        .find(|c| c.id == "drm_component--fresh-install")
        .expect("the recorded fresh install case");
    case.value["steps"][0]["result"]["source"] = json!("cache");
    let problems = replay_case(&case).expect_err("a tampered recording must fail the replay");
    assert!(
        problems.iter().all(|m| m.contains(&case.id)),
        "{problems:?}"
    );
}

/// A recorded fetch the Rust makes differently, and a recorded tool run it never makes, each fail the replay too.
#[test]
fn a_tampered_fetch_or_tool_run_fails_the_replay() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let case = cases
        .into_iter()
        .find(|c| c.id == "drm_component--fresh-install")
        .expect("the recorded fresh install case");
    let mut url = case.clone();
    url.value["steps"][0]["rust"][0]["args"][0] = json!("https://evil.example/component.tar.gz");
    let problems = replay_case(&url).expect_err("a tampered fetch must fail the replay");
    assert!(
        problems.iter().any(|m| m.contains("evil.example")),
        "{problems:?}"
    );
    let mut tool = case;
    tool.value["steps"][0]["spawns"][0]["argv"][1] = json!("--sign");
    let problems = replay_case(&tool).expect_err("a tampered tool run must fail the replay");
    assert!(
        problems.iter().any(|m| m.contains("--sign")),
        "{problems:?}"
    );
}
