//! `InProcessJobHost` (90.1-10): one real depot install job over the depot crate's synthetic fixtures
//! and local fake CDN, run end to end through the in-process host, with the request code asked of a
//! test `InstallCm` from inside the depot crate's `spawn_blocking` worker through `call_blocking`;
//! the request-code mapping, the install-root guard and the EOF cancel ported from the shell's
//! `depot_dispatch.rs` tests; and the event queue's drop policy.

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
use gamelib_depot::fetch::BLOCKED_REPLY;
use gamelib_depot::job::JobEventBody;
use gamelib_depot::TokenRequest;
use gamelib_depot::{JobContext, JobEvent, JobHost};
use gamelib_steamcm::asyncapi;
use gamelib_steaminstall::host::{
    guard_install_root, reply_to_code, reply_to_option, transient, CodeScope, InProcessJobHost,
    Offer, BAD_REPLY, EVENT_QUEUE_BOUND,
};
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

fn fail(kind: &str) -> Result<Value, String> {
    Ok(json!({ "ok": false, "kind": kind }))
}

// --- Ported from depot_dispatch.rs (the request-code mapping, now from the typed CM reply) ---

#[test]
fn request_code_reply_maps_unavailable_to_a_transient_error() {
    // The session's not-signed-in (Refusal::NotSignedIn) must reach the crate as not_signed_in, or
    // it offers a network retry instead of sign-in (C2/WR-03).
    assert_eq!(
        reply_to_code(fail("leaseUnknown")),
        Err("transient:not_signed_in".to_string())
    );
    assert_eq!(
        reply_to_code(Ok(json!({ "ok": false, "refusal": "not-signed-in" }))),
        Err("transient:not_signed_in".to_string())
    );
    assert_eq!(
        reply_to_code(fail("timeout")),
        Err("transient:timeout".to_string())
    );
    assert_eq!(
        reply_to_code(fail("network")),
        Err("transient:network".to_string())
    );
    // The port's own timeout word is the same transient timeout.
    assert_eq!(
        reply_to_code(Err("timeout".to_string())),
        Err("transient:timeout".to_string())
    );
    // Every other refusal and infrastructure error is the fixed `failed`, never the error's text.
    for other in [
        fail("replaced"),
        fail("ambiguous"),
        fail("shuttingDown"),
        fail("protocol"),
        Ok(json!({ "ok": false })),
        Err("steamcm:join".to_string()),
        Err("steamsvc:not-ready".to_string()),
    ] {
        assert_eq!(reply_to_code(other), Err("transient:failed".to_string()));
    }
    // A reason is clipped to 32 ASCII characters.
    let long = transient(&"x".repeat(100));
    assert_eq!(long.len(), "transient:".len() + 32);
    assert_eq!(transient("ab\u{e9}cd"), "transient:abcd");
}

#[test]
fn request_code_reply_maps_blocked_to_the_skip_marker() {
    assert_eq!(
        reply_to_code(Ok(json!({ "ok": false, "kind": "eresult", "eresult": 40 }))),
        Err(BLOCKED_REPLY.to_string())
    );
    // Any other EResult is not a skip.
    assert_eq!(
        reply_to_code(Ok(json!({ "ok": false, "kind": "eresult", "eresult": 15 }))),
        Err("transient:failed".to_string())
    );
    let ok =
        |code: Value| reply_to_code(Ok(json!({ "ok": true, "result": { "requestCode": code } })));
    assert_eq!(ok(json!("123")), Ok(Some("123".to_string())));
    assert_eq!(
        ok(json!("18446744073709551615")),
        Ok(Some("18446744073709551615".to_string()))
    );
    assert_eq!(ok(json!(98765)), Ok(Some("98765".to_string())));
    // No code, `0` or a non-decimal code is "no code", as requestCodeRefresher answered null.
    for none in [json!(null), json!(""), json!("0"), json!("12x"), json!(0)] {
        assert_eq!(ok(none.clone()), Ok(None), "{none}");
    }
    assert_eq!(
        reply_to_code(Ok(json!({ "ok": true, "result": {} }))),
        Ok(None)
    );
    // The wrong shape.
    for bad in [
        json!(null),
        json!("123"),
        json!({ "result": { "requestCode": "1" } }),
        json!({ "ok": true }),
        json!({ "ok": true, "result": "1" }),
        json!({ "ok": true, "result": { "requestCode": true } }),
        json!({ "ok": true, "result": { "requestCode": -1 } }),
    ] {
        assert_eq!(
            reply_to_code(Ok(bad.clone())),
            Err(BAD_REPLY.to_string()),
            "{bad}"
        );
    }
}

