//! Replays `golden/update_estimate` (90.1-07, recorded from the TypeScript
//! `resolveBridgeUpdateContext`, `estimateBridgeUpdate`, `getSteamOptInDlc` and `getSteamUpdateInfo`)
//! against `estimate.rs`, `opt_in.rs` and `update_info.rs`.
//!
//! [`Scripted`] checks every recorded call in order: the signed-in acquire and release, the PICS reads
//! (anonymous and leased), the depot keys, the content servers, the `depot_manifest_summary` job (its
//! request pins the depot refs with their `fromManifest` GIDs, the hosts and the job id), the owner's
//! `steamlib_update_*` ops (D-17) and the ACF reads. The answer is compared against the recorded one:
//! `result` for the context and the opt-in read, `result.result` for the estimate and the info read.
//! `result.mirror` is the TS mirror after the step; the Rust holds no copy, and the write that changes
//! it is the recorded `steamlib_update_set_estimate`.
//!
//! What the shell does and the recording only describes stands in front of [`Scripted`]:
//!
//! - the owner's library listing and its cached update state ([`LibOwner::app_ids`],
//!   [`LibOwner::update_state`]), from `seed.library` and `seed.stores.steamUpdateOwner`;
//! - the open lease's licence list ([`InstallCm::acquire_open_licensed`]), from the reply of the
//!   step's recorded `steamsvc_session_acquire_open`;
//! - the host probes the oracle answered off the record: `pgrep` from the step's `input.steamPids`,
//!   and the `df` free-space read as the fixed 487926349824 bytes (90.1-07 SUMMARY, deviation 3);
//! - the bound: a recorded summary with neither `reply` nor `reject` hung in the oracle until the
//!   estimate's timeout fired. The job port advances the replay's clock by the step's bound and holds
//!   the job until the step ends; the step starts at `atMs` less that bound and must end exactly at
//!   `atMs` (T-90.1-48).
//!
//! T-90.1-46: no opt-in replay and no info replay without `computeSize` may make a signed-in acquire;
//! the CM port counts them, and the scripted port also fails any acquire the recording does not hold.
#![cfg(unix)]

mod common;

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use common::*;
use gamelib_core::clock::Clock;
use gamelib_depot::JobHost;
use gamelib_i18n::Catalog;
use gamelib_steaminstall::estimate::{
    estimate_bridge_update_with, resolve_bridge_update_context, EstimateArgs, ESTIMATE_TIMEOUT_MS,
};
use gamelib_steaminstall::opt_in::{get_opt_in_dlc, OptInArgs};
use gamelib_steaminstall::plan::CancelToken;
use gamelib_steaminstall::ports::{
    Acquired, HelperOutput, HelperRun, InstallCm, InstallCtx, JobRunner, LibOwner,
};
use gamelib_steaminstall::update::UpdateSettings;
use gamelib_steaminstall::update_info::{get_update_info_with, InfoArgs};
use serde_json::{json, Value};

/// The update oracle's `PINNED_NOW_MS`; a step's `atMs` is relative to it.
const PINNED_NOW_MS: u64 = 1_795_953_600_000;

/// The update world's Steam bottle.
const STEAM_BOTTLE: &str = "GameLibSteam";

/// The free bytes the oracle's disk probe answered, as the `df -P -k` line that says so.
const DF_OUTPUT: &str = "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk3s5 976490576 500000000 476490576 51% /\n";
const FREE_BYTES: u64 = 487_926_349_824;

/// The keyed copy the size error is recorded as (90.3-02, todo 18): the recorded value is the key; the
/// Rust renders the inline default through the empty test catalog, with the params the goldens use.
/// None of the defaults names a session refusal word.
const ESTIMATE_COPIES: &[(&str, &str, &str)] = &[
    (
        "gamelib:steam.update.estimateTimedOut",
        "Checking the update size took longer than {{seconds}} seconds, so it was stopped.",
        r#"{"seconds":"60"}"#,
    ),
    (
        "gamelib:steam.update.estimateSignIn",
        "Sign in to Steam to see the size of this update.",
        "{}",
    ),
    (
        "gamelib:steam.update.estimateNotReady",
        "Steam isn't ready, so the size of this update couldn't be checked. Try again in a moment.",
        "{}",
    ),
];

