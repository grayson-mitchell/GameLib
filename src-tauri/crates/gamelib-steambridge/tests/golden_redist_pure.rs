//! The redist_pure family (95.1-01) replayed through `gamelib_steambridge::redist::pure`: every pure helper of
//! `sharedRedists.ts` that had no Rust twin, one step per vector. `op` is the TypeScript helper's name, `input`
//! its arguments and `result` the TypeScript answer (`null` stays `null`; a throw is recorded as
//! `{ "throws": <message> }` and the Rust answer is the matching `Err`).
//!
//! Every step of every case must be an op this file knows: an op it does not know fails the replay, so a
//! recorded step can never be skipped. The security-critical builder, `buildRedistProcessCommandParts`
//! (T-95.1-09), carries the hostile vectors: control characters, `..`, quotes, `%INSTALLDIR%` escapes, cmd.exe
//! metacharacters in a `.cmd` path or argument or the install dir, and non-switch arguments for an auto kind.

mod common;

use common::{load_family, report};
use gamelib_steambridge::redist::pure::{
    build_redist_process_command_parts, entry_applies_to_bottle, to_bottle_windows_path,
    BOTTLE_WINDOWS_VERSION,
};
use gamelib_steaminstall::redist::{InstallScriptEntry, InstallScriptProcess, SharedRedistKind};
use serde_json::{json, Value};

/// The vectors the TypeScript oracle recorded in total (`REDIST_PURE_VECTOR_FLOOR` in
/// `src/backend/__tests__/oracle/steamBridgeRedistPure.oracle.test.ts`, measured by 95.1-01). The replay
/// compares at least this many; lowering `MANIFEST.json` cannot weaken it.
const REDIST_PURE_VECTOR_FLOOR: usize = 342;

/// The case floor the TypeScript test carries (`REDIST_PURE_CASE_FLOOR`).
const REDIST_PURE_CASE_FLOOR: usize = 11;

/// The ops still without a Rust twin in the tracer; the next task empties this list. Its exact size is
/// asserted so nothing is silently skipped.
const PENDING_OPS: [&str; 12] = [
    "buildHasRunKeyAddParts",
    "buildHasRunKeyQueryParts",
    "parseRegQueryDword",
    "buildWineGraphicsQueryParts",
    "buildWineGraphicsSetParts",
    "buildWineGraphicsDeleteParts",
    "parseRegQueryGraphics",
    "isRedistSuccessExit",
    "normaliseSharedRedistOptIn",
    "sharedRedistLedgerKey",
    "buildMonoSupportMsiParts",
    "systemRegHasWineMono",
];

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_else(|| panic!("not a string: {v}"))
}

fn argv(parts: Vec<String>) -> Value {
    Value::Array(parts.into_iter().map(Value::String).collect())
}

fn thrown<T>(
    r: Result<T, gamelib_steambridge::redist::pure::PureError>,
    ok: impl FnOnce(T) -> Value,
) -> Value {
    match r {
        Ok(v) => ok(v),
        Err(e) => json!({ "throws": e.to_string() }),
    }
}

/// The Rust answer to one recorded step, `None` for an op this file does not know.
fn replay(op: &str, input: &Value) -> Option<Value> {
    Some(match op {
        "BOTTLE_WINDOWS_VERSION" => json!(BOTTLE_WINDOWS_VERSION),
        "entryAppliesToBottle" => {
            let entry: InstallScriptEntry = serde_json::from_value(json!({
                "name": "x",
                "minimumHasRunValue": 1,
                "processes": [],
                "requirementOs": input["requirementOs"],
            }))
            .expect("a recorded requirementOs decodes");
            json!(entry_applies_to_bottle(&entry))
        }
        "toBottleWindowsPath" => {
            thrown(to_bottle_windows_path(s(&input["hostPath"])), |p| json!(p))
        }
        "buildRedistProcessCommandParts" => {
            let proc: InstallScriptProcess =
                serde_json::from_value(input["proc"].clone()).expect("a recorded proc decodes");
            let kind: SharedRedistKind =
                serde_json::from_value(input["kind"].clone()).expect("a recorded kind decodes");
            match build_redist_process_command_parts(&proc, kind, s(&input["installDirWin"])) {
                Some(parts) => argv(parts),
                None => Value::Null,
            }
        }
        _ => return None,
    })
}

#[test]
fn redist_pure_replays_every_recorded_vector() {
    let (cases, manifest) = load_family("redist_pure").expect("the redist_pure family loads");
    assert!(
        cases.len() >= REDIST_PURE_CASE_FLOOR && manifest.floor >= REDIST_PURE_CASE_FLOOR,
        "the redist_pure case floor is {REDIST_PURE_CASE_FLOOR}: {} cases, manifest floor {}",
        cases.len(),
        manifest.floor
    );

    let mut compared = 0usize;
    let mut pending = std::collections::BTreeSet::new();
    let mut failures = Vec::new();
    for case in &cases {
        for (i, step) in case.steps().iter().enumerate() {
            let op = step.op();
            if PENDING_OPS.contains(&op) {
                pending.insert(op.to_string());
                continue;
            }
            let Some(answer) = replay(op, step.input()) else {
                panic!(
                    "redist_pure/{}: step {i} is the op `{op}`, which this replay does not know",
                    case.id
                );
            };
            compared += 1;
            if &answer != step.result() {
                failures.push(format!(
                    "redist_pure/{} step {i} ({op}): input {} -> Rust {answer}, TS {}",
                    case.id,
                    step.input(),
                    step.result()
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} vector(s) differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert_eq!(
        pending.len(),
        PENDING_OPS.len(),
        "the pending list must name exactly the ops the family still holds: {pending:?}"
    );
    assert!(compared > 0, "no vector was compared");
    report("redist_pure", compared, REDIST_PURE_VECTOR_FLOOR);
}
