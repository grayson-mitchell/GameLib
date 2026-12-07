//! T-28-04 / T-90.1-24 (90.1-10 T2, Nyquist): the in-process `JobHost` formats no job id, depot key,
//! token, request code or CDN URL into a log line or an error.
//!
//! Two halves. Behaviour: a capturing `log::Log` (every level, every thread) records while the host is
//! driven through its whole `JobHost` surface the way the depot crate drives it (request codes asked
//! from a `spawn_blocking` worker of another runtime, CDN tokens, events through the writer thread,
//! `finish`), with planted secret values in every input and every CM reply, success and failure; no
//! captured record, returned error or `Debug` render may carry one. Source: a comment-stripped scan
//! of `src/host.rs` finds no log or print macro and no `format!` other than `transient`'s, and the scan
//! is shown to fail on planted lines.
//!
//! Scope: the plan's truth names `host.rs`. `job.rs::log_outcome` logs `jobId=` (ported from the TS
//! `[depot-rust] outcome` line) and is outside this test.

use std::sync::{Arc, Mutex, Once};
use std::time::Duration;

use gamelib_depot::job::JobEventBody;
use gamelib_depot::{JobEvent, JobHost, TokenRequest};
use gamelib_steamcm::asyncapi;
use gamelib_steaminstall::host::{CodeScope, InProcessJobHost};
use gamelib_steaminstall::ports::{Acquired, InstallCm};
use serde_json::{json, Value};

static RECORDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Captures every record at every level, from any thread (the host's writer thread included).
struct Capture;

impl log::Log for Capture {
    fn enabled(&self, _metadata: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        let line = format!("{} {} {}", record.level(), record.target(), record.args());
        RECORDS.lock().unwrap_or_else(|e| e.into_inner()).push(line);
    }
    fn flush(&self) {}
}

fn install_logger() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        static CAPTURE: Capture = Capture;
        log::set_logger(&CAPTURE).expect("install the capture logger");
        log::set_max_level(log::LevelFilter::Trace);
    });
}

