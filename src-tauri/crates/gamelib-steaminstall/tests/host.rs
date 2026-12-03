//! `InProcessJobHost` (90.1-10): one real depot install job over the depot crate's synthetic fixtures
//! and local fake CDN, run end to end through the in-process host, with the request code asked of a
//! test `InstallCm` from inside the depot crate's `spawn_blocking` worker through `call_blocking`.

#[allow(dead_code)]
#[path = "../../gamelib-depot/tests/support/encode.rs"]
mod encode;
#[allow(dead_code)]
#[path = "../../gamelib-depot/tests/support/fake_cdn.rs"]
mod fake_cdn;
#[allow(dead_code)]
#[path = "../../gamelib-depot/tests/support/fixture_builder.rs"]
mod fixture_builder;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fake_cdn::{FakeCdn, Reply};
use fixture_builder::{all_cases, render, DIRECTORY_FLAG};
use gamelib_depot::job::JobEventBody;
use gamelib_depot::{JobContext, JobEvent, JobHost};
use gamelib_steamcm::asyncapi;
use gamelib_steaminstall::host::{CodeScope, InProcessJobHost};
use gamelib_steaminstall::ports::{Acquired, InstallCm};
use serde_json::{json, Value};

/// The depot registry is process-wide: a test that cancels every job must not run beside the job.
static REGISTRY: Mutex<()> = Mutex::new(());

fn registry_lock() -> std::sync::MutexGuard<'static, ()> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

/// One request-code call as the CM saw it, and where it was asked from.
#[derive(Clone, Debug, PartialEq, Eq)]
struct CodeCall {
    lease_id: u32,
    app_id: u32,
    depot_id: u32,
    manifest_id: String,
    branch: String,
    in_runtime_context: bool,
    thread_name: Option<String>,
}

/// An `InstallCm` that answers `manifest_request_code` only, with a scripted typed reply, going
/// through `asyncapi::call_blocking` the way `ServicesInstallCm` does.
struct CodeCm {
    reply: Result<Value, String>,
    calls: Mutex<Vec<CodeCall>>,
}

impl CodeCm {
    fn new(reply: Result<Value, String>) -> Arc<Self> {
        Arc::new(Self {
            reply,
            calls: Mutex::new(Vec::new()),
        })
    }

    fn calls(&self) -> Vec<CodeCall> {
        self.calls.lock().unwrap().clone()
    }
}

impl InstallCm for CodeCm {
    fn acquire(&self, _reason: &str, _app_name: Option<&str>) -> Acquired {
        panic!("not used")
    }
    fn acquire_open(&self, _reason: &str) -> Option<u32> {
        panic!("not used")
    }
    fn release(&self, _lease_id: u32) {
        panic!("not used")
    }
    fn licenses(&self, _lease_id: u32) -> Result<Value, String> {
        panic!("not used")
    }
    fn product_info(
        &self,
        _lease_id: u32,
        _apps: Vec<u32>,
        _packages: Vec<u32>,
        _incl_tokens: bool,
        _timeout: Option<Duration>,
    ) -> Result<Value, String> {
        panic!("not used")
    }
    fn depot_key(&self, _lease_id: u32, _app_id: u32, _depot_id: u32) -> Result<Value, String> {
        panic!("not used")
    }
    fn manifest_request_code(
        &self,
        lease_id: u32,
        app_id: u32,
        depot_id: u32,
        manifest_id: String,
        branch: String,
    ) -> Result<Value, String> {
        self.calls.lock().unwrap().push(CodeCall {
            lease_id,
            app_id,
            depot_id,
            manifest_id,
            branch,
            in_runtime_context: tokio::runtime::Handle::try_current().is_ok(),
            thread_name: std::thread::current().name().map(str::to_owned),
        });
        let reply = self.reply.clone();
        asyncapi::call_blocking(async move { reply }).and_then(|r| r)
    }
    fn content_servers(&self, _lease_id: u32, _app_id: Option<u32>) -> Result<Value, String> {
        panic!("not used")
    }
    fn anon_product_info(
        &self,
        _apps: Vec<u32>,
        _packages: Vec<u32>,
        _incl_tokens: bool,
        _timeout: Option<Duration>,
    ) -> Result<Value, String> {
        panic!("not used")
    }
    fn ensure_client_ready(&self, _app_id: &str) -> Value {
        panic!("not used")
    }
    fn persisted_steam_id64(&self) -> Option<String> {
        panic!("not used")
    }
}

fn code_ok(code: &str) -> Result<Value, String> {
    Ok(json!({ "ok": true, "result": { "requestCode": code } }))
}

/// What the sink saw, and whether any call landed after `finish()` returned.
#[derive(Default)]
struct SinkLog {
    events: Mutex<Vec<JobEvent>>,
    finished: AtomicBool,
    late: AtomicBool,
}

fn sink_into(log: &Arc<SinkLog>) -> Box<dyn Fn(JobEvent) + Send> {
    let log = Arc::clone(log);
    Box::new(move |ev| {
        if log.finished.load(Ordering::SeqCst) {
            log.late.store(true, Ordering::SeqCst);
        }
        log.events.lock().unwrap().push(ev);
    })
}