/// Checks the Rust `error` and `sizeError` against the recorded ones and, when the recorded value is a
/// key in [`ESTIMATE_COPIES`], writes the recorded spelling back over the Rust's rendered default so
/// the rest compares byte for byte. A rendered value that is not that key's rendered default is a
/// problem.
fn rekey(at: &str, recorded: &Value, got: &mut Value, problems: &mut Vec<String>) {
    for field in ["error", "sizeError"] {
        let (Some(want), Some(have)) = (recorded[field].as_str(), got[field].as_str()) else {
            continue;
        };
        let Some((_, default, params)) = ESTIMATE_COPIES.iter().find(|(key, _, _)| *key == want)
        else {
            continue;
        };
        let params: Value = serde_json::from_str(params).expect("the table's params are JSON");
        let rendered = Catalog::default().t_unescaped(
            want,
            default,
            &params.as_object().cloned().unwrap_or_default(),
        );
        if have == rendered {
            got[field] = json!(want);
        } else {
            problems.push(format!(
                "{at}: the Rust's {field} {have:?} is not the rendered copy {rendered:?} of {want:?}"
            ));
        }
    }
}

fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The replay's clock, moved only by a step's start and a hung summary's bound.
struct StepClock(Mutex<u64>);

impl Clock for StepClock {
    fn now_ms(&self) -> u64 {
        *locked(&self.0)
    }
}

/// [`LibOwner`] over [`Scripted`], adding the library listing and the cached update state.
struct EstimateOwner {
    inner: Arc<Scripted>,
    ids: Vec<String>,
}

impl LibOwner for EstimateOwner {
    fn op(&self, op: &str, args: Value) -> Result<Value, String> {
        self.inner.op(op, args)
    }
    fn entry(&self, app_id: &str) -> Option<Value> {
        LibOwner::entry(&*self.inner, app_id)
    }
    fn app_ids(&self) -> Vec<String> {
        self.ids.clone()
    }
    fn update_state(&self, app_id: &str) -> Option<Value> {
        self.inner
            .store("steamUpdateOwner")?
            .get(app_id)?
            .get("state")
            .filter(|s| s.is_object())
            .cloned()
    }
}

/// [`InstallCm`] over [`Scripted`]: counts signed-in acquires and carries the open lease's licences.
struct EstimateCm {
    inner: Arc<Scripted>,
    open_licenses: Mutex<Option<Value>>,
    acquires: Mutex<usize>,
    /// Run inside every `release` (after the inner release), `None` unless a test sets it.
    on_release: Mutex<Option<Box<dyn Fn() + Send>>>,
}

impl InstallCm for EstimateCm {
    fn acquire(&self, reason: &str, app_name: Option<&str>) -> Acquired {
        *locked(&self.acquires) += 1;
        self.inner.acquire(reason, app_name)
    }
    fn acquire_open(&self, reason: &str) -> Option<u32> {
        self.inner.acquire_open(reason)
    }
    fn acquire_open_licensed(&self, reason: &str) -> Option<(u32, Option<Value>)> {
        let lease = self.inner.acquire_open(reason)?;
        Some((lease, locked(&self.open_licenses).clone()))
    }
    fn release(&self, lease_id: u32) {
        self.inner.release(lease_id);
        if let Some(hook) = locked(&self.on_release).as_ref() {
            hook();
        }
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
        self.inner
            .anon_product_info(apps, packages, incl_tokens, timeout)
    }
    fn ensure_client_ready(&self, app_id: &str) -> Value {
        self.inner.ensure_client_ready(app_id)
    }
    fn persisted_steam_id64(&self) -> Option<String> {
        self.inner.persisted_steam_id64()
    }
}

