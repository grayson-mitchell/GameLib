//! The redist_run family (95.1-01, 95.1-02) replayed through `ops::dispatch("steambridge_redist_install", ...)`
//! (95.1-08): the shared-redist pass over one per-game bridge bottle.
//!
//! The unit is the recorded STEP, not the case. A step is replayed when the Rust pass answers it today: the
//! settled fast paths and the repair (95.1-08), and (95.1-12) the download, the entry loop, the null display
//! window, the Mono repair and the engine hint, and (95.1-13) the failure arms: a failed, thrown or timed-out
//! installer recorded and backed off, a rejected entry, the retry of an owed HasRunKey mark, and every no-switch
//! case of the null display window. Every other step is in the DEFERRED list below, each with the reason it is
//! there, and the list's length is asserted, so no step is skipped silently. 95.1-16 empties the list.
//!
//! State. A step's ledger is the bottle's whole persisted state, and a recording holds the ledger after every
//! step (`result.ledger`). A step is replayed on the ledger its predecessor left in the recording: a replayed
//! step runs, a deferred one is carried over (its recorded ledger is written, its `before` files are written),
//! so a replayed step after a deferred one starts from exactly what the TypeScript left.
//!
//! A replayed step is held to the recording on five things: the ledger bytes after it (`result.ledger`, or no
//! ledger file), the files it created and removed under the profile, the wine and engine calls it made (each
//! asserted against the next recorded `rust` entry by `common::Scripted`), the recorded `spawns`, and the
//! frontend emits and bus events.
//!
//! Seam translations (not behaviour deltas):
//! - The TypeScript's stock-CrossOver session end spawned `<bin>/wineserver -k` itself, so the recording holds a
//!   `spawns` entry; the Rust asks `engine_bottle_kill_wineserver { bottleName, wineserverBin, extraEnv,
//!   timeoutMs }`. `common::Scripted` holds that call to the spawn (binary, `-k`, bound).
//! - A recorded `abort: "before the call"` is a signal already aborted. The wire op has no abort input: the
//!   app's cancel reaches a run through `steaminstall_cancel` by app id. The replay cancels the app from inside
//!   the opt-in read, which the pass makes after the ledger and before anything else. The other two recorded
//!   aborts land inside the pass and are fired by `Scripted::abort_during`: from the download port (the
//!   TypeScript's abort listener sent `steaminstall_cancel`, which the port consumes; the Rust's cancel is the
//!   run's token) and from the first installer step (which completes, as a running installer is not killed).
//! - A backup of an unreadable ledger is named with the wall clock's stamp, the TypeScript's with its pinned
//!   one, so a file name is compared with the stamp masked.
//! - The engine hint of the session end: the TypeScript hinted CrossOver from the Steam bottle's persisted
//!   engine (none is seeded), the Rust from the game's own CrossOver `wineVersion.bin`. See `Scripted`.
//! - `<HOME>` inside a bottle path (`Z:<HOME>\engine`) is the profile in its backslash form.
//! - A recorded `gate.rejectBackup` makes the TypeScript's backup write fail. The Rust gate is in process, so
//!   the replay makes the bottle folder read-only (a process that can write anyway, root, cannot show the
//!   refusal and is counted apart).
//!
//! - A recorded payload that names the bare shared bottle (`run--nd3-no-switch-shared-bottle`) is a deliberate
//!   delta (T-95.1-12): the TypeScript ran there without switching the display, the Rust op refuses it. The
//!   replay holds the refusal (`bad-args`, no call, nothing written) instead of the recorded install.
//!
//! Unix only: a recorded path is `/`-separated and one seam is a file mode.
#![cfg(unix)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use common::{build_ctx, build_redist_ctx, load_family, report, Case, FakeHome, Scripted, Step};
use gamelib_steambridge::ops;
use gamelib_steambridge::redist::{self, ledger::LEDGER_FILE};
use serde_json::{json, Value};

const OP: &str = "steambridge_redist_install";

/// The floor the test itself carries: lowering `MANIFEST.json` alone cannot weaken it.
const REDIST_RUN_FLOOR: usize = 72;

