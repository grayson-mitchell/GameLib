//! A quit with a bridge helper running and an ensure waiting drains inside the exit budget, holds nothing and
//! leaves no helper behind (96-16: D-07's helper half, T-96-38, the Rust shutdown convention).
//!
//! A helper is a `SpawnClass::Helper` child that holds a `steambridge-helper` registrant until it is gone, and the
//! ensure op runs under the `steambridge` registrant `ops::dispatch` takes. Left alone, either would stall the
//! drain to its deadline and be named as an overrun, or leave the child running after GameLib quit. This is the
//! proof that neither happens: the global token cancels the spec runner's group kill, the readiness wait ends on
//! its shutdown-aware clock, and both registrants drop. A cancelled `global()` token cannot be reset, so this is
//! the only test of this binary (the `shutdown_install.rs` shape).
//!
//! Driven the way the shell drives it: a real [`ProcHelperSpawner`] and [`SystemHelperClock`] over `global()`,
//! the helper being a temp shell script (never the real helper, which `helper_real.rs` runs): it records its pid
//! in its working directory, announces a LISTEN line when it is the first appId and then `exec`s a long `sleep`.
//! The first appId's helper is live with its port known; the second appId's ensure is in flight on its own thread
//! through `ops::dispatch("steambridge_helper_ensure", ..)`, its helper never announcing a port.
#![cfg(unix)]

mod helper_ports;
mod install_ports;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_steambridge::helper::ports::HelperCtx;
use gamelib_steambridge::helper::registry::Registry;
use gamelib_steambridge::helper::spawn::ensure_spawned;
use gamelib_steambridge::helper::{self};
use gamelib_steambridge::ops;
use gamelib_steambridge::prod::{ProcHelperSpawner, SystemHelperClock};
use helper_ports::{helper_ctx, ScriptedSpawner};
use install_ports::bridge_ctx;
use serde_json::json;

const LIVE_APP: &str = "206060";
const WAITING_APP: &str = "1284190";
const WAIT: Duration = Duration::from_secs(15);

/// The stand-in helper: argv is `--appid <id> --port 0`, so `$2` is the appId. It records its pid in its working
/// directory (the per-appId state dir) before anything else, and only the live appId announces a port.
const STAND_IN: &str = "#!/bin/sh\n\
echo $$ > pid\n\
if [ \"$2\" = \"206060\" ]; then\n\
  echo \"[t] LISTEN 127.0.0.1:40123 appid=$2 mode=full\" >&2\n\
fi\n\
exec sleep 600\n";

fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    let started = Instant::now();
    while !ready() {
        assert!(started.elapsed() < WAIT, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn pid_in(dir: &Path) -> Option<u32> {
    std::fs::read_to_string(dir.join("pid"))
        .ok()
        .and_then(|text| text.trim().parse().ok())
}

fn alive(pid: u32) -> bool {
    Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "pid="])
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// A helper context over the real spawner and clock, both watching `global()`, and the stand-in as the helper.
fn live_ctx(state_root: &Path, helper: &Path) -> Arc<HelperCtx> {
    let mut ctx = helper_ctx(ScriptedSpawner::new(), state_root);
    ctx.spawner = Arc::new(ProcHelperSpawner::new(global().clone()));
    ctx.clock = Arc::new(SystemHelperClock::new(global().clone()));
    ctx.helper_path = Some(helper.to_path_buf());
    // The stand-ins serve no socket, so the guard's real helper is never run.
    ctx.other_session_check_enabled = Arc::new(|| false);
    ctx.shutdown = global().clone();
    ctx.registry = Arc::new(Registry::new());
    Arc::new(ctx)
}

#[test]
fn a_quit_with_a_helper_live_and_an_ensure_waiting_drains_inside_the_budget_leaving_no_helper() {
    let dir = tempfile::tempdir().expect("temp dir");
    let state_root = dir.path().join("state");
    std::fs::create_dir_all(&state_root).expect("state root");
    let helper_path = dir.path().join("stand-in-helper");
    std::fs::write(&helper_path, STAND_IN).expect("writes the stand-in");
    std::fs::set_permissions(&helper_path, std::fs::Permissions::from_mode(0o755))
        .expect("makes it executable");

    let ctx = live_ctx(&state_root, &helper_path);
    helper::install_for_test(ctx.clone());

    // The first appId's helper is live, and its LISTEN line has reached its entry.
    let live = ensure_spawned(&ctx, LIVE_APP, false, None).expect("the first helper spawns");
    let live_dir = state_root.join(LIVE_APP);
    wait_for("the first helper's pid file", || {
        pid_in(&live_dir).is_some()
    });
    wait_for("the first helper's LISTEN line", || {
        live.snapshot().port == Some(40123)
    });
    let live_pid = pid_in(&live_dir).expect("pid");
    assert!(alive(live_pid), "the first helper is running");

    // The second appId's ensure is in flight: its helper is spawned and never announces a port, so the call waits
    // for the LISTEN line on the shutdown-aware clock.
    let bridge = bridge_ctx(global().clone());
    let waiting = std::thread::spawn(move || {
        ops::dispatch(
            "steambridge_helper_ensure",
            Some(&bridge),
            &[json!({ "appId": WAITING_APP, "offline": false })],
        )
    });
    let waiting_dir = state_root.join(WAITING_APP);
    wait_for("the second helper's pid file", || {
        pid_in(&waiting_dir).is_some()
    });
    let waiting_pid = pid_in(&waiting_dir).expect("pid");
    assert!(alive(waiting_pid), "the second helper is running");
    assert!(ctx.registry.has_live(), "two helpers are registered");

    // The exit path: cancel the token, then wait for the registrants within the drain share of the budget.
    let started = Instant::now();
    let left = global().drain(ExitBudget::DEFAULT.drain_budget());
    let elapsed = started.elapsed();
    assert!(
        left.is_empty(),
        "work was still registered at the exit deadline: {left:?}"
    );
    assert!(elapsed < ExitBudget::DEFAULT.drain_budget(), "{elapsed:?}");

    // The in-flight ensure answered the shutdown word.
    let answer = waiting.join().expect("the ensure thread");
    assert_eq!(answer, Err("steambridge:shutting-down".to_string()));

    // Nothing is held, by name: neither the op's registrant nor the helper's.
    let held = global().drain(Duration::ZERO);
    assert!(!held.contains(&"steambridge"), "{held:?}");
    assert!(!held.contains(&"steambridge-helper"), "{held:?}");
    assert!(held.is_empty(), "{held:?}");

    // Both children are gone.
    assert!(!alive(live_pid), "the first helper outlived the drain");
    assert!(!alive(waiting_pid), "the second helper outlived the drain");

    helper::reset_for_test();
}
