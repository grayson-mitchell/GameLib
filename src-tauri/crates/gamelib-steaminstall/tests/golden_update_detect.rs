//! Replays `golden/update_detect` (90.1-07, recorded from the TypeScript `detectSteamUpdates`,
//! `invalidateSteamUpdateState`, `recordSteamUpdateEstimate` and `gateBridgeLaunchOnUpdate`) against
//! `update.rs`.
//!
//! Every step's `rust` list is checked call for call by [`Scripted`]: the ACF reads, the owner's
//! `steamlib_update_*` ops (D-17) and the one batched anonymous PICS read. Three ports sit in front of
//! it, each standing in for what the shell does and the recording only describes:
//!
//! - the owner's library listing ([`LibOwner::app_ids`]), from `seed.library` in its recorded order;
//! - the Steam-process probe: the oracle answered `pgrep` off the record and wrote the answer into the
//!   step's `input.steamPids` (`null` a failed probe, `[]` not running), so the probe port answers the
//!   `pgrep -x steam_osx` run from it;
//! - the PICS bound: a recorded read with neither `reply` nor `reject` hung in the oracle until its
//!   bound fired, so the CM port answers [`TIMEOUT`] and advances the clock by the bound the Rust
//!   passed. The step starts at `atMs` less that bound and must end exactly at `atMs`, which pins the
//!   20 s refresh and 3 s pre-launch timeouts (T-90.1-38).
//!
//! Compared per op: `detectSteamUpdates` its `result.states`; `invalidateSteamUpdateState` and
//! `recordSteamUpdateEstimate` the state the owner answered against `result.mirror` (none when the
//! owner rejected; the TS mirror then kept its prior). `result.mirror` is otherwise the sidecar's copy
//! and is not Rust's.

#![cfg(unix)]

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::*;
use gamelib_core::clock::Clock;
use gamelib_steaminstall::ports::{
    Acquired, HelperOutput, HelperRun, InstallCm, LibOwner, TIMEOUT,
};
use gamelib_steaminstall::update::{
    detect_updates, invalidate_update_state, record_update_estimate, DetectArgs, UpdateSettings,
    STEAM_UPDATE_PRELAUNCH_TIMEOUT_MS, STEAM_UPDATE_REFRESH_TIMEOUT_MS,
};
use serde_json::{json, Value};

/// The update oracle's `PINNED_NOW_MS` (`Date.UTC(2026, 10, 29, 12, 0, 0)`); a step's `atMs` is
/// relative to it.
const PINNED_NOW_MS: u64 = 1_795_953_600_000;

/// The Steam bottle the update world's `getSteamBottleSettings` answered.
const STEAM_BOTTLE: &str = "GameLibSteam";

/// Whether the prompt cases (`gateBridgeLaunchOnUpdate`) run yet (90.1-14 Task 3).
const PROMPTS: bool = false;

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The replay's clock, moved only by a step's start and a fired PICS bound.
struct StepClock(Mutex<u64>);

impl Clock for StepClock {
    fn now_ms(&self) -> u64 {
        *locked(&self.0)
    }
}

/// [`LibOwner`] over [`Scripted`], adding the library listing from `seed.library`.
struct LibraryOwner {
    inner: Arc<Scripted>,
    ids: Vec<String>,
}

impl LibOwner for LibraryOwner {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.inner.op(op, args)
    }
    fn entry(&self, app_id: &str) -> Option<Value> {
        LibOwner::entry(&*self.inner, app_id)
    }
    fn app_ids(&self) -> Vec<String> {
        self.ids.clone()
    }
}

