//! The stand-ins and the setup for driving the whole shared-redist op over the production `ProcWineRunner`, for the
//! two real-child cancel proofs: `shutdown.rs` (the app's quit, 95.1-16) and `redist_user_cancel.rs` (the user's
//! cancel, 95.1-22).
//!
//! The two are separate test binaries, and so separate processes: the quit cancels
//! `gamelib_core::shutdown::global()`, which cannot be reset, and the redist slot (`redist::install_for_test`) and the
//! tracked-op registry are process-wide. Each binary passes its own sleep marker ([`marker`]): the marker carries the
//! test process's pid and `find_child` matches it to the end of the command line, so a concurrent run from a sibling
//! worktree, or a `sleep` left by an earlier failed run, is never matched.
//!
//! The download is scripted to answer one vcredist depot with one entry; the "wine" is a small script that answers
//! `reg` steps at once (so the null display window opens and its marker is written to the ledger) and runs `sleep`
//! for the installer, so the installer is a real long child. Nothing here derives `Debug` (T-28-04).
#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::global;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_proc::spec::SpecProcRunner;
use gamelib_steambridge::ports::{
    BridgeCtx, BridgeEngine, BridgePaths, BridgeStore, RedistDownload, RedistOptIn,
};
use gamelib_steambridge::prod::{InProcessScans, ProcWineRunner};
use gamelib_steambridge::redist::{self, RedistCtx};
use gamelib_steaminstall::bridge_facts::bottle_dir;
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::{Acquired, Frontend, InstallCm};
use gamelib_store::host::StoreHost;
use gamelib_wine::ctx::WineCtx;
use gamelib_wine::wine_cmd::WineHost;
use serde_json::{json, Value};

pub const APP_ID: &str = "1000000";
pub const BOTTLE: &str = "GameLibSteamBridge-1000000";

pub fn wine_ctx(root: &Path) -> Arc<WineCtx> {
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
/// process itself, so `pgrep -f` finds it and killing the step's tree kills it. It logs with `printf`, never `echo`:
/// the installer's `$1` is a Windows path, and macOS `sh`'s `echo` reads the `\c` in `Z:\cache` as "stop, no newline",
/// which glues the next step onto the installer's line and hides it from [`reg_steps`].
pub fn write_wine(path: &Path, log: &Path, marker: &str) {
    let script = format!(
        "#!/bin/sh\nprintf '%s %s\\n' \"$1\" \"$2\" >> '{log}'\ncase \"$1\" in\n  reg)\n    case \"$2\" in\n      query) exit 1 ;;\n      *) exit 0 ;;\n    esac ;;\nesac\nexec /bin/sleep {marker}\n",
        log = log.display()
    );
    fs::create_dir_all(path.parent().expect("a bin directory")).expect("make the bin directory");
    fs::write(path, script).expect("write the stand-in wine");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("make it executable");
}

/// Every line the stand-in wine has logged, in order.
pub fn steps(log: &Path) -> Vec<String> {
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

/// How many `reg` steps the stand-in wine has logged.
pub fn reg_steps(log: &Path) -> usize {
    steps(log)
        .iter()
        .filter(|line| line.starts_with("reg "))
        .count()
}

/// The sleep length of this test process's installer stand-in: `base` with the process id appended as further
/// decimals, so it is still a length `sleep` takes.
pub fn marker(base: &str) -> String {
    format!("{base}{}", std::process::id())
}

/// The pid of the one process running `sleep <marker>`, polled for at most `limit`. The pattern is end-anchored, so
/// the marker of a process whose pid merely extends this one's digits does not match.
pub fn find_child(marker: &str, limit: Duration) -> Option<u32> {
    let pattern = format!("sleep {}$", marker.replace('.', "\\."));
    let started = Instant::now();
    while started.elapsed() < limit {
        let out = Command::new("pgrep").args(["-f", &pattern]).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(pid) = text.lines().find_map(|l| l.trim().parse::<u32>().ok()) {
            return Some(pid);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

/// Whether process `pid` exists (a zombie counts: the runner reaps its child before it answers).
pub fn pid_alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// The download: one vcredist depot with one entry, answered at once.
pub struct OneDepot;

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
pub struct NoOptIn;

impl RedistOptIn for NoOptIn {
    fn steam_shared_redists(&self, _: &str) -> Option<Value> {
        None
    }
}

/// Answers the session end as a CrossOver install that was found and a `wineserver -k` that ran, and records
/// every `engine_bottle_kill_wineserver` and how many came after `after_cancel` was set (the test sets it just
/// before its quit or its user cancel).
pub struct RecordingEngine {
    pub after_cancel: Arc<AtomicBool>,
    pub kills: AtomicUsize,
    pub kills_after_cancel: AtomicUsize,
    pub ops: Mutex<Vec<String>>,
}

impl RecordingEngine {
    pub fn new(after_cancel: Arc<AtomicBool>) -> RecordingEngine {
        RecordingEngine {
            after_cancel,
            kills: AtomicUsize::new(0),
            kills_after_cancel: AtomicUsize::new(0),
            ops: Mutex::new(Vec::new()),
        }
    }
}

impl BridgeEngine for RecordingEngine {
    fn op(&self, op: &str, _: Value) -> Result<Value, String> {
        self.ops.lock().unwrap().push(op.to_string());
        match op {
            "engine_cx_resolve_bin_dir" => Ok(json!("/nonexistent/crossover/bin")),
            "engine_bottle_kill_wineserver" => {
                self.kills.fetch_add(1, Ordering::SeqCst);
                if self.after_cancel.load(Ordering::SeqCst) {
                    self.kills_after_cancel.fetch_add(1, Ordering::SeqCst);
                }
                Ok(json!(true))
            }
            _ => Ok(Value::Null),
        }
    }
}

/// Nothing the op reads on the renderer or the bus matters here.
pub struct Quiet;

impl Frontend for Quiet {
    fn emit(&self, _: &str, _: Value) {}
    fn bus(&self, _: &str, _: Value) {}
}

/// A store with no record for any app.
pub struct NoStore;

impl BridgeStore for NoStore {
    fn bridge_record(&self, _: &str) -> Option<Value> {
        None
    }
    fn replace_bridge_record(&self, _: &str, _: Option<Value>) -> Result<bool, String> {
        Err("read-only".to_string())
    }
}

/// A CM that answers every read as down: the redist op never reaches it.
pub struct NoCm;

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

/// One set-up shared-redist op: what to dispatch it with, and what the test reads back.
pub struct Rig {
    pub bridge: BridgeCtx,
    pub args: Value,
    pub log: PathBuf,
    pub bottle: PathBuf,
    pub engine: Arc<RecordingEngine>,
    pub after_cancel: Arc<AtomicBool>,
}

/// Seeds the per-game bottle under `root`, writes the stand-in wine with `marker`, and installs the redist context
/// over the production `ProcWineRunner` on the process-wide shutdown, as the shell does.
pub fn rig(root: &Path, marker: &str) -> Rig {
    let home = root.join("home");
    let bottle = bottle_dir(&home, BOTTLE);
    fs::create_dir_all(&bottle).expect("seed the per-game bottle, no ledger");
    let log = root.join("wine-steps.log");
    let wine_bin = root.join("engine").join("bin").join("wine");
    write_wine(&wine_bin, &log, marker);

    let ctx = wine_ctx(root);
    let after_cancel = Arc::new(AtomicBool::new(false));
    let engine = Arc::new(RecordingEngine::new(after_cancel.clone()));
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
            user_home: home,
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
    Rig {
        bridge,
        args,
        log,
        bottle,
        engine,
        after_cancel,
    }
}
