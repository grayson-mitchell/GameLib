//! The verdict family (95-06) replayed through `gamelib_steambridge::verdict` (95-09): the `.bridge` record's
//! schema (`readBridgeVerdict`, `readBridgeModeVerdict`: every vector parses to the recorded answer or to
//! none), the launch-target write (`setBridgeLaunchTarget`) and the dual-writer orderings on
//! `steam_metadata.<appId>`.
//!
//! The store is an in-memory `steam_metadata` document seeded from the case. A write goes through
//! `BridgeStore::replace_bridge_record`, which replaces the `.bridge` sub-record of an existing entry and
//! nothing else, as the production owner's `set_metadata_subkey` does (Pitfall 5); each replay holds the
//! entry after the step, and the count of writes, to the recording.
//!
//! The dual-writer cases are the same shape as `golden_mac_arch` in `gamelib-steamlib`. The recorded
//! TypeScript wrote the WHOLE entry from a read it took before the library owner's write, so a stale read
//! erased what the owner wrote (the defect todo
//! `2026-11-29-steam-metadata-read-modify-write-by-the-ts-can-erase-a-mac-arch-verdict` closes in 97 by
//! deleting the TypeScript writer). The replay asserts two things for each ordering:
//!
//! - the recording still holds the loss (the golden shows the owner's keys gone), so the defect is pinned
//!   as recorded and is not reproduced;
//! - the Rust write, taken after the owner's write as the Rust always reads fresh, keeps every key the owner
//!   wrote and every non-`.bridge` key byte-equal.
//!
//! Two differences from the recording, each a documented delta (`verdict/deltas.json`, the table
//! [`DELTAS`]); the expected values are derived from the recording and never typed by hand:
//!
//! - the Rust never fabricates a `steam_metadata` entry for an app that has none (the library owner does);
//! - the writer counts the 512 bound in code points, the reader's own rule, where the TypeScript counted
//!   UTF-16 units (95-06 finding: it refused 257 astral characters the reader accepts).
//!
//! The five install-path writers (`writeBridgeScanVerdict`, `setBridgeSteamApiPrescreen`,
//! `setBridgeUserRoute`, `writeBridgeDrmVerdict`, `writeBridgeModeVerdict`; 95.2-02) replay through their
//! Rust twins over the same store: each holds the entry after the step and the write count to the
//! recording, and holds every non-`.bridge` key byte-equal across the write (Pitfall 5). No recorded step
//! of these five writes for an app with no entry, so none needs a delta: the TypeScript fabricated an entry
//! there, the Rust answers `Ok(false)`, and the crate's unit tests hold that for each writer.
//!
//! The four other writers (`clearBridgeScanVerdict`, `setBridgeNoticeAcknowledged`,
//! `markBridgeLimitedNoticeShown`, `setBridgeIdentityFallback`) have no Rust twin yet: the install path does
//! not call them. [`DEFERRED_OPS`] names them and the test holds the deferred step count exactly, so a step
//! is never skipped silently and a writer that lands must come off the list. A deferred step leaves the
//! store at the entry the recording holds after it, so the replayed writers that follow start from the
//! recorded state.
//!
//! Every other op must be one this file knows: an unknown op fails the replay.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use common::{load_family, report, Case, Step};
use gamelib_steambridge::ports::BridgeStore;
use gamelib_steambridge::verdict::{
    read_bridge_mode_verdict, read_bridge_verdict, set_identity_fallback, set_launch_target,
    set_steam_api_prescreen, set_user_route, write_drm_verdict, write_mode_verdict,
    write_scan_verdict, BridgeMode, LaunchTarget, SteamApi, UserRoute, VerdictDrm,
};
use serde_json::{json, Map, Value};

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it.
const VERDICT_FLOOR: usize = 27;

/// The writers with no Rust twin yet (see the module doc), and the steps the family records for them.
const DEFERRED_OPS: [&str; 3] = [
    "clearBridgeScanVerdict",
    "setBridgeNoticeAcknowledged",
    "markBridgeLimitedNoticeShown",
];
const DEFERRED_STEPS: usize = 8;

/// The cases replayed as a documented delta from the recording (`verdict/deltas.json`).
const DELTAS: [&str; 2] = [
    "verdict--write-launch-target-fabricates-a-minimal-entry-when-none-exists",
    "verdict--write-launch-target-refusals-leave-the-store-alone",
];

