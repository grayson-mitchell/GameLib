//! The DRM stage's production `reg add` (`ProdWineReg`, 97.1-08) over a real child: it is bounded, it ends when the app quits,
//! it holds a `steambridge-drm` registrant for exactly its run, and it leaves no orphan (T-97.1-30, D-09).
//!
//! `ProdWineReg` runs gamelib-wine's `run_wine_command`, which spawns through gamelib-proc's `SpecProcRunner` (helper class).
//! The wine is a small script, so the child is real: it logs its arguments and answers at once, or becomes a `sleep` with a
//! marker no other process uses, so a `pgrep -f` finds it. Each test builds its own wine context over its own `Shutdown`
//! (never the process-wide one, which cannot be reset), so the three tests run side by side, each with its own marker.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform};
use gamelib_proc::spec::SpecProcRunner;
use gamelib_steambridge::drm::ports::{BottleTarget, ProdWineReg, RegAddOutcome, WineRegPort};
use gamelib_steambridge::drm::registry::build_drm_registry_commands;
use gamelib_store::host::StoreHost;
use gamelib_wine::ctx::WineCtx;
use gamelib_wine::wine_cmd::WineHost;
use serde_json::json;

const BOTTLE: &str = "GameLibSteamBridge-1000000";

fn wine_ctx(root: &Path, shutdown: &Shutdown) -> Arc<WineCtx> {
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
        shutdown.clone(),
    )
    // The production spawn seam: gamelib-proc, helper class.
    .with_proc(Arc::new(SpecProcRunner));
    Arc::new(WineCtx::new(Arc::new(engine), root.join("runtime")))
}

/// Writes the stand-in wine with `body` as its script.
fn write_wine(root: &Path, body: &str) -> PathBuf {
    let path = root.join("engine").join("bin").join("wine");
    fs::create_dir_all(path.parent().expect("a bin directory")).expect("make the bin directory");
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write the stand-in wine");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("make it executable");
    path
}

fn target(root: &Path, wine_bin: &Path) -> BottleTarget {
    BottleTarget {
        app_id: "1000000".to_string(),
        bottle_name: BOTTLE.to_string(),
        bottle_dir: root.join("home").join(BOTTLE),
        settings: json!({
            "wineCrossoverBottle": BOTTLE,
            "winePrefix": root.join("prefix").to_string_lossy(),
            "wineVersion": { "bin": wine_bin.to_string_lossy(), "name": "stand-in", "type": "crossover" },
        }),
        runner_bin_dir: None,
    }
}

fn port(root: &Path, shutdown: &Shutdown) -> ProdWineReg {
    let ctx = wine_ctx(root, shutdown);
    ProdWineReg::new(
        move || Some(ctx.clone()),
        WineHost::default,
        shutdown.clone(),
    )
}

/// The pid of the one process running `sleep <marker>`, polled for at most `limit`.
fn find_child(marker: &str, limit: Duration) -> Option<u32> {
    let started = Instant::now();
    while started.elapsed() < limit {
        let out = Command::new("pgrep")
            .args(["-f", &format!("sleep {marker}")])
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

fn run(
    rt: &tokio::runtime::Runtime,
    port: &ProdWineReg,
    target: BottleTarget,
    timeout_ms: u64,
) -> RegAddOutcome {
    let argv = build_drm_registry_commands()[0].clone();
    rt.block_on(port.reg_add(target, argv, timeout_ms))
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("a runtime")
}

#[test]
fn a_reg_add_that_ends_answers_its_code_and_its_output_and_holds_nothing_after() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path().to_path_buf();
    let log = root.join("wine-args.log");
    let wine_bin = write_wine(
        &root,
        &format!(
            "echo \"$@\" >> '{}'\necho wine-said-this\necho wine-complained >&2\nexit 0",
            log.display()
        ),
    );
    let shutdown = Shutdown::new();
    let reg = port(&root, &shutdown);
    let rt = runtime();
    let answer = run(&rt, &reg, target(&root, &wine_bin), 20_000);
    let RegAddOutcome::Done {
        code,
        stderr,
        output,
    } = answer
    else {
        panic!("the reg add timed out: {answer:?}");
    };
    assert_eq!(code, Some(0));
    assert!(stderr.contains("wine-complained"), "{stderr}");
    assert!(output.contains("wine-said-this"), "{output}");
    assert!(output.contains("wine-complained"), "{output}");
    // The command that reached the stand-in is the `reg add` argv, whole.
    let logged = fs::read_to_string(&log).expect("the stand-in logged its arguments");
    for part in ["reg", "add", "SteamClientDll64", "REG_SZ", "/f"] {
        assert!(logged.contains(part), "{part} is not in: {logged}");
    }
    // Nothing is held once the call answered.
    assert!(shutdown.drain(Duration::ZERO).is_empty());
}

#[test]
fn a_reg_add_that_passes_its_bound_is_ended_with_its_tree_and_answers_timed_out() {
    const MARKER: &str = "61.7392";
    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path().to_path_buf();
    let wine_bin = write_wine(&root, &format!("exec /bin/sleep {MARKER}"));
    let shutdown = Shutdown::new();
    let reg = port(&root, &shutdown);
    let rt = runtime();
    let started = Instant::now();
    let answer = run(&rt, &reg, target(&root, &wine_bin), 400);
    let elapsed = started.elapsed();
    assert_eq!(answer, RegAddOutcome::TimedOut);
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
    // The sleep was the wine, and it is gone with its tree.
    let waited = Instant::now();
    while let Some(pid) = find_child(MARKER, Duration::from_millis(50)) {
        assert!(
            waited.elapsed() < Duration::from_secs(5),
            "the timed-out child (pid {pid}) outlived its bound"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(shutdown.drain(Duration::ZERO).is_empty());
}

#[test]
fn a_quit_during_a_reg_add_ends_it_within_the_drain_and_leaves_no_orphan() {
    const MARKER: &str = "61.7393";
    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path().to_path_buf();
    let wine_bin = write_wine(&root, &format!("exec /bin/sleep {MARKER}"));
    let shutdown = Shutdown::new();
    let reg = Arc::new(port(&root, &shutdown));
    let rt = Arc::new(runtime());
    let target = target(&root, &wine_bin);
    let call = {
        let (reg, rt) = (Arc::clone(&reg), Arc::clone(&rt));
        std::thread::spawn(move || run(&rt, &reg, target, 60_000))
    };
    let pid = find_child(MARKER, Duration::from_secs(10)).expect("the reg add never started");
    assert!(pid_alive(pid), "the child is not running before the quit");

    // The exit path: cancel the token, then wait for the registrants within the drain share of the budget.
    let started = Instant::now();
    let still_held = shutdown.drain(Duration::from_millis(3500));
    let elapsed = started.elapsed();
    // The drain waited for the work (the registrant was held while it ran) and the work ended inside the budget.
    assert!(
        still_held.is_empty(),
        "work was still registered at the deadline: {still_held:?}"
    );
    assert!(elapsed < Duration::from_millis(3500), "{elapsed:?}");
    assert!(
        !pid_alive(pid),
        "the child (pid {pid}) was still alive when the drain returned"
    );
    let answer = call.join().expect("the call's thread");
    assert!(
        matches!(&answer, RegAddOutcome::Done { code: None, .. }),
        "a quit is a cancelled run, not a timeout: {answer:?}"
    );
}
