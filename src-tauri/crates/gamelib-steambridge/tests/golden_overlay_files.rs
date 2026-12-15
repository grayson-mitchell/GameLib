//! The `overlay_files` family (97.2-02) replayed through `gamelib_steambridge::overlay::{inputs, wine_log}`: the overlay's
//! file effects, held to the goldens `steamBridgeOverlayFiles.oracle.test.ts` recorded from `checkOverlayInputs`
//! (`overlayLaunch.ts`) and `openOverlayWineLog` (`overlayWineLog.ts`).
//!
//! **What a recorded step is.** One call over a fresh slot of a fake HOME (`<HOME>/overlay-files/s<step index>`), seeded
//! from the step's `input.seed` the way `steamBridgeOracle/overlayRig.ts` seeds it (the layout is a contract with the
//! rig, spelled out there). After the call the slot's tree manifest (`common::tree::tree_manifest`) must equal the
//! recording's `tree`.
//! - `check_overlay_inputs`: `input.seed` is `{ loader, renderer, shim }` (each `file`, `dir`, `missing`, `symlink-to-file`
//!   or `symlink-dangling`); the answer is `{ status: 'ok' }` or `{ status: 'error', step, cause }`;
//! - `prepare_overlay_wine_log`: `input` is `{ seed: { root, existing? }, appId, now }` (`relativeRoot: true` hands the
//!   Rust a relative app folder); the answer is `{ path, rootMode }`: the new log relative to the trace root or `null`,
//!   and the trace root's permission bits in octal when it is a real directory afterwards, else `null`.
//!
//! Every step of every case must be an op this file knows: an op it does not know fails the replay, so a recorded step
//! can never be skipped.
//!
//! **Deltas** (`overlay_files/deltas.json`, [`DELTAS`]): where the Rust differs from a recording on purpose, the case is
//! named here and in the file with its reason. A delta is never a re-record.
//! - `op-open` (RESEARCH delta 4, D-11): the TypeScript created the log itself (an exclusive open, then closed); the Rust
//!   `prepare_overlay_wine_log` answers the path only and the launch op's own `O_NOFOLLOW` open
//!   (`prod::BoundedWineLog::open`) creates the file. A case that answers a path therefore carries this delta, and the
//!   replay opens the answered path with the op's open before it compares the recorded tree. A case that is not in the
//!   table and answers a path fails on its tree: nothing opened the log.
//! - `fixed-words` (RESEARCH delta 3, T-28-04): the TypeScript logged a thrown error's text, which carries an absolute path
//!   (`mkdir '<path>'`). The Rust logs fixed words. The answer and the tree are the recorded ones;
//!   `the_refusal_warnings_are_fixed_words_and_name_no_path` holds the Rust's warnings to the fixed shape over these
//!   cases and hostile arms.
//!
//! **The two-profile rule.** This is the isolated half: every tree is seeded in a fresh temp directory, nothing reads the
//! operator's profile. The read-only real-profile arm of the input checks is `real_crossover.rs`.

#![cfg(unix)]

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};

use common::{load_family_in, report, Case, FakeHome, Step};
use gamelib_steambridge::head::wine_log::trace_roots;
use gamelib_steambridge::overlay::inputs::check_overlay_inputs;
use gamelib_steambridge::overlay::wine_log::prepare_overlay_wine_log;
use gamelib_steambridge::prod::BoundedWineLog;
use serde_json::{json, Value};

const FAMILY: &str = "overlay_files";

/// The floor the test itself carries (82 D-05): lowering `MANIFEST.json` alone cannot weaken it. The recorded count of the
/// family: every case is replayed.
const OVERLAY_FILES_FLOOR: usize = 22;

/// The reason word of the delta that moves the file's creation to the launch op's open.
const OP_OPEN: &str = "op-open";

/// The reason word of the delta that replaces a thrown error's text with fixed words.
const FIXED_WORDS: &str = "fixed-words";