/// [`JobRunner`] over [`Scripted`]: a recorded summary that hung advances the clock by the step's
/// bound and holds the job thread until the step ends.
struct EstimateJobs {
    inner: Arc<Scripted>,
    clock: Arc<StepClock>,
    bound_ms: Mutex<u64>,
    hung: Mutex<usize>,
    released: (Mutex<bool>, Condvar),
}

impl EstimateJobs {
    fn release(&self) {
        *locked(&self.released.0) = true;
        self.released.1.notify_all();
    }
}

impl JobRunner for EstimateJobs {
    fn run(&self, op: &str, request: &Value, host: Arc<dyn JobHost>) -> Result<Value, String> {
        let res = JobRunner::run(&*self.inner, op, request, host);
        if op == "depot_manifest_summary" && res == Ok(Value::Null) {
            *locked(&self.hung) += 1;
            *locked(&self.clock.0) += *locked(&self.bound_ms);
            let mut released = locked(&self.released.0);
            while !*released {
                released = self
                    .released
                    .1
                    .wait(released)
                    .unwrap_or_else(|e| e.into_inner());
            }
            return Err("the hung summary was released".to_string());
        }
        res
    }
    fn cancel(&self, job_id: &str) -> bool {
        self.inner.cancel(job_id)
    }
}

/// [`HelperRun`] answering the host probes the oracle answered off the record; any other run goes to
/// [`Scripted`], which checks it against the recorded `spawns`.
struct ProbePort {
    inner: Arc<Scripted>,
    pids: Mutex<Value>,
    df_paths: Mutex<Vec<String>>,
}

