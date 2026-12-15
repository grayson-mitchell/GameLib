//! The `drm_valve` family (97.1-06) replayed through `gamelib_steambridge::drm::valve_client`: the genuine Valve client fetch
//! (`ensure_valve_client`), held to the goldens `steamBridgeDrmValve.oracle.test.ts` recorded from `valveClient.ts` (record
//! before port, 95 D-03). The replay runs the real Rust over a fake HOME with the one effect seam, the network
//! ([`ValveNet`]), answered from each step's recording; the zip is read in process, the manifest is parsed by the real
//! `gamelib_steamfiles::readers::parse_valve_manifest`.
//!
//! **What a recorded step is.**
//! - `ensure_valve_client`: `input` is `{ appFolder }` (with `<HOME>`); `result` is `{ status: "ok", clientDir,
//!   manifestVersion, dlls, source }` or `{ status: "error", step, cause }`. `rust` is the network in order. The replay's
//!   [`ScriptedNet`] checks each call the Rust makes against the next recorded entry (channel, URL, byte cap) and answers
//!   it: a `valve_net_get` answers the recorded manifest text (then `padBytes` spaces), a `valve_net_download` writes the
//!   recorded package fixture (from `tests/fixtures/valve/`, without its last `truncate` bytes) to the destination the Rust
//!   names, and a recorded `reject` is the fixed [`NetCode`] word. A call the recording does not hold, or a recorded call
//!   the Rust never made, fails the case. `tree` is the manifest of what is under the fake HOME's `Library`, and `files`
//!   the files created and removed since the step before;
//! - `edit_file`: `input` is `{ path, text }`; the replay writes `text` to the file, as the recorder did.
//!
//! The TypeScript's `unzip` spawns are not in the recording (the Rust reads the zip in process, so there is no spawn to hold
//! it to): the tree the extraction leaves is what is compared.
//!
//! **Deltas** ([`DELTAS`], and a `drm_valve/deltas.json` once one exists): where the Rust answers differently from a recording on purpose, the case
//! is named here and in the file with its reason, and the replay holds the Rust to the delta's own answer. A delta is never
//! a re-record. None today.
//!
//! Unix only: the DRM layout is POSIX text.

#![cfg(unix)]

mod common;

