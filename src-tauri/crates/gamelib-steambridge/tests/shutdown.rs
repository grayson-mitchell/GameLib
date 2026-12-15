//! The whole shared-redist op, quit by the process-wide shutdown token while an installer runs, leaves no orphan
//! and does no exit-path restore (95.1-03 seam half, 95.1-16 op half: SC2, T-95.1-26, T-95.1-27, Pitfall 4).
//!
//! `ProcWineRunner` runs gamelib-wine's `run_wine_command`, which spawns through gamelib-proc's `SpecProcRunner`
//! (helper class); that runner watches `gamelib_core::shutdown::global()`, and a cancelled token cannot be
//! reset, so this is the only test of this binary (the `gamelib-legendary` `shutdown_stub.rs` shape). The wine
//! context's shutdown is the global one, as in the shell.
//!
//! The op is driven the way the shell drives it: `ops::dispatch("steambridge_redist_install", ...)` on a thread,
//! which holds the `steambridge` registrant for the op, over the production `ProcWineRunner`. The download is
//! scripted to answer one vcredist depot with one entry; the "wine" is a small script that answers `reg` steps at
//! once (so the null display window opens and its marker is written to the ledger) and runs `sleep` for the
//! installer, so the installer is a real long child. The test waits until that child is alive, cancels the token
//! and drains with the budget's drain share, then proves from outside that the drain returned inside the bound with
//! nothing still held, the child no longer exists, the op answered `cancelled`, no `reg` step and no session end
//! ran after the cancel, and the ledger still carries the `displayDriver` marker the next run repairs first.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_proc::spec::SpecProcRunner;
use gamelib_steambridge::ops;
use gamelib_steambridge::ports::{
    BridgeCtx, BridgeEngine, BridgePaths, BridgeStore, RedistDownload, RedistOptIn,
};
use gamelib_steambridge::prod::{InProcessScans, ProcWineRunner};
use gamelib_steambridge::redist::{self, ledger::LEDGER_FILE, RedistCtx};
use gamelib_steaminstall::bridge_facts::bottle_dir;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::{Acquired, Frontend, InstallCm};
use gamelib_store::host::StoreHost;
use gamelib_wine::ctx::WineCtx;
use gamelib_wine::wine_cmd::WineHost;
use serde_json::{json, Value};

/// A sleep length no other process on the machine uses, so a `pgrep -f` on it finds this child only.
const MARKER: &str = "61.7391";
const APP_ID: &str = "1000000";
const BOTTLE: &str = "GameLibSteamBridge-1000000";

fn wine_ctx(root: &Path) -> Arc<WineCtx> {
    let engine = EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        Platform::Linux,
        EnginePaths {
            app_folder: root.to_path_buf(),
            user_data: root.to_path_buf(),
            tools_path: root.join("tools"),
            user_home: root.join("home"),
            temp: root.join("temp"),
        },
        global().clone(),
    )
    // The production spawn seam: gamelib-proc, helper class.
    .with_proc(Arc::new(SpecProcRunner));
    Arc::new(WineCtx::new(Arc::new(engine), root.join("runtime")))
}

/// The stand-in wine: logs `$1 $2` of every step, answers `reg query` as "no such value" and every other `reg`
/// step as done, and runs the marker sleep for anything else (the installer). `exec` makes the sleep the
/// process itself, so `pgrep -f` finds it and killing the step's tree kills it.
fn write_wine(path: &Path, log: &Path) {
    let script = format!(
        "#!/bin/sh\necho \"$1 $2\" >> '{log}'\ncase \"$1\" in\n  reg)\n    case \"$2\" in\n      query) exit 1 ;;\n      *) exit 0 ;;\n    esac ;;\nesac\nexec /bin/sleep {MARKER}\n",
        log = log.display()
    );
    fs::create_dir_all(path.parent().expect("a bin directory")).expect("make the bin directory");
    fs::write(path, script).expect("write the stand-in wine");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("make it executable");
}

/// How many `reg` steps the stand-in wine has logged.
fn reg_steps(log: &Path) -> usize {
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .filter(|line| line.starts_with("reg "))
        .count()
}

