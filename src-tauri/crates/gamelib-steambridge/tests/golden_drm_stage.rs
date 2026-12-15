//! The `drm_stage` family (97.1-08) replayed through `gamelib_steambridge::drm::stage`: the DRM bottle stage
//! (`stage_drm_bottle`), held to the goldens `steamBridgeDrmStage.oracle.test.ts` recorded from `stageDrmBottle.ts` (record
//! before port, 95 D-03). The replay runs the real Rust over a fake HOME with the stage's three effect ports answered from
//! each step's recording: the wine `reg add` ([`common::drm_stage::ScriptedReg`]), the bottle's processes
//! ([`common::drm_stage::ScriptedProcs`]) and the depot select of a missing original
//! ([`common::drm_stage::ScriptedDepot`]). The shape of a recorded step, and how a port departure fails the case, is in
//! `tests/common/drm_stage.rs`.
//!
//! **Deltas** ([`DELTAS`]): where the Rust answers differently from a recording on purpose, the case is named here with the
//! cause the Rust gives instead, and the replay holds the Rust to it. A delta is never a re-record.
//!
//! - **`GAMELIB_DRM_STAGE_FIRST_TIMEOUT_MS` is not ported (assumption A4).** The TypeScript read this variable in a dev
//!   (unpackaged) sidecar to shorten the first `reg add` attempt so the live gate could force the retry path. Nothing in
//!   the Rust reads it: no UAT item names it (grep of `.planning/phases/97*`), the app has no users to ask, and the retry
//!   path it exercised is pinned instead by the recorded cases that script a timed-out `reg add` (the first call times out,
//!   the second passes; both time out). The TypeScript's own cases that set the variable (a forced attempt 0, an ignored
//!   packaged value) are not recorded, so no golden reads it.
//! - **Own bottle only.** The TypeScript staged any sanitised bottle name; the Rust refuses any bottle that is not the app's
//!   own `GameLibSteamBridge-<appId>` before any write (T-97.1-28). No recorded case stages another bottle, so the check is
//!   pinned by the stage's own unit tests, not by a delta.
//! - **The stage session's leftover kill.** After a timed-out `reg add` the TypeScript ended the session with
//!   `wineserver -k` and then `SIGKILL`ed each process it found by `ps -E` and an `lsof` cwd match. The Rust ends the
//!   session through `bottle::stop::end_session_with`, whose engine ops `wineserver -k` and then reap the prefix's survivors
//!   (`engine_bottle_reap_survivors`, scope `all`), the one owner of that kill; nothing in `drm/` signals a process of its
//!   own (the Rust shutdown contract).
//! - **The stage log's output is delivered at exit.** `run_wine_command` returns the session's output once the command
//!   ended; the TypeScript streamed it chunk by chunk (`onOutput`). A timed-out command's output is not delivered.
//! - **Wine's stderr is not part of the cause: WR-04, 97.1-13.** The TypeScript put the first 120 characters of a failed
//!   `reg add`'s stderr in the cause (`... failed code=1 stderr=boom`); wine prints bottle paths there, and the cause is
//!   logged and emitted as the notice's cause token (T-28-04). The Rust answers `reg add {name} failed code={n}`; the stderr
//!   goes to the private stage wine log only. Three recorded cases carry it and replay through
//!   [`common::drm_stage::STAGE_CASE_DELTAS`], which the log-hygiene test holds the Rust to as well.
//!
//! Unix only: the fake HOME's links and the bottle's layout need the unix API.
#![cfg(unix)]

mod common;

use std::path::{Path, PathBuf};

use common::drm_stage::{replay_case, STAGE_CASE_DELTAS};
use common::{load_family_in, report};
use serde_json::json;

const FAMILY: &str = "drm_stage";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const DRM_STAGE_FLOOR: usize = 40;

