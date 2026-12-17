//! Replay of the `bottle_remove` golden family (recorded by the TypeScript oracle in 95.1-05, one case per
//! arm of `removePerGameBridgeBottle`) against `gamelib_engine::bottles::remove_bridge` (95.1-11).
//!
//! The family lives in the sibling crate's fixture tree
//! (`gamelib-steambridge/tests/fixtures/golden/bottle_remove`); this crate reads it by path, it does not
//! depend on that crate. The loader is strict: a member nothing here knows, or a required one that is
//! missing, fails the load, and the case count must equal the manifest's and reach [`BOTTLE_REMOVE_FLOOR`].
//!
//! What each case holds the Rust to: the outcome, the spawn argv list (and, from `tree.spawnEnv`, the
//! environment each helper run was given), the removal guard's calls (each request equals the recorded
//! one) and the Bottles tree after the step (path, kind, size, sha1, link target) plus the link referent.
//! What the recording gives the Rust to answer with: the guard's replies, CrossOver's bin dir, the spawn
//! replies, and the reap's found list (answered through a scripted `ps`/`lsof` and a scripted terminator,
//! so no real pid is ever signalled).
//!
//! Not part of the Rust contract, so not compared (none of these is a delta):
//! - the TS error texts. They carried paths, which T-28-04 forbids; each is read here only to pick the
//!   closed reason word the Rust answers with.
//! - `timeoutMs`. The TS spawns had none; the Rust caps every helper run.
//! - the number of CrossOver lookups. The TS resolved the bin dir once for the wineserver stop and once
//!   for `cxbottle`; the core resolves it once for both.
//! - the guard's transport failures. A rejected or malformed `safety_check_removal` reply has no
//!   in-process twin; the scripted guard answers a verdict-less refusal, which the core words
//!   `bad-reply` (the TS `rust-invoke-failed` is read as that word).
//! - the guard's own check before its delete. The TS asked once more before `safety_remove_tree`
//!   (`guardedRemoveTree`); `remove_tree` checks itself, so that recorded check becomes the verdict the
//!   scripted delete answers with.
#![cfg(unix)]

mod common;

use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::process::{BoxFuture, LineSink, ProcSpec, SpecOutput, SpecRunner};
use gamelib_engine::bottles::reap::Terminator;
use gamelib_engine::bottles::remove_bridge::{remove_bridge_bottle_with, RemoveBridgeRequest};
use gamelib_engine::bottles::remove_core::{CheckReply, RemovalGuard, RemoveAnswer, SafetyGuard};
use gamelib_engine::testing::{RecordedSpawn, RecordingLog, ScriptedSpecRunner};
use gamelib_proc::{StampedOutcome, StampedPid};
use gamelib_safety::tri::Tri;
use gamelib_safety::wire::{Known, Outcome, RemoveReply, Reply, Request};
use serde_json::{json, Value};

use common::Profile;

/// The floor the retired recorder held (`steamBridgeBottleRemove.oracle.test.ts`, retired in 95.1-15 with the TS
/// removal body it drove): the lowest number of cases the family may ever hold. Never lower it.
const BOTTLE_REMOVE_FLOOR: usize = 26;

const CASE_MEMBERS: [&str; 6] = ["family", "case", "tag", "platform", "seed", "steps"];
const SEED_MEMBERS: [&str; 4] = ["config", "library", "stores", "files"];
const STEP_MEMBERS: [&str; 11] = [
    "op", "input", "result", "rust", "emits", "bus", "opens", "spawns", "files", "atMs", "tree",
];
const STEP_REQUIRED: [&str; 10] = [
    "op", "input", "result", "rust", "emits", "bus", "opens", "spawns", "files", "atMs",
];
const RUST_MEMBERS: [&str; 4] = ["channel", "args", "reply", "reject"];
const SPAWN_MEMBERS: [&str; 3] = ["argv", "timeoutMs", "reply"];