/// The pid of the one process running `sleep MARKER`, polled for at most `limit`.
fn find_child(limit: Duration) -> Option<u32> {
    let started = Instant::now();
    while started.elapsed() < limit {
        let out = Command::new("pgrep")
            .args(["-f", &format!("sleep {MARKER}")])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(pid) = text.lines().find_map(|l| l.trim().parse::<u32>().ok()) {
            return Some(pid);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

/// Whether process `pid` exists (a zombie counts: the runner reaps its child before it answers).
fn pid_alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// The download: one vcredist depot with one entry, answered at once.
struct OneDepot;

impl RedistDownload for OneDepot {
    fn download(
        &self,
        _: &Value,
        _: &CancelToken,
        on_component: &dyn Fn(&str),
    ) -> Result<Value, String> {
        on_component("vcredist 2010");
        Ok(json!({
            "status": "ok",
            "depots": [{
                "depotId": "228983",
                "gid": "gid-228983",
                "kind": "vcredist",
                "label": "vcredist 2010",
                "installDirHost": "/cache/steamapps/common/Steamworks Shared",
                "entries": [{
                    "name": "x86",
                    "hasRunKey": "HKEY_LOCAL_MACHINE\\Software\\Valve\\Steam\\Apps\\CommonRedist\\vcredist\\2010",
                    "minimumHasRunValue": 1,
                    "processes": [{
                        "process": "%INSTALLDIR%\\_CommonRedist\\vcredist\\2010\\vcredist_x86.exe",
                        "command": "/quiet /norestart"
                    }],
                    "requirementOs": null
                }]
            }],
            "failed": [],
            "skipped": []
        }))
    }
}

/// No known-fix opt-in.
struct NoOptIn;

impl RedistOptIn for NoOptIn {
    fn steam_shared_redists(&self, _: &str) -> Option<Value> {
        None
    }
}

/// Answers the session end as a CrossOver install that was found and a `wineserver -k` that ran, and records
/// every `engine_bottle_kill_wineserver` and how many came after the exit began.
struct RecordingEngine {
    quitting: Arc<AtomicBool>,
    kills: AtomicUsize,
    kills_after_quit: AtomicUsize,
    ops: Mutex<Vec<String>>,
}

impl BridgeEngine for RecordingEngine {
    fn op(&self, op: &str, _: Value) -> Result<Value, String> {
        self.ops.lock().unwrap().push(op.to_string());
        match op {
            "engine_cx_resolve_bin_dir" => Ok(json!("/nonexistent/crossover/bin")),
            "engine_bottle_kill_wineserver" => {
                self.kills.fetch_add(1, Ordering::SeqCst);
                if self.quitting.load(Ordering::SeqCst) {
                    self.kills_after_quit.fetch_add(1, Ordering::SeqCst);
                }
                Ok(json!(true))
            }
            _ => Ok(Value::Null),
        }
    }
}

/// Nothing the op reads on the renderer or the bus matters here.
struct Quiet;

impl Frontend for Quiet {
    fn emit(&self, _: &str, _: Value) {}
    fn bus(&self, _: &str, _: Value) {}
}

/// A store with no record for any app.
struct NoStore;

impl BridgeStore for NoStore {
    fn bridge_record(&self, _: &str) -> Option<Value> {
        None
    }
    fn replace_bridge_record(&self, _: &str, _: Option<Value>) -> Result<bool, String> {
        Err("read-only".to_string())
    }
}

/// A CM that answers every read as down: the redist op never reaches it.
struct NoCm;

impl InstallCm for NoCm {
    fn acquire(&self, _: &str, _: Option<&str>) -> Acquired {
        Acquired::Refused {
            refusal: "not-signed-in".to_string(),
        }
    }
    fn acquire_open(&self, _: &str) -> Option<u32> {
        None
    }
    fn release(&self, _: u32) {}
    fn licenses(&self, _: u32) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn product_info(
        &self,
        _: u32,
        _: Vec<u32>,
        _: Vec<u32>,
        _: bool,
        _: Option<Duration>,
    ) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn depot_key(&self, _: u32, _: u32, _: u32) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn manifest_request_code(
        &self,
        _: u32,
        _: u32,
        _: u32,
        _: String,
        _: String,
    ) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn content_servers(&self, _: u32, _: Option<u32>) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn anon_product_info(
        &self,
        _: Vec<u32>,
        _: Vec<u32>,
        _: bool,
        _: Option<Duration>,
    ) -> Result<Value, String> {
        Err("down".to_string())
    }
    fn ensure_client_ready(&self, _: &str) -> Value {
        json!({ "status": "needs-install", "ready": false })
    }
    fn persisted_steam_id64(&self) -> Option<String> {
        None
    }
}

#[test]
fn shutdown_during_a_redist_installer_leaves_no_orphan_and_no_exit_path_restore() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path().to_path_buf();
    let home = root.join("home");
    let bottle = bottle_dir(&home, BOTTLE);
    fs::create_dir_all(&bottle).expect("seed the per-game bottle, no ledger");
    let log = root.join("wine-steps.log");
    let wine_bin = root.join("engine").join("bin").join("wine");
    write_wine(&wine_bin, &log);

    let ctx = wine_ctx(&root);
    let quitting = Arc::new(AtomicBool::new(false));
    let engine = Arc::new(RecordingEngine {
        quitting: quitting.clone(),
        kills: AtomicUsize::new(0),
        kills_after_quit: AtomicUsize::new(0),
        ops: Mutex::new(Vec::new()),
    });
    redist::install_for_test(Arc::new(RedistCtx {
        wine: Arc::new(ProcWineRunner::new(
            {
                let ctx = ctx.clone();
                move || Some(ctx.clone())
            },
            WineHost::default,
        )),
        engine: engine.clone(),
        download: Arc::new(OneDepot),
        opt_in: Arc::new(NoOptIn),
        frontend: Arc::new(Quiet),
        clock: Arc::new(SystemClock),
        cache_steamapps_dir: root.join("cache"),
        user_home: home.clone(),
        platform: "darwin",
        shutdown: global().clone(),
    }));
    let bridge = BridgeCtx {
        store: Arc::new(NoStore),
        paths: BridgePaths {
            user_home: home.clone(),
            built_shim86: root.join("built").join("steam_api.dll"),
            built_shim64: root.join("built").join("steam_api64.dll"),
        },
        scans: Arc::new(InProcessScans),
        cm: Arc::new(NoCm),
        shutdown: global().clone(),
    };
    let args = json!({
        "appId": APP_ID,
        "bottleSettings": {
            "wineCrossoverBottle": BOTTLE,
            "winePrefix": root.join("prefix").to_string_lossy(),
            "wineVersion": { "bin": wine_bin.to_string_lossy(), "name": "stand-in", "type": "crossover" },
        },
    });

    // The op's thread: `ops::dispatch` holds the `steambridge` registrant for the whole op.
    let op = std::thread::spawn(move || {
        ops::dispatch("steambridge_redist_install", Some(&bridge), &[args])
    });

    let pid = find_child(Duration::from_secs(10)).expect("the installer never started");
    assert!(
        pid_alive(pid),
        "the installer is not running before the exit"
    );
    let reg_before_quit = reg_steps(&log);
    assert!(
        reg_before_quit >= 2,
        "the null display window never opened ({reg_before_quit} reg steps)"
    );
    let marker_on_disk = fs::read_to_string(bottle.join(LEDGER_FILE)).expect("the ledger on disk");
    assert!(
        marker_on_disk.contains("displayDriver"),
        "the window's marker was not written before the switch: {marker_on_disk}"
    );

    // The exit path: cancel the token, then wait for the registrants within the drain share of the budget.
    quitting.store(true, Ordering::SeqCst);
    global().token().cancel();
    let started = Instant::now();
    let still_held = global().drain(ExitBudget::DEFAULT.drain_budget());
    let elapsed = started.elapsed();

    let answer = op.join().expect("the op thread");
    assert!(
        still_held.is_empty(),
        "work was still registered at the exit deadline: {still_held:?}"
    );
    assert!(elapsed < ExitBudget::DEFAULT.drain_budget(), "{elapsed:?}");

    // No orphan: the installer is gone once the exit drain finished.
    let waited = Instant::now();
    while pid_alive(pid) {
        assert!(
            waited.elapsed() < Duration::from_secs(5),
            "the installer (pid {pid}) outlived the shutdown"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    let answer = answer.expect("the op answered");
    assert_eq!(answer["status"], json!("cancelled"), "{answer}");

    // The exit path restored nothing and ended no session: no `reg` step and no `wineserver -k` after the
    // cancel, and the marker the next run repairs first is still in the ledger.
    assert_eq!(
        reg_steps(&log),
        reg_before_quit,
        "a reg step ran after the quit"
    );
    assert_eq!(
        engine.kills_after_quit.load(Ordering::SeqCst),
        0,
        "the session was ended after the quit (ops: {:?})",
        engine.ops.lock().unwrap()
    );
    let ledger = fs::read_to_string(bottle.join(LEDGER_FILE)).expect("the ledger on disk");
    assert!(
        ledger.contains("displayDriver"),
        "the marker was cleared by the exit path: {ledger}"
    );
    assert!(
        !ledger.contains("settled"),
        "a cancelled pass settled: {ledger}"
    );
}