/// The writer of the dual-writer case that pins the sub-key ordering: the Rust twin is
/// `set_steam_api_prescreen`, whose `.bridge` sub-record write is what the case pins.
const PRESCREEN_WRITER: &str = "setBridgeSteamApiPrescreen";

/// An in-memory `steam_metadata` document: the production owner's `.bridge` sub-record write, plus the
/// owner's own writes to other keys of the entry.
struct MemStore {
    seed: Map<String, Value>,
    entries: Mutex<Map<String, Value>>,
    writes: AtomicUsize,
}

impl MemStore {
    fn new(case: &Case) -> MemStore {
        let seed = case
            .seed_stores()
            .get("steam_metadata")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        MemStore {
            entries: Mutex::new(seed.clone()),
            seed,
            writes: AtomicUsize::new(0),
        }
    }

    fn entry(&self, app_id: &str) -> Option<Value> {
        self.entries.lock().unwrap().get(app_id).cloned()
    }

    /// The entry as the case seeded it (or absent).
    fn reset(&self, app_id: &str) {
        let mut entries = self.entries.lock().unwrap();
        match self.seed.get(app_id) {
            Some(entry) => entries.insert(app_id.to_string(), entry.clone()),
            None => entries.remove(app_id),
        };
    }

    /// Puts `entry` in place as the app's entry, or removes it.
    fn set_entry(&self, app_id: &str, entry: Option<Value>) {
        let mut entries = self.entries.lock().unwrap();
        match entry {
            Some(entry) => entries.insert(app_id.to_string(), entry),
            None => entries.remove(app_id),
        };
    }

    /// The library owner writing one member of the entry (`mac_arch` and the like).
    fn owner_write(&self, app_id: &str, key: &str, value: Value) {
        let mut entries = self.entries.lock().unwrap();
        if let Some(Value::Object(entry)) = entries.get_mut(app_id) {
            entry.insert(key.to_string(), value);
        }
    }

    fn writes(&self) -> usize {
        self.writes.load(Ordering::SeqCst)
    }
}

impl BridgeStore for MemStore {
    fn bridge_record(&self, app_id: &str) -> Option<Value> {
        self.entry(app_id)?
            .get("bridge")
            .filter(|v| !v.is_null())
            .cloned()
    }

    fn replace_bridge_record(&self, app_id: &str, record: Option<Value>) -> Result<bool, String> {
        let mut entries = self.entries.lock().unwrap();
        let Some(Value::Object(entry)) = entries.get_mut(app_id) else {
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
        self.writes.fetch_add(1, Ordering::SeqCst);
        Ok(true)
    }
}

/// A serialised verdict in the recording's spelling: no `null` member (an absent optional is absent), and
/// an integral float is the integer the TypeScript wrote.
fn plain(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k, plain(v)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(plain).collect()),
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() && f.fract() == 0.0 && f.abs() < 9.0e15 => json!(f as i64),
            _ => Value::Number(n),
        },
        other => other,
    }
}