// ---------------------------------------------------------------------------------------------
// The loader
// ---------------------------------------------------------------------------------------------

fn family_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../gamelib-steambridge/tests/fixtures/golden/bottle_remove")
}

fn members_ok(
    at: &str,
    what: &str,
    v: &Value,
    allowed: &[&str],
    required: &[&str],
) -> Result<(), String> {
    let map = v
        .as_object()
        .ok_or_else(|| format!("golden `{at}`: {what} is not an object"))?;
    let mut extra: Vec<&String> = map
        .keys()
        .filter(|k| !allowed.contains(&k.as_str()))
        .collect();
    extra.sort();
    if !extra.is_empty() {
        return Err(format!(
            "golden `{at}`: {what} has the unknown member(s) {extra:?}"
        ));
    }
    for key in required {
        if !map.contains_key(*key) {
            return Err(format!("golden `{at}`: {what} has no `{key}`"));
        }
    }
    Ok(())
}

/// Every case of the family, strictly loaded: `(case id, value)`, sorted by file name.
fn load_family() -> Result<Vec<(String, Value)>, String> {
    let dir = family_dir();
    if !dir.is_dir() {
        return Err(format!(
            "golden family `bottle_remove` is not recorded: no directory at {}",
            dir.display()
        ));
    }
    let manifest: Value = serde_json::from_slice(
        &std::fs::read(dir.join("MANIFEST.json")).map_err(|e| format!("no MANIFEST.json: {e}"))?,
    )
    .map_err(|e| format!("MANIFEST.json is not JSON: {e}"))?;
    members_ok(
        "MANIFEST.json",
        "the manifest",
        &manifest,
        &["count", "floor"],
        &["count", "floor"],
    )?;
    let count = manifest["count"]
        .as_u64()
        .ok_or("MANIFEST.json has no count")? as usize;
    let floor = manifest["floor"]
        .as_u64()
        .ok_or("MANIFEST.json has no floor")? as usize;
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .map_err(|e| format!("cannot list {}: {e}", dir.display()))?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.ends_with(".json") && n != "MANIFEST.json" && n != "deltas.json")
        .collect();
    names.sort();
    let mut cases = Vec::new();
    for name in names {
        let id = name.trim_end_matches(".json").to_string();
        let value: Value = serde_json::from_slice(
            &std::fs::read(dir.join(&name)).map_err(|e| format!("{name}: cannot read: {e}"))?,
        )
        .map_err(|e| format!("{name}: not JSON: {e}"))?;
        if value["case"].as_str() != Some(id.as_str())
            || value["family"].as_str() != Some("bottle_remove")
        {
            return Err(format!(
                "golden `{name}`: its `case` or `family` member is not what its file says"
            ));
        }
        members_ok(&id, "the case", &value, &CASE_MEMBERS, &CASE_MEMBERS)?;
        members_ok(&id, "`seed`", &value["seed"], &SEED_MEMBERS, &[])?;
        let steps = value["steps"]
            .as_array()
            .ok_or_else(|| format!("golden `{id}`: `steps` is not a list"))?;
        for (i, step) in steps.iter().enumerate() {
            let here = format!("step {i}");
            members_ok(&id, &here, step, &STEP_MEMBERS, &STEP_REQUIRED)?;
            for entry in step["rust"]
                .as_array()
                .ok_or_else(|| format!("golden `{id}`: {here} `rust` is not a list"))?
            {
                members_ok(
                    &id,
                    &format!("{here} `rust` entry"),
                    entry,
                    &RUST_MEMBERS,
                    &["channel", "args"],
                )?;
            }
            for entry in step["spawns"]
                .as_array()
                .ok_or_else(|| format!("golden `{id}`: {here} `spawns` is not a list"))?
            {
                members_ok(
                    &id,
                    &format!("{here} `spawns` entry"),
                    entry,
                    &SPAWN_MEMBERS,
                    &SPAWN_MEMBERS,
                )?;
            }
        }
        cases.push((id, value));
    }
    if cases.len() != count {
        return Err(format!(
            "MANIFEST.json says {count} cases, {} case files on disk",
            cases.len()
        ));
    }
    if count < floor {
        return Err(format!("{count} cases is below the manifest floor {floor}"));
    }
    if cases.len() < BOTTLE_REMOVE_FLOOR {
        return Err(format!(
            "bottle_remove: scanned {} cases, below BOTTLE_REMOVE_FLOOR {BOTTLE_REMOVE_FLOOR}",
            cases.len()
        ));
    }
    Ok(cases)
}