/// The cases the Rust differs from on purpose, with the kind of difference (see `deltas.json`).
const DELTAS: [(&str, &str); 11] = [
    (
        "overlay_files--wine-log-a-dangling-linked-root-is-refused",
        FIXED_WORDS,
    ),
    (
        "overlay_files--wine-log-a-root-that-is-a-file-is-refused",
        FIXED_WORDS,
    ),
    (
        "overlay_files--wine-log-an-entry-already-at-the-new-path-is-refused",
        FIXED_WORDS,
    ),
    (
        "overlay_files--wine-log-keeps-every-log-while-fewer-than-eight",
        OP_OPEN,
    ),
    (
        "overlay_files--wine-log-keeps-seven-older-logs-and-the-new-one",
        OP_OPEN,
    ),
    (
        "overlay_files--wine-log-makes-the-root-0700-and-answers-the-new-path",
        OP_OPEN,
    ),
    (
        "overlay_files--wine-log-orders-the-retention-by-number-not-by-text",
        OP_OPEN,
    ),
    (
        "overlay_files--wine-log-retention-spares-other-names-and-other-kinds",
        OP_OPEN,
    ),
    (
        "overlay_files--wine-log-retention-spares-the-logs-of-other-apps",
        OP_OPEN,
    ),
    (
        "overlay_files--wine-log-sets-an-existing-root-to-0700",
        OP_OPEN,
    ),
    (
        "overlay_files--wine-log-stamps-the-name-with-the-clock-as-an-integer",
        OP_OPEN,
    ),
];

fn delta_of(case: &str) -> Option<&'static str> {
    DELTAS
        .iter()
        .find(|(id, _)| *id == case)
        .map(|(_, kind)| *kind)
}

fn golden_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(common::GOLDEN_ROOT)
}

fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key]
        .as_str()
        .ok_or_else(|| format!("member `{key}` is not text"))
}

/// `<dir>/<name>` of a seed: a file, a directory (holding `keep.txt` when `dir-with-file`), nothing, a link to
/// `<slot>/real/<name>`, or a link to nothing.
fn seed_name(slot: &Path, dir: &Path, name: &str, kind: &str) -> Result<(), String> {
    let at = dir.join(name);
    let io = |e: std::io::Error| e.to_string();
    match kind {
        "missing" => {}
        "file" => fs::write(&at, format!("{name}\n")).map_err(io)?,
        "dir" => fs::create_dir(&at).map_err(io)?,
        "dir-with-file" => {
            fs::create_dir(&at).map_err(io)?;
            fs::write(at.join("keep.txt"), "keep\n").map_err(io)?;
        }
        "symlink-to-file" => {
            let real = slot.join("real");
            fs::create_dir_all(&real).map_err(io)?;
            fs::write(real.join(name), format!("{name}\n")).map_err(io)?;
            symlink(real.join(name), &at).map_err(io)?;
        }
        "symlink-dangling" => {
            symlink(slot.join("nowhere").join(name), &at).map_err(io)?;
        }
        other => return Err(format!("seed kind `{other}` is not one this replay knows")),
    }
    Ok(())
}

/// `<slot>` for step `index` of a case, made.
fn slot_dir(home: &FakeHome, index: usize) -> PathBuf {
    let slot = home.path().join("overlay-files").join(format!("s{index}"));
    fs::create_dir_all(&slot).expect("make a slot");
    slot
}

