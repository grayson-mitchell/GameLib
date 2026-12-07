//! The pending-adoption record across a reinstall and a refused restart (90.2-33, G-90.2-4-ADOPT).
//!
//! Live, a record GameLib wrote for a reinstall was gone after two refused "Restart Steam now" presses
//! whose log lines said "pending adoption kept", and nothing in gamelib.log said which path cleared it.
//! These tests drive the real crate API (`adoption_tail`, `on_adoption_state`, `restart_now`) over one
//! scripted case whose steps are the recorded `adoption` goldens' own steps, trimmed to what the call under
//! test makes, so every poll call, spawn, emit and open the Rust makes is still asserted by
//! [`Scripted::finish`]. A capturing `log::Log` (as `restart_probe.rs`) reads what reached gamelib.log.

mod common;

use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Once};
use std::time::{Duration, SystemTime};

use common::{
    build_ctx, golden_root, load_family_in, FakeHome, GoldenCase, GoldenStep, Scripted,
    PENDING_ADOPTION_STORE,
};
use gamelib_steamlaunch::adoption::{self, AdoptionHost, AdoptionState, SteamfilesAcfParse};
use gamelib_steamlaunch::direct::NoticeSeq;
use gamelib_steamlaunch::ports::{Frontend, LaunchCtx, LaunchOwner, LaunchStore, LaunchStoreName};
use gamelib_steamlaunch::prod::SettingsSteamLibraries;
use serde_json::{json, Value};

const APP: &str = "900200";
/// The tail of a GameLib install while Mac Steam runs: records and watches.
const TAIL: &str = "adoption--install-tail-records-and-watches";
/// The watch's adopted frame: clears the record.
const ADOPTED: &str = "adoption--watch-frame-adopted-clears-record";
/// Restart Steam now with a bridged game running: refused `game-running`, the record kept.
const REFUSED: &str = "adoption--restart-refused-bridged-game-running";
/// The install's end with Steam not running and a valid record stored: the record is dropped.
const NO_PID: &str = "adoption--install-tail-no-steam-pid-clears";

static RECORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static SERIAL: Mutex<()> = Mutex::new(());

struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _metadata: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        let line = format!("{} {}", record.level(), record.args());
        RECORDS.lock().unwrap_or_else(|e| e.into_inner()).push(line);
    }
    fn flush(&self) {}
}

/// Installs the capture logger once, takes the serial lock and clears what was captured so far.
fn begin_test() -> MutexGuard<'static, ()> {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        static CAPTURE: Capture = Capture;
        log::set_logger(&CAPTURE).expect("install the capture logger");
        log::set_max_level(log::LevelFilter::Trace);
    });
    let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    RECORDS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    guard
}

fn records() -> Vec<String> {
    RECORDS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The captured lines that say a record was cleared, oldest first.
fn cleared_lines() -> Vec<String> {
    records()
        .into_iter()
        .filter(|l| l.contains("pending adoption for") && l.contains("cleared:"))
        .collect()
}

fn case(id: &str) -> GoldenCase {
    let (cases, _) = load_family_in(&golden_root(), "adoption");
    cases
        .into_iter()
        .find(|c| c.case == id)
        .unwrap_or_else(|| panic!("the golden case {id} exists"))
}

/// The scripted owner, with the running bridged game a test sets (`bridge_running`, ruling 5).
struct BridgedOwner {
    inner: Arc<Scripted>,
    bridged: Arc<AtomicU32>,
}

impl LaunchOwner for BridgedOwner {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        LaunchOwner::op(&*self.inner, op, args)
    }
    fn entry(&self, app_id: &str) -> Option<Value> {
        self.inner.entry(app_id)
    }
    fn metadata(&self, app_id: &str) -> Option<Value> {
        self.inner.metadata(app_id)
    }
    fn bridge_failed(&self, app_id: &str) -> bool {
        self.inner.bridge_failed(app_id)
    }
    fn running_bridged_app_id(&self) -> Result<u32, String> {
        Ok(self.bridged.load(Ordering::SeqCst))
    }
}

/// A frontend that, when `channel` is emitted, removes the app's record from the store first: another path
/// clearing it in the middle of a refusal, which is what the "kept" line has to notice.
struct DropsRecordOn {
    inner: Arc<Scripted>,
    channel: &'static str,
}

