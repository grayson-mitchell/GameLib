//! Replays `golden/install_job` (90.1-04, recorded from the TypeScript depot job path) against
//! `job.rs`.
//!
//! Two ops:
//! - `buildDepotJob`: the job JSON from the recorded refs (each key the oracle's `synthKey`), hosts,
//!   finalize spec, select paths and update delta, compared with the recorded job.
//! - `downloadSteamDepotsRust`: a whole run through `job::download_steam_depots` over `Scripted`,
//!   comparing every port call and the outcome.
//!
//! A scripted `depot_job_run` "runs" between its own recorded entry and the next: the entries the
//! recording holds right after it are what the job did while it ran, and the replay does the same at
//! the same point. A `steamcm_manifest_request_code` is the depot crate asking the host for a code
//! (`JobHost::manifest_request_code`, answered by the CM on the held lease); a `depot_job_cancel` is
//! the oracle's `ctx.abort()` during the job (the token is cancelled, and its listener sends the
//! cancel). The one abort the recording cannot place, `abortAfterPlan` (an abort as the plan returns),
//! is injected at the finalize spec's owner read, the first port call after the plan.
//!
//! An error outcome was recorded with no i18n catalog, so its `error` is the lookup key (plus any
//! suffix the TS appended); the Rust run renders the inline default through an empty `Catalog`. The
//! replay compares the key and suffix, and the rest of the outcome byte for byte (90.1-11's rule).

mod common;

use common::*;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_depot::job::JobMode;
use gamelib_depot::JobHost;
use gamelib_steaminstall::job::{
    build_depot_job, download_steam_depots, DownloadOpts, FinalizeSpec, JobArgs,
};
use gamelib_steaminstall::plan::{
    CancelToken, ContentServerHosts, DepotRefEntry, HostMeta, PlanOpts,
};
use gamelib_steaminstall::ports::{Acquired, InstallCm, InstallCtx, JobRunner};
use serde_json::{json, Value};

/// The oracle's `synthKey`: `fa4e` and the depot id in hex, 64 hex characters.
fn synth_key(depot_id: &str) -> String {
    format!("fa4e{:060x}", depot_id.parse::<u64>().unwrap_or(0))
}

/// The oracle's `createUuidNamer`: the n-th id a case asks for is `<UUID-n>`.
fn uuid_namer() -> impl Fn() -> String {
    let next = Mutex::new(0u32);
    move || {
        let mut n = next.lock().unwrap();
        *n += 1;
        format!("<UUID-{n}>")
    }
}

/// The recording's `<HOME>/...` paths spelled with this host's separator: a run on Windows joins with
/// `\`, as the TS `join` there would have.
fn host_separators(value: &Value) -> Value {
    match value {
        Value::String(s) if cfg!(windows) => match s.strip_prefix("<HOME>/") {
            Some(rest) => Value::String(format!("<HOME>\\{}", rest.replace('/', "\\"))),
            None => value.clone(),
        },
        Value::Array(items) => Value::Array(items.iter().map(host_separators).collect()),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), host_separators(v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

// ---------------------------------------------------------------------------------------------
// buildDepotJob
// ---------------------------------------------------------------------------------------------

fn refs_of(value: &Value) -> Vec<DepotRefEntry> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let depot_id = r["depotId"].as_str().unwrap_or_default().to_string();
            DepotRefEntry {
                key_hex: synth_key(&depot_id),
                depot_id,
                gid: r["gid"].as_str().unwrap_or_default().to_string(),
                owner_app_id: r["ownerAppId"].as_str().unwrap_or_default().to_string(),
                appinfo_rank: r["appinfoRank"].as_u64().map(|n| n as usize),
            }
        })
        .collect()
}

fn pairs(value: &Value) -> Vec<(String, Value)> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| (p[0].as_str().unwrap_or_default().to_string(), p[1].clone()))
        .collect()
}