fn records() -> Vec<String> {
    RECORDS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

// Planted secrets. Numeric ones are the shapes Steam really uses, so the host parses rather than
// refuses them; each is distinctive enough not to occur by chance.
const JOB_ID: &str = "job-SECRETJOB-7f3a9c";
const APP_ID: &str = "731337";
const DEPOT_ID: &str = "731338";
const MANIFEST_ID: &str = "8133713371337133713";
const REQUEST_CODE: &str = "9876543210987654321";
const DEPOT_KEY: &str = "SECRETKEYdeadbeefcafef00d0123456789abcdef";
const TOKEN: &str = "SECRETTOKENeyJhbGciOiJ";
const CDN_URL: &str = "https://secretcdn.example.invalid/depot/731338/chunk/abc";

const SECRETS: [&str; 7] = [
    JOB_ID,
    MANIFEST_ID,
    REQUEST_CODE,
    DEPOT_KEY,
    TOKEN,
    CDN_URL,
    "secretcdn",
];

/// A CM whose `manifest_request_code` answers the scripted replies in turn, each laced with secrets.
struct LeakyCm {
    replies: Mutex<Vec<Result<Value, String>>>,
}

impl InstallCm for LeakyCm {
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
        _lease_id: u32,
        _app_id: u32,
        _depot_id: u32,
        _manifest_id: String,
        _branch: String,
    ) -> Result<Value, String> {
        let reply = self.replies.lock().unwrap().remove(0);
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

/// Every refusal and error shape a CM reply can take, each carrying secrets in every free field.
fn secret_replies() -> Vec<Result<Value, String>> {
    let leak = format!("{DEPOT_KEY} {TOKEN} {CDN_URL} {REQUEST_CODE} {JOB_ID}");
    vec![
        Err(leak.clone()),
        Ok(json!({ "ok": false, "eresult": 40, "message": leak })),
        Ok(json!({ "ok": false, "kind": "leaseUnknown", "message": leak })),
        Ok(json!({ "ok": false, "refusal": "not-signed-in", "message": leak })),
        Ok(json!({ "ok": false, "kind": "timeout", "message": leak })),
        Ok(json!({ "ok": false, "kind": "network", "message": leak })),
        Ok(json!({ "ok": false, "kind": leak, "message": leak })),
        Ok(json!({ "ok": true, "result": leak })),
        Ok(json!({ "ok": true, "result": { "requestCode": { "k": leak } } })),
        Ok(json!({ "ok": true, "result": { "requestCode": leak } })),
        Ok(json!({ "leak": leak })),
        // The success path last: the code itself must come back only as the value.
        Ok(json!({ "ok": true, "result": { "requestCode": REQUEST_CODE } })),
    ]
}

fn assert_clean(what: &str, text: &str) {
    for s in SECRETS {
        assert!(!text.contains(s), "{what} leaks {s:?}: {text}");
    }
}

#[test]
fn the_host_puts_no_secret_in_any_log_record_error_or_debug_render() {
    install_logger();
    let replies = secret_replies();
    let n = replies.len();
    let cm = Arc::new(LeakyCm {
        replies: Mutex::new(replies),
    });
    let sunk = Arc::new(Mutex::new(0usize));
    let sink_count = Arc::clone(&sunk);
    let scope = CodeScope::from_request(
        &json!({ "depots": [{ "depotId": DEPOT_ID, "ownerAppId": APP_ID }] }),
        "public",
    );
    let host = InProcessJobHost::with_scope(
        JOB_ID.to_string(),
        7,
        APP_ID.to_string(),
        scope,
        cm,
        Box::new(move |_ev| *sink_count.lock().unwrap() += 1),
    );
    assert_clean("Debug", &format!("{host:?}"));

    // The depot crate asks from a spawn_blocking worker of its own runtime.
    let rt = tokio::runtime::Runtime::new().unwrap();
    let worker_host = Arc::clone(&host);
    let answers: Vec<Result<Option<String>, String>> = rt.block_on(async move {
        tokio::task::spawn_blocking(move || {
            let mut out = Vec::new();
            for _ in 0..n {
                out.push(worker_host.manifest_request_code(APP_ID, DEPOT_ID, MANIFEST_ID));
            }
            // A depot id that does not parse, carrying a secret: refused before any CM call.
            out.push(worker_host.manifest_request_code(APP_ID, DEPOT_KEY, MANIFEST_ID));
            out.push(worker_host.manifest_request_code(TOKEN, "x", CDN_URL));
            out
        })
        .await
        .unwrap()
    });
    assert_eq!(answers.len(), n + 2);
    for (i, a) in answers.iter().enumerate() {
        match a {
            Err(e) => assert_clean(&format!("error {i}"), e),
            Ok(Some(code)) => {
                assert_eq!(i, n - 1, "only the success reply yields a code");
                assert_eq!(code, REQUEST_CODE);
            }
            Ok(None) => {}
        }
    }
    let errors = answers.iter().filter(|a| a.is_err()).count();
    assert!(
        errors >= n - 1,
        "anti-vacuity: the refusal paths returned errors ({errors})"
    );

    // CDN tokens for this job, its summary id, and a foreign job carrying a secret.
    for job in [
        JOB_ID.to_string(),
        format!("summary-{APP_ID}"),
        TOKEN.to_string(),
    ] {
        let r = host.cdn_token(TokenRequest {
            job_id: job,
            app_id: APP_ID.to_string(),
            depot_id: DEPOT_ID.to_string(),
            host: CDN_URL.to_string(),
            force: true,
        });
        assert_clean("cdn_token", &format!("{r:?}"));
    }

    // Events through the writer thread, a warning and stage laced with secrets, then finish.
    for (seq, body) in [
        JobEventBody::Stage {
            stage: CDN_URL.to_string(),
        },
        JobEventBody::Warning {
            message: format!("{DEPOT_KEY} {TOKEN}"),
            count: 1,
        },
    ]
    .into_iter()
    .enumerate()
    {
        host.emit(JobEvent {
            job_id: JOB_ID.to_string(),
            seq: seq as u64,
            body,
        });
    }
    host.finish();
    host.finish();
    assert_eq!(*sunk.lock().unwrap(), 2, "the sink got both events");
    assert_clean("Debug after finish", &format!("{host:?}"));

    for r in records() {
        assert_clean("log record", &r);
    }
}

/// Block comments, then whole-line `//` comments (doc comments included).
fn strip_comments(src: &str) -> String {
    let mut out = String::new();
    let mut rest = src;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        rest = rest[start..]
            .find("*/")
            .map_or("", |end| &rest[start + end + 2..]);
    }
    out.push_str(rest);
    out.lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

const LOG_MACROS: [&str; 10] = [
    "log::",
    "trace!",
    "debug!",
    "info!",
    "warn!",
    "error!",
    "println!",
    "eprintln!",
    "print!",
    "dbg!",
];

/// What in `src` could put a value into a log line or an error string: any log/print macro, and any
/// `format!` other than `transient`'s fixed prefix plus clipped reason.
fn scan(src: &str) -> Vec<String> {
    let code = strip_comments(src);
    let mut hits = Vec::new();
    for line in code.lines() {
        if let Some(m) = LOG_MACROS.iter().find(|m| line.contains(*m)) {
            hits.push(format!("{m} {}", line.trim()));
        }
        if line.contains("format!")
            && !line.contains("format!(\"{TRANSIENT_REPLY_PREFIX}{clipped}\")")
        {
            hits.push(format!("format! {}", line.trim()));
        }
    }
    hits
}

#[test]
fn host_rs_has_no_log_macro_and_no_interpolating_format() {
    let src = include_str!("../src/host.rs");
    assert!(
        src.contains("impl JobHost for InProcessJobHost"),
        "anti-vacuity: the real host.rs"
    );
    assert_eq!(scan(src), Vec::<String>::new());
}

#[test]
fn the_source_scan_can_fail() {
    for planted in [
        "    log::warn!(\"code {code} for job {}\", self.job_id);",
        "    eprintln!(\"{url}\");",
        "    return Err(format!(\"depot:{depot_id}:{manifest_id}\"));",
        "    tracing::info!(key = %key);",
    ] {
        assert!(!scan(planted).is_empty(), "missed: {planted}");
    }
    assert!(scan("// log::warn!(\"{job_id}\")\n/* format!(\"{key}\") */").is_empty());
}