impl Frontend for DropsRecordOn {
    fn emit(&self, channel: &str, payload: Value) {
        if channel == self.channel {
            let _ = LaunchStore::remove(&*self.inner, LaunchStoreName::PendingAdoption, APP);
        }
        self.inner.emit(channel, payload);
    }
    fn bus(&self, event: &str, payload: Value) {
        self.inner.bus(event, payload);
    }
}

/// What one step of a scenario does.
#[derive(Clone, Copy)]
enum Do {
    /// `adoption_tail` over the seeded manifest (a GameLib install's end).
    Tail,
    /// `on_adoption_state` with the step's recorded payload.
    Frame,
    /// `restart_now`.
    RestartNow,
}

struct Step {
    what: Do,
    step: GoldenStep,
    /// A bridged game (its appId) running while this step runs.
    bridged: u32,
}

/// The tail step of [`TAIL`], trimmed to the calls `adoption_tail` itself makes (the route around it is not
/// under test) and its page status given the `seq` the scenario's host will hand out.
fn tail_step(seq: u64) -> Step {
    let mut step = case(TAIL).steps.remove(0);
    step.rust
        .retain(|c| c.channel.starts_with("steampoll_adoption"));
    step.emits[0].args[0]["seq"] = json!(seq);
    Step {
        what: Do::Tail,
        step,
        bridged: 0,
    }
}

/// The install-end step of [`NO_PID`] (Steam not running), trimmed as [`tail_step`] is. With a record
/// stored the tail unwatches and pushes the page status (`seq` 1); with none stored it makes neither.
fn no_pid_step(record_stored: bool) -> Step {
    let mut step = case(NO_PID).steps.remove(0);
    step.rust
        .retain(|c| c.channel.starts_with("steampoll_adoption"));
    if record_stored {
        step.emits[0].args[0]["seq"] = json!(1);
    } else {
        step.rust.clear();
        step.emits.clear();
    }
    Step {
        what: Do::Tail,
        step,
        bridged: 0,
    }
}

/// [`NO_PID`] with the stored record replaced by `stored`, or removed when `None`.
fn no_pid_case(stored: Option<Value>) -> GoldenCase {
    let mut base = case(NO_PID);
    let records = base
        .seed
        .stores
        .get_mut(PENDING_ADOPTION_STORE)
        .and_then(Value::as_object_mut)
        .expect("the case seeds the pending-adoption store");
    match stored {
        Some(value) => records.insert(APP.to_string(), value),
        None => records.remove(APP),
    };
    base
}

/// The adopted frame of [`ADOPTED`] with its page status's `seq`.
fn adopted_step(seq: u64) -> Step {
    let mut step = case(ADOPTED).steps.remove(0);
    step.emits[0].args[0]["seq"] = json!(seq);
    Step {
        what: Do::Frame,
        step,
        bridged: 0,
    }
}

/// The refused Restart Steam now of [`REFUSED`], a bridged game running.
fn refused_step() -> Step {
    Step {
        what: Do::RestartNow,
        step: case(REFUSED).steps.remove(0),
        bridged: 900201,
    }
}

/// Builds the frontend a scenario runs with from the scripted ports.
type MakeFrontend = dyn Fn(&Arc<Scripted>) -> Arc<dyn Frontend>;

/// What a scenario left behind, read after each step.
struct After {
    record_present: bool,
    answer: Value,
    cleared: usize,
    problems: Vec<String>,
}

