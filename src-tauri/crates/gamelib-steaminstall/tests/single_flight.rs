//! The install single-flight, cancel and shutdown contract on real threads (90.1-15, T-23-12,
//! T-23-15, D-UAT-05, D-UAT-09, D-19).
//!
//! A small world stands in for every port: the CM answers one app with one depot, the owner and the
//! poll crate record what they were asked, and the client gate, the target read, the depot job and
//! the incomplete-breadcrumb write can each be held on a latch, so a test can land a second install
//! or a cancel exactly while a run is parked there. Nothing reaches the network, a process or the
//! real profile: the home is a fresh temp directory per test.
//!
//! The registry is process-wide, and `cancel_all` reaches every run in it, so the tests in this
//! binary run one at a time.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use gamelib_core::clock::Clock;
use gamelib_core::shutdown::Shutdown;
use gamelib_depot::JobHost;
use gamelib_i18n::Catalog;
use gamelib_steaminstall::bridge_ops::{
    download_depots_with, verify_installed_depots_with, DownloadDepotsArgs, VerifyArgs,
};
use gamelib_steaminstall::cancel_delete::{delete_cancelled_install, CancelDeleteArgs};
use gamelib_steaminstall::install::{cancel, cancel_all, install, run_info, InstallOpArgs};
use gamelib_steaminstall::ports::{
    Acquired, Frontend, HelperOutput, HelperRun, InstallCm, InstallCtx, InstallPaths, JobRunner,
    LibOwner, Opener, PollOps, PromptAcks, SafetyOps, Sleeper,
};
use gamelib_steaminstall::resume::{resume_interrupted_install_with, ResumeArgs};
use gamelib_steaminstall::update::UpdateSettings;
use serde_json::{json, Value};

static SERIAL: Mutex<()> = Mutex::new(());

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn serial() -> MutexGuard<'static, ()> {
    locked(&SERIAL)
}