#[test]
fn install_root_guard_rejects_relative_dotdot_and_non_steamapps() {
    for bad in [
        "",
        "relative/steamapps/common/Game",
        "steamapps/common/Game",
        "/lib/steamapps/common/../../../etc",
        "/lib/./steamapps/common/Game",
        "/lib/common/Game",
        "/lib/steamapps",
        "/steamapps",
        "/",
    ] {
        assert_eq!(
            guard_install_root(bad),
            Err("depot_job_run:bad-install-root".to_string()),
            "should reject {bad:?}"
        );
    }
    #[cfg(windows)]
    for bad in [
        r"D:\SteamLibrary\steamapps",
        r"D:\lib\..\steamapps\common\Game",
    ] {
        assert_eq!(
            guard_install_root(bad),
            Err("depot_job_run:bad-install-root".to_string()),
            "should reject {bad:?}"
        );
    }
}

#[test]
fn install_root_guard_accepts_library_bridge_and_redist_roots() {
    for ok in [
        "/Users/me/Library/Application Support/Steam/steamapps/common/Game",
        "/Volumes/Games/SteamLibrary/SteamApps/common/Game",
        "/Users/me/bottle/drive_c/Program Files (x86)/Steam/steamapps/common/Game",
        "/Users/me/Library/Application Support/gamelib/sharedRedist/steamapps/common/Redist",
    ] {
        // A rootless `/x` is not absolute on Windows; drive-qualify it there.
        let ok = if cfg!(windows) {
            format!("C:{ok}")
        } else {
            ok.to_string()
        };
        assert_eq!(guard_install_root(&ok), Ok(()), "should accept {ok:?}");
    }
    #[cfg(windows)]
    assert_eq!(
        guard_install_root(r"D:\SteamLibrary\steamapps\common\Game"),
        Ok(())
    );
}

#[test]
fn reply_mapping() {
    assert_eq!(reply_to_option(Value::Null), Ok(None));
    assert_eq!(
        reply_to_option(Value::String(String::new())),
        Ok(Some(String::new()))
    );
    assert!(reply_to_option(json!(1)).is_err());
}

#[test]
fn depot_eof_cancels_all_jobs() {
    // What the shell's on_sidecar_eof_cancel_jobs does, through the registry it calls.
    let _registry = registry_lock();
    let a = gamelib_depot::registry::register("host-eof-test-a");
    let b = gamelib_depot::registry::register("host-eof-test-b");
    assert!(gamelib_depot::registry::cancel_all() >= 2);
    assert!(a.token.is_cancelled());
    assert!(b.token.is_cancelled());
}

// --- The host itself ---

#[test]
fn the_request_code_is_asked_for_the_depot_owner_on_the_scope_branch() {
    let cm = CodeCm::new(code_ok("77"));
    let scope = CodeScope {
        branch: "beta".to_string(),
        owner_by_depot: [("11".to_string(), "20".to_string())].into(),
    };
    let host = InProcessJobHost::with_scope(
        "job-1".into(),
        9,
        "10".into(),
        scope,
        cm.clone(),
        Box::new(|_| {}),
    );
    assert_eq!(
        host.manifest_request_code("10", "11", "555"),
        Ok(Some("77".to_string()))
    );
    // A depot with no recorded owner falls back to the job's app, as the TS refresher did.
    assert_eq!(
        host.manifest_request_code("10", "12", "556"),
        Ok(Some("77".to_string()))
    );
    // An id the CM cannot take is a transient failure, not a panic.
    assert_eq!(
        host.manifest_request_code("10", "not-a-depot", "557"),
        Err("transient:failed".to_string())
    );
    let got: Vec<(u32, u32, u32, String, String)> = cm
        .calls()
        .into_iter()
        .map(|c| (c.lease_id, c.app_id, c.depot_id, c.manifest_id, c.branch))
        .collect();
    assert_eq!(
        got,
        vec![
            (9, 20, 11, "555".to_string(), "beta".to_string()),
            (9, 10, 12, "556".to_string(), "beta".to_string()),
        ]
    );
    // new() is every depot on the job's app, on public.
    let cm2 = CodeCm::new(fail("leaseUnknown"));
    let plain = InProcessJobHost::new(
        "job-2".into(),
        3,
        "10".into(),
        cm2.clone(),
        Box::new(|_| {}),
    );
    assert_eq!(
        plain.manifest_request_code("10", "11", "1"),
        Err("transient:not_signed_in".to_string())
    );
    assert_eq!(cm2.calls()[0].branch, "public");
    assert_eq!(cm2.calls()[0].app_id, 10);
    host.finish();
    plain.finish();
}

#[test]
fn cdn_token_is_empty_for_its_own_job_and_summary_and_none_otherwise() {
    let host = InProcessJobHost::new(
        "job-7".into(),
        1,
        "480".into(),
        CodeCm::new(code_ok("1")),
        Box::new(|_| {}),
    );
    let req = |job: &str| TokenRequest {
        job_id: job.to_string(),
        app_id: "480".into(),
        depot_id: "481".into(),
        host: "cdn.example".into(),
        force: false,
    };
    assert_eq!(host.cdn_token(req("job-7")), Ok(Some(String::new())));
    assert_eq!(host.cdn_token(req("summary-480")), Ok(Some(String::new())));
    assert_eq!(host.cdn_token(req("job-8")), Ok(None));
    assert_eq!(host.cdn_token(req("summary-481")), Ok(None));
    host.finish();
}