/// Runs `steps` in order over `base`'s seed, `frontend` replacing the scripted frontend when given.
fn run(base: &GoldenCase, steps: Vec<Step>, frontend: Option<&MakeFrontend>) -> Vec<After> {
    let home = FakeHome::for_case(base);
    for (relative, content) in &base.seed.files {
        let path = relative
            .split('/')
            .fold(home.path().to_path_buf(), |path, part| path.join(part));
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).expect("create the seed directory");
        }
        fs::write(&path, home.expand_text(content)).expect("write the seed file");
        if let Some(ms) = base.seed.stores.get("acfMtimeMs").and_then(Value::as_u64) {
            let when = SystemTime::UNIX_EPOCH + Duration::from_millis(ms);
            fs::File::options()
                .write(true)
                .open(&path)
                .and_then(|f| f.set_modified(when))
                .expect("set the seed mtime");
        }
    }
    let scripted = Scripted::new(base, &home);
    let bridged = Arc::new(AtomicU32::new(0));
    let mut ctx: LaunchCtx = build_ctx(base, &scripted, &home);
    ctx.owner = Arc::new(BridgedOwner {
        inner: scripted.clone(),
        bridged: bridged.clone(),
    });
    if let Some(make) = frontend {
        ctx.frontend = make(&scripted);
    }
    let steam_path = home.expand(&base.seed.config["settings"]["defaultSteamPath"]);
    let host = AdoptionHost {
        state: Arc::new(AdoptionState::new()),
        notice_seq: Arc::new(NoticeSeq::new()),
        libraries: Arc::new(SettingsSteamLibraries::new(Box::new(move || {
            steam_path.as_str().map(str::to_string)
        }))),
        acf: Arc::new(SteamfilesAcfParse),
        system_root: None,
    };
    let manifest = home
        .path()
        .join("Library/Application Support/Steam/steamapps/appmanifest_900200.acf")
        .to_string_lossy()
        .into_owned();
    let mut out = Vec::new();
    for Step {
        what,
        step,
        bridged: running,
    } in steps
    {
        bridged.store(running, Ordering::SeqCst);
        scripted.begin(&step);
        let answer = match what {
            Do::Tail => json!(adoption::adoption_tail(&ctx, &host, APP, &manifest)),
            Do::Frame => {
                adoption::on_adoption_state(&ctx, &host, &step.input["payload"]);
                Value::Null
            }
            Do::RestartNow => json!(adoption::restart_now(&ctx, &host, APP).as_str()),
        };
        let problems = scripted.finish().err().unwrap_or_default();
        out.push(After {
            record_present: scripted
                .store(LaunchStoreName::PendingAdoption)
                .contains_key(APP),
            answer,
            cleared: cleared_lines().len(),
            problems,
        });
    }
    out
}

/// Install, adopt, reinstall, refused restart: a GameLib install leaves a record; an adoption clears it; a
/// reinstall of the already-adopted game records a fresh one; a refused Restart Steam now (a bridged game
/// running) leaves that record in the store, and only a later legitimate adoption clears it. Every clear
/// says why, and the one clear a refusal could be blamed for does not happen.
#[test]
fn record_survives_install_adopt_reinstall_and_a_refused_restart() {
    let _serial = begin_test();
    let after = run(
        &case(TAIL),
        vec![
            tail_step(1),
            adopted_step(2),
            tail_step(3),
            refused_step(),
            adopted_step(4),
        ],
        None,
    );
    for (i, a) in after.iter().enumerate() {
        assert!(a.problems.is_empty(), "step {i}: {:#?}", a.problems);
    }
    // 0: the install's end records (Steam did not adopt it yet) and answers "not adopted".
    assert!(after[0].record_present, "the install leaves a record");
    assert_eq!(after[0].answer, json!(false));
    assert_eq!(after[0].cleared, 0);
    // 1: Steam adopts it: the record goes, and the line names the watch.
    assert!(!after[1].record_present, "an adoption clears the record");
    assert_eq!(after[1].cleared, 1);
    // 2: the reinstall of the adopted game records a fresh one.
    assert!(
        after[2].record_present,
        "a reinstall records a fresh record"
    );
    assert_eq!(after[2].cleared, 1, "the reinstall clears nothing");
    // 3: the refused restart leaves it, clears nothing, and refuses with the recorded word.
    assert_eq!(after[3].answer, json!("game-running"));
    assert!(
        after[3].record_present,
        "a refused restart keeps the record"
    );
    assert_eq!(after[3].cleared, 1, "a refusal clears nothing");
    // 4: only a later legitimate adoption clears it.
    assert!(!after[4].record_present);
    assert_eq!(after[4].cleared, 2);
    let lines = cleared_lines();
    let want = format!("pending adoption for {APP} cleared: adopted-by-watch");
    assert_eq!(lines.len(), 2);
    for line in &lines {
        assert!(
            line.starts_with("INFO") && line.contains(&want),
            "the clear names its cause: {line}"
        );
    }
}