use std::collections::{BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use common::tree::list_files;
use common::{load_family_in, report, Case, FakeHome, Step};
use gamelib_core::process::BoxFuture;
use gamelib_steambridge::clone::ntdll_patch::sha256_hex;
use gamelib_steambridge::drm::valve_client::{
    ensure_valve_client, Downloaded, NetCode, ValveClientFlights, ValveNet,
};
use serde_json::{json, Value};
use sha1::{Digest as _, Sha1};

const FAMILY: &str = "drm_valve";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const DRM_VALVE_FLOOR: usize = 18;

/// The cases the Rust answers differently from on purpose, each with the cause the Rust answers instead (none today, so no `deltas.json`).
const DELTAS: [(&str, &str); 0] = [];

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(common::GOLDEN_ROOT)
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/valve")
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
// The scripted network
// ---------------------------------------------------------------------------------------------

/// One recorded network call.
#[derive(Debug, Clone)]
struct Recorded {
    channel: String,
    url: String,
    max_bytes: u64,
    reply: Value,
    reject: Option<String>,
}

/// A [`ValveNet`] that answers from one step's recorded `rust` list, in order, and notes every way the Rust departs from it.
#[derive(Default)]
struct ScriptedNet {
    queue: Mutex<VecDeque<Recorded>>,
    problems: Mutex<Vec<String>>,
}

impl ScriptedNet {
    fn expect(&self, step: &Step) {
        let entries = step
            .rust()
            .iter()
            .map(|entry| Recorded {
                channel: entry["channel"].as_str().unwrap_or_default().to_string(),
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

    /// The next recorded call, if it is the one the Rust made.
    fn take(&self, channel: &str, url: &str, max_bytes: u64) -> Option<Recorded> {
        let next = self.queue.lock().expect("the queue").pop_front();
        let Some(next) = next else {
            self.note(format!(
                "the Rust made a {channel} call the recording does not hold"
            ));
            return None;
        };
        if next.channel != channel || next.url != url || next.max_bytes != max_bytes {
            self.note(format!(
                "the Rust made {channel} {url} (cap {max_bytes}), the recording holds {} {} (cap {})",
                next.channel, next.url, next.max_bytes
            ));
            return None;
        }
        Some(next)
    }

    /// What is left unmade and every problem noted, drained.
    fn finish(&self) -> Vec<String> {
        let mut problems = std::mem::take(&mut *self.problems.lock().expect("the problems"));
        let left = self.queue.lock().expect("the queue").len();
        if left > 0 {
            problems.push(format!("{left} recorded network call(s) were never made"));
        }
        problems
    }
}

fn refusal(recorded: &Recorded) -> Option<NetCode> {
    recorded.reject.as_deref().map(|word| {
        NetCode::from_word(word).unwrap_or_else(|| panic!("the recording rejects with `{word}`"))
    })
}

impl ValveNet for ScriptedNet {
    fn get(&self, url: &str, max_bytes: u64) -> BoxFuture<Result<Vec<u8>, NetCode>> {
        let answer = match self.take("valve_net_get", url, max_bytes) {
            None => Err(NetCode::Request),
            Some(recorded) => match refusal(&recorded) {
                Some(code) => Err(code),
                None => {
                    let mut body = recorded.reply["text"]
                        .as_str()
                        .unwrap_or_default()
                        .as_bytes()
                        .to_vec();
                    let pad = recorded.reply["padBytes"].as_u64().unwrap_or(0);
                    body.extend(std::iter::repeat_n(b' ', pad as usize));
                    Ok(body)
                }
            },
        };
        Box::pin(async move { answer })
    }

    fn download(
        &self,
        url: &str,
        dest: &Path,
        max_bytes: u64,
    ) -> BoxFuture<Result<Downloaded, NetCode>> {
        let answer = match self.take("valve_net_download", url, max_bytes) {
            None => Err(NetCode::Request),
            Some(recorded) => match refusal(&recorded) {
                Some(code) => Err(code),
                None => {
                    let fixture = recorded.reply["fixture"].as_str().unwrap_or_default();
                    let whole = fs::read(fixtures_dir().join(fixture))
                        .unwrap_or_else(|e| panic!("fixture {fixture}: {e}"));
                    let cut = recorded.reply["truncate"].as_u64().unwrap_or(0) as usize;
                    let bytes = &whole[..whole.len() - cut];
                    fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(dest)
                        .and_then(|mut file| std::io::Write::write_all(&mut file, bytes))
                        .map_err(|_| NetCode::Io)
                        .map(|()| Downloaded {
                            bytes: bytes.len() as u64,
                            sha256: sha256_hex(bytes),
                        })
                }
            },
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

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

/// The Rust's answer to one `ensure_valve_client` step, in the recorder's shape, with `<HOME>` for the profile.
fn answer_json(
    home: &FakeHome,
    answer: &Result<
        gamelib_steambridge::drm::valve_client::ValveClientReady,
        gamelib_steambridge::drm::mode::DrmStepError,
    >,
) -> Value {
    match answer {
        Ok(ready) => home.normalise(&json!({
            "status": "ok",
            "clientDir": ready.client_dir,
            "manifestVersion": ready.manifest_version,
            "dlls": {
                "steamclient64": ready.dlls.steamclient64,
                "tier0": ready.dlls.tier0,
                "vstdlib": ready.dlls.vstdlib,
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
    let net = ScriptedNet::default();
    let flights = ValveClientFlights::new();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let mut baseline = list_files(home.path());
    for (index, step) in steps.iter().enumerate() {
        let here = format!("{} step {index} ({})", case.id, step.op());
        match step.op() {
            "ensure_valve_client" => {
                net.expect(step);
                let app_folder = PathBuf::from(
                    home.expand_text(step.input()["appFolder"].as_str().unwrap_or_default()),
                );
                let answer = rt.block_on(ensure_valve_client(&net, &flights, &app_folder));
                let found = answer_json(&home, &answer);
                let mut expected = step.result().clone();
                if let Some(cause) = delta_cause(&case.id) {
                    expected["cause"] = json!(cause);
                }
                problems.extend(differs(&here, "the answer", &found, &expected));
                problems.extend(net.finish().into_iter().map(|p| format!("{here}: {p}")));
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
fn the_drm_valve_goldens_replay_through_the_rust_valve_client() {
    let (cases, manifest) =
        load_family_in(&golden_root(), FAMILY).expect("the drm_valve family loads");
    assert!(
        cases.len() >= DRM_VALVE_FLOOR && manifest.floor >= DRM_VALVE_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {DRM_VALVE_FLOOR}",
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
        .find(|c| c.value["steps"][0]["op"] == "ensure_valve_client")
        .expect("a recorded ensure case");
    case.value["steps"][0]["result"]["manifestVersion"] = json!("1");
    let problems = replay_case(&case).expect_err("a tampered recording must fail the replay");
    assert!(
        problems.iter().all(|m| m.contains(&case.id)),
        "{problems:?}"
    );
}

/// A recorded network call the Rust never makes, or one it makes differently, fails the replay too.
#[test]
fn a_tampered_network_call_fails_the_replay() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let mut case = cases
        .into_iter()
        .find(|c| c.id == "drm_valve--cold-fetch-on-the-first-base")
        .expect("the recorded cold fetch case");
    case.value["steps"][0]["rust"][0]["args"][0] = json!("https://evil.example/steam_client_win64");
    let problems = replay_case(&case).expect_err("a tampered call must fail the replay");
    assert!(
        problems.iter().any(|m| m.contains("evil.example")),
        "{problems:?}"
    );
}