/// `seedOverlayTraceRoot`: the app folder `<slot>/app` and its overlay trace root, seeded from `seed`.
fn seed_trace_root(slot: &Path, seed: &Value) -> Result<(PathBuf, PathBuf), String> {
    let io = |e: std::io::Error| e.to_string();
    let app_folder = slot.join("app");
    let root = trace_roots(&app_folder)[1].clone();
    fs::create_dir_all(root.parent().expect("the trace root has a parent")).map_err(io)?;
    match text(seed, "root")? {
        "missing" => {}
        kind @ ("dir" | "dir-0755") => {
            fs::create_dir(&root).map_err(io)?;
            let mode = if kind == "dir" { 0o700 } else { 0o755 };
            fs::set_permissions(&root, fs::Permissions::from_mode(mode)).map_err(io)?;
        }
        "symlink-to-dir" => {
            let outside = slot.join("outside");
            fs::create_dir(&outside).map_err(io)?;
            symlink(&outside, &root).map_err(io)?;
        }
        "symlink-dangling" => symlink(slot.join("nowhere"), &root).map_err(io)?,
        "file" => fs::write(&root, "not a directory\n").map_err(io)?,
        other => {
            return Err(format!(
                "trace root kind `{other}` is not one this replay knows"
            ))
        }
    }
    for entry in seed
        .get("existing")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
    {
        seed_name(slot, &root, text(entry, "name")?, text(entry, "kind")?)?;
    }
    Ok((app_folder, root))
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

/// The recorded tree against the slot's tree now.
fn differs_tree(here: &str, slot: &Path, step: &Step) -> Vec<String> {
    match step.tree() {
        None => vec![format!("{here}: the step records no tree")],
        Some(want) => differs(here, "the tree", &common::tree::tree_manifest(slot), want),
    }
}

fn replay_inputs(
    here: &str,
    home: &FakeHome,
    index: usize,
    step: &Step,
) -> Result<Vec<String>, String> {
    let seed = &step.input()["seed"];
    let slot = slot_dir(home, index);
    let steam_dir = slot.join("steam-dir");
    let shim_dir = slot.join("shim");
    fs::create_dir_all(&steam_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&shim_dir).map_err(|e| e.to_string())?;
    seed_name(
        &slot,
        &steam_dir,
        "steamloader.dylib",
        text(seed, "loader")?,
    )?;
    seed_name(
        &slot,
        &steam_dir,
        "gameoverlayrenderer.dylib",
        text(seed, "renderer")?,
    )?;
    seed_name(&slot, &shim_dir, "overlay_shim.dylib", text(seed, "shim")?)?;
    let found = match check_overlay_inputs(&shim_dir.join("overlay_shim.dylib"), &steam_dir) {
        Ok(()) => json!({ "status": "ok" }),
        Err(e) => json!({ "status": "error", "step": e.step.as_str(), "cause": e.cause }),
    };
    let mut problems = differs(here, "the answer", &found, step.result());
    problems.extend(differs_tree(here, &slot, step));
    Ok(problems)
}

/// The trace root's permission bits in octal when it is a real directory (an `lstat`), else `None`.
fn real_dir_mode(root: &Path) -> Option<String> {
    let meta = fs::symlink_metadata(root).ok()?;
    meta.is_dir()
        .then(|| format!("{:o}", meta.permissions().mode() & 0o777))
}

fn replay_wine_log(
    here: &str,
    case: &Case,
    home: &FakeHome,
    index: usize,
    step: &Step,
) -> Result<Vec<String>, String> {
    let input = step.input();
    let app_id = text(input, "appId")?;
    let now = input["now"]
        .as_u64()
        .ok_or("member `now` is not a whole number")?;
    let relative = input.get("relativeRoot").and_then(Value::as_bool) == Some(true);
    let slot = slot_dir(home, index);
    let (app_folder, root) = seed_trace_root(&slot, &input["seed"])?;
    let handed = if relative {
        PathBuf::from("relative")
    } else {
        app_folder
    };
    let answered = prepare_overlay_wine_log(&handed, app_id, now);
    if let (Some(path), Some(OP_OPEN)) = (&answered, delta_of(&case.id)) {
        // RESEARCH delta 4: the launch op's own open creates the file the TypeScript created itself.
        BoundedWineLog::open(path).ok_or("the op's open refused the answered path")?;
    }
    let path = match &answered {
        Some(p) => json!(p
            .strip_prefix(&root)
            .map_err(|_| "the answered path is not under the trace root")?
            .to_string_lossy()),
        None => Value::Null,
    };
    let root_mode = if relative {
        Value::Null
    } else {
        real_dir_mode(&root).map_or(Value::Null, Value::from)
    };
    let found = json!({ "path": path, "rootMode": root_mode });
    let mut problems = differs(here, "the answer", &found, step.result());
    problems.extend(differs_tree(here, &slot, step));
    Ok(problems)
}

/// One step's differences from the recording (none when it replays).
fn replay_step(case: &Case, home: &FakeHome, index: usize, step: &Step) -> Vec<String> {
    let here = format!("{} step {index} ({})", case.id, step.op());
    let outcome = match step.op() {
        "check_overlay_inputs" => replay_inputs(&here, home, index, step),
        "prepare_overlay_wine_log" => replay_wine_log(&here, case, home, index, step),
        other => Err(format!("op `{other}` is not one this replay knows")),
    };
    match outcome {
        Ok(problems) => problems,
        Err(why) => vec![format!("{here}: {why}")],
    }
}

/// A case's differences from its recording, naming the case.
fn replay_case(case: &Case) -> Result<usize, Vec<String>> {
    let steps = case.steps();
    let mut problems = Vec::new();
    if steps.is_empty() {
        problems.push(format!("{}: the case records no step", case.id));
    }
    let home = FakeHome::new();
    for (index, step) in steps.iter().enumerate() {
        problems.extend(replay_step(case, &home, index, step));
    }
    if problems.is_empty() {
        Ok(steps.len())
    } else {
        Err(problems)
    }
}

#[test]
fn the_overlay_files_goldens_replay_through_the_rust_overlay_file_effects() {
    let (cases, manifest) =
        load_family_in(&golden_root(), FAMILY).expect("the overlay_files family loads");
    assert!(
        cases.len() >= OVERLAY_FILES_FLOOR && manifest.floor >= OVERLAY_FILES_FLOOR,
        "{} cases, manifest floor {}, the test's floor is {OVERLAY_FILES_FLOOR}",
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
        .find(|c| c.value["steps"][0]["op"] == "check_overlay_inputs")
        .expect("a recorded input check");
    case.value["steps"][0]["result"] = json!({ "status": "error", "step": "shim", "cause": "x" });
    let problems = replay_case(&case).expect_err("a tampered recording must fail the replay");
    assert!(
        problems.iter().all(|m| m.contains(&case.id)),
        "{problems:?}"
    );
}

/// A tampered tree is a failure too: the manifest is compared, not only the answer.
#[test]
fn a_tampered_tree_fails_the_replay() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let mut case = cases
        .into_iter()
        .find(|c| c.value["steps"][0]["op"] == "prepare_overlay_wine_log")
        .expect("a recorded wine-log case");
    case.value["steps"][0]["tree"] = json!([]);
    let problems = replay_case(&case).expect_err("a tampered tree must fail the replay");
    assert!(
        problems.iter().any(|m| m.contains("the tree")),
        "{problems:?}"
    );
}

/// A case that answers a path and is not in [`DELTAS`] fails: nothing opened the log, so its tree lacks the file. That is
/// what ties the `op-open` delta to the table.
#[test]
fn a_creating_case_outside_the_delta_table_fails_on_its_tree() {
    let (cases, _) = load_family_in(&golden_root(), FAMILY).expect("the family loads");
    let mut case = cases
        .into_iter()
        .find(|c| delta_of(&c.id) == Some(OP_OPEN))
        .expect("a recorded creating case");
    case.id = "overlay_files--not-in-the-table".to_string();
    let problems = replay_case(&case).expect_err("an unopened log leaves the recorded tree unmet");
    assert!(
        problems.iter().any(|m| m.contains("the tree")),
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

/// `deltas.json` (absent when there is none) names exactly the cases [`DELTAS`] differs on.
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

// ---------------------------------------------------------------------------------------------
// The op's open creates the log (D-11, delta 4)
// ---------------------------------------------------------------------------------------------

/// A canonical temp app folder (macOS hands out `/var/...`, a link into `/private/var/...`).
fn temp_app_folder() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::Builder::new()
        .prefix("gamelib-overlay-files-")
        .tempdir()
        .expect("a temp dir");
    let app = fs::canonicalize(dir.path())
        .expect("canonicalise the temp dir")
        .join("app");
    fs::create_dir(&app).expect("make the app folder");
    (dir, app)
}

/// `prepare_overlay_wine_log` creates only the 0700 root and answers the path; the op's `O_NOFOLLOW` open creates the file
/// (mode 0600, regular) and refuses a link planted at the answered path in the meantime.
#[test]
fn the_op_open_creates_the_answered_path_under_a_0700_root() {
    let (_guard, app) = temp_app_folder();
    let root = trace_roots(&app)[1].clone();
    let path = prepare_overlay_wine_log(&app, "206060", 1_700_000_000_000)
        .expect("a fresh app folder answers a path");
    assert_eq!(path.parent(), Some(root.as_path()));
    assert_eq!(
        real_dir_mode(&root).as_deref(),
        Some("700"),
        "the trace root is made 0700"
    );
    assert!(
        fs::symlink_metadata(&path).is_err(),
        "prepare creates no file: the op's open does"
    );

    let log = BoundedWineLog::open(&path).expect("the op's open creates the answered path");
    drop(log);
    let meta = fs::symlink_metadata(&path).expect("the log exists after the open");
    assert!(meta.is_file(), "a regular file");
    assert_eq!(meta.permissions().mode() & 0o777, 0o600, "mode 0600");

    // A link planted at the next answered path between prepare and open: the open does not follow it.
    let next = prepare_overlay_wine_log(&app, "206060", 1_700_000_000_001)
        .expect("a second stamp answers a path");
    let target = app.join("elsewhere.txt");
    symlink(&target, &next).expect("plant a link at the answered path");
    assert!(
        BoundedWineLog::open(&next).is_none(),
        "the op's open refuses a link at the path"
    );
    assert!(!target.exists(), "nothing was created through the link");
}

// ---------------------------------------------------------------------------------------------
// Refusals log fixed words (delta 3)
// ---------------------------------------------------------------------------------------------

/// A process-wide capture of every log line this binary writes.
struct Capture;

static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static INSTALL: Once = Once::new();

impl log::Log for Capture {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        if let Ok(mut lines) = LINES.lock() {
            lines.push(record.args().to_string());
        }
    }
    fn flush(&self) {}
}

fn install_capture() {
    INSTALL.call_once(|| {
        log::set_logger(&Capture).expect("install the capturing logger");
        log::set_max_level(log::LevelFilter::Warn);
    });
}

/// Every captured line that is one of the wine log's own (the replay tests run beside this one and log too).
fn captured_wine_log_lines() -> Vec<String> {
    LINES
        .lock()
        .expect("the capture is not poisoned")
        .iter()
        .filter(|l| l.starts_with("SteamGame: appId "))
        .cloned()
        .collect()
}

const UNAVAILABLE_WORDS: [&str; 6] = [
    "invalid-app-id",
    "root-not-absolute",
    "root-unavailable",
    "root-not-directory",
    "path-taken",
    "path-unavailable",
];

/// Whether `line` is one of the three fixed shapes: `SteamGame: appId <digits|invalid> overlay wine log unavailable
/// (<word>)`, `... retention failed` or `... removal failed`.
fn is_fixed_shape(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("SteamGame: appId ") else {
        return false;
    };
    let Some((id, tail)) = rest.split_once(' ') else {
        return false;
    };
    let id_ok =
        id == "invalid" || ((1..=10).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()));
    let tail_ok = match tail.strip_prefix("overlay wine log ") {
        Some("retention failed" | "removal failed") => true,
        Some(more) => more
            .strip_prefix("unavailable (")
            .and_then(|w| w.strip_suffix(')'))
            .is_some_and(|word| UNAVAILABLE_WORDS.contains(&word)),
        None => false,
    };
    id_ok && tail_ok
}