/// Polls `cond` until it holds, failing the test after 10 s with `what`.
fn wait_until(what: &str, cond: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !cond() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

// ---------------------------------------------------------------------------------------------
// Latches
// ---------------------------------------------------------------------------------------------

#[derive(Default)]
struct LatchState {
    armed: bool,
    entered: bool,
    open: bool,
    cancelled: bool,
}

/// Holds the next pass through a port until the test opens it (or a job cancel wakes it).
#[derive(Default)]
struct Latch {
    state: Mutex<LatchState>,
    cv: Condvar,
}

impl Latch {
    fn arm(&self) {
        *locked(&self.state) = LatchState {
            armed: true,
            ..LatchState::default()
        };
    }

    /// The port's side. Returns whether a cancel woke it.
    fn pass(&self) -> bool {
        let mut st = locked(&self.state);
        if !st.armed {
            return false;
        }
        st.armed = false;
        st.entered = true;
        self.cv.notify_all();
        while !st.open && !st.cancelled {
            st = self.cv.wait(st).unwrap_or_else(|e| e.into_inner());
        }
        st.cancelled
    }

    fn wait_entered(&self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut st = locked(&self.state);
        while !st.entered {
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "timed out waiting for the latch");
            st = self
                .cv
                .wait_timeout(st, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    fn open(&self) {
        locked(&self.state).open = true;
        self.cv.notify_all();
    }

    fn wake_cancelled(&self) {
        locked(&self.state).cancelled = true;
        self.cv.notify_all();
    }
}

// ---------------------------------------------------------------------------------------------
// The world
// ---------------------------------------------------------------------------------------------

/// How the depot job takes a cancel.
#[derive(Clone, Copy, PartialEq, Eq)]
enum JobCancel {
    /// The job stops and reports cancelled.
    Honour,
    /// The job had already finished: the cancel finds nothing and the job reports completed.
    TooLate,
}

struct World {
    app: String,
    depot: String,
    home: tempfile::TempDir,
    log: Mutex<Vec<String>>,
    leases: AtomicU32,
    job_cancel: JobCancel,
    gate: Latch,
    target: Latch,
    job: Latch,
    incomplete: Latch,
    /// `safety_remove_tree`: a cancel-delete parked mid-removal (CR-01).
    remove: Latch,
    /// The owner's entry carries a cancelled run's resume breadcrumb, so a cancel-delete reaches its
    /// removal.
    breadcrumb: AtomicBool,
    /// Every signed-in PICS read panics (WR-03: a panic inside a leased op).
    panic_pics: AtomicBool,
    /// The anonymous target read panics (WR-01: a panic on the target-resolve thread).
    panic_target: AtomicBool,
    /// `safety_check_removal` answers an overall `yes` with no items (IN-12).
    drop_items: AtomicBool,
}

impl World {
    fn new(app: u32, job_cancel: JobCancel) -> Arc<World> {
        let home = tempfile::tempdir().expect("a temp home");
        let world = World {
            app: app.to_string(),
            depot: (app + 1).to_string(),
            home,
            log: Mutex::new(Vec::new()),
            leases: AtomicU32::new(0),
            job_cancel,
            gate: Latch::default(),
            target: Latch::default(),
            job: Latch::default(),
            incomplete: Latch::default(),
            remove: Latch::default(),
            breadcrumb: AtomicBool::new(false),
            panic_pics: AtomicBool::new(false),
            panic_target: AtomicBool::new(false),
            drop_items: AtomicBool::new(false),
        };
        let steamapps = world.steam_root().join("steamapps");
        fs::create_dir_all(&steamapps).expect("steamapps");
        let vdf = format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t\t\"apps\"\n\t\t{{\n\t\t}}\n\t}}\n}}\n",
            world.steam_root().display()
        );
        fs::write(steamapps.join("libraryfolders.vdf"), vdf).expect("libraryfolders.vdf");
        Arc::new(world)
    }

    fn root(&self) -> PathBuf {
        #[cfg(unix)]
        return fs::canonicalize(self.home.path()).expect("canonical home");
        #[cfg(not(unix))]
        return self.home.path().to_path_buf();
    }

    fn steam_root(&self) -> PathBuf {
        self.root().join("Steam")
    }

    fn note(&self, line: impl Into<String>) {
        locked(&self.log).push(line.into());
    }

    fn log(&self) -> Vec<String> {
        locked(&self.log).clone()
    }

    fn count(&self, line: &str) -> usize {
        self.log().iter().filter(|l| *l == line).count()
    }

    fn position(&self, line: &str) -> Option<usize> {
        self.log().iter().position(|l| l == line)
    }

    fn appinfo(&self) -> Value {
        json!({
            "appinfo": {
                "common": { "name": "Test Game" },
                "config": { "installdir": "Test Game" },
                "depots": {
                    (self.depot.clone()): {
                        "manifests": { "public": { "gid": "9000000000000000101", "size": 1010 } },
                        "config": { "oslist": "macos" }
                    },
                    "branches": { "public": { "buildid": "9001" } }
                }
            },
            "depotOrder": [self.depot.clone()]
        })
    }

    fn ctx(self: &Arc<World>) -> InstallCtx {
        let root = self.root();
        InstallCtx {
            cm: self.clone(),
            owner: self.clone(),
            poll: self.clone(),
            safety: self.clone(),
            jobs: self.clone(),
            frontend: self.clone(),
            opener: self.clone(),
            helper: self.clone(),
            acks: self.clone(),
            sleeper: self.clone(),
            clock: self.clone(),
            paths: InstallPaths {
                home: root.clone(),
                user_data: root.join("GameLib"),
                manifest_cache_dir: root.join("GameLib").join("depot-manifests"),
                locales_dir: root.join("locales"),
            },
            catalog: Arc::new(Catalog::default()),
            platform: "darwin",
            shutdown: Shutdown::new(),
        }
    }

    fn settings(&self) -> UpdateSettings {
        UpdateSettings {
            default_steam_path: self.steam_root().to_string_lossy().into_owned(),
            steam_bottle: None,
        }
    }

    fn args(&self) -> InstallOpArgs {
        serde_json::from_value(json!({
            "appId": self.app,
            "os": "macos",
            "targetSteamappsDirOverride": null,
            "pollerSource": null,
            "installArgs": { "platformToInstall": "Mac" }
        }))
        .expect("install args")
    }

    /// Starts an install of this world's app on its own thread.
    fn spawn_install(self: &Arc<World>, ctx: &InstallCtx) -> JoinHandle<Value> {
        let ctx = ctx.clone();
        let settings = self.settings();
        let args = self.args();
        std::thread::spawn(move || install(&ctx, &settings, &args))
    }

    /// The `steamlib_session_native` ops the owner saw, in order.
    fn pushes(&self) -> Vec<String> {
        self.log()
            .iter()
            .filter_map(|l| {
                l.strip_prefix("steamlib_session_native:")
                    .map(str::to_string)
            })
            .collect()
    }

    fn leases_released(&self) -> bool {
        let log = self.log();
        let acquired = log.iter().filter(|l| l.starts_with("acquire ")).count();
        let released = log.iter().filter(|l| l.starts_with("release ")).count();
        acquired == released
    }
}

fn completed(job_id: &str, status: &str) -> Value {
    json!({
        "jobId": job_id,
        "status": status,
        "failures": [],
        "allFilesVerified": status == "completed",
        "allModesApplied": status == "completed",
        "attemptedDepots": [],
        "skippedDepots": [],
        "acf": null,
        "missing": null,
        "files": null,
        "stats": {
            "bytesFetched": 0,
            "chunksFetched": 0,
            "containers": { "vz": 0, "vsza": 0, "pk": 0 },
            "machoExecApplied": 0,
            "shebangExecApplied": 0,
            "pathCollisions": 0,
            "elapsedMs": 1
        }
    })
}

impl InstallCm for World {
    fn acquire(&self, _reason: &str, _app_name: Option<&str>) -> Acquired {
        let lease_id = self.leases.fetch_add(1, Ordering::SeqCst) + 1;
        self.note(format!("acquire {lease_id}"));
        Acquired::Granted {
            lease_id,
            steam_id: "76561197960265729".to_string(),
            licenses: Some(json!([{ "package_id": 1000 }])),
        }
    }
    fn acquire_open(&self, _reason: &str) -> Option<u32> {
        None
    }
    fn release(&self, lease_id: u32) {
        self.note(format!("release {lease_id}"));
    }
    fn licenses(&self, _lease_id: u32) -> Result<Value, String> {
        Ok(json!([]))
    }
    fn product_info(
        &self,
        _lease_id: u32,
        apps: Vec<u32>,
        _packages: Vec<u32>,
        _incl_tokens: bool,
        _timeout: Option<Duration>,
    ) -> Result<Value, String> {
        if self.panic_pics.load(Ordering::SeqCst) {
            panic!("scripted PICS panic");
        }
        let app: u32 = self.app.parse().unwrap_or(0);
        let depot: u32 = self.depot.parse().unwrap_or(0);
        if apps.is_empty() {
            return Ok(json!({ "ok": true, "result": {
                "apps": {},
                "packages": { "1000": { "packageinfo": { "appids": [app], "depotids": [depot] } } },
                "unknownApps": [], "unknownPackages": []
            }}));
        }
        Ok(json!({ "ok": true, "result": {
            "apps": { (self.app.clone()): self.appinfo() },
            "packages": {}, "unknownApps": [], "unknownPackages": []
        }}))
    }
    fn depot_key(&self, _lease_id: u32, _app_id: u32, _depot_id: u32) -> Result<Value, String> {
        Ok(json!({ "ok": true, "result": {
            "eresult": 1,
            "keyHex": "fa4e000000000000000000000000000000000000000000000000000000000065"
        }}))
    }
    fn manifest_request_code(
        &self,
        _lease_id: u32,
        _app_id: u32,
        _depot_id: u32,
        _manifest_id: String,
        _branch: String,
    ) -> Result<Value, String> {
        Ok(json!({ "ok": true, "result": { "requestCode": "0" } }))
    }
    fn content_servers(&self, _lease_id: u32, _app_id: Option<u32>) -> Result<Value, String> {
        Ok(json!({ "ok": true, "result": [
            { "Host": "cdn.test.invalid", "type": "CDN", "https_support": "mandatory", "weightedload": 1 }
        ]}))
    }
    fn anon_product_info(
        &self,
        _apps: Vec<u32>,
        _packages: Vec<u32>,
        _incl_tokens: bool,
        _timeout: Option<Duration>,
    ) -> Result<Value, String> {
        self.note("target");
        if self.panic_target.load(Ordering::SeqCst) {
            panic!("the target read panicked");
        }
        self.target.pass();
        Ok(
            json!({ "ok": true, "result": { "apps": { (self.app.clone()): {
                "appinfo": { "config": { "installdir": "Test Game" } }
            }}}}),
        )
    }
    fn ensure_client_ready(&self, _app_id: &str) -> Value {
        self.note("gate");
        self.gate.pass();
        json!({ "ready": true })
    }
    fn persisted_steam_id64(&self) -> Option<String> {
        None
    }
}

impl LibOwner for World {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        let word = args["op"].as_str().unwrap_or_default().to_string();
        self.note(format!("{op}:{word}"));
        if op == "steamlib_resume" && word == "markIncomplete" {
            self.incomplete.pass();
        }
        Ok(json!({}))
    }
    fn entry(&self, app_id: &str) -> Option<Value> {
        if app_id != self.app || !self.breadcrumb.load(Ordering::SeqCst) {
            return None;
        }
        Some(json!({ "install": {
            "steamResumePending": true,
            "steamResumeTargetSteamappsDir": self.steam_root().join("steamapps").to_string_lossy(),
            "steamResumeInstalldir": "Test Game",
        }}))
    }
}

impl PollOps for World {
    fn op(&self, op: &str, _args: Value) -> Result<Value, String> {
        self.note(op);
        // 90.3-05: a conflict scan that does not answer an array refuses the whole cancel-delete, so
        // the stub answers "no other manifest" for it.
        if op == "steampoll_acf_find_other_manifests" {
            return Ok(json!([]));
        }
        Ok(Value::Null)
    }
}

impl SafetyOps for World {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.note(op);
        if op == "safety_remove_tree" {
            self.remove.pass();
        }
        // 90.3-05: the cancel-delete asks the guard about the partial tree once the conflict scan is
        // clean, so the stub answers an all-clear for every target it is asked about.
        if op == "safety_check_removal" {
            if self.drop_items.load(Ordering::SeqCst) {
                return Ok(json!({ "overall": "yes", "items": [] }));
            }
            let items: Vec<Value> = args["targets"]
                .as_array()
                .map(|t| {
                    t.iter()
                        .map(|t| {
                            json!({
                                "id": t["id"],
                                "verdict": "yes",
                                "reason": "ok",
                                "isLink": false,
                                "absent": false,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            return Ok(json!({ "overall": "yes", "items": items }));
        }
        Ok(Value::Null)
    }
}

impl JobRunner for World {
    fn run(&self, op: &str, request: &Value, _host: Arc<dyn JobHost>) -> Result<Value, String> {
        self.note(op);
        let job_id = request["jobId"].as_str().unwrap_or_default();
        let cancelled = self.job.pass();
        Ok(completed(
            job_id,
            if cancelled { "cancelled" } else { "completed" },
        ))
    }
    fn cancel(&self, _job_id: &str) -> bool {
        match self.job_cancel {
            JobCancel::Honour => {
                self.note("depot_job_cancel");
                self.job.wake_cancelled();
                true
            }
            JobCancel::TooLate => {
                self.note("depot_job_cancel:too-late");
                false
            }
        }
    }
}

impl Frontend for World {
    fn emit(&self, _channel: &str, _payload: Value) {}
    fn bus(&self, _event: &str, _payload: Value) {}
}

impl Opener for World {
    fn open(&self, url: &str) -> Result<(), String> {
        self.note(format!("open {url}"));
        Ok(())
    }
}

impl HelperRun for World {
    fn run(&self, _argv: Vec<String>, _timeout: Duration) -> HelperOutput {
        HelperOutput::default()
    }
}

impl PromptAcks for World {
    fn get(&self, _app_id: &str) -> Option<String> {
        None
    }
    fn set(&self, _app_id: &str, _target_build: &str) -> Result<(), String> {
        Ok(())
    }
}

impl Sleeper for World {
    fn sleep(&self, _duration: Duration) {}
}

impl Clock for World {
    fn now_ms(&self) -> u64 {
        1_795_521_600_000
    }
}

fn status_of(answer: &Value) -> &str {
    answer["result"]["status"].as_str().unwrap_or_default()
}

fn manifest_path(world: &World) -> String {
    Path::new(&world.steam_root())
        .join("steamapps")
        .join(format!("appmanifest_{}.acf", world.app))
        .to_string_lossy()
        .into_owned()
}

// ---------------------------------------------------------------------------------------------
// The cases
// ---------------------------------------------------------------------------------------------

#[test]
fn a_second_install_during_a_live_run_joins_it_and_one_job_runs() {
    let _serial = serial();
    let world = World::new(9101, JobCancel::Honour);
    let ctx = world.ctx();
    world.job.arm();
    let first = world.spawn_install(&ctx);
    world.job.wait_entered();
    let second = world.spawn_install(&ctx);
    wait_until("the second install to join", || {
        run_info(&world.app).is_some_and(|i| i.joiners == 1)
    });
    // 98.2-14: a Refresh reads the apps the table holds.
    assert!(gamelib_steaminstall::install::apps_in_flight().contains(&world.app));
    world.job.open();
    let a = first.join().expect("first install");
    let b = second.join().expect("second install");
    assert_eq!(a, b, "both callers answer the one run");
    assert_eq!(status_of(&a), "done");
    assert_eq!(a["handoff"]["manifestPath"], json!(manifest_path(&world)));
    assert_eq!(world.count("depot_job_run"), 1);
    assert_eq!(world.count("gate"), 1);
    assert_eq!(world.pushes(), ["begin", "end"]);
    assert!(run_info(&world.app).is_none());
    assert!(!gamelib_steaminstall::install::apps_in_flight().contains(&world.app));
    assert!(world.leases_released());
}

#[test]
fn an_install_during_a_teardown_waits_for_it_then_starts_fresh() {
    let _serial = serial();
    let world = World::new(9111, JobCancel::Honour);
    let ctx = world.ctx();
    world.job.arm();
    world.incomplete.arm();
    let first = world.spawn_install(&ctx);
    world.job.wait_entered();
    assert!(cancel(&world.app));
    // The first run is parked writing its incomplete breadcrumb: still tearing down.
    world.incomplete.wait_entered();
    let second = world.spawn_install(&ctx);
    wait_until("the second install to wait out the teardown", || {
        run_info(&world.app).is_some_and(|i| i.aborted && i.waiting == 1)
    });
    assert_eq!(
        world.count("gate"),
        1,
        "nothing of the second run before the teardown ends"
    );
    world.incomplete.open();
    let a = first.join().expect("first install");
    let b = second.join().expect("second install");
    assert_eq!(status_of(&a), "abort");
    assert_eq!(status_of(&b), "done");
    assert_eq!(world.count("depot_job_run"), 2);
    assert_eq!(world.pushes(), ["begin", "aborted", "end", "begin", "end"]);
    let first_end = world
        .position("steamlib_session_native:end")
        .expect("an end");
    let second_gate = world
        .log()
        .iter()
        .enumerate()
        .filter(|(_, l)| *l == "gate")
        .nth(1)
        .map(|(i, _)| i)
        .expect("a second gate");
    assert!(
        first_end < second_gate,
        "the runs never overlap: {:?}",
        world.log()
    );
    assert!(world.leases_released());
}

#[test]
fn a_cancel_during_the_client_gate_starts_no_job() {
    let _serial = serial();
    let world = World::new(9121, JobCancel::Honour);
    let ctx = world.ctx();
    world.gate.arm();
    let run = world.spawn_install(&ctx);
    world.gate.wait_entered();
    assert!(cancel(&world.app));
    world.gate.open();
    let answer = run.join().expect("install");
    assert_eq!(status_of(&answer), "abort");
    assert_eq!(world.count("depot_job_run"), 0);
    assert_eq!(world.position("steamlib_resume:markStarted"), None);
    assert_eq!(
        world
            .log()
            .iter()
            .filter(|l| l.starts_with("acquire "))
            .count(),
        0
    );
    // The owner sees begin before aborted although the cancel landed first.
    assert_eq!(world.pushes(), ["begin", "aborted", "end"]);
    assert!(run_info(&world.app).is_none());
}

#[test]
fn a_cancel_during_the_target_resolve_starts_no_job_and_releases_the_lease() {
    let _serial = serial();
    let world = World::new(9131, JobCancel::Honour);
    let ctx = world.ctx();
    world.target.arm();
    let run = world.spawn_install(&ctx);
    world.target.wait_entered();
    assert!(cancel(&world.app));
    world.target.open();
    let answer = run.join().expect("install");
    assert_eq!(status_of(&answer), "abort");
    assert_eq!(world.count("depot_job_run"), 0);
    assert_eq!(world.position("steamlib_resume:markStarted"), None);
    assert_eq!(world.pushes(), ["begin", "aborted", "end"]);
    assert!(world.leases_released(), "{:?}", world.log());
}

/// 90.5-02 (todo steam-install-cancel-during-target-resolve-waits-out-the-pics-bound): the target read
/// is parked and never answers until the test ends, as a silent PICS read would. The cancel ends the
/// install at once as an abort, instead of after the read's own bound.
#[test]
fn cancel_during_a_target_read_that_never_answers() {
    let _serial = serial();
    let world = World::new(9133, JobCancel::Honour);
    let ctx = world.ctx();
    world.target.arm();
    let run = world.spawn_install(&ctx);
    world.target.wait_entered();
    let cancelled_at = Instant::now();
    assert!(cancel(&world.app));
    // The read is still parked: the install must not be waiting on it.
    let deadline = Instant::now() + Duration::from_secs(2);
    while !run.is_finished() {
        assert!(
            Instant::now() < deadline,
            "the install is still waiting on a target read that never answers: {:?}",
            world.log()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    let answer = run.join().expect("install");
    assert!(cancelled_at.elapsed() < Duration::from_secs(2));
    assert_eq!(status_of(&answer), "abort");
    assert_eq!(world.count("depot_job_run"), 0);
    assert_eq!(world.position("steamlib_resume:markStarted"), None);
    assert_eq!(world.pushes(), ["begin", "aborted", "end"]);
    assert!(world.leases_released(), "{:?}", world.log());
    assert!(run_info(&world.app).is_none());
    // Let the abandoned read finish so its thread does not outlive the test.
    world.target.open();
}

/// 90.5 WR-01: a panic on the target-resolve thread reaches the install as a panic, at once. It used to
/// leave the waiter blocked until a cancel, because the cancel listener kept a sender alive.
#[test]
fn a_panic_in_the_target_resolve_ends_the_install_without_a_cancel() {
    let _serial = serial();
    let world = World::new(9135, JobCancel::Honour);
    let ctx = world.ctx();
    world.panic_target.store(true, Ordering::SeqCst);
    let run = world.spawn_install(&ctx);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !run.is_finished() {
        assert!(
            Instant::now() < deadline,
            "the install is still waiting on a target resolve that panicked: {:?}",
            world.log()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(run.join().is_err(), "the panic surfaces from the install");
    assert!(world.leases_released(), "{:?}", world.log());
    assert!(run_info(&world.app).is_none());
}

#[test]
fn a_cancel_raced_against_a_finished_job_reports_cancelled() {
    let _serial = serial();
    let world = World::new(9141, JobCancel::TooLate);
    let ctx = world.ctx();
    world.job.arm();
    let run = world.spawn_install(&ctx);
    world.job.wait_entered();
    assert!(cancel(&world.app));
    // The job finishes anyway: the cancel found nothing to stop.
    world.job.open();
    let answer = run.join().expect("install");
    assert_eq!(status_of(&answer), "abort");
    assert_eq!(world.count("depot_job_cancel:too-late"), 1);
    assert_eq!(world.count("steamlib_resume:markIncomplete"), 1);
    assert_eq!(world.count("steamlib_resume:clear"), 0);
    assert!(answer.get("handoff").is_none());
    assert!(world.leases_released());
}

#[test]
fn a_shutdown_mid_job_cancels_it_writes_incomplete_and_releases_the_registrant() {
    let _serial = serial();
    let world = World::new(9151, JobCancel::Honour);
    let ctx = world.ctx();
    world.job.arm();
    let run = world.spawn_install(&ctx);
    world.job.wait_entered();
    // The exit drain: cancels the token, then waits for every registrant.
    let held = ctx.shutdown.drain(Duration::from_secs(5));
    assert!(held.is_empty(), "still held at the deadline: {held:?}");
    // The registrant is dropped only after the breadcrumb write (WR-05: no durable step cut).
    assert_eq!(world.count("depot_job_cancel"), 1);
    assert_eq!(world.count("steamlib_resume:markIncomplete"), 1);
    let answer = run.join().expect("install");
    assert_eq!(status_of(&answer), "abort");
    assert!(world.leases_released());
    assert!(run_info(&world.app).is_none());
}

#[test]
fn cancel_all_cancels_every_live_run_and_a_cancel_with_no_run_is_false() {
    let _serial = serial();
    assert!(!cancel("9169"));
    assert_eq!(cancel_all(), 0);
    let one = World::new(9161, JobCancel::Honour);
    let two = World::new(9163, JobCancel::Honour);
    let (ctx_one, ctx_two) = (one.ctx(), two.ctx());
    one.job.arm();
    two.job.arm();
    let a = one.spawn_install(&ctx_one);
    let b = two.spawn_install(&ctx_two);
    one.job.wait_entered();
    two.job.wait_entered();
    assert_eq!(cancel_all(), 2);
    assert_eq!(status_of(&a.join().expect("first")), "abort");
    assert_eq!(status_of(&b.join().expect("second")), "abort");
    assert_eq!(one.count("steamlib_resume:markIncomplete"), 1);
    assert_eq!(two.count("steamlib_resume:markIncomplete"), 1);
    assert!(!cancel(&one.app), "an ended run is not cancelled again");
}

/// CR-01: the TS deleted with no await between its last in-flight check and the removal, so a
/// restarted install could not race it. Rust ops run on their own threads, so the delete reserves the
/// app: an install that arrives while the partial tree is being removed waits until the delete ends,
/// then starts fresh, and never touches the tree (or the breadcrumb) mid-removal.
#[test]
fn an_install_during_a_cancel_delete_waits_for_the_removal_to_end() {
    let _serial = serial();
    let world = World::new(9171, JobCancel::Honour);
    world.breadcrumb.store(true, Ordering::SeqCst);
    let ctx = world.ctx();
    world.remove.arm();
    let delete = {
        let ctx = ctx.clone();
        let settings = world.settings();
        let args = CancelDeleteArgs {
            app_id: world.app.clone(),
            known_installs: Some(Vec::new()),
            protected_roots: Vec::new(),
        };
        std::thread::spawn(move || delete_cancelled_install(&ctx, &settings, &args))
    };
    world.remove.wait_entered();
    let install = world.spawn_install(&ctx);
    wait_until("the install to wait out the delete", || {
        run_info(&world.app).is_some_and(|i| i.aborted && i.waiting == 1)
    });
    assert_eq!(
        world.count("gate"),
        0,
        "no install step while the delete is removing files: {:?}",
        world.log()
    );
    world.remove.open();
    delete.join().expect("cancel-delete");
    let answer = install.join().expect("install");
    assert_eq!(status_of(&answer), "done");
    let removed = world.position("safety_remove_tree").expect("a removal");
    let gate = world.position("gate").expect("a gate");
    assert!(
        removed < gate,
        "the install began after the removal: {:?}",
        world.log()
    );
    // Nothing of the reservation reaches the owner: one run, one begin and one end.
    assert_eq!(world.pushes(), ["begin", "end"]);
    assert!(run_info(&world.app).is_none());
    assert!(!cancel(&world.app));
}

/// IN-12: a `yes` verdict that carries no item for the install root gives the delete nothing to
/// re-assert against, so it refuses and removes nothing. (`check_removal` rejects the reply as a
/// bad one first; the explicit refusal behind it keeps the delete closed if that check changes.)
#[test]
fn a_cancel_delete_refuses_a_yes_verdict_that_carries_no_item_for_the_install_root() {
    let _serial = serial();
    let world = World::new(9191, JobCancel::Honour);
    world.breadcrumb.store(true, Ordering::SeqCst);
    world.drop_items.store(true, Ordering::SeqCst);
    let ctx = world.ctx();
    let args = CancelDeleteArgs {
        app_id: world.app.clone(),
        known_installs: Some(Vec::new()),
        protected_roots: Vec::new(),
    };
    let answer = delete_cancelled_install(&ctx, &world.settings(), &args);
    assert_eq!(answer["status"], "refused", "{answer}");
    assert_eq!(
        world.count("safety_remove_tree"),
        0,
        "nothing was removed: {:?}",
        world.log()
    );
}

/// CR-01: a delete that finds a run already registered is refused and leaves the run alone.
#[test]
fn a_cancel_delete_reservation_is_refused_while_a_run_holds_the_app() {
    let _serial = serial();
    let world = World::new(9181, JobCancel::Honour);
    let ctx = world.ctx();
    world.job.arm();
    let run = world.spawn_install(&ctx);
    world.job.wait_entered();
    assert!(gamelib_steaminstall::install::reserve_for_delete(&ctx, &world.app).is_none());
    world.job.open();
    assert_eq!(status_of(&run.join().expect("install")), "done");
    let reservation = gamelib_steaminstall::install::reserve_for_delete(&ctx, &world.app)
        .expect("a free app is reserved");
    assert!(!cancel(&world.app), "a reservation is not a run to cancel");
    drop(reservation);
    assert!(run_info(&world.app).is_none());
}

// ---------------------------------------------------------------------------------------------
// CR-02: the job-root guard (T-73-45 / T-90.1-25) on the in-process job path
// ---------------------------------------------------------------------------------------------

fn bridge_opts(target: &Path, installdir: &str, update: bool) -> Value {
    let mut opts = json!({
        "os": "macos",
        "targetSteamappsDir": target.to_string_lossy(),
        "installdir": installdir,
    });
    if update {
        opts["oldGidByDepot"] = json!([["9192", "9000000000000000101"]]);
    }
    opts
}

fn bridge_download(world: &Arc<World>, target: &Path, installdir: &str, update: bool) -> Value {
    let args: DownloadDepotsArgs = serde_json::from_value(json!({
        "appId": world.app,
        "opts": bridge_opts(target, installdir, update),
    }))
    .expect("download args");
    let out = download_depots_with(
        &world.ctx(),
        &args,
        &gamelib_steaminstall::plan::CancelToken::new(),
        &|| "job-1".to_string(),
    );
    serde_json::to_value(&out).expect("an outcome")
}

#[test]
fn a_bridge_download_into_the_library_runs_its_job() {
    // The positive control: the refusals below are the guard, not a world that cannot reach a job.
    let _serial = serial();
    let world = World::new(9191, JobCancel::Honour);
    let steamapps = world.steam_root().join("steamapps");
    let out = bridge_download(&world, &steamapps, "Test Game", false);
    assert_eq!(world.count("depot_job_run"), 1, "{out} {:?}", world.log());
    assert!(world.leases_released());
}

#[test]
fn a_bridge_update_whose_installdir_climbs_out_of_common_is_refused_before_any_lease() {
    let _serial = serial();
    let world = World::new(9191, JobCancel::Honour);
    let steamapps = world.steam_root().join("steamapps");
    for installdir in ["../..", "../../../..", "..", "a/../../b", "", "   "] {
        let out = bridge_download(&world, &steamapps, installdir, true);
        assert_eq!(out["status"], json!("error"), "{installdir:?}: {out}");
    }
    assert_eq!(world.count("depot_job_run"), 0, "{:?}", world.log());
    assert!(
        !world.log().iter().any(|l| l.starts_with("acquire ")),
        "no lease for a refused installdir: {:?}",
        world.log()
    );
}

#[test]
fn a_bridge_download_whose_target_is_outside_any_steamapps_starts_no_job() {
    let _serial = serial();
    let world = World::new(9191, JobCancel::Honour);
    let outside = world.root().join("Elsewhere");
    let out = bridge_download(&world, &outside, "Test Game", false);
    assert_eq!(out["status"], json!("error"), "{out}");
    assert_eq!(world.count("depot_job_run"), 0, "{:?}", world.log());
    assert!(world.leases_released());
}

#[test]
fn a_bridge_verify_whose_target_is_outside_any_steamapps_starts_no_job() {
    let _serial = serial();
    let world = World::new(9191, JobCancel::Honour);
    let outside = world.root().join("Elsewhere");
    let args: VerifyArgs = serde_json::from_value(json!({
        "appId": world.app,
        "opts": bridge_opts(&outside, "Test Game", false),
        "installed": { "buildid": "9001", "depots": [
            { "depotId": world.depot, "manifest": "9000000000000000101" }
        ]},
    }))
    .expect("verify args");
    let out = verify_installed_depots_with(
        &world.ctx(),
        &args,
        &gamelib_steaminstall::plan::CancelToken::new(),
        &|| "job-1".to_string(),
    );
    let out = serde_json::to_value(&out).expect("an outcome");
    assert_eq!(out["status"], json!("error"), "{out}");
    assert_eq!(world.count("depot_job_run"), 0, "{:?}", world.log());
    assert!(world.leases_released());
}

// ---------------------------------------------------------------------------------------------
// WR-03: a panic inside a leased op still releases its lease
// ---------------------------------------------------------------------------------------------

/// Runs `op` expecting it to panic (as `ops::dispatch`'s `catch_unwind` would turn into `<op>:panic`).
fn panics(op: impl FnOnce()) {
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(op));
    assert!(caught.is_err(), "the scripted panic did not reach the op");
}

#[test]
fn a_panic_in_a_bridge_download_releases_its_lease() {
    let _serial = serial();
    let world = World::new(9201, JobCancel::Honour);
    world.panic_pics.store(true, Ordering::SeqCst);
    let steamapps = world.steam_root().join("steamapps");
    panics(|| {
        bridge_download(&world, &steamapps, "Test Game", false);
    });
    assert_eq!(world.count("acquire 1"), 1, "{:?}", world.log());
    assert!(world.leases_released(), "{:?}", world.log());
}

#[test]
fn a_panic_in_a_bridge_verify_releases_its_lease() {
    let _serial = serial();
    let world = World::new(9203, JobCancel::Honour);
    world.panic_pics.store(true, Ordering::SeqCst);
    let steamapps = world.steam_root().join("steamapps");
    let args: VerifyArgs = serde_json::from_value(json!({
        "appId": world.app,
        "opts": bridge_opts(&steamapps, "Test Game", false),
        "installed": { "buildid": "9001", "depots": [
            { "depotId": world.depot, "manifest": "9000000000000000101" }
        ]},
    }))
    .expect("verify args");
    panics(|| {
        verify_installed_depots_with(
            &world.ctx(),
            &args,
            &gamelib_steaminstall::plan::CancelToken::new(),
            &|| "job-1".to_string(),
        );
    });
    assert_eq!(world.count("acquire 1"), 1, "{:?}", world.log());
    assert!(world.leases_released(), "{:?}", world.log());
}

#[test]
fn a_panic_in_a_prescreen_releases_its_lease() {
    let _serial = serial();
    let world = World::new(9205, JobCancel::Honour);
    world.panic_pics.store(true, Ordering::SeqCst);
    let opts = gamelib_steaminstall::plan::PlanOpts {
        os: "windows".to_string(),
        target_steamapps_dir: world.steam_root().join("steamapps"),
        installdir: "Test Game".to_string(),
        ..Default::default()
    };
    panics(|| {
        gamelib_steaminstall::plan::prescreen_bridge_depots(
            &world.ctx(),
            &world.app,
            &opts,
            &gamelib_steaminstall::plan::CancelToken::new(),
            &|| "job-1".to_string(),
        );
    });
    assert_eq!(world.count("acquire 1"), 1, "{:?}", world.log());
    assert!(world.leases_released(), "{:?}", world.log());
}

// ---------------------------------------------------------------------------------------------
// WR-04: a non-digit app id never names a manifest path (a TF-19-2 sibling)
// ---------------------------------------------------------------------------------------------

#[test]
fn a_resume_of_a_non_numeric_app_id_answers_null_and_touches_nothing() {
    let _serial = serial();
    let world = World::new(9211, JobCancel::Honour);
    let ctx = world.ctx();
    for app_id in ["../../../etc/x", "abc", "12a", ""] {
        let args = ResumeArgs {
            app_id: app_id.to_string(),
        };
        let answer =
            resume_interrupted_install_with(&ctx, &world.settings(), &args, &|| "job".to_string());
        assert_eq!(answer, Value::Null, "{app_id:?}");
    }
    assert!(
        world.log().is_empty(),
        "no owner push, poll or port call: {:?}",
        world.log()
    );
}

#[test]
fn an_install_of_a_non_numeric_app_id_is_refused_before_the_gate_the_slot_and_any_push() {
    let _serial = serial();
    let world = World::new(9213, JobCancel::Honour);
    let ctx = world.ctx();
    let mut args = world.args();
    args.app_id = "../../x".to_string();
    let answer = install(&ctx, &world.settings(), &args);
    assert_eq!(status_of(&answer), "error", "{answer}");
    // 90.5-02: the hand-off's spelling, and the refusal is the first check.
    assert_eq!(
        answer["result"]["error"],
        json!("Invalid appId: ../../x"),
        "{answer}"
    );
    assert!(
        world.log().is_empty(),
        "no client gate, push, lease, target resolve or breadcrumb: {:?}",
        world.log()
    );
    assert!(run_info("../../x").is_none(), "no run slot was registered");
}
