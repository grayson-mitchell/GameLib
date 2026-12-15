//! The redist_run family (95.1-01, 95.1-02) replayed through `ops::dispatch("steambridge_redist_install", ...)`
//! (95.1-08): the shared-redist pass over one per-game bridge bottle.
//!
//! The unit is the recorded STEP, not the case. Every step is replayed (95.1-16 closed the last six) except
//! the one that is not an install step and is held by another crate's replay, and the replay counts each
//! treatment exactly, so no step moves between them silently:
//! - 92 steps replay through the op against the recording: the settled fast paths and the repair, the download,
//!   the entry loop, the null display window, the Mono repair and the engine hint, the failure arms, the aborts
//!   (a cancel reaches a run through `steaminstall_cancel` by app id, `cancel_tracked_app`), the covered joins,
//!   the two injected-gate steps (as their in-process equivalents) and the Q6 join delta;
//! - 1 step is delegated (`observeWhileIndexLockHeld`, see below).
//!
//! The single flight (Q6, 95.1-08). A `joinedFirstCall` step is a call that arrived while another was in flight.
//! A joiner the leader covers (it does not need `allowLogon`, or the leader had it) gets the leader's answer and
//! makes no call of its own: the replay runs the two on two threads, holds the leader's download until the joiner
//! has joined (`redist::flight_joiners`), and holds both to the recording. A joiner that needs `allowLogon` while
//! the leader lacked it waits for the leader and then runs a pass of its own: the TypeScript handed it the
//! leader's answer, which for a caller that may open Steam was the bug (Pitfall 5). That is the one documented
//! delta of this family (`redist_run/deltas.json`, [`DELTAS`]): the expectation is the recording plus one more
//! `steaminstall_shared_redist` call with the recorded args except `allowLogon: true`, answered with the case's
//! recorded reply, and never typed by hand.
//!
//! The injected gate. The TypeScript asked Rust for the ledger's version gate over rustInvoke, and two cases
//! injected the answer (`gate.answer: "newer"`, `gate.rejectGate`). The Rust gate is in process, so nothing can
//! be injected; the replay builds the condition the injected answer stood for and holds the pass to the same
//! recording: a ledger a newer build wrote (the `version` member bumped, the recorded ledger bumped alike) is
//! skipped untouched, and a ledger that cannot be read at all (a directory at the ledger path) is skipped
//! untouched; both answer `skipped`, make no call and write nothing.
//!
//! The delegated step. `observeWhileIndexLockHeld` is not an install step: it observed the index lock the
//! download holds. That lock is `gamelib-steaminstall`'s (95.1-04), replayed by its own golden
//! (`redist--concurrent-same-cache-fifo`); this replay asserts that recording still exists and holds the
//! recorded observation.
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
use std::time::{Duration, Instant};

use common::{build_ctx, build_redist_ctx, load_family, report, Case, FakeHome, Scripted, Step};
use gamelib_steambridge::ops;
use gamelib_steambridge::redist::{self, ledger::LEDGER_FILE};
use serde_json::{json, Value};

const OP: &str = "steambridge_redist_install";

/// The floor the test itself carries: the recorder's own case floor (`REDIST_RUN_FLOOR` in
/// `src/backend/__tests__/oracle/steamBridgeRedistRun.oracle.test.ts`), so lowering `MANIFEST.json` alone cannot
/// weaken it. Every case holds at least one step, so the compared steps are at least this many.
const REDIST_RUN_FLOOR: usize = 72;

/// Every recorded step of the family: 93 at the time of writing.
const STEPS_TOTAL: usize = 93;
/// The steps replayed through the op against the recording (or its derived expectation).
const STEPS_REPLAYED: usize = 92;
/// The steps held by another crate's replay (see the module docs).
const STEPS_DELEGATED: usize = 1;
/// The recording the delegated step's lock is replayed by, relative to this crate.
const LOCK_GOLDEN: &str =
    "../gamelib-steaminstall/tests/fixtures/golden/redist/redist--concurrent-same-cache-fifo.json";

/// The cases replayed as a documented delta from the recording (`redist_run/deltas.json`, 95.1-16, Q6).
const DELTAS: [&str; 1] = ["run--join-allowlogon-after-play"];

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

/// What a recorded injected gate stood for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gate {
    /// `gate.answer: "newer"`: the ledger is from a newer build.
    Newer,
    /// `gate.rejectGate`: the gate could not be asked, so the ledger cannot be read.
    Unreadable,
}

fn injected_gate(case: &Case) -> Option<Gate> {
    let gate = case.seed_config()?.get("gate")?;
    if gate.get("answer").is_some() {
        Some(Gate::Newer)
    } else if gate.get("rejectGate").is_some() {
        Some(Gate::Unreadable)
    } else {
        None
    }
}