/// Why a step is not replayed yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Deferral {
    /// The step joined a run in flight (`joinedFirstCall`): the join needs concurrent callers, which a step-by-step
    /// replay cannot make, and it reaches the download as well. Q6's golden delta is recorded by 95.1-16.
    Join,
    /// The recording injected an answer into the TypeScript's gate (`gate.answer`, `gate.rejectGate`). The Rust
    /// gate is in process (`redist_ledger.rs` covers it); there is nothing to inject.
    InjectedGate,
    /// Not an install step (`observeWhileIndexLockHeld`): the index lock is held around the download (95.1-12).
    OtherOp,
}

/// Every recorded step of the family: 93 at the time of writing.
const STEPS_TOTAL: usize = 93;
/// The steps replayed through the op: the settled fast paths, the newer ledger, the unwritable backup, the
/// aborted calls, the display-driver marker repair (95.1-08), (95.1-12) every plain install, offline,
/// download-error, null-display-window and H1/H2 step, and (95.1-13) every failure, backoff, rejection,
/// mark-retry, timeout and no-switch step.
const STEPS_REPLAYED: usize = 87;
/// The DEFERRED list's exact length, and its length by reason.
const DEFERRED_LEN: usize = 6;
const DEFERRED_BY_REASON: [(Deferral, usize); 3] = [
    (Deferral::Join, 3),
    (Deferral::InjectedGate, 2),
    (Deferral::OtherOp, 1),
];