fn hosts_of(value: &Value) -> ContentServerHosts {
    let text = |v: &Value| v.as_str().map(str::to_string);
    ContentServerHosts {
        hosts: value["hosts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(text)
            .collect(),
        weighted_loads: pairs(&value["weightedLoads"])
            .into_iter()
            .map(|(h, w)| (h, w.as_f64().unwrap_or(f64::NAN)))
            .collect(),
        host_meta: pairs(&value["hostMeta"])
            .into_iter()
            .map(|(h, m)| {
                (
                    h,
                    HostMeta {
                        https_support: text(&m["httpsSupport"]),
                        usetokenauth: m["usetokenauth"] == json!(true),
                        kind: text(&m["type"]),
                    },
                )
            })
            .collect(),
    }
}

fn string_pairs(value: &Value) -> Option<Vec<(String, String)>> {
    value.as_array().map(|items| {
        items
            .iter()
            .map(|p| {
                (
                    p[0].as_str().unwrap_or_default().to_string(),
                    p[1].as_str().unwrap_or_default().to_string(),
                )
            })
            .collect()
    })
}

fn strings(value: &Value) -> Option<Vec<String>> {
    value.as_array().map(|items| {
        items
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect()
    })
}

/// The oracle's `stepBuildJob`. `installRoot` is `<HOME>`-relative.
fn build_job(home: &FakeHome, input: &Value) -> Result<Value, String> {
    let install_root = input["installRoot"]
        .as_str()
        .unwrap_or_default()
        .split('/')
        .fold(home.path().to_path_buf(), |p, part| p.join(part));
    let mode: JobMode = serde_json::from_value(input["mode"].clone()).map_err(|e| e.to_string())?;
    let finalize: Option<FinalizeSpec> =
        serde_json::from_value(input["finalize"].clone()).map_err(|e| e.to_string())?;
    let refs = refs_of(&input["refs"]);
    let retired = refs_of(&input["retiredDepots"]);
    let hosts = hosts_of(&input["hosts"]);
    let select_paths = strings(&input["selectPaths"]);
    let old = string_pairs(&input["oldGidByDepot"]);
    let job = build_depot_job(&JobArgs {
        job_id: &uuid_namer()(),
        app_id: input["appId"].as_str().unwrap_or_default(),
        mode,
        install_root: &install_root.to_string_lossy(),
        refs: &refs,
        hosts: &hosts,
        finalize: finalize.as_ref(),
        select_paths: select_paths.as_deref(),
        old_gid_by_depot: old.as_deref(),
        retired_depots: &retired,
    });
    Ok(job.as_value().clone())
}

// ---------------------------------------------------------------------------------------------
// downloadSteamDepotsRust
// ---------------------------------------------------------------------------------------------

/// What the job did while it ran, read from the entries recorded right after its `depot_job_run`.
#[derive(Clone)]
enum DuringJob {
    /// The crate asked the host for this depot's manifest request code.
    RequestCode {
        depot_id: String,
        manifest_id: String,
    },
    /// The oracle aborted; the cancel the listener sends is the recorded entry.
    Abort,
}

fn during_job(step: &Step) -> Vec<DuringJob> {
    let rust = step.rust();
    let Some(at) = rust.iter().position(|e| e["channel"] == "depot_job_run") else {
        return Vec::new();
    };
    rust[at + 1..]
        .iter()
        .map_while(|e| match e["channel"].as_str() {
            Some("steamcm_manifest_request_code") => Some(DuringJob::RequestCode {
                depot_id: e["args"][0]["depotId"].to_string(),
                manifest_id: e["args"][0]["manifestId"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
            }),
            Some("depot_job_cancel") => Some(DuringJob::Abort),
            _ => None,
        })
        .collect()
}

/// `Scripted`'s job runner, doing what the recorded job did while it ran.
struct TestJobs {
    inner: Arc<Scripted>,
    during: Vec<DuringJob>,
    cancel: CancelToken,
}

impl JobRunner for TestJobs {
    fn run(&self, op: &str, request: &Value, host: Arc<dyn JobHost>) -> Result<Value, String> {
        let reply = JobRunner::run(&*self.inner, op, request, host.clone());
        if op == "depot_job_run" {
            let app_id = request["appId"].as_str().unwrap_or_default();
            for what in &self.during {
                match what {
                    DuringJob::RequestCode {
                        depot_id,
                        manifest_id,
                    } => {
                        let _ = host.manifest_request_code(app_id, depot_id, manifest_id);
                    }
                    DuringJob::Abort => self.cancel.cancel(),
                }
            }
        }
        reply
    }

    fn cancel(&self, job_id: &str) -> bool {
        JobRunner::cancel(&*self.inner, job_id)
    }
}

/// `Scripted`'s CM; with `abort_after_plan`, the second owner read (the finalize spec's, the first
/// port call after the plan returned) cancels.
struct TestCm {
    inner: Arc<Scripted>,
    abort_after_plan: bool,
    owner_reads: Mutex<u32>,
    cancel: CancelToken,
}

impl InstallCm for TestCm {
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
        self.inner
            .anon_product_info(apps, packages, incl_tokens, timeout)
    }
    fn ensure_client_ready(&self, app_id: &str) -> Value {
        self.inner.ensure_client_ready(app_id)
    }
    fn persisted_steam_id64(&self) -> Option<String> {
        let mut reads = self.owner_reads.lock().unwrap();
        *reads += 1;
        if self.abort_after_plan && *reads == 2 {
            self.cancel.cancel();
        }
        self.inner.persisted_steam_id64()
    }
}

/// The oracle's `depotOptions`.
fn download_opts(home: &FakeHome, input: &Value) -> DownloadOpts {
    let steam_root: PathBuf = ["Library", "Application Support", "Steam"]
        .iter()
        .fold(home.path().to_path_buf(), |p, part| p.join(part));
    DownloadOpts {
        plan: PlanOpts {
            os: input["os"].as_str().unwrap_or_default().to_string(),
            language: input["language"].as_str().map(str::to_string),
            branch: input["branch"].as_str().map(str::to_string),
            target_steamapps_dir: steam_root.join("steamapps"),
            installdir: input["installdir"]
                .as_str()
                .unwrap_or("Oracle Game")
                .to_string(),
            default_steam_path: Some(steam_root.to_string_lossy().into_owned()),
            old_gid_by_depot: string_pairs(&input["oldGidByDepot"]),
            installed_depot_ids: strings(&input["installedDepotIds"]),
            chosen_opt_in_dlc: strings(&input["chosenOptInDlc"]),
        },
        session_reason: input["sessionReason"].as_str().map(str::to_string),
    }
}

fn download(
    case: &Case,
    ctx: &InstallCtx,
    home: &FakeHome,
    input: &Value,
    cancel: &CancelToken,
) -> Result<Value, String> {
    let app_id = input["appId"].as_str().unwrap_or_default();
    let opts = download_opts(home, &input["opts"]);
    let outcome = download_steam_depots(ctx, app_id, &opts, cancel, &uuid_namer());
    let mut got = serde_json::to_value(&outcome).map_err(|e| e.to_string())?;
    // The error copy: the recording's key (and suffix) against the Rust default (and the same suffix).
    if let (Some(rust_error), Some(classified)) = (got.get("error").cloned(), &outcome.classified) {
        let recorded = case.steps()[0].result()["error"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let suffix = recorded.strip_prefix(classified.key).ok_or_else(|| {
            format!(
                "recorded error {recorded:?} is not keyed {}",
                classified.key
            )
        })?;
        let want = format!("{}{suffix}", classified.rendered);
        if rust_error != json!(want) {
            return Err(format!(
                "rust error {rust_error} is not the rendered copy {want:?}"
            ));
        }
        got["error"] = json!(recorded);
    }
    Ok(got)
}

// ---------------------------------------------------------------------------------------------
// The replay
// ---------------------------------------------------------------------------------------------

fn replay(case: &Case) -> Vec<String> {
    let case = Case {
        id: case.id.clone(),
        value: host_separators(&case.value),
    };
    let home = FakeHome::for_case(&case);
    let scripted = Scripted::new(&case, &home);
    let cancel = CancelToken::new();
    let mut problems = Vec::new();
    for (i, step) in case.steps().iter().enumerate() {
        let mut ctx = build_ctx(&case, &scripted, &home);
        ctx.cm = Arc::new(TestCm {
            inner: scripted.clone(),
            abort_after_plan: case.id == "install_job--zero-depot-finalize-cancelled-preserved",
            owner_reads: Mutex::new(0),
            cancel: cancel.clone(),
        });
        ctx.jobs = Arc::new(TestJobs {
            inner: scripted.clone(),
            during: during_job(step),
            cancel: cancel.clone(),
        });
        scripted.begin(step);
        let input = home.expand(step.input());
        let got = match step.op() {
            "buildDepotJob" => build_job(&home, &input),
            "downloadSteamDepotsRust" => download(&case, &ctx, &home, &input, &cancel),
            other => Err(format!("unknown op {other}")),
        };
        match got.map(|v| home.normalise(&v)) {
            Ok(got) if &got == step.result() => {}
            Ok(got) => problems.push(format!(
                "step {i} {}: result differs\n  recorded {}\n  rust     {}",
                step.op(),
                step.result(),
                got
            )),
            Err(e) => problems.push(format!("step {i} {}: {e}", step.op())),
        }
        if let Err(p) = scripted.finish() {
            problems.extend(p.into_iter().map(|p| format!("step {i}: {p}")));
        }
    }
    problems
}

#[test]
fn every_install_job_case_builds_and_maps_what_the_typescript_did() {
    let (cases, manifest) = load_family("install_job").expect("golden/install_job loads");
    let mut failed = Vec::new();
    for case in &cases {
        let problems = replay(case);
        if !problems.is_empty() {
            failed.push(format!("{}:\n  {}", case.id, problems.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
    assert!(cases.len() >= manifest.floor);
    report("install_job", cases.len(), manifest.floor);
}
