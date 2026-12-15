//! A quit with one bottle settle pending and one settle reap running drains inside the exit budget, holds nothing and
//! fires nothing late (96.1-06: D-07's exit half for the lifecycle's own work, T-96.1-17, the Rust shutdown convention).
//!
//! A pending settle is a timer entry in the crate's one settle queue and holds no Registrant: if it did, every quit
//! would stall by up to the settle's delay (6 s by default, past the whole 5 s exit budget) and be named as an overrun.
//! A running settle reap is a blocking engine call that holds one `steambridge-bottle-settle` Registrant for exactly its
//! own duration: if it held none, a quit would not wait for it and a reap could outlive GameLib mid-call; if it held it
//! past the call, the drain would never end. This is the proof of both halves, and that the op an app sends after the
//! quit began answers `steambridge:shutting-down` and does nothing. A cancelled `global()` token cannot be reset, so this
//! is the only test of this binary (the `shutdown_helper.rs` shape).
//!
//! Driven the way the shell drives it: the production settle timer (`RuntimeSettleTimer`, built by `BottleCtx::new`) and
//! the real `ops::dispatch` over `global()`. The engine is scripted: the reap of app 1284190 (settle delay 0) blocks
//! inside the engine until the test releases it, which is what a reap mid-`SIGTERM`-grace looks like; app 206060's settle
//! (delay 60000 ms) stays pending.
#![cfg(unix)]

mod install_ports;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use gamelib_core::shutdown::{global, ExitBudget};
use gamelib_steambridge::bottle::{self, BottleCtx};
use gamelib_steambridge::ops;
use gamelib_steambridge::ports::BridgeEngine;
use install_ports::bridge_ctx;
use serde_json::{json, Value};

const PENDING_APP: &str = "206060";
const RUNNING_APP: &str = "1284190";
const PENDING_BOTTLE: &str = "GameLibSteamBridge-206060";
const RUNNING_BOTTLE: &str = "GameLibSteamBridge-1284190";
const WAIT: Duration = Duration::from_secs(15);

/// An engine whose reap of one bottle blocks until released.
struct BlockingEngine {
    /// Every `(op, bottleName)` the engine was asked.
    calls: Mutex<Vec<(String, String)>>,
    /// Set once the running app's reap is inside the engine.
    started: AtomicBool,
    released: Mutex<bool>,
    wake: Condvar,
}

impl BlockingEngine {
    fn new() -> Arc<BlockingEngine> {
        Arc::new(BlockingEngine {
            calls: Mutex::new(Vec::new()),
            started: AtomicBool::new(false),
            released: Mutex::new(false),
            wake: Condvar::new(),
        })
    }

    fn release(&self) {
        *self.released.lock().unwrap() = true;
        self.wake.notify_all();
    }

    fn calls(&self) -> Vec<(String, String)> {
        self.calls.lock().unwrap().clone()
    }
}

impl BridgeEngine for BlockingEngine {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        let bottle = args["bottleName"].as_str().unwrap_or_default().to_string();
        self.calls
            .lock()
            .unwrap()
            .push((op.to_string(), bottle.clone()));
        if op == "engine_bottle_reap_survivors" && bottle == RUNNING_BOTTLE {
            self.started.store(true, Ordering::SeqCst);
            let released = self.released.lock().unwrap();
            // A safety bound so a broken test fails instead of hanging; the release comes within a second.
            let (_released, timeout) = self
                .wake
                .wait_timeout_while(released, WAIT, |released| !*released)
                .unwrap();
            assert!(!timeout.timed_out(), "the reap was never released");
        }
        Ok(json!({ "found": [], "terminated": 0, "killed": 0, "kept": [] }))
    }
}

fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    let started = Instant::now();
    while !ready() {
        assert!(started.elapsed() < WAIT, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_quit_with_a_settle_pending_and_a_reap_running_drains_inside_the_budget() {
    let dir = tempfile::tempdir().expect("temp dir");
    let engine = BlockingEngine::new();
    bottle::install_for_test(Arc::new(BottleCtx::new(
        engine.clone(),
        dir.path().to_path_buf(),
        global().clone(),
    )));
    let bridge = bridge_ctx(global().clone());

    // The pending settle (60 s) and the settle that fires at once and blocks in its reap.
    for (app, name, delay_ms) in [
        (PENDING_APP, PENDING_BOTTLE, 60_000u64),
        (RUNNING_APP, RUNNING_BOTTLE, 0),
    ] {
        let answer = ops::dispatch(
            "steambridge_bottle_settle",
            Some(&bridge),
            &[
                json!({ "action": "schedule", "appId": app, "bottleName": name, "delayMs": delay_ms }),
            ],
        );
        assert_eq!(answer, Ok(json!({ "scheduled": true })), "{app}");
    }
    wait_for("the running settle's reap to be inside the engine", || {
        engine.started.load(Ordering::SeqCst)
    });

    // The exit path begins: the token is cancelled. What is held at that instant is the running reap's Registrant and
    // nothing else: the pending settle holds none, the driver holds none, and both ops' `steambridge` ones are gone.
    let held = global().drain(Duration::ZERO);
    assert_eq!(held, vec!["steambridge-bottle-settle"], "{held:?}");

    // The reap finishes half a second into the drain; the drain waits for it, inside its budget, and ends empty.
    let engine_for_release = engine.clone();
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        engine_for_release.release();
    });
    let started = Instant::now();
    let left = global().drain(ExitBudget::DEFAULT.drain_budget());
    let elapsed = started.elapsed();
    release.join().expect("the release thread");
    assert!(
        left.is_empty(),
        "work was still registered at the exit deadline: {left:?}"
    );
    assert!(
        elapsed >= Duration::from_millis(400),
        "the drain did not wait for the running reap: {elapsed:?}"
    );
    assert!(elapsed < ExitBudget::DEFAULT.drain_budget(), "{elapsed:?}");

    // Nothing is held, by name.
    let still = global().drain(Duration::ZERO);
    assert!(still.is_empty(), "{still:?}");

    // The pending settle never fired: the only reap the engine saw is the running app's, and nothing else was asked.
    let calls = engine.calls();
    assert_eq!(
        calls,
        vec![(
            "engine_bottle_reap_survivors".to_string(),
            RUNNING_BOTTLE.to_string()
        )],
        "{calls:?}"
    );

    // An op sent after the quit began answers the shutdown word and does nothing.
    let stop = json!({
        "appId": PENDING_APP,
        "mode": "kill",
        "timeoutMs": 1000,
        "facts": {
            "protectedNames": [],
            "drmRunnerBinDir": null,
            "registeredWineserverBin": null,
            "hintWineBins": []
        }
    });
    assert_eq!(
        ops::dispatch("steambridge_bottle_stop", Some(&bridge), &[stop]),
        Err("steambridge:shutting-down".to_string())
    );
    assert_eq!(
        ops::dispatch(
            "steambridge_bottle_settle",
            Some(&bridge),
            &[json!({ "action": "cancel", "appId": PENDING_APP })]
        ),
        Err("steambridge:shutting-down".to_string())
    );
    assert_eq!(engine.calls(), calls, "the refused ops touched nothing");

    bottle::reset_for_test();
}