/// A refused Restart Steam now whose record is in the store when the line is written says "pending
/// adoption kept", and never "is gone".
#[test]
fn kept_line_is_written_only_when_the_record_is_read_back() {
    let _serial = begin_test();
    let after = run(&case(REFUSED), vec![refused_step()], None);
    assert!(after[0].problems.is_empty(), "{:#?}", after[0].problems);
    assert_eq!(after[0].answer, json!("game-running"));
    assert!(after[0].record_present);
    let lines = records();
    let kept = lines
        .iter()
        .find(|l| l.contains("pending adoption kept"))
        .unwrap_or_else(|| panic!("the refusal says the record was kept: {lines:#?}"));
    assert!(kept.contains("refused (game-running)"), "{kept}");
    assert!(
        !lines.iter().any(|l| l.contains("is gone")),
        "no gone line while the record is there: {lines:#?}"
    );
}

/// The same refusal with the record removed before the line is written (another path cleared it): the
/// line must not claim it was kept. A WARN says the record is gone instead.
#[test]
fn gone_line_replaces_kept_when_the_record_is_missing() {
    let _serial = begin_test();
    let drop_record = |scripted: &Arc<Scripted>| -> Arc<dyn Frontend> {
        Arc::new(DropsRecordOn {
            inner: scripted.clone(),
            channel: "steamRequestNotice",
        })
    };
    let after = run(&case(REFUSED), vec![refused_step()], Some(&drop_record));
    assert!(after[0].problems.is_empty(), "{:#?}", after[0].problems);
    assert!(!after[0].record_present, "the frontend removed the record");
    let lines = records();
    assert!(
        !lines.iter().any(|l| l.contains("pending adoption kept")),
        "kept is not claimed for a record the store does not hold: {lines:#?}"
    );
    let said = lines
        .iter()
        .find(|l| l.contains(&format!("pending adoption for {APP} is gone")))
        .unwrap_or_else(|| panic!("a line says the record is gone: {lines:#?}"));
    assert!(said.starts_with("WARN"), "{said}");
}

/// T-90.4-01: the install tail's "is there a record" guard reads the raw stored value, not the parsed
/// record. A stored value `PendingRecord::parse` rejects reads as no record to `read_pending`, and a guard
/// built on it would leave that value in the store for good. The tail still clears it, unwatches and
/// pushes the page status.
#[test]
fn a_malformed_stored_record_is_still_cleared_at_install_end() {
    let _serial = begin_test();
    let after = run(
        &no_pid_case(Some(json!({ "steamPid": "x" }))),
        vec![no_pid_step(true)],
        None,
    );
    assert!(after[0].problems.is_empty(), "{:#?}", after[0].problems);
    assert!(
        !after[0].record_present,
        "the malformed record is removed from the store"
    );
    assert_eq!(after[0].answer, json!(false));
    assert_eq!(after[0].cleared, 1);
    let want = format!("pending adoption for {APP} cleared: steam-not-running-at-install-end");
    assert!(
        records()
            .iter()
            .any(|l| l.starts_with("INFO") && l.contains(&want)),
        "the clear names its cause: {:#?}",
        records()
    );
}

/// With no record stored, the install's end has nothing to clear: no unwatch is sent (the tail is the
/// only writer of records, so there is no watch to drop) and no page status is pushed. The step's
/// expectation is [`Scripted::finish`]'s: a call or emit the Rust made that the step does not list fails it.
#[test]
fn install_end_with_no_stored_record_sends_no_unwatch_and_no_status_push() {
    let _serial = begin_test();
    let after = run(&no_pid_case(None), vec![no_pid_step(false)], None);
    assert!(after[0].problems.is_empty(), "{:#?}", after[0].problems);
    assert!(!after[0].record_present);
    assert_eq!(after[0].answer, json!(false));
    assert_eq!(after[0].cleared, 0, "nothing was cleared");
    let want = format!("no pending adoption for {APP} to clear (steam-not-running-at-install-end)");
    assert!(
        records()
            .iter()
            .any(|l| l.starts_with("INFO") && l.contains(&want)),
        "the tail says there was nothing to clear: {:#?}",
        records()
    );
}