impl HelperRun for ProbePort {
    fn run(&self, argv: Vec<String>, timeout: Duration) -> HelperOutput {
        if argv == ["/usr/bin/pgrep", "-x", "steam_osx"] {
            return match &*locked(&self.pids) {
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
            };
        }
        if argv.len() == 4 && argv[..3] == ["df", "-P", "-k"] {
            locked(&self.df_paths).push(argv[3].clone());
            return HelperOutput {
                stdout: DF_OUTPUT.to_string(),
                code: Some(0),
                ..HelperOutput::default()
            };
        }
        HelperRun::run(&*self.inner, argv, timeout)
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

/// The step's bound: its own `timeoutMs`, else the estimate's default.
fn step_bound_ms(step: &Step) -> u64 {
    step.input()["timeoutMs"]
        .as_u64()
        .unwrap_or(ESTIMATE_TIMEOUT_MS)
}

/// Whether the step's summary hung (a recorded entry with neither `reply` nor `reject`).
fn summary_hung(step: &Step) -> bool {
    step.rust().iter().any(|e| {
        e["channel"] == json!("depot_manifest_summary")
            && e.get("reply").is_none()
            && e.get("reject").is_none()
    })
}

/// The licence list of the step's recorded open-lease grant.
fn open_licenses(step: &Step) -> Option<Value> {
    step.rust()
        .iter()
        .find(|e| e["channel"] == json!("steamsvc_session_acquire_open"))
        .and_then(|e| e["reply"].get("licenses").cloned())
        .filter(|l| !l.is_null())
}

struct World {
    ctx: InstallCtx,
    clock: Arc<StepClock>,
    cm: Arc<EstimateCm>,
    jobs: Arc<EstimateJobs>,
    probe: Arc<ProbePort>,
}

fn world(case: &Case, scripted: &Arc<Scripted>, home: &FakeHome) -> World {
    let clock = Arc::new(StepClock(Mutex::new(PINNED_NOW_MS)));
    let cm = Arc::new(EstimateCm {
        inner: scripted.clone(),
        open_licenses: Mutex::new(None),
        acquires: Mutex::new(0),
        on_release: Mutex::new(None),
    });
    let jobs = Arc::new(EstimateJobs {
        inner: scripted.clone(),
        clock: clock.clone(),
        bound_ms: Mutex::new(ESTIMATE_TIMEOUT_MS),
        hung: Mutex::new(0),
        released: (Mutex::new(false), Condvar::new()),
    });
    let probe = Arc::new(ProbePort {
        inner: scripted.clone(),
        pids: Mutex::new(Value::Null),
        df_paths: Mutex::new(Vec::new()),
    });
    let mut ctx = build_ctx(case, scripted, home);
    ctx.owner = Arc::new(EstimateOwner {
        inner: scripted.clone(),
        ids: library_ids(case),
    });
    ctx.cm = cm.clone();
    ctx.jobs = jobs.clone();
    ctx.helper = probe.clone();
    ctx.clock = clock.clone();
    World {
        ctx,
        clock,
        cm,
        jobs,
        probe,
    }
}

fn settings_for(case: &Case, home: &FakeHome) -> UpdateSettings {
    UpdateSettings {
        default_steam_path: case
            .seed_config()
            .and_then(|c| c["defaultSteamPath"].as_str())
            .map(|p| home.expand_text(p))
            .unwrap_or_default(),
        steam_bottle: Some(STEAM_BOTTLE.to_string()),
    }
}

fn replay(case: &Case) -> Vec<String> {
    replay_with(case, |_| None)
}

/// [`replay`] with a hook `on_release` builds from the fake HOME and runs inside every signed-in
/// lease release (`None`: no hook).
fn replay_with(
    case: &Case,
    on_release: impl FnOnce(&FakeHome) -> Option<Box<dyn Fn() + Send>>,
) -> Vec<String> {
    let home = FakeHome::for_case(case);
    let scripted = Scripted::new(case, &home);
    let w = world(case, &scripted, &home);
    *locked(&w.cm.on_release) = on_release(&home);
    let settings = settings_for(case, &home);
    let ids = Mutex::new(0_usize);
    let new_id = || {
        let mut n = locked(&ids);
        *n += 1;
        format!("<UUID-{n}>")
    };

    let mut problems = Vec::new();
    for (index, step) in case.steps().iter().enumerate() {
        let at = format!("{} step {index} ({})", case.id, step.op());
        let input = step.input();
        let bound = step_bound_ms(step);
        let end_ms = PINNED_NOW_MS + step.at_ms();
        *locked(&w.clock.0) = end_ms - if summary_hung(step) { bound } else { 0 };
        *locked(&w.jobs.bound_ms) = bound;
        *locked(&w.jobs.released.0) = false;
        *locked(&w.cm.open_licenses) = open_licenses(step);
        *locked(&w.cm.acquires) = 0;
        *locked(&w.probe.pids) = input["steamPids"].clone();
        locked(&w.probe.df_paths).clear();
        scripted.begin(step);

        let app_id = input["appId"].as_str().unwrap_or_default().to_string();
        let (got, want) = match step.op() {
            "resolveBridgeUpdateContext" => (
                resolve_bridge_update_context(&w.ctx, &app_id),
                step.result().clone(),
            ),
            "estimateBridgeUpdate" => {
                let args = EstimateArgs {
                    app_id,
                    timeout_ms: input["timeoutMs"].as_u64(),
                    chosen_opt_in_dlc: input["opts"]["chosenOptInDlc"].as_array().map(|ids| {
                        ids.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    }),
                };
                let got = estimate_bridge_update_with(
                    &w.ctx,
                    &settings,
                    &args,
                    &CancelToken::new(),
                    &new_id,
                );
                (got, step.result()["result"].clone())
            }
            "getSteamOptInDlc" => {
                let args = OptInArgs {
                    app_id,
                    windows_build: input["opts"]["windowsBuild"] == json!(true),
                    is_native: None,
                };
                (get_opt_in_dlc(&w.ctx, &args), step.result().clone())
            }
            "getSteamUpdateInfo" => {
                let args = InfoArgs {
                    app_id,
                    compute_size: input["opts"]["computeSize"] == json!(true),
                };
                let got = get_update_info_with(&w.ctx, &settings, &args, &new_id);
                (got, step.result()["result"].clone())
            }
            other => {
                problems.push(format!("{at}: an op this replay does not know ({other})"));
                let _ = scripted.finish();
                continue;
            }
        };
        w.jobs.release();
        if let Err(lines) = scripted.finish() {
            problems.extend(lines.into_iter().map(|l| format!("{at}: {l}")));
        }
        let mut got = home.normalise(&got);
        rekey(&at, &want, &mut got, &mut problems);
        if got != want {
            problems.push(format!(
                "{at}: the Rust answered {got}, the recording says {want}"
            ));
        }

        let reads = step.op() == "getSteamOptInDlc"
            || (step.op() == "getSteamUpdateInfo" && input["opts"]["computeSize"] != json!(true));
        let acquires = *locked(&w.cm.acquires);
        if reads && acquires != 0 {
            problems.push(format!(
                "{at}: a read made {acquires} signed-in acquire(s) (T-90.1-46)"
            ));
        }
        if summary_hung(step) && *locked(&w.jobs.hung) == 0 {
            problems.push(format!("{at}: the hung summary was never run"));
        }
        let df: Vec<String> = locked(&w.probe.df_paths)
            .iter()
            .map(|p| {
                home.normalise(&json!(p))
                    .as_str()
                    .unwrap_or_default()
                    .to_string()
            })
            .collect();
        if want["estimate"]["freeBytes"] == json!(FREE_BYTES) {
            let dir = "<HOME>/Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-440/drive_c/Program Files (x86)/Steam/steamapps";
            if df != [dir] {
                problems.push(format!(
                    "{at}: the disk probe read {df:?}, the bridge steamapps is {dir}"
                ));
            }
        } else if !df.is_empty() {
            problems.push(format!("{at}: a disk probe the TS did not make: {df:?}"));
        }
        let now = w.clock.now_ms();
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
fn every_update_estimate_case_does_what_the_typescript_did() {
    let (cases, manifest) = load_family("update_estimate").expect("golden/update_estimate loads");
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in &cases {
        assert_eq!(case.family(), "update_estimate");
        problems.extend(replay(case));
        compared += 1;
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(compared > 0, "no case ran");
    assert_eq!(compared, manifest.count, "every manifest case ran");
    report("update_estimate", compared, manifest.floor);
}

#[test]
fn the_estimate_bound_is_sixty_seconds() {
    assert_eq!(ESTIMATE_TIMEOUT_MS, 60_000);
}

#[test]
fn malformed_payloads_do_not_decode() {
    assert!(EstimateArgs::decode(&json!({ "appId": "440" })).is_ok());
    assert!(EstimateArgs::decode(&json!({ "appId": "440", "signal": true })).is_err());
    assert!(OptInArgs::decode(&json!({ "appId": "440", "windowsBuild": true })).is_ok());
    assert!(OptInArgs::decode(&json!({ "appId": "440", "windowsBuild": "yes" })).is_err());
    assert!(InfoArgs::decode(&json!({ "appId": "440", "computeSize": true })).is_ok());
    assert!(InfoArgs::decode(&json!({ "appId": 440 })).is_err());
}

/// Item 4 of 90.4: a size click resolves the bridge update context once. The estimate's lease release is
/// its last port call, so the bridge ACF is removed from disk there: a second resolution for the
/// free-space figure would fail and leave `freeBytes` out, where reading it from the context the
/// estimate resolved still finds the bridge steamapps directory.
#[test]
fn size_click_resolves_the_bridge_context_once_and_reads_free_space_from_it() {
    let (cases, _) = load_family("update_estimate").expect("golden/update_estimate loads");
    let case = cases
        .iter()
        .find(|c| c.id == "update_estimate--info-compute-size-on-click")
        .expect("the size-click case is recorded");
    let problems = replay_with(case, |home| {
        let acf = home.path().join(
            "Library/Application Support/CrossOver/Bottles/GameLibSteamBridge-440/drive_c/Program Files (x86)/Steam/steamapps/appmanifest_440.acf",
        );
        assert!(acf.exists(), "the case seeds the bridge ACF: {acf:?}");
        Some(Box::new(move || {
            let _ = std::fs::remove_file(&acf);
        }))
    });
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