fn launch_target(target: &Value) -> LaunchTarget {
    LaunchTarget {
        executable: target["executable"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        installdir: target["installdir"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        workingdir: target["workingdir"].as_str().map(str::to_string),
    }
}

/// A closed-set member of a step's input: absent or `null` is `None` (a removal), anything else must be a
/// value of the enum.
fn enum_input<T: serde::de::DeserializeOwned>(value: &Value) -> Option<T> {
    (!value.is_null())
        .then(|| serde_json::from_value(value.clone()).expect("a recorded enum value"))
}

/// The recorded `storeWrites`' app keys: one `set` of the key (and one of its timestamp) per write.
fn recorded_writes(step: &Step) -> usize {
    step.result()["storeWrites"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter_map(|w| w["key"].as_str())
        .filter(|key| !key.starts_with("__timestamp."))
        .count()
}

fn recorded_entry(step: &Step) -> Option<Value> {
    Some(step.result()["entry"].clone()).filter(|e| !e.is_null())
}

/// What a replay did: the problems, and how many steps it replayed and deferred.
#[derive(Default)]
struct Outcome {
    problems: Vec<String>,
    replayed: usize,
    deferred: usize,
}

/// Compares the entry after a step and the write count to the recording (or to the delta's expectation).
fn check_store(
    out: &mut Outcome,
    at: &str,
    store: &MemStore,
    app_id: &str,
    want_entry: Option<Value>,
    want_writes: usize,
) {
    let got = store.entry(app_id);
    if got != want_entry {
        out.problems.push(format!(
            "{at}: the {app_id} entry is recorded as {}, the Rust left {}",
            want_entry.map_or("none".to_string(), |e| e.to_string()),
            got.map_or("none".to_string(), |e| e.to_string())
        ));
    }
    if store.writes() != want_writes {
        out.problems.push(format!(
            "{at}: recorded {want_writes} write(s), the Rust made {}",
            store.writes()
        ));
    }
}

/// The members of `entry` other than `bridge`.
fn non_bridge(entry: &Value) -> Map<String, Value> {
    entry
        .as_object()
        .map(|m| {
            m.iter()
                .filter(|(k, _)| *k != "bridge")
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        })
        .unwrap_or_default()
}

fn replay(case: &Case) -> Outcome {
    let mut out = Outcome::default();
    let store = MemStore::new(case);
    let app = case
        .seed_config()
        .and_then(|c| c["appId"].as_str())
        .unwrap_or("1000000")
        .to_string();

    for (i, step) in case.steps().iter().enumerate() {
        let at = format!("{} step {i} ({})", case.id, step.op());
        let input = step.input();
        store.writes.store(0, Ordering::SeqCst);
        if DEFERRED_OPS.contains(&step.op()) {
            // No Rust twin yet: the entry the recording holds after the step is the state the next step
            // starts from.
            store.set_entry(&app, recorded_entry(step));
            out.deferred += 1;
            continue;
        }
        out.replayed += 1;
        match step.op() {
            "readBridgeVerdict" | "readBridgeModeVerdict" => {
                let id = input["appId"].as_str().unwrap_or_default();
                store.reset(id);
                if let Some(bridge) = input.get("bridge") {
                    let _ = store.replace_bridge_record(id, Some(bridge.clone()));
                } else if id == app {
                    // The mode reader's input names no record: the oracle seeded one, and the entry it
                    // read is the recorded one (a read changes nothing).
                    store.set_entry(id, recorded_entry(step));
                }
                let answer = if step.op() == "readBridgeVerdict" {
                    read_bridge_verdict(&store, id)
                        .map(|v| plain(serde_json::to_value(v).expect("a verdict serialises")))
                } else {
                    read_bridge_mode_verdict(&store, id)
                        .map(|m| serde_json::to_value(m).expect("a mode serialises"))
                }
                .unwrap_or(Value::Null);
                let want = plain(step.result()["returned"].clone());
                if answer != want {
                    out.problems
                        .push(format!("{at}: recorded {want}, the Rust answered {answer}"));
                }
            }
            "setBridgeLaunchTarget" => {
                let id = input["appId"].as_str().unwrap_or_default();
                let target = launch_target(&input["target"]);
                if let Err(e) = set_launch_target(&store, id, &target) {
                    out.problems.push(format!("{at}: the write failed: {e}"));
                }
                let (want_entry, want_writes) = launch_target_expectation(case, i, step);
                check_store(&mut out, &at, &store, &app, want_entry, want_writes);
            }
            "writeBridgeScanVerdict"
            | "setBridgeSteamApiPrescreen"
            | "setBridgeUserRoute"
            | "writeBridgeDrmVerdict"
            | "writeBridgeModeVerdict"
            | "setBridgeIdentityFallback" => {
                let id = input["appId"].as_str().unwrap_or_default();
                let before = store.entry(&app);
                let written = match step.op() {
                    "writeBridgeScanVerdict" => write_scan_verdict(&store, id, &input["scan"]),
                    "setBridgeSteamApiPrescreen" => {
                        let steam_api: SteamApi = enum_input(&input["steamApi"]).expect("steamApi");
                        set_steam_api_prescreen(&store, id, steam_api)
                    }
                    "setBridgeUserRoute" => {
                        set_user_route(&store, id, enum_input::<UserRoute>(&input["userRoute"]))
                    }
                    "writeBridgeDrmVerdict" => {
                        write_drm_verdict(&store, id, enum_input::<VerdictDrm>(&input["drm"]))
                    }
                    "setBridgeIdentityFallback" => set_identity_fallback(
                        &store,
                        id,
                        input["identityFallback"]
                            .as_bool()
                            .expect("a recorded identityFallback flag"),
                    ),
                    _ => {
                        let mode: BridgeMode = enum_input(&input["mode"]).expect("mode");
                        write_mode_verdict(&store, id, mode)
                    }
                };
                if let Err(e) = written {
                    out.problems.push(format!("{at}: the write failed: {e}"));
                }
                check_store(
                    &mut out,
                    &at,
                    &store,
                    &app,
                    recorded_entry(step),
                    recorded_writes(step),
                );
                // Pitfall 5: whatever the writer did, every non-`.bridge` key is byte-equal.
                if let (Some(before), Some(after)) = (before, store.entry(&app)) {
                    if non_bridge(&before) != non_bridge(&after) {
                        out.problems
                            .push(format!("{at}: a non-.bridge key of the entry changed"));
                    }
                }
            }
            "tsWholeEntryWrite" => {
                assert_eq!(input["writer"], "setBridgeLaunchTarget", "{at}");
                let id = input["appId"].as_str().unwrap_or_default();
                let _ = set_launch_target(&store, id, &launch_target(&input["target"]));
                check_store(
                    &mut out,
                    &at,
                    &store,
                    &app,
                    recorded_entry(step),
                    recorded_writes(step),
                );
            }
            "ownerSubRecordWrite" => {
                assert_eq!(input["key"], "bridge", "{at}");
                let id = input["appId"].as_str().unwrap_or_default();
                let _ = store.replace_bridge_record(id, Some(input["value"].clone()));
                // The owner's write is not a `steam_metadata` set the oracle's store counts.
                check_store(&mut out, &at, &store, &app, recorded_entry(step), 1);
            }
            "tsWholeEntryWriteReadBeforeSubKeyWrites" => {
                dual_writer_sub_keys(&mut out, &at, &store, &app, step);
            }
            "tsWholeEntryWriteReadBeforeSubRecordWrite" => {
                dual_writer_sub_record(&mut out, &at, &store, &app, step, true);
            }
            "tsWriteReadBeforeSubRecordWrite" => {
                dual_writer_sub_record(&mut out, &at, &store, &app, step, false);
            }
            other => panic!("a verdict op this replay does not know: {other}"),
        }
    }
    out
}

/// The entry and the write count a `setBridgeLaunchTarget` step is held to: the recording's, with the
/// documented deltas applied (derived from the recording).
fn launch_target_expectation(case: &Case, index: usize, step: &Step) -> (Option<Value>, usize) {
    if case.id == DELTAS[0] {
        // No entry is fabricated: the app stays without one and nothing is written.
        return (None, 0);
    }
    if case.id == DELTAS[1]
        && step.input()["name"]
            .as_str()
            .is_some_and(|n| n.contains("257 astral characters"))
    {
        // The reader's code-point rule: the target is written. The entry is the previous step's (a refusal
        // left it alone) plus the one `.bridge.launchTarget` this step's input names.
        let previous = recorded_entry(&case.steps()[index - 1]).expect("the entry before");
        let target = &step.input()["target"];
        let mut entry = previous;
        entry["bridge"] = json!({ "launchTarget": {
            "executable": target["executable"], "installdir": target["installdir"]
        }});
        return (Some(entry), 1);
    }
    (recorded_entry(step), recorded_writes(step))
}

/// Ordering (a), a stale whole-entry read before the owner's `mac_arch` sub-key writes.
fn dual_writer_sub_keys(out: &mut Outcome, at: &str, store: &MemStore, app: &str, step: &Step) {
    let input = step.input();
    assert_eq!(input["writer"], PRESCREEN_WRITER, "{at}");
    let owner_keys: Vec<String> = input["ownerWrote"]
        .as_array()
        .expect("ownerWrote is a list")
        .iter()
        .filter_map(|k| k.as_str().map(str::to_string))
        .collect();
    let seed = store.entry(app).expect("the case seeds the entry");

    // The recording: the TS write put the entry it read before the owner wrote back, so the owner's keys
    // that were new are gone and the rest are the stale values. That is the TS defect, pinned as recorded.
    let recorded = recorded_entry(step).expect("a recorded entry");
    let mut stale = seed.clone();
    stale["bridge"] = json!({ "steamApi": input["steamApi"] });
    if recorded != stale || owner_keys.iter().all(|k| seed.get(k).is_some()) {
        out.problems.push(format!(
            "{at}: the recording no longer shows the TS write restoring the entry it read before the owner wrote"
        ));
    }

    // The Rust: the owner writes, then the real prescreen writer reads fresh and writes the `.bridge`
    // sub-record only.
    for key in &owner_keys {
        store.owner_write(app, key, json!("owner-wrote"));
    }
    store.writes.store(0, Ordering::SeqCst);
    let steam_api: SteamApi = enum_input(&input["steamApi"]).expect("steamApi");
    let _ = set_steam_api_prescreen(store, app, steam_api);
    if store.writes() != 1 {
        out.problems.push(format!(
            "{at}: expected 1 Rust write, the Rust made {}",
            store.writes()
        ));
    }
    let got = store.entry(app).expect("the entry");
    for key in &owner_keys {
        if got.get(key) != Some(&json!("owner-wrote")) {
            out.problems
                .push(format!("{at}: the Rust write erased the owner's {key}"));
        }
    }
    let mut want = seed;
    for key in &owner_keys {
        want[key] = json!("owner-wrote");
    }
    want["bridge"] = json!({ "steamApi": input["steamApi"] });
    if got != want {
        out.problems.push(format!(
            "{at}: expected the owner's keys and the seed's other keys byte-equal, got {got}"
        ));
    }
}

/// Ordering (a) for the whole `.bridge` record (`erases == true`: the TS write changed the launch target,
/// its stale write erased the owner's record), and the no-op write (`erases == false`: the same target, so
/// the TS wrote nothing and could not clobber).
fn dual_writer_sub_record(
    out: &mut Outcome,
    at: &str,
    store: &MemStore,
    app: &str,
    step: &Step,
    erases: bool,
) {
    let input = step.input();
    assert_eq!(input["writer"], "setBridgeLaunchTarget", "{at}");
    assert_eq!(input["ownerWrote"]["key"], "bridge", "{at}");
    let owner_bridge = input["ownerWrote"]["value"].clone();
    let target = launch_target(&input["target"]);
    let seed = store.entry(app).expect("the case seeds the entry");
    let recorded = recorded_entry(step).expect("a recorded entry");

    let target_json = json!({ "executable": target.executable, "installdir": target.installdir });
    if erases {
        // The recording: the TS wrote `{ launchTarget }` over the owner's record.
        if recorded["bridge"] != json!({ "launchTarget": target_json })
            || recorded_writes(step) != 1
            || owner_bridge.get("steamApi").is_none()
        {
            out.problems.push(format!(
                "{at}: the recording no longer shows the TS write erasing the owner's record"
            ));
        }
    } else if recorded_writes(step) != 0 || recorded["bridge"] != owner_bridge {
        // The recording: the same target, so the TS wrote nothing and the owner's record stands.
        out.problems.push(format!(
            "{at}: the recording no longer shows the unchanged TS write leaving the owner's record"
        ));
    }

    // The Rust: the owner writes the record, then the target write merges into it.
    let _ = store.replace_bridge_record(app, Some(owner_bridge.clone()));
    store.writes.store(0, Ordering::SeqCst);
    let _ = set_launch_target(store, app, &target);
    let got = store.entry(app).expect("the entry");
    let mut want_bridge = owner_bridge.as_object().cloned().unwrap_or_default();
    want_bridge.insert("launchTarget".to_string(), target_json);
    if got["bridge"] != Value::Object(want_bridge) {
        out.problems.push(format!(
            "{at}: the Rust write did not keep the owner's record and add the target: {}",
            got["bridge"]
        ));
    }
    if non_bridge(&got) != non_bridge(&seed) {
        out.problems
            .push(format!("{at}: a non-.bridge key of the entry changed"));
    }
    let want_writes = usize::from(erases);
    if store.writes() != want_writes {
        out.problems.push(format!(
            "{at}: expected {want_writes} Rust write(s), the Rust made {}",
            store.writes()
        ));
    }
}

#[test]
fn every_verdict_case_replays_through_the_rust_verdict() {
    let (cases, manifest) = load_family("verdict").expect("the verdict family loads");
    assert!(
        manifest.floor >= VERDICT_FLOOR && cases.len() >= VERDICT_FLOOR,
        "the verdict family is {} cases, floor {}; this test carries its own floor {VERDICT_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let mut problems = Vec::new();
    let (mut replayed, mut deferred) = (0, 0);
    for case in &cases {
        let out = replay(case);
        problems.extend(out.problems);
        replayed += out.replayed;
        deferred += out.deferred;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    common::print_line(&format!(
        "verdict: {replayed} steps replayed, {deferred} deferred across {} writers",
        DEFERRED_OPS.len()
    ));
    assert_eq!(
        deferred, DEFERRED_STEPS,
        "the deferred writer steps changed: a writer that landed must come off DEFERRED_OPS"
    );
    assert!(replayed >= 115, "only {replayed} steps replayed");
    report("verdict", cases.len(), VERDICT_FLOOR);
}

/// Both dual-writer orderings are named cases, replayed with the Rust write held to the owner's keys.
#[test]
fn both_dual_writer_orderings_are_replayed() {
    let (cases, _) = load_family("verdict").expect("the verdict family loads");
    for id in [
        // ordering (a): the TS read before the owner wrote
        "verdict--dual-writer-ts-read-before-mac-arch-write-erases-the-verdict-keys",
        "verdict--dual-writer-ts-read-before-subrecord-write-erases-it",
        "verdict--dual-writer-ts-write-that-changes-nothing-never-clobbers",
        // ordering (b): the owner wrote after the TS write
        "verdict--dual-writer-subrecord-write-after-ts-write-keeps-both",
    ] {
        let case = cases
            .iter()
            .find(|c| c.id == id)
            .unwrap_or_else(|| panic!("the dual-writer case {id} is not recorded"));
        let out = replay(case);
        assert!(out.replayed >= 1 && out.deferred == 0, "{id}");
        assert_eq!(out.problems, Vec::<String>::new(), "{id}");
    }
}

/// `verdict/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with a reason.
#[test]
fn the_documented_verdict_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join("verdict")
        .join("deltas.json");
    let text = std::fs::read_to_string(&path).expect("verdict/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut named: Vec<&str> = deltas.keys().map(String::as_str).collect();
    named.sort_unstable();
    let mut table = DELTAS.to_vec();
    table.sort_unstable();
    assert_eq!(named, table);
    for (case, reason) in deltas {
        assert!(
            reason.as_str().is_some_and(|r| r.len() > 80),
            "{case}: a delta carries its reason"
        );
    }
}

fn planted(op: &str, input: Value, result: Value) -> Case {
    let value = json!({
        "family": "verdict", "case": "planted", "tag": "none", "platform": "darwin",
        "seed": {
            "config": { "appId": "1000000" }, "library": null,
            "stores": { "steam_metadata": { "1000000": { "art_cover": "" } } }, "files": {}
        },
        "steps": [{
            "op": op, "input": input, "result": result,
            "rust": [], "emits": [], "bus": [], "opens": [], "spawns": [],
            "files": { "created": [], "removed": [] }, "atMs": 0
        }]
    });
    Case {
        id: "planted".to_string(),
        text: value.to_string(),
        value,
    }
}

#[test]
#[should_panic(expected = "a verdict op this replay does not know")]
fn an_op_the_replay_does_not_know_fails_rather_than_skips() {
    let _ = replay(&planted("someNewOracleOp", json!({}), json!({})));
}

#[test]
fn a_replay_that_disagrees_with_the_recording_fails() {
    // A record with an unknown enum reads as never scanned; recorded as parsed, the replay must say so.
    let case = planted(
        "readBridgeVerdict",
        json!({ "appId": "1000000", "bridge": { "steamApi": "arm" } }),
        json!({ "returned": { "steamApi": "arm" } }),
    );
    let out = replay(&case);
    assert_eq!(out.problems.len(), 1, "{:?}", out.problems);
    assert!(
        out.problems[0].contains("the Rust answered null"),
        "{:?}",
        out.problems
    );
}

#[test]
fn a_write_that_erases_a_key_outside_the_bridge_record_fails() {
    // The guard that proves the non-`.bridge` comparison can fail: a store whose sub-record write replaces
    // the whole entry (the TS defect) is caught by the same dual-writer check.
    struct WholeEntry(MemStore);
    impl BridgeStore for WholeEntry {
        fn bridge_record(&self, app_id: &str) -> Option<Value> {
            self.0.bridge_record(app_id)
        }
        fn replace_bridge_record(
            &self,
            app_id: &str,
            record: Option<Value>,
        ) -> Result<bool, String> {
            let mut entries = self.0.entries.lock().unwrap();
            entries.insert(app_id.to_string(), json!({ "bridge": record }));
            Ok(true)
        }
    }
    let case = planted("tsWriteReadBeforeSubRecordWrite", json!({}), json!({}));
    let store = WholeEntry(MemStore::new(&case));
    let _ = set_launch_target(
        &store,
        "1000000",
        &LaunchTarget {
            executable: "Game.exe".to_string(),
            installdir: "G".to_string(),
            workingdir: None,
        },
    );
    let after = store.0.entry("1000000").expect("an entry");
    assert!(
        after.get("art_cover").is_none(),
        "the planted whole-entry store erased art_cover, as the TS write did"
    );
    assert_ne!(non_bridge(&after), non_bridge(&json!({ "art_cover": "" })));
}