fn event(seq: u64, body: JobEventBody) -> JobEvent {
    JobEvent {
        job_id: "q".into(),
        seq,
        body,
    }
}

fn progress() -> JobEventBody {
    JobEventBody::Progress {
        done_bytes: 1,
        net_bytes: 1,
        total_bytes: 2,
        files_done: 0,
        files_total: 1,
        host: None,
        elapsed_ms: 0,
    }
}

fn planned() -> JobEventBody {
    JobEventBody::Planned {
        total_bytes: 2,
        total_files: 1,
        depots: Vec::new(),
    }
}

#[test]
fn a_full_queue_drops_progress_and_retries_planned_once() {
    let (entered_tx, entered_rx) = std::sync::mpsc::channel::<()>();
    let (gate_tx, gate_rx) = std::sync::mpsc::channel::<()>();
    let seen = Arc::new(Mutex::new(Vec::<u64>::new()));
    let sink_seen = Arc::clone(&seen);
    let entered_tx = Mutex::new(Some(entered_tx));
    let gate_rx = Mutex::new(gate_rx);
    // The writer takes the first event and parks in the sink until the gate opens, so the queue fills.
    let sink = Box::new(move |ev: JobEvent| {
        sink_seen.lock().unwrap().push(ev.seq);
        if let Some(tx) = entered_tx.lock().unwrap().take() {
            let _ = tx.send(());
            let _ = gate_rx.lock().unwrap().recv();
        }
    });
    let host = InProcessJobHost::new("q".into(), 1, "1".into(), CodeCm::new(code_ok("1")), sink);

    assert_eq!(host.offer(event(0, planned())), Offer::Queued);
    entered_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("the writer took the first event");
    for seq in 1..=EVENT_QUEUE_BOUND as u64 {
        let body = JobEventBody::Warning {
            message: "w".into(),
            count: 1,
        };
        assert_eq!(host.offer(event(seq, body)), Offer::Queued, "seq {seq}");
    }

    // Full: progress and a host summary are dropped at once, with no retry.
    assert_eq!(
        host.offer(event(100, progress())),
        Offer::Dropped { retried: false }
    );
    assert_eq!(
        host.offer(event(101, JobEventBody::HostSummary { hosts: Vec::new() })),
        Offer::Dropped { retried: false }
    );
    // A planned event gets one retry after 2 ms, then is dropped.
    let t = std::time::Instant::now();
    assert_eq!(
        host.offer(event(102, planned())),
        Offer::Dropped { retried: true }
    );
    assert!(t.elapsed() >= Duration::from_millis(2));

    gate_tx.send(()).unwrap();
    host.finish();
    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen, (0..=EVENT_QUEUE_BOUND as u64).collect::<Vec<_>>());
    // After finish nothing is queued, and the call does not block.
    assert_eq!(host.offer(event(103, planned())), Offer::Closed);
    host.finish();
}

#[test]
fn no_debug_render_or_error_carries_a_key_code_or_token() {
    let host = InProcessJobHost::with_scope(
        "job-SECRETJOB-1".into(),
        424242,
        "771771".into(),
        CodeScope {
            branch: "secretbranch".into(),
            owner_by_depot: [("881881".to_string(), "991991".to_string())].into(),
        },
        CodeCm::new(code_ok("31415926535")),
        Box::new(|_| {}),
    );
    let rendered = format!("{host:?} {host:#?}");
    for secret in [
        "SECRETJOB",
        "424242",
        "771771",
        "secretbranch",
        "881881",
        "991991",
        "31415926535",
    ] {
        assert!(!rendered.contains(secret), "{rendered}");
    }
    // Every error is a fixed word: no reply text, code or id is echoed.
    let leaky = [
        Ok(json!({ "ok": false, "kind": "31415926535-key-abcdef" })),
        Ok(json!({ "ok": false, "kind": "eresult", "eresult": 2, "message": "token=abcdef" })),
        Err("https://cdn.example/depot/1/manifest/2/5/31415926535?token=abcdef".to_string()),
        Ok(json!({ "ok": true, "result": { "requestCode": { "code": "31415926535" } } })),
    ];
    for reply in leaky {
        let err = reply_to_code(reply).unwrap_err();
        assert!(
            ["transient:failed", BAD_REPLY].contains(&err.as_str()),
            "{err}"
        );
    }
    let err = host
        .manifest_request_code("771771", "SECRET", "31415926535")
        .unwrap_err();
    assert_eq!(err, "transient:failed");
    host.finish();
}