/// The documented deltas (97.1-08): what the Rust does not do, or does differently, from the TypeScript, and why. Each is a
/// decision, never a re-record; the module doc says more.
const DELTAS: [(&str, &str); 5] = [
    (
        "GAMELIB_DRM_STAGE_FIRST_TIMEOUT_MS",
        "the dev-only first-attempt timeout override is not ported (assumption A4): no UAT item names it, the app has no users, \
         and the retry path is pinned by the recorded scripted-timeout cases; nothing under `src/` reads or names it",
    ),
    (
        "own bottle only",
        "the stage refuses any bottle but GameLibSteamBridge-<appId> before any write (T-97.1-28); pinned by the stage's unit tests",
    ),
    (
        "the stage session's leftover kill",
        "the TypeScript's lsof and ps SIGKILL of leftovers is the engine's reap_survivors after wineserver -k; nothing in drm/ signals a process",
    ),
    (
        "the stage log's output",
        "run_wine_command returns the session's output at exit; the TypeScript streamed chunks; a timed-out command's output is not delivered",
    ),
    (
        "wine's stderr is not part of the cause",
        "the cause is `reg add {name} failed code={n}`; the stderr stays in the private stage wine log (WR-04, T-97.1-49, 97.1-13)",
    ),
];

/// The cases the Rust answers differently from on purpose, each with the cause the Rust answers instead: the one table the
/// log-hygiene test uses too.
const CASE_DELTAS: [(&str, &str); 3] = STAGE_CASE_DELTAS;

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(common::GOLDEN_ROOT)
}

#[test]
fn the_drm_stage_goldens_replay_through_the_rust_bottle_stage() {
    let (cases, manifest) =
        load_family_in(&golden_root(), FAMILY).expect("the drm_stage family loads");
    assert!(
        cases.len() >= DRM_STAGE_FLOOR && manifest.floor >= DRM_STAGE_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {DRM_STAGE_FLOOR}",
        cases.len(),
        manifest.floor
    );
    let mut failures: Vec<String> = Vec::new();
    let mut steps = 0;
    for case in &cases {
        match replay_case(case, &CASE_DELTAS) {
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
        .find(|c| c.id == "drm_stage--fresh-bottle")
        .expect("the recorded fresh bottle case");
    case.value["steps"][0]["result"]["registryWritten"] = json!(false);
    let problems =
        replay_case(&case, &CASE_DELTAS).expect_err("a tampered recording must fail the replay");
    assert!(
        problems.iter().all(|m| m.contains(&case.id)),
        "{problems:?}"
    );
}

/// Each stderr delta is live (T-97.1-50): the case replayed with an empty table fails, so a delta cannot rot into a dead
/// entry, and the failure names the recorded stderr clause the Rust no longer answers.
#[test]
fn every_stderr_delta_is_needed_to_replay_its_case() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    for (id, cause) in CASE_DELTAS {
        let case = cases
            .iter()
            .find(|c| c.id == id)
            .unwrap_or_else(|| panic!("the recorded case {id}"));
        assert!(replay_case(case, &CASE_DELTAS).is_ok(), "{id} replays");
        let problems = replay_case(case, &[]).expect_err(id);
        assert!(
            problems.iter().any(|m| m.contains("stderr=")),
            "{id}: {problems:?}"
        );
        assert!(!cause.contains("stderr"), "{id}: the delta holds no stderr");
    }
}

/// A recorded `reg add` the Rust makes differently, and a recorded one it never makes, each fail the replay too.
#[test]
fn a_tampered_reg_add_fails_the_replay() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let case = cases
        .into_iter()
        .find(|c| c.id == "drm_stage--fresh-bottle")
        .expect("the recorded fresh bottle case");
    let mut argv = case.clone();
    argv.value["steps"][0]["spawns"][1]["argv"][4] = json!("Other");
    let problems =
        replay_case(&argv, &CASE_DELTAS).expect_err("a tampered argv must fail the replay");
    assert!(problems.iter().any(|m| m.contains("Other")), "{problems:?}");
    let mut extra = case;
    let first = extra.value["steps"][0]["spawns"][0].clone();
    extra.value["steps"][0]["spawns"]
        .as_array_mut()
        .expect("the recorded spawns")
        .push(first);
    let problems =
        replay_case(&extra, &CASE_DELTAS).expect_err("a missing reg add must fail the replay");
    assert!(
        problems.iter().any(|m| m.contains("never made")),
        "{problems:?}"
    );
}

/// The dropped variable is read by nothing: no source file under `src/` names it, and no recorded case sets or reads it.
#[test]
fn the_dropped_first_timeout_variable_is_named_only_by_the_delta_table() {
    let name = DELTAS[0].0;
    let mut stack = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("list the source").flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).expect("read a source file");
                assert!(!text.contains(name), "{} names {name}", path.display());
            }
        }
    }
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    for case in &cases {
        assert!(
            !case.value.to_string().contains(name),
            "{} names {name}",
            case.id
        );
    }
}