#[test]
fn a_real_install_job_runs_end_to_end_through_the_in_process_host() {
    let _registry = registry_lock();
    let case = all_cases()
        .into_iter()
        .find(|c| c.name == "zip-deflate")
        .expect("the zip-deflate fixture");
    let files = render(&case);
    let case_json: Value = serde_json::from_slice(&files["case.json"]).unwrap();

    // The CDN lives on its own runtime: the job blocks this thread on the depot crate's runtime.
    let rt = tokio::runtime::Runtime::new().unwrap();
    let cdn = rt.block_on(FakeCdn::start());
    let depot_ids: Vec<String> = case_json["depots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["depotId"].as_str().unwrap().to_string())
        .collect();
    for (rel, bytes) in &files {
        if let Some(sha) = rel
            .strip_prefix("chunks/")
            .and_then(|r| r.strip_suffix(".bin"))
        {
            for d in &depot_ids {
                cdn.script(
                    &format!("/depot/{d}/chunk/{sha}"),
                    vec![Reply::Status(200, bytes.clone())],
                );
            }
        } else if let Some(stem) = rel
            .strip_prefix("manifests/")
            .and_then(|r| r.strip_suffix(".bin"))
        {
            let (d, g) = stem.split_once('_').unwrap();
            // The manifest is served only under the code the CM answers.
            cdn.script(
                &format!("/depot/{d}/manifest/{g}/5/4242"),
                vec![Reply::Status(200, bytes.clone())],
            );
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let steamapps = dir.path().join("steamapps");
    let root = steamapps.join("common").join(case.name);
    let app_id = case.app_id.to_string();
    let job_id = "host-e2e-1".to_string();
    let depots: Vec<Value> = case_json["depots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            json!({
                "depotId": d["depotId"], "manifestId": d["manifestId"],
                // No code up front: the job asks the host, and the host asks the CM.
                "requestCode": null, "key": d["keyHex"],
                "ownerAppId": app_id, "fromManifest": null,
            })
        })
        .collect();
    let request = json!({
        "jobId": job_id, "mode": "install", "appId": app_id,
        "installRoot": root.to_string_lossy(),
        "depots": depots,
        "hosts": [{
            "host": cdn.host(), "vhost": null, "kind": "SteamCache",
            "httpsSupport": null, "useTokenAuth": false, "weightedLoad": null
        }],
        "selectPaths": null,
        "finalize": {
            "steamappsDir": steamapps.to_string_lossy(),
            "installdir": case.name,
            "name": "Fixture", "buildid": "1001",
            "lastOwner": "76561197960265728", "allowFullOwnership": true
        },
        "limits": null
    });

    let cm = CodeCm::new(code_ok("4242"));
    let log = Arc::new(SinkLog::default());
    let host = InProcessJobHost::with_scope(
        job_id.clone(),
        7,
        app_id.clone(),
        CodeScope::from_request(&request, "public"),
        cm.clone(),
        sink_into(&log),
    );
    let ctx = JobContext {
        cache_dir: dir.path().join("cache"),
    };

    // A plain thread, as the install op runs: run_job must not be called inside a runtime.
    let dyn_host: Arc<dyn JobHost> = host.clone();
    let outcome = std::thread::spawn(move || {
        gamelib_depot::dispatch("depot_job_run", &request, &ctx, dyn_host)
    })
    .join()
    .expect("the job thread")
    .expect("dispatch answers an outcome");
    host.finish();
    log.finished.store(true, Ordering::SeqCst);

    assert_eq!(outcome["status"], "completed", "{outcome}");
    for f in &case.depots[0].files {
        let p = root.join(&f.path);
        if f.flags & DIRECTORY_FLAG != 0 {
            assert!(p.is_dir(), "{}", f.path);
        } else {
            assert_eq!(std::fs::read(&p).unwrap(), f.content, "{}", f.path);
        }
    }
    assert!(steamapps
        .join(format!("appmanifest_{app_id}.acf"))
        .is_file());

    // The code was asked of the CM on the held lease, for the owner and branch, from the depot
    // crate's spawn_blocking worker (a thread in that runtime's context), through call_blocking.
    let calls = cm.calls();
    assert!(
        !calls.is_empty(),
        "the host asked the CM for a request code"
    );
    for c in &calls {
        assert_eq!(c.lease_id, 7);
        assert_eq!(c.app_id.to_string(), app_id);
        assert!(depot_ids.contains(&c.depot_id.to_string()));
        assert_eq!(c.branch, "public");
        assert!(c.in_runtime_context, "asked from inside a runtime context");
        assert_eq!(c.thread_name.as_deref(), Some("gamelib-depot"));
    }

    // Every event reached the sink before finish() returned, planned first.
    std::thread::sleep(Duration::from_millis(20));
    assert!(
        !log.late.load(Ordering::SeqCst),
        "an event arrived after finish()"
    );
    let events = log.events.lock().unwrap().clone();
    assert!(matches!(
        events.first().map(|e| &e.body),
        Some(JobEventBody::Planned { .. })
    ));
    assert!(events
        .iter()
        .any(|e| matches!(e.body, JobEventBody::Progress { .. })));
    let seqs: Vec<u64> = events.iter().map(|e| e.seq).collect();
    assert_eq!(seqs, (0..seqs.len() as u64).collect::<Vec<_>>());
    drop(rt);
}