fn app_id(step: &Step) -> String {
    step.input()["appId"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

fn ledger_path(home: &Path, app_id: &str) -> PathBuf {
    home.join("Library/Application Support/CrossOver/Bottles")
        .join(format!("GameLibSteamBridge-{app_id}"))
        .join(LEDGER_FILE)
}

fn injected_gate(case: &Case) -> bool {
    case.seed_config()
        .and_then(|c| c.get("gate"))
        .is_some_and(|g| g.get("answer").is_some() || g.get("rejectGate").is_some())
}

fn rejects_backup(case: &Case) -> bool {
    case.seed_config()
        .and_then(|c| c.get("gate"))
        .is_some_and(|g| g["rejectBackup"] == json!(true))
}

/// Why `step` waits, `None` when the op answers it today.
fn deferral(case: &Case, step: &Step) -> Option<Deferral> {
    if step.op() != "installSteamBridgeSharedRedists" {
        return Some(Deferral::OtherOp);
    }
    if step.result()["joinedFirstCall"] == json!(true) {
        return Some(Deferral::Join);
    }
    if injected_gate(case) {
        return Some(Deferral::InjectedGate);
    }
    None
}

/// Every file under `root`, as a path relative to it.
fn snapshot(root: &Path) -> BTreeSet<String> {
    fn walk(dir: &Path, root: &Path, out: &mut BTreeSet<String>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                walk(&path, root, out);
            } else {
                let relative = path.strip_prefix(root).unwrap_or(&path);
                out.insert(relative.to_string_lossy().into_owned());
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(root, root, &mut out);
    out
}

/// `path` with a backup's stamp replaced by `<STAMP>`: the part of `<name>.v<N>.<stamp>.bak.json` between the
/// version and the extension (the Rust writes the wall clock's stamp, the TypeScript harness a counter).
fn mask_stamp(path: &str) -> String {
    let Some(stem) = path.strip_suffix(".bak.json") else {
        return path.to_string();
    };
    let Some(at) = stem.rfind(".v") else {
        return path.to_string();
    };
    let tail = &stem[at + 2..];
    let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || tail.as_bytes().get(digits) != Some(&b'.') {
        return path.to_string();
    }
    format!("{}.v{}.<STAMP>.bak.json", &stem[..at], &tail[..digits])
}

/// A recorded list of `<HOME>` paths, as sorted paths relative to the profile, stamps masked.
fn recorded_paths(list: &[Value]) -> Vec<String> {
    let mut out: Vec<String> = list
        .iter()
        .filter_map(|p| p.as_str())
        .map(|p| mask_stamp(p.trim_start_matches("<HOME>/")))
        .collect();
    out.sort();
    out
}

/// Writes what the step's `before` holds (known-fix profiles and the like) into the profile.
fn write_before(home: &FakeHome, step: &Step) {
    if let Some(files) = step.input()["before"].as_object() {
        for (relative, text) in files {
            let file = (
                relative.clone(),
                text.as_str().unwrap_or_default().to_string(),
            );
            home.write_files(&BTreeMap::from([file]));
        }
    }
}

/// Carries a deferred step's recorded state over: its `before` files and the ledger it left.
fn carry_over(home: &FakeHome, step: &Step) {
    write_before(home, step);
    let Some(ledger) = step.result().get("ledger") else {
        return;
    };
    let path = ledger_path(home.path(), &app_id(step));
    match ledger.as_str() {
        Some(text) => {
            fs::create_dir_all(path.parent().expect("a bottle folder"))
                .expect("make the bottle folder");
            fs::write(&path, home.expand_text(text)).expect("carry the ledger over");
        }
        None => {
            let _ = fs::remove_file(&path);
        }
    }
}

/// The op's argument object for a step: `opts.allowLogon` becomes `allowLogon`.
fn op_args(home: &FakeHome, step: &Step) -> Value {
    let input = step.input();
    let mut args = json!({
        "appId": input["appId"],
        "bottleSettings": home.expand(&input["bottleSettings"]),
    });
    if let Some(allow) = input["opts"]["allowLogon"].as_bool() {
        args["allowLogon"] = json!(allow);
    }
    args
}

/// What replaying one step did.
enum Replayed {
    Compared,
    /// The refusal could not be shown (a process that can write into a read-only folder).
    Privileged,
}

/// The recorded payload names a bottle other than the app's own per-game one (`run--nd3-no-switch-shared-bottle`
/// addresses the bare shared bottle).
fn names_another_bottle(step: &Step) -> bool {
    let own = format!("GameLibSteamBridge-{}", app_id(step));
    step.input()["bottleSettings"]["wineCrossoverBottle"].as_str() != Some(own.as_str())
}

/// A deliberate delta from the recording (T-95.1-12): the TypeScript ran the redists in the bare shared bottle
/// and simply did not switch its display; the Rust op refuses any bottle that is not the app's own, so the
/// shared bottle can never be addressed. Held to the refusal: the op answers `bad-args`, makes no call, and
/// leaves the profile as it was. The recorded ledger is carried over, as for a deferred step.
fn replay_refusal(id: &str, step: &Step, home: &FakeHome, scripted: &Arc<Scripted>) -> Replayed {
    let before = snapshot(home.path());
    let bridge = build_ctx(scripted, home);
    let answer = ops::dispatch(OP, Some(&bridge), &[op_args(home, step)]);
    assert_eq!(
        answer,
        Err(format!("{OP}:bad-args")),
        "{id}: a bottle that is not the app's own is refused"
    );
    if let Err(problems) = scripted.finish() {
        panic!(
            "{id}: the refused op made a call:\n  {}",
            problems.join("\n  ")
        );
    }
    assert_eq!(
        snapshot(home.path()),
        before,
        "{id}: a refused op wrote nothing"
    );
    carry_over(home, step);
    Replayed::Compared
}

fn replay_step(
    case: &Case,
    index: usize,
    step: &Step,
    home: &FakeHome,
    scripted: &Arc<Scripted>,
) -> Replayed {
    let id = format!("{}#{index}", case.id);
    write_before(home, step);
    if names_another_bottle(step) {
        return replay_refusal(&id, step, home, scripted);
    }
    let bottle = ledger_path(home.path(), &app_id(step))
        .parent()
        .expect("a bottle folder")
        .to_path_buf();

    if rejects_backup(case) {
        fs::set_permissions(&bottle, fs::Permissions::from_mode(0o555))
            .expect("make the bottle read-only");
        let can_write_anyway = fs::write(bottle.join("probe"), b"x").is_ok();
        let _ = fs::remove_file(bottle.join("probe"));
        if can_write_anyway {
            fs::set_permissions(&bottle, fs::Permissions::from_mode(0o755))
                .expect("restore the mode");
            return Replayed::Privileged;
        }
    }

    scripted.begin(step);
    scripted.cancel_on_opt_in(step.input()["abort"] == json!("before the call"));
    scripted.abort_during(step.input()["abort"].as_str(), &app_id(step));
    let before = snapshot(home.path());
    let bridge = build_ctx(scripted, home);
    let answer = ops::dispatch(OP, Some(&bridge), &[op_args(home, step)]);
    let after = snapshot(home.path());
    scripted.cancel_on_opt_in(false);
    if rejects_backup(case) {
        fs::set_permissions(&bottle, fs::Permissions::from_mode(0o755)).expect("restore the mode");
    }

    let answer = answer.unwrap_or_else(|e| panic!("{id}: the op refused: {e}"));
    if step.input()["abort"] == json!("before the call") {
        assert_eq!(answer["status"], json!("cancelled"), "{id}");
    }
    if case.id.contains("nd3-restore-failure") {
        // The repair verified and the ledger is settled at this opt-in: the pass ends on the fast path.
        assert_eq!(answer["status"], json!("settled"), "{id}");
    }
    if rejects_backup(case) || case.id.contains("leaves-newer") {
        assert_eq!(answer["status"], json!("skipped"), "{id}");
    }

    if let Err(problems) = scripted.finish() {
        panic!(
            "{id}: the calls differ from the recording:\n  {}",
            problems.join("\n  ")
        );
    }

    let path = ledger_path(home.path(), &app_id(step));
    match step.result()["ledger"].as_str() {
        Some(text) => assert_eq!(
            fs::read_to_string(&path).ok(),
            Some(home.expand_text(text)),
            "{id}: the ledger differs from the recording"
        ),
        None => assert!(
            !path.exists(),
            "{id}: a ledger was written, the recording holds none"
        ),
    }

    let created: Vec<String> = after.difference(&before).map(|p| mask_stamp(p)).collect();
    let removed: Vec<String> = before.difference(&after).map(|p| mask_stamp(p)).collect();
    assert_eq!(
        created,
        recorded_paths(&step.files_created()),
        "{id}: files created"
    );
    assert_eq!(
        removed,
        recorded_paths(&step.files_removed()),
        "{id}: files removed"
    );
    Replayed::Compared
}

#[test]
fn every_step_the_pass_answers_replays_and_every_other_step_is_counted() {
    let (cases, manifest) = load_family("redist_run").expect("the redist_run family loads");
    assert!(manifest.count >= REDIST_RUN_FLOOR && manifest.floor >= REDIST_RUN_FLOOR);
    assert_eq!(cases.len(), manifest.count);

    let mut deferred: Vec<(String, Deferral)> = Vec::new();
    let (mut compared, mut privileged, mut total) = (0usize, 0usize, 0usize);
    for case in &cases {
        let home = FakeHome::for_case(case);
        let scripted = Scripted::new(case, &home);
        redist::install_for_test(Arc::new(build_redist_ctx(&scripted, &home)));
        for (index, step) in case.steps().iter().enumerate() {
            total += 1;
            match deferral(case, step) {
                Some(reason) => {
                    deferred.push((format!("{}#{index}", case.id), reason));
                    carry_over(&home, step);
                }
                None => match replay_step(case, index, step, &home, &scripted) {
                    Replayed::Compared => compared += 1,
                    Replayed::Privileged => {
                        privileged += 1;
                        carry_over(&home, step);
                    }
                },
            }
        }
        redist::reset_for_test();
    }

    assert_eq!(
        total, STEPS_TOTAL,
        "the recording grew or shrank: re-count the DEFERRED list"
    );
    assert_eq!(
        compared + privileged,
        STEPS_REPLAYED,
        "replayed steps: {compared} compared, {privileged} unprovable here"
    );
    assert_eq!(
        deferred.len(),
        DEFERRED_LEN,
        "DEFERRED is {} steps; a step moved without the count being updated:\n{deferred:#?}",
        deferred.len()
    );
    assert_eq!(compared + privileged + deferred.len(), total);
    for (reason, expected) in DEFERRED_BY_REASON.iter().filter(|(_, n)| *n > 0) {
        let got = deferred.iter().filter(|(_, r)| r == reason).count();
        assert_eq!(got, *expected, "DEFERRED by reason {reason:?}");
    }
    assert!(
        compared >= 1,
        "no step was compared: the replay would pass vacuously"
    );
    report("redist_run", compared, STEPS_REPLAYED);
}