/// Each refusal arm logs one line of fixed words: the app id only when it is digits, never a path, a home or a thrown
/// error's text.
#[test]
fn the_refusal_warnings_are_fixed_words_and_name_no_path() {
    install_capture();
    let (_guard, app) = temp_app_folder();
    let root = trace_roots(&app)[1].clone();
    let parent = root
        .parent()
        .expect("the trace root has a parent")
        .to_path_buf();
    fs::create_dir_all(&parent).expect("make the overlay folder");

    // A root that is a file, a dangling link and a link to a directory.
    fs::write(&root, "not a directory\n").expect("seed a file root");
    assert_eq!(prepare_overlay_wine_log(&app, "4242", 5), None);
    fs::remove_file(&root).expect("clear the file root");
    symlink(app.join("nowhere"), &root).expect("seed a dangling root");
    assert_eq!(prepare_overlay_wine_log(&app, "4242", 5), None);
    fs::remove_file(&root).expect("clear the dangling root");
    fs::create_dir(app.join("outside")).expect("make a link target");
    symlink(app.join("outside"), &root).expect("seed a linked root");
    assert_eq!(prepare_overlay_wine_log(&app, "4242", 5), None);
    fs::remove_file(&root).expect("clear the linked root");

    // An entry at the new path.
    fs::create_dir(&root).expect("seed a real root");
    fs::write(root.join("4242-5.overlay.wine.log"), "taken\n").expect("seed the new path");
    assert_eq!(prepare_overlay_wine_log(&app, "4242", 5), None);

    // A hostile app id and a relative app folder.
    assert_eq!(
        prepare_overlay_wine_log(&app, "/Users/someone/../x", 5),
        None
    );
    assert_eq!(
        prepare_overlay_wine_log(Path::new("relative"), "4242", 5),
        None
    );

    let lines = captured_wine_log_lines();
    for line in &lines {
        assert!(is_fixed_shape(line), "not a fixed-words line: {line}");
        assert!(
            !line.contains('/') && !line.contains("Users") && !line.contains("tmp"),
            "a path-like line: {line}"
        );
    }
    let mine = |word: &str| {
        lines
            .iter()
            .filter(|l| {
                l.as_str() == format!("SteamGame: appId 4242 overlay wine log unavailable ({word})")
            })
            .count()
    };
    assert_eq!(
        mine("root-unavailable"),
        2,
        "the file root and the dangling link"
    );
    assert_eq!(mine("root-not-directory"), 1, "the linked root");
    assert_eq!(mine("path-taken"), 1, "the entry at the new path");
    assert_eq!(mine("root-not-absolute"), 1, "the relative app folder");
    assert!(
        lines
            .iter()
            .any(|l| l == "SteamGame: appId invalid overlay wine log unavailable (invalid-app-id)"),
        "the hostile app id is named `invalid`, never as given"
    );
}

#[test]
fn the_fixed_shape_check_can_fail() {
    for bad in [
        "SteamGame: appId 4242 overlay wine log unavailable (EEXIST: file exists, mkdir '/tmp/x')",
        "SteamGame: appId /Users/x overlay wine log unavailable (root-unavailable)",
        "SteamGame: appId 4242 overlay wine log unavailable (some-other-word)",
        "SteamGame: appId 4242 overlay wine log unavailable (path-taken) /tmp/x",
    ] {
        assert!(!is_fixed_shape(bad), "{bad}");
    }
    assert!(is_fixed_shape(
        "SteamGame: appId 4242 overlay wine log unavailable (path-taken)"
    ));
    assert!(is_fixed_shape(
        "SteamGame: appId invalid overlay wine log retention failed"
    ));
}