/// A ledger text as a newer build would have written it: the `version` member one higher.
fn from_a_newer_build(text: &str) -> String {
    assert!(
        text.contains("\"version\":1"),
        "the recorded ledger has no compact `version` member"
    );
    text.replacen("\"version\":1", "\"version\":2", 1)
}

fn rejects_backup(case: &Case) -> bool {
    case.seed_config()
        .and_then(|c| c.get("gate"))
        .is_some_and(|g| g["rejectBackup"] == json!(true))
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

/// The ledger text a step is expected to leave, `None` for no ledger file.
fn want_ledger(step: &Step, gate: Option<Gate>) -> Option<String> {
    let text = step.result()["ledger"].as_str()?;
    Some(match gate {
        Some(Gate::Newer) => from_a_newer_build(text),
        _ => text.to_string(),
    })
}

/// Holds the profile to what `steps` recorded, after they ran from the profile as `before` found it: the
/// ledger the last of them left, and the files they created and removed together.
fn check_profile(
    id: &str,
    home: &FakeHome,
    steps: &[&Step],
    gate: Option<Gate>,
    before: &BTreeSet<String>,
    after: &BTreeSet<String>,
) {
    let last = steps.last().expect("a step");
    let path = ledger_path(home.path(), &app_id(last));
    match want_ledger(last, gate) {
        Some(text) => assert_eq!(
            fs::read_to_string(&path).ok(),
            Some(home.expand_text(&text)),
            "{id}: the ledger differs from the recording"
        ),
        None => assert!(
            !path.exists(),
            "{id}: a ledger was written, the recording holds none"
        ),
    }
    let created: Vec<String> = after.difference(before).map(|p| mask_stamp(p)).collect();
    let removed: Vec<String> = before.difference(after).map(|p| mask_stamp(p)).collect();
    let mut want_created = Vec::new();
    let mut want_removed = Vec::new();
    for step in steps {
        want_created.extend(step.files_created());
        want_removed.extend(step.files_removed());
    }
    assert_eq!(
        created,
        recorded_paths(&want_created),
        "{id}: files created"
    );
    assert_eq!(
        removed,
        recorded_paths(&want_removed),
        "{id}: files removed"
    );
}

/// Makes the profile the condition an injected gate stood for. Called after the step's `before` files are
/// written and before the profile is measured, so the preparation is not a file the pass created.
fn prepare_gate(gate: Gate, home: &FakeHome, step: &Step) {
    let path = ledger_path(home.path(), &app_id(step));
    let seeded = fs::read_to_string(&path).expect("the seeded ledger");
    match gate {
        Gate::Newer => {
            fs::write(&path, from_a_newer_build(&seeded)).expect("write the newer ledger")
        }
        Gate::Unreadable => {
            fs::remove_file(&path).expect("remove the seeded ledger");
            fs::create_dir(&path).expect("a directory at the ledger path");
        }
    }
}

fn replay_step(
    case: &Case,
    index: usize,
    step: &Step,
    expected: &Step,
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

    let gate = injected_gate(case);
    if let Some(gate) = gate {
        prepare_gate(gate, home, step);
    }
    scripted.begin(expected);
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
    if gate == Some(Gate::Unreadable) {
        // Nothing was written over what could not be read: the directory is still there.
        let path = ledger_path(home.path(), &app_id(step));
        assert!(path.is_dir(), "{id}: the unreadable ledger was replaced");
        fs::remove_dir(&path).expect("remove the directory");
        fs::write(
            &path,
            home.expand_text(step.result()["ledger"].as_str().expect("a ledger")),
        )
        .expect("put the recorded ledger back");
    }

    let answer = answer.unwrap_or_else(|e| panic!("{id}: the op refused: {e}"));
    if step.input()["abort"] == json!("before the call") {
        assert_eq!(answer["status"], json!("cancelled"), "{id}");
    }
    if case.id.contains("nd3-restore-failure") {
        // The repair verified and the ledger is settled at this opt-in: the pass ends on the fast path.
        assert_eq!(answer["status"], json!("settled"), "{id}");
    }
    if rejects_backup(case) || case.id.contains("leaves-newer") || gate.is_some() {
        assert_eq!(answer["status"], json!("skipped"), "{id}");
    }

    if let Err(problems) = scripted.finish() {
        panic!(
            "{id}: the calls differ from the recording:\n  {}",
            problems.join("\n  ")
        );
    }
    check_profile(&id, home, &[expected], gate, &before, &after);
    Replayed::Compared
}

/// A joiner the leader covers (95.1-08, Q6): it gets the leader's answer and makes no call of its own.
/// `leader` and `joiner` are two consecutive recorded steps; the replay runs them on two threads, holds the
/// leader's download until the joiner has joined its flight, and holds the pair to the recording as one:
/// the leader's calls, emits and files, the joiner's none, the ledger the joiner's step left, and one answer
/// for both.
fn replay_join(
    case: &Case,
    index: usize,
    leader: &Step,
    joiner: &Step,
    home: &FakeHome,
    scripted: &Arc<Scripted>,
) {
    let id = format!("{}#{index}+{}", case.id, index + 1);
    for quiet in [
        joiner.rust(),
        joiner.emits(),
        joiner.bus(),
        joiner.opens(),
        joiner.spawns(),
    ] {
        assert!(quiet.is_empty(), "{id}: the recorded joiner made a call");
    }
    write_before(home, leader);
    write_before(home, joiner);
    scripted.begin(leader);
    let release = scripted.hold_download();
    let before = snapshot(home.path());
    let bridge = build_ctx(scripted, home);
    let app = app_id(leader);
    let wait_until = |done: &dyn Fn() -> bool, what: &str| {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(
                Instant::now() < deadline,
                "{id}: timed out waiting for {what}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let (led, joined) = std::thread::scope(|scope| {
        let led = scope.spawn(|| ops::dispatch(OP, Some(&bridge), &[op_args(home, leader)]));
        wait_until(
            &|| redist::flight_joiners(&app).is_some(),
            "the leader's flight",
        );
        let joined = scope.spawn(|| ops::dispatch(OP, Some(&bridge), &[op_args(home, joiner)]));
        wait_until(
            &|| redist::flight_joiners(&app).is_some_and(|n| n >= 1),
            "the joiner to join",
        );
        release.send(()).expect("release the download");
        (
            led.join().expect("the leader thread"),
            joined.join().expect("the joiner thread"),
        )
    });
    let after = snapshot(home.path());
    let led = led.unwrap_or_else(|e| panic!("{id}: the leader refused: {e}"));
    let joined = joined.unwrap_or_else(|e| panic!("{id}: the joiner refused: {e}"));
    assert_eq!(
        led, joined,
        "{id}: a covered joiner answers the leader's answer"
    );
    if let Err(problems) = scripted.finish() {
        panic!(
            "{id}: the calls differ from the recording:\n  {}",
            problems.join("\n  ")
        );
    }
    check_profile(&id, home, &[leader, joiner], None, &before, &after);
}

/// The recorded step as the Rust is expected to replay it. Only the Q6 delta differs from the recording: the
/// joiner that needs `allowLogon` after a leader that lacked it runs a pass of its own, so it makes the
/// leader's one download call again, with `allowLogon: true`, and is answered the recorded reply. Derived from
/// the recording, never typed.
fn q6_expected_step(leader: &Step, joiner: &Step) -> Step {
    let downloads: Vec<Value> = leader
        .rust()
        .into_iter()
        .filter(|e| e["channel"] == json!("steaminstall_shared_redist"))
        .collect();
    assert_eq!(
        downloads.len(),
        1,
        "the Q6 derivation needs the leader's one download call"
    );
    assert!(
        leader.input()["opts"]["allowLogon"] != json!(true)
            && joiner.input()["opts"]["allowLogon"] == json!(true),
        "the Q6 derivation is for a joiner that needs logon after a leader without it"
    );
    let mut call = downloads[0].clone();
    call["args"][0]["allowLogon"] = json!(true);
    let mut value = joiner.value.clone();
    value["rust"] = json!([call]);
    Step { value }
}

/// How the replay treats a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Treatment {
    /// Replayed as recorded.
    Plain,
    /// The leader of a covered join: replayed with the step after it, on two threads.
    CoveredJoinLeader,
    /// The joiner of a covered join, replayed with the leader before it.
    CoveredJoiner,
    /// A joiner that needs `allowLogon` after a leader without it (the Q6 delta).
    Q6,
    /// Not an install step: held by another crate's replay.
    Delegated,
}