// ---------------------------------------------------------------------------------------------
// SHA-1 (the manifests are recorded with it; the crate has no sha1, and none is added for a test)
// ---------------------------------------------------------------------------------------------

fn sha1_hex(data: &[u8]) -> String {
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for (slot, word) in w.iter_mut().zip(chunk.chunks_exact(4)) {
            *slot = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (slot, add) in h.iter_mut().zip([a, b, c, d, e]) {
            *slot = slot.wrapping_add(add);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[test]
fn sha1_matches_the_published_vectors() {
    assert_eq!(sha1_hex(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
    assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    assert_eq!(
        sha1_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
    );
}

// ---------------------------------------------------------------------------------------------
// Manifests: the oracle's `bottlesManifest`
// ---------------------------------------------------------------------------------------------

fn walk_manifest(profile: &Profile, root: &Path, dir: &Path, out: &mut Vec<Value>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let full = entry.path();
        let path = full
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let meta = std::fs::symlink_metadata(&full).unwrap();
        if meta.file_type().is_symlink() {
            let target = std::fs::read_link(&full).unwrap();
            out.push(json!({
                "path": path, "kind": "link",
                "target": profile.normalise_text(&target.to_string_lossy()),
            }));
        } else if meta.is_dir() {
            out.push(json!({"path": path, "kind": "dir"}));
            walk_manifest(profile, root, &full, out);
        } else {
            let bytes = std::fs::read(&full).unwrap();
            out.push(json!({
                "path": path, "kind": "file", "size": bytes.len(), "sha1": sha1_hex(&bytes),
            }));
        }
    }
}

/// Every entry under `root` as `{path, kind, size?, sha1?, target?}`, sorted by path; links are never
/// followed. A root that does not exist has an empty manifest.
fn manifest(profile: &Profile, root: &Path) -> Value {
    let mut out = Vec::new();
    walk_manifest(profile, root, root, &mut out);
    out.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    Value::Array(out)
}

// ---------------------------------------------------------------------------------------------
// The scripted guard, terminator and cxbottle
// ---------------------------------------------------------------------------------------------

/// One scripted answer, in the order the core asks.
enum Entry {
    Check(Reply),
    /// The delete's answer, and whether the production `remove_tree` really runs (its answer must then
    /// equal the recorded one).
    Remove(RemoveReply, bool),
}

/// Answers the core's guard calls from the recording, asserting each request.
struct ReplayGuard {
    script: Mutex<VecDeque<Entry>>,
    expected_request: Option<Value>,
    problems: Mutex<Vec<String>>,
    terminator: Arc<ReplayTerminator>,
}

fn strip_nulls(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k, strip_nulls(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(strip_nulls).collect()),
        other => other,
    }
}

impl ReplayGuard {
    fn problem(&self, text: String) {
        self.problems.lock().unwrap().push(text);
    }

    fn next(&self, what: &str, req: &Request) -> Option<Entry> {
        let got = strip_nulls(serde_json::to_value(req).unwrap());
        match &self.expected_request {
            Some(want) if *want == got => {}
            Some(want) => self.problem(format!("{what}: request {got} is not the recorded {want}")),
            None => self.problem(format!("{what}: the recording has no guard call")),
        }
        let entry = self.script.lock().unwrap().pop_front();
        if entry.is_none() {
            self.problem(format!("{what}: a guard call the recording does not have"));
        }
        entry
    }
}

fn refusing_reply() -> Reply {
    Reply {
        overall: Tri::No,
        items: Vec::new(),
    }
}

impl RemovalGuard for ReplayGuard {
    fn check(&self, req: &Request) -> CheckReply {
        match self.next("check", req) {
            Some(Entry::Check(reply)) => reply,
            Some(Entry::Remove(..)) => {
                self.problem("check: the recording has a delete here".to_string());
                refusing_reply()
            }
            None => refusing_reply(),
        }
    }

    fn remove(&self, req: &Request) -> RemoveAnswer {
        match self.next("remove", req) {
            Some(Entry::Remove(reply, real)) => {
                if real {
                    let answer = SafetyGuard.remove(req);
                    if answer.outcome != reply.outcome {
                        self.problem(format!(
                            "remove: the production delete answered {:?}, the recording {:?}",
                            answer.outcome, reply.outcome
                        ));
                    }
                    answer
                } else {
                    reply
                }
            }
            Some(Entry::Check(_)) => {
                self.problem("remove: the recording has a check here".to_string());
                RemoveAnswer {
                    overall: Tri::No,
                    items: Vec::new(),
                    outcome: Outcome::Failed,
                }
            }
            None => RemoveAnswer {
                overall: Tri::No,
                items: Vec::new(),
                outcome: Outcome::Failed,
            },
        }
    }

    fn terminator(&self) -> Arc<dyn Terminator> {
        self.terminator.clone()
    }
}

/// Names the pids the reap would end and ends none: the first `terminated` of them answer
/// terminated, the rest killed (the recorded counts).
struct ReplayTerminator {
    terminated: usize,
    calls: Mutex<Vec<Vec<u32>>>,
}

impl Terminator for ReplayTerminator {
    fn stamp(&self, pid: u32) -> Option<u64> {
        Some(u64::from(pid))
    }

    fn terminate(
        &self,
        targets: &[StampedPid],
        _grace: Duration,
        _cancelled: &dyn Fn() -> bool,
    ) -> Vec<(u32, StampedOutcome)> {
        self.calls
            .lock()
            .unwrap()
            .push(targets.iter().map(|t| t.pid).collect());
        targets
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let how = if i < self.terminated {
                    StampedOutcome::Terminated
                } else {
                    StampedOutcome::Killed
                };
                (t.pid, how)
            })
            .collect()
    }
}

/// A runner whose `cxbottle` removes the bottle directory, as CrossOver does, when the recording says it
/// did.
struct CxbottleRunner {
    inner: Arc<ScriptedSpecRunner>,
    dir: PathBuf,
    deletes: bool,
}

impl SpecRunner for CxbottleRunner {
    fn run(&self, spec: ProcSpec, on_line: Option<LineSink>) -> BoxFuture<SpecOutput> {
        if self.deletes && spec.program.ends_with("/cxbottle") {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
        self.inner.run(spec, on_line)
    }
}

// ---------------------------------------------------------------------------------------------
// Reading a recording
// ---------------------------------------------------------------------------------------------

fn decode_check(entry: &Value) -> Reply {
    entry
        .get("reply")
        .and_then(|r| serde_json::from_value::<Reply>(r.clone()).ok())
        .unwrap_or_else(refusing_reply)
}

fn decode_remove(entry: &Value) -> RemoveReply {
    entry
        .get("reply")
        .and_then(|r| serde_json::from_value::<RemoveReply>(r.clone()).ok())
        .unwrap_or(RemoveReply {
            overall: Tri::Yes,
            items: Vec::new(),
            outcome: Outcome::Failed,
        })
}

/// The Rust guard calls the recorded TS guard calls stand for, in order, and whether `cxbottle` deleted
/// the bottle (its recorded re-check reported the bottle absent).
///
/// The TS asked: the first check; then, when CrossOver was found and the bottle is not a link, the WR-09
/// check; then, when anything was left, `guardedRemoveTree`: a check and, when that allowed, the delete.
/// The Rust asks: the first check; the re-check (every bottle that is not a link); the delete, which
/// checks itself.
fn derive(rust: &[Value], bin: bool, delete_really_runs: bool) -> (VecDeque<Entry>, bool) {
    let events: Vec<&Value> = rust
        .iter()
        .filter(|e| {
            e["channel"]
                .as_str()
                .is_some_and(|c| c.starts_with("safety_"))
        })
        .collect();
    let mut out = VecDeque::new();
    let Some((first, mut rest)) = events.split_first() else {
        return (out, false);
    };
    let e0 = decode_check(first);
    let link = e0.items.first().is_some_and(|i| i.is_link);
    let allowed = e0.overall.allows();
    out.push_back(Entry::Check(e0.clone()));
    if !allowed {
        return (out, false);
    }
    let mut cx_deletes = false;
    if !link {
        let recheck = match (bin, rest.split_first()) {
            (true, Some((wr09, after))) => {
                let reply = decode_check(wr09);
                cx_deletes = reply.items.first().is_some_and(|i| i.absent);
                rest = after;
                reply
            }
            _ => e0,
        };
        out.push_back(Entry::Check(recheck));
    }
    let Some((guarded_check, after)) = rest.split_first() else {
        return (out, cx_deletes);
    };
    let g = decode_check(guarded_check);
    match after.first() {
        Some(delete) => {
            let reply = decode_remove(delete);
            let real = delete_really_runs && reply.outcome == Outcome::Removed;
            out.push_back(Entry::Remove(reply, real));
        }
        None => out.push_back(Entry::Remove(
            RemoveReply {
                overall: g.overall,
                items: g.items,
                outcome: Outcome::Refused,
            },
            false,
        )),
    }
    (out, cx_deletes)
}

/// The Rust outcome the TS result stands for, as `to_value()` words it. The TS error texts are read only
/// to pick the closed word (they carried paths, T-28-04).
fn expected_outcome(result: &Value) -> Result<Value, String> {
    match result["status"].as_str() {
        Some("removed") => Ok(json!({"outcome": "removed"})),
        Some("absent") => Ok(json!({"outcome": "absent"})),
        Some("refused") => {
            let reason = result["reason"]
                .as_str()
                .ok_or("a refusal without a reason")?;
            let word = if reason == "rust-invoke-failed" {
                "bad-reply"
            } else {
                reason
            };
            let mut out = json!({"outcome": "refused", "reason": word});
            if let Some(key) = result.get("otherKey") {
                out["otherKey"] = key.clone();
            }
            Ok(out)
        }
        Some("error") => {
            let text = result["error"].as_str().ok_or("an error without a text")?;
            let (outcome, reason) = [
                ("Invalid appId", "invalid", "bad-app-id"),
                ("Invalid bottle name", "invalid", "unsafe-name"),
                (
                    "Refusing to remove protected bottle",
                    "invalid",
                    "protected-name",
                ),
                (
                    "outside the Bottles directory",
                    "invalid",
                    "outside-bottles-root",
                ),
                (
                    "deleted by cxbottle but the removal guard now objects",
                    "failed",
                    "guard-objects-after-cxbottle",
                ),
                ("could not be removed", "failed", "delete-failed"),
                (
                    "still exists after removal attempt",
                    "failed",
                    "still-present",
                ),
            ]
            .into_iter()
            .find(|(needle, _, _)| text.contains(needle))
            .map(|(_, outcome, reason)| (outcome, reason))
            .ok_or_else(|| "an error text the replay does not know".to_string())?;
            Ok(json!({"outcome": outcome, "reason": reason}))
        }
        other => Err(format!("an unknown TS status {other:?}")),
    }
}

fn output_of(reply: &Value) -> SpecOutput {
    SpecOutput {
        code: reply["code"].as_i64().map(|c| c as i32),
        stdout: reply["stdout"].as_str().unwrap_or_default().to_string(),
        stderr: reply["stderr"]
            .as_str()
            .or_else(|| reply["reject"].as_str())
            .unwrap_or_default()
            .to_string(),
        ..SpecOutput::default()
    }
}

fn ok_out(stdout: &str) -> SpecOutput {
    SpecOutput {
        code: Some(0),
        stdout: stdout.to_string(),
        ..SpecOutput::default()
    }
}

// ---------------------------------------------------------------------------------------------
// One case
// ---------------------------------------------------------------------------------------------

async fn replay(case: &Value) -> Result<(), String> {
    if case["platform"].as_str().unwrap_or("darwin") != "darwin" {
        return Err("a case that is not a darwin recording".to_string());
    }
    let steps = case["steps"].as_array().unwrap();
    if steps.len() != 1 {
        return Err(format!("{} steps, the replay reads one", steps.len()));
    }
    let step = &steps[0];
    if step["op"] != "removePerGameBridgeBottle" {
        return Err(format!("an op the replay does not know: {}", step["op"]));
    }
    let app_id = step["input"]["appId"]
        .as_str()
        .ok_or("an input without an appId")?;
    let profile = Profile::new();
    let bottles = profile.bottles_root();

    // The starting state: the seeded files, and a link at the bottle's place for a link case.
    if let Some(files) = case["seed"]["files"].as_object() {
        for (path, text) in files {
            let at = profile.root().join(path);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(
                &at,
                profile.expand(text.as_str().ok_or("a non-text seed file")?),
            )
            .unwrap();
        }
    }
    let config = &case["seed"]["config"];
    if config["target"] == "link" {
        let name = config["link"]["name"]
            .as_str()
            .ok_or("a link seed without a name")?;
        let target = profile.expand(
            config["link"]["target"]
                .as_str()
                .ok_or("a link seed without a target")?,
        );
        std::fs::create_dir_all(&bottles).unwrap();
        std::os::unix::fs::symlink(target, bottles.join(name)).unwrap();
    }
    let tree = &step["tree"];
    if manifest(&profile, &bottles) != tree["before"] {
        return Err("the seeded Bottles tree is not the recorded `tree.before`".to_string());
    }

    // What the recording gives the Rust to answer with.
    let rust = step["rust"].as_array().unwrap();
    let channel = |name: &'static str| rust.iter().filter(move |e| e["channel"] == name);
    let bin_dir = channel("engine_cx_resolve_bin_dir")
        .next()
        .and_then(|e| e["reply"].as_str())
        .filter(|d| !d.is_empty())
        .map(str::to_string);
    let expected = expected_outcome(&step["result"])?;
    let still_present = expected == json!({"outcome": "failed", "reason": "still-present"});
    let (script, cx_deletes) = derive(rust, bin_dir.is_some(), !still_present);
    let first_check = channel("safety_check_removal").next();
    let expected_request = first_check.map(|e| strip_nulls(profile.expand_value(&e["args"][0])));

    // The guard's request, rebuilt from the recording's own facts.
    let (known_installs, self_key, protected_roots) = match first_check {
        Some(e) => {
            let args = profile.expand_value(&e["args"][0]);
            (
                serde_json::from_value::<Option<Vec<Known>>>(args["knownInstalls"].clone())
                    .map_err(|e| e.to_string())?,
                args["selfKey"].as_str().map(str::to_string),
                serde_json::from_value::<Vec<String>>(args["protectedRoots"].clone())
                    .map_err(|e| e.to_string())?,
            )
        }
        None => (
            Some(Vec::new()),
            Some(format!("steam:{app_id}")),
            Vec::new(),
        ),
    };
    let protected_names: Vec<String> = ["bottleName", "wineCrossoverBottle"]
        .iter()
        .filter_map(|k| config[*k].as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let request = RemoveBridgeRequest {
        app_id: app_id.to_string(),
        known_installs,
        self_key,
        protected_roots,
        protected_names,
    };

    // The spawns: each recorded helper run answered with its recorded reply; the reap's probes answered
    // from the recorded reap reply, naming the recorded pids in the recorded bottle.
    let mut scripted = ScriptedSpecRunner::new(Vec::new());
    for spawn in step["spawns"].as_array().unwrap() {
        let argv: Vec<&str> = spawn["argv"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap())
            .collect();
        scripted = scripted.on(argv[0], &argv[1..], output_of(&spawn["reply"]));
    }
    let reap = channel("engine_bottle_reap_survivors").next();
    let found: Vec<(u64, String)> = reap
        .and_then(|e| e["reply"]["found"].as_array())
        .map(|list| {
            list.iter()
                .map(|p| {
                    (
                        p["pid"].as_u64().unwrap(),
                        p["name"].as_str().unwrap().to_string(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    if !found.is_empty() {
        let name = reap.unwrap()["args"][0]["bottleName"]
            .as_str()
            .ok_or("a reap without a bottle name")?;
        let dir = bottles.join(name).to_string_lossy().into_owned();
        let commands: String = found
            .iter()
            .map(|(pid, n)| format!("{pid:>6} C:\\windows\\system32\\{n}\n"))
            .collect();
        let names: String = found
            .iter()
            .map(|(pid, n)| format!("{pid:>6} {n}\n"))
            .collect();
        let lsof: String = found
            .iter()
            .map(|(pid, _)| format!("p{pid}\nfcwd\nn{dir}/drive_c/windows\n"))
            .collect();
        scripted = scripted
            .on(
                "/bin/ps",
                &["-ww", "-axo", "pid=,command="],
                ok_out(&commands),
            )
            .on("/bin/ps", &["-ww", "-axo", "pid=,ucomm="], ok_out(&names))
            .on_program("/usr/sbin/lsof", ok_out(&lsof));
    }
    let scripted = Arc::new(scripted);
    let runner = Arc::new(CxbottleRunner {
        inner: scripted.clone(),
        dir: bottles.join(format!("GameLibSteamBridge-{app_id}")),
        deletes: cx_deletes,
    });

    let terminated = reap
        .and_then(|e| e["reply"]["terminated"].as_u64())
        .unwrap_or(0) as usize;
    let terminator = Arc::new(ReplayTerminator {
        terminated,
        calls: Mutex::new(Vec::new()),
    });
    let guard = Arc::new(ReplayGuard {
        script: Mutex::new(script),
        expected_request,
        problems: Mutex::new(Vec::new()),
        terminator: terminator.clone(),
    });
    let ctx = profile.ctx_with(Arc::new(RecordingLog::new()), Some(runner));
    let ctx = match bin_dir {
        Some(dir) => ctx.with_crossover_bin_dir(Arc::new(move || {
            let dir = dir.clone();
            Box::pin(async move { Some(dir) })
        })),
        None => ctx,
    };

    let outcome = remove_bridge_bottle_with(&ctx, &request, guard.clone()).await;

    // The outcome.
    if outcome.to_value() != expected {
        return Err(format!(
            "outcome {} is not the recorded {expected}",
            outcome.to_value()
        ));
    }
    // The guard's calls: every request was the recorded one, every recorded call was made.
    let problems = guard.problems.lock().unwrap().clone();
    if !problems.is_empty() {
        return Err(format!("guard: {problems:?}"));
    }
    let left = guard.script.lock().unwrap().len();
    if left != 0 {
        return Err(format!("{left} recorded guard call(s) the Rust never made"));
    }
    // The reap: the terminator was asked for exactly the recorded survivors, or not at all.
    let asked = terminator.calls.lock().unwrap().clone();
    let want: Vec<Vec<u32>> = if found.is_empty() {
        Vec::new()
    } else {
        vec![found.iter().map(|(pid, _)| *pid as u32).collect()]
    };
    if asked != want {
        return Err(format!(
            "the reap asked to end {asked:?}, the recording {want:?}"
        ));
    }
    // The spawns: the argv list, then each run's environment. The reap's probes are not the removal's.
    let made: Vec<RecordedSpawn> = scripted
        .spawns()
        .into_iter()
        .filter(|s| s.program != "/bin/ps" && s.program != "/usr/sbin/lsof")
        .collect();
    let recorded_spawns = step["spawns"].as_array().unwrap();
    let made_argv: Vec<Vec<String>> = made
        .iter()
        .map(|s| {
            std::iter::once(s.program.clone())
                .chain(s.argv.iter().cloned())
                .collect()
        })
        .collect();
    let recorded_argv: Vec<Vec<String>> = recorded_spawns
        .iter()
        .map(|s| {
            s["argv"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| a.as_str().unwrap().to_string())
                .collect()
        })
        .collect();
    if made_argv != recorded_argv {
        return Err(format!(
            "spawns {made_argv:?} are not the recorded {recorded_argv:?}"
        ));
    }
    let envs = tree["spawnEnv"]
        .as_array()
        .ok_or("a tree without spawnEnv")?;
    if envs.len() != made.len() {
        return Err(format!(
            "{} recorded environments for {} spawns",
            envs.len(),
            made.len()
        ));
    }
    for (i, (spawn, env)) in made.iter().zip(envs).enumerate() {
        let got: BTreeSet<&String> = spawn.env_set.keys().collect();
        match env.as_object() {
            None => {
                if !got.is_empty() {
                    return Err(format!("spawn {i} set {got:?}, the recording set nothing"));
                }
            }
            Some(obj) => {
                let added: Vec<String> = obj["added"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| n.as_str().unwrap().to_string())
                    .collect();
                if got != added.iter().collect::<BTreeSet<_>>() {
                    return Err(format!("spawn {i} set {got:?}, the recording {added:?}"));
                }
                for name in &added {
                    let want = profile.expand(
                        obj[name.as_str()]
                            .as_str()
                            .ok_or("an environment value that is not text")?,
                    );
                    if spawn.env_set.get(name) != Some(&want) {
                        return Err(format!(
                            "spawn {i}: {name} is {:?}, the recording {want:?}",
                            spawn.env_set.get(name)
                        ));
                    }
                }
            }
        }
    }
    // The tree after: the Bottles root, and a link's referent.
    let after = manifest(&profile, &bottles);
    if after != tree["after"] {
        return Err(format!(
            "the Bottles tree after is {after}, not the recorded {}",
            tree["after"]
        ));
    }
    if let Some(referent) = tree.get("referent") {
        let root = profile.root().join("precious-referent");
        if manifest(&profile, &root) != referent["after"] {
            return Err("the link's referent changed".to_string());
        }
    }
    Ok(())
}

#[tokio::test]
async fn every_recorded_bottle_remove_case_replays_in_rust() {
    let cases = load_family().unwrap_or_else(|e| panic!("{e}"));
    let mut failures = Vec::new();
    for (id, case) in &cases {
        if let Err(why) = replay(case).await {
            failures.push(format!("{id}: {why}"));
        }
    }
    // Past libtest's capture, so a plain `cargo test` shows it.
    {
        use std::io::Write;
        let mut out = std::io::stdout().lock();
        let _ = writeln!(
            out,
            "golden bottle_remove: compared {} floor {BOTTLE_REMOVE_FLOOR}",
            cases.len()
        );
        let _ = out.flush();
    }
    assert!(
        failures.is_empty(),
        "{} case(s) differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