fn library_ids(case: &Case) -> Vec<String> {
    match case.seed_library() {
        Some(Value::Object(by_id)) => by_id.keys().cloned().collect(),
        Some(Value::Array(entries)) => entries
            .iter()
            .filter_map(|e| e.get("app_name").and_then(Value::as_str))
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

/// [`HelperRun`] answering the macOS Steam probe from the step's `input.steamPids`. Any other run goes
/// to [`Scripted`], which checks it against the recorded `spawns`.
struct ProbePort {
    inner: Arc<Scripted>,
    pids: Mutex<Value>,
    probes: Mutex<usize>,
}

impl HelperRun for ProbePort {
    fn run(&self, argv: Vec<String>, timeout: Duration) -> HelperOutput {
        if argv != ["/usr/bin/pgrep", "-x", "steam_osx"] {
            return self.inner.run(argv, timeout);
        }
        *locked(&self.probes) += 1;
        assert_eq!(timeout, Duration::from_millis(5000), "the probe's bound");
        match &*locked(&self.pids) {
            Value::Array(pids) if pids.is_empty() => HelperOutput {
                code: Some(1),
                ..HelperOutput::default()
            },
            Value::Array(pids) => HelperOutput {
                stdout: pids.iter().map(|p| format!("{p}\n")).collect(),
                code: Some(0),
                ..HelperOutput::default()
            },
            _ => HelperOutput::default(),
        }
    }
}

/// [`InstallCm`] over [`Scripted`]: a recorded PICS read that hung answers [`TIMEOUT`] after the bound
/// the Rust passed, on the replay's clock.
struct BoundedCm {
    inner: Arc<Scripted>,
    clock: Arc<StepClock>,
    bounds: Mutex<Vec<Option<Duration>>>,
}

impl InstallCm for BoundedCm {
    fn acquire(&self, reason: &str, app_name: Option<&str>) -> Acquired {
        self.inner.acquire(reason, app_name)
    }
    fn acquire_open(&self, reason: &str) -> Option<u32> {
        self.inner.acquire_open(reason)
    }
    fn release(&self, lease_id: u32) {
        self.inner.release(lease_id)
    }
    fn licenses(&self, lease_id: u32) -> Result<Value, String> {
        self.inner.licenses(lease_id)
    }
    fn product_info(
        &self,
        lease_id: u32,
        apps: Vec<u32>,
        packages: Vec<u32>,
        incl_tokens: bool,
        timeout: Option<Duration>,
    ) -> Result<Value, String> {
        self.inner
            .product_info(lease_id, apps, packages, incl_tokens, timeout)
    }
    fn depot_key(&self, lease_id: u32, app_id: u32, depot_id: u32) -> Result<Value, String> {
        self.inner.depot_key(lease_id, app_id, depot_id)
    }
    fn manifest_request_code(
        &self,
        lease_id: u32,
        app_id: u32,
        depot_id: u32,
        manifest_id: String,
        branch: String,
    ) -> Result<Value, String> {
        self.inner
            .manifest_request_code(lease_id, app_id, depot_id, manifest_id, branch)
    }
    fn content_servers(&self, lease_id: u32, app_id: Option<u32>) -> Result<Value, String> {
        self.inner.content_servers(lease_id, app_id)
    }
    fn anon_product_info(
        &self,
        apps: Vec<u32>,
        packages: Vec<u32>,
        incl_tokens: bool,
        timeout: Option<Duration>,
    ) -> Result<Value, String> {
        locked(&self.bounds).push(timeout);
        match self
            .inner
            .anon_product_info(apps, packages, incl_tokens, timeout)
        {
            // A recorded entry with no reply and no reject: the read hung until its bound fired.
            Ok(Value::Null) => {
                let bound = timeout.map_or(0, |t| t.as_millis() as u64);
                *locked(&self.clock.0) += bound;
                Err(TIMEOUT.to_string())
            }
            other => other,
        }
    }
    fn ensure_client_ready(&self, app_id: &str) -> Value {
        self.inner.ensure_client_ready(app_id)
    }
    fn persisted_steam_id64(&self) -> Option<String> {
        self.inner.persisted_steam_id64()
    }
}

/// Whether the step's PICS read hung (a recorded entry with neither `reply` nor `reject`).
fn pics_hung(step: &Step) -> bool {
    step.rust().iter().any(|e| {
        e["channel"] == json!("steamcm_anon_product_info")
            && e.get("reply").is_none()
            && e.get("reject").is_none()
    })
}

/// The bound a step's detection runs under: its own `timeoutMs`, else the pre-launch bound for a
/// prompt and the refresh bound otherwise.
fn step_bound_ms(step: &Step) -> u64 {
    step.input()["timeoutMs"]
        .as_u64()
        .unwrap_or(if step.op() == "gateBridgeLaunchOnUpdate" {
            STEAM_UPDATE_PRELAUNCH_TIMEOUT_MS
        } else {
            STEAM_UPDATE_REFRESH_TIMEOUT_MS
        })
}

fn detect_args(input: &Value) -> DetectArgs {
    DetectArgs {
        app_ids: input["appIds"].as_array().map(|ids| {
            ids.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        }),
        force: input["force"] == json!(true),
        timeout_ms: input["timeoutMs"].as_u64(),
    }
}

fn replay(case: &Case) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let clock = Arc::new(StepClock(Mutex::new(PINNED_NOW_MS)));
    let probe = Arc::new(ProbePort {
        inner: scripted.clone(),
        pids: Mutex::new(Value::Null),
        probes: Mutex::new(0),
    });
    let cm = Arc::new(BoundedCm {
        inner: scripted.clone(),
        clock: clock.clone(),
        bounds: Mutex::new(Vec::new()),
    });
    let mut ctx = build_ctx(case, &scripted, &home);
    ctx.owner = Arc::new(LibraryOwner {
        inner: scripted.clone(),
        ids: library_ids(case),
    });
    ctx.helper = probe.clone();
    ctx.cm = cm.clone();
    ctx.clock = clock.clone();
    let settings = UpdateSettings {
        default_steam_path: case
            .seed_config()
            .and_then(|c| c["defaultSteamPath"].as_str())
            .map(|p| home.expand_text(p))
            .unwrap_or_default(),
        steam_bottle: Some(STEAM_BOTTLE.to_string()),
    };

    let mut problems = Vec::new();
    for (index, step) in case.steps().iter().enumerate() {
        let at = format!("{} step {index} ({})", case.id, step.op());
        let input = step.input();
        let bound = step_bound_ms(step);
        let end_ms = PINNED_NOW_MS + step.at_ms();
        *locked(&clock.0) = end_ms - if pics_hung(step) { bound } else { 0 };
        *locked(&probe.pids) = input["steamPids"].clone();
        locked(&cm.bounds).clear();
        scripted.begin(step);

        match step.op() {
            "detectSteamUpdates" => {
                let states = home.normalise(&detect_updates(&ctx, &settings, &detect_args(input)));
                if states != step.result()["states"] {
                    problems.push(format!(
                        "{at}: the Rust answered {states}, the recording says {}",
                        step.result()["states"]
                    ));
                }
            }
            "invalidateSteamUpdateState" | "recordSteamUpdateEstimate" => {
                let app_id = input["appId"].as_str().unwrap_or_default();
                let state = if step.op() == "invalidateSteamUpdateState" {
                    invalidate_update_state(&ctx, app_id)
                } else {
                    record_update_estimate(&ctx, app_id, &input["estimate"])
                };
                let state = state.map(|s| home.normalise(&s)).unwrap_or(Value::Null);
                // A refused op leaves the TS mirror's prior in place, and the Rust answers no state.
                let refused = step.rust().iter().any(|e| e.get("reject").is_some());
                let want = if refused {
                    Value::Null
                } else {
                    step.result()["mirror"][app_id].clone()
                };
                if state != want {
                    problems.push(format!(
                        "{at}: the Rust answered {state}, the recording's owner left {want}"
                    ));
                }
            }
            other => {
                problems.push(format!("{at}: an op this replay does not know ({other})"));
                let _ = scripted.finish();
                continue;
            }
        }

        if let Err(lines) = scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
        for bound_seen in locked(&cm.bounds).iter() {
            if *bound_seen != Some(Duration::from_millis(bound)) {
                problems.push(format!(
                    "{at}: the PICS read was bounded by {bound_seen:?}, the step runs under {bound} ms"
                ));
            }
        }
        let now = clock.now_ms();
        if now != end_ms {
            problems.push(format!(
                "{at}: the step ended at +{} ms, the recording at +{} ms",
                now.saturating_sub(PINNED_NOW_MS),
                step.at_ms()
            ));
        }
    }
    problems
}

#[test]
fn every_update_detect_case_does_what_the_typescript_did() {
    let (cases, manifest) = load_family("update_detect").expect("golden/update_detect loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "update_detect");
        let is_prompt = case
            .steps()
            .iter()
            .any(|s| s.op() == "gateBridgeLaunchOnUpdate");
        if is_prompt && !PROMPTS {
            continue;
        }
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(compared > 0, "no case ran");
    if PROMPTS {
        assert_eq!(compared, manifest.count, "every manifest case ran");
        report("update_detect", compared, manifest.floor);
    } else {
        print_line(&format!(
            "golden update_detect detection: compared {compared}"
        ));
    }
}