fn is_join(step: &Step) -> bool {
    step.result()["joinedFirstCall"] == json!(true)
}

fn treatment(steps: &[Step], index: usize) -> Treatment {
    let step = &steps[index];
    if step.op() != "installSteamBridgeSharedRedists" {
        return Treatment::Delegated;
    }
    if is_join(step) {
        let leader = &steps[index - 1];
        return if step.input()["opts"]["allowLogon"] == json!(true)
            && leader.input()["opts"]["allowLogon"] != json!(true)
        {
            Treatment::Q6
        } else {
            Treatment::CoveredJoiner
        };
    }
    if steps.get(index + 1).is_some_and(is_join)
        && treatment(steps, index + 1) == Treatment::CoveredJoiner
    {
        return Treatment::CoveredJoinLeader;
    }
    Treatment::Plain
}

#[test]
fn every_step_replays_and_the_one_not_an_install_step_is_held_by_its_own_crate() {
    let (cases, manifest) = load_family("redist_run").expect("the redist_run family loads");
    assert!(manifest.count >= REDIST_RUN_FLOOR && manifest.floor >= REDIST_RUN_FLOOR);
    assert_eq!(cases.len(), manifest.count);

    let mut delegated: Vec<String> = Vec::new();
    let mut q6: Vec<String> = Vec::new();
    let (mut compared, mut privileged, mut total) = (0usize, 0usize, 0usize);
    for case in &cases {
        let home = FakeHome::for_case(case);
        let scripted = Scripted::new(case, &home);
        redist::install_for_test(Arc::new(build_redist_ctx(&scripted, &home)));
        let steps = case.steps();
        for (index, step) in steps.iter().enumerate() {
            total += 1;
            match treatment(&steps, index) {
                Treatment::Delegated => {
                    delegated.push(format!("{}#{index}", case.id));
                    assert_eq!(step.op(), "observeWhileIndexLockHeld", "{}", case.id);
                    assert_eq!(step.result()["lockHeld"], json!(true), "{}", case.id);
                    carry_over(&home, step);
                }
                Treatment::CoveredJoinLeader => {
                    replay_join(case, index, step, &steps[index + 1], &home, &scripted);
                    compared += 1;
                }
                Treatment::CoveredJoiner => compared += 1,
                Treatment::Q6 => {
                    q6.push(case.id.clone());
                    let expected = q6_expected_step(&steps[index - 1], step);
                    match replay_step(case, index, step, &expected, &home, &scripted) {
                        Replayed::Compared => compared += 1,
                        Replayed::Privileged => privileged += 1,
                    }
                }
                Treatment::Plain => match replay_step(case, index, step, step, &home, &scripted) {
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
        "the recording grew or shrank: re-count the treatments"
    );
    assert_eq!(
        compared + privileged,
        STEPS_REPLAYED,
        "replayed steps: {compared} compared, {privileged} unprovable here"
    );
    assert_eq!(delegated.len(), STEPS_DELEGATED, "{delegated:#?}");
    assert_eq!(compared + privileged + delegated.len(), total);
    assert_eq!(q6, DELTAS, "the Q6 delta is exactly the documented cases");
    assert!(
        compared >= REDIST_RUN_FLOOR,
        "compared {compared} steps, the floor is {REDIST_RUN_FLOOR}"
    );
    assert!(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(LOCK_GOLDEN)
            .is_file(),
        "the recording that replays the index lock is gone: {LOCK_GOLDEN}"
    );
    report("redist_run", compared, STEPS_REPLAYED);
}

/// `redist_run/deltas.json` names exactly the cases [`DELTAS`] replays differently, each with a reason.
#[test]
fn the_documented_redist_run_deltas_are_exactly_those_this_replay_treats_differently() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(common::GOLDEN_ROOT)
        .join("redist_run")
        .join("deltas.json");
    let text = fs::read_to_string(&path).expect("redist_run/deltas.json exists");
    let deltas: Value = serde_json::from_str(&text).expect("deltas.json is JSON");
    let deltas = deltas.as_object().expect("deltas.json is an object");
    let mut named: Vec<&str> = deltas.keys().map(String::as_str).collect();
    named.sort_unstable();
    let mut table = DELTAS.to_vec();
    table.sort_unstable();
    assert_eq!(named, table);
    for (case, reason) in deltas {
        let reason = reason.as_str().unwrap_or_default();
        assert!(reason.len() > 80, "{case}: a delta carries its reason");
        for needle in ["95.1-16", "Q6", "Pitfall 5"] {
            assert!(reason.contains(needle), "{case}: the reason names {needle}");
        }
    }
}

/// The Q6 expectation is the recording with one thing changed: the joiner makes the leader's download call
/// again with `allowLogon: true`. Nothing else of the step is touched.
#[test]
fn the_q6_expectation_is_the_recording_plus_one_download_call_with_allow_logon() {
    let (cases, _) = load_family("redist_run").expect("the redist_run family loads");
    let case = cases
        .iter()
        .find(|c| c.id == DELTAS[0])
        .expect("the delta case is recorded");
    let steps = case.steps();
    assert_eq!(treatment(&steps, 1), Treatment::Q6);
    let derived = q6_expected_step(&steps[0], &steps[1]);
    let call = &derived.rust()[0];
    let recorded = &steps[0].rust()[0];
    assert_eq!(call["channel"], recorded["channel"]);
    assert_eq!(call["reply"], recorded["reply"]);
    let mut args = recorded["args"].clone();
    args[0]["allowLogon"] = json!(true);
    assert_eq!(call["args"], args);
    assert_eq!(derived.rust().len(), 1);
    assert!(
        steps[1].rust().is_empty(),
        "the recording holds no call there"
    );
    for member in [
        "op", "input", "result", "emits", "bus", "opens", "spawns", "files", "atMs",
    ] {
        assert_eq!(derived.value[member], steps[1].value[member], "{member}");
    }
}
