//! Replays the Humble adapter against the TypeScript's recorded wire and the one real capture (94-23,
//! D-05, Pitfall 4/5; debug `humble-library-cloudflare-403`).
//!
//! Each adapter golden (`golden/adapter/<case>.json`: `{fn, input, requests, result, actionIds}`) has its
//! recording beside it (`recorded/adapter/<case>/exchanges.json`). A case is split between the two seams:
//! the GETs are served by a [`Replay`] on `ctx.http` (pinning the method, target and every header the
//! TypeScript sent), the Next-Action POSTs by an [`ActionReplay`] on `ctx.action` (pinning the path, the
//! allowlisted caller headers, the body and the referrer), and one consumption log pins the global order
//! across both. What the TypeScript recorded is never typed here.
//!
//! Two invariants hold across every case: no request carrying `next-action` (and no POST at all) reaches
//! the `Http` seam, and every action session opened is closed.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_humble::action::{split_recorded, ActionPost, ActionReplay, ActionSessionGuard};
use gamelib_humble::adapter::action_ids::{ActionIdEntry, ServerAction};
use gamelib_humble::adapter::library_action::{library_page, library_part_zero, PageOutcome};
use gamelib_humble::adapter::session::{
    session_status, session_status_of, SessionStatus, ACCEPT_ENCODING,
};
use gamelib_humble::ctx::{HumbleCtx, HumbleLog, Platform};
use gamelib_humble::http::{Http, HttpFuture, Method, Replay, Request};
use gamelib_humble::js_value::JsValue;
use gamelib_store::host::StoreHost;
use serde_json::Value;

/// A cookie value no fixture contains: any log line, error or request failure that carries it is a leak.
const LIVE_COOKIE_SECRET: &str = "LIVE-SECRET-COOKIE-VALUE";

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn golden_text(id: &str) -> String {
    std::fs::read_to_string(fixtures().join(format!("golden/adapter/{id}.json")))
        .unwrap_or_else(|e| panic!("golden {id}: {}", e.kind()))
}

/// A golden as an order-preserving value.
fn golden(id: &str) -> JsValue {
    serde_json::from_str(&golden_text(id)).expect("a golden is JSON")
}

fn golden_ids(prefix: &str) -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(fixtures().join("golden/adapter"))
        .expect("the golden directory")
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".json") && n.starts_with(prefix))
        .map(|n| n.trim_end_matches(".json").to_string())
        .collect();
    ids.sort();
    ids
}

fn wire_headers() -> Value {
    serde_json::from_str(
        &std::fs::read_to_string(fixtures().join("recorded/real/WIRE_HEADERS.json"))
            .expect("WIRE_HEADERS.json"),
    )
    .expect("WIRE_HEADERS.json is JSON")
}

/// The live cookie for a recorded one: the recorder's `REDACTED` token replaced by a fake secret.
fn live_cookie(recorded: &str) -> String {
    recorded.replace("REDACTED", LIVE_COOKIE_SECRET)
}

// ------------------------------------------------------------------------------------------------
// The rig
// ------------------------------------------------------------------------------------------------

/// One request that reached the `Http` seam.
struct Seen {
    method: Method,
    target: String,
    headers: Vec<(String, String)>,
}

/// Wraps the replayed `Http`, recording every request that reaches it.
struct SpyHttp {
    inner: Arc<Replay>,
    seen: Mutex<Vec<Seen>>,
}

impl Http for SpyHttp {
    fn send(&self, request: Request) -> HttpFuture<'_> {
        let target = request
            .url
            .split_once("humblebundle.com")
            .map_or(request.url.clone(), |(_, rest)| rest.to_string());
        self.seen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(Seen {
                method: request.method,
                target,
                headers: request.headers.clone(),
            });
        Box::pin(async move { self.inner.send(request).await })
    }
}

#[derive(Default)]
struct RecordingLog(Mutex<Vec<String>>);

impl HumbleLog for RecordingLog {
    fn info(&self, line: &str) {
        self.0.lock().unwrap().push(format!("info {line}"));
    }
    fn warn(&self, line: &str) {
        self.0.lock().unwrap().push(format!("warn {line}"));
    }
    fn error(&self, line: &str) {
        self.0.lock().unwrap().push(format!("error {line}"));
    }
}

struct Rig {
    ctx: HumbleCtx,
    replay: Arc<Replay>,
    action: Arc<ActionReplay>,
    spy: Arc<SpyHttp>,
    log: Arc<RecordingLog>,
}

impl Rig {
    fn over(replay: Replay, action: ActionReplay) -> Rig {
        let replay = Arc::new(replay);
        let action = Arc::new(action);
        let spy = Arc::new(SpyHttp {
            inner: replay.clone(),
            seen: Mutex::new(Vec::new()),
        });
        let log = Arc::new(RecordingLog::default());
        let ctx = HumbleCtx::new(
            Arc::new(StoreHost::new()),
            PathBuf::new(),
            Arc::new(SystemClock),
            Platform::Mac,
            Shutdown::new(),
            spy.clone(),
        )
        .with_action(action.clone())
        .with_log(log.clone());
        Rig {
            ctx,
            replay,
            action,
            spy,
            log,
        }
    }

    /// A rig over a recorded adapter case, split between the two seams.
    fn adapter_case(case: &str) -> Rig {
        let (replay, action) = split_recorded(&fixtures().join("recorded/adapter").join(case))
            .unwrap_or_else(|e| panic!("case {case}: {e}"));
        Rig::over(replay, action.with_library_part_zero(&library_part_zero()))
    }

    /// The requests that reached `Http`, with the invariant checked: no POST and no `next-action`.
    fn http_requests(&self) -> Vec<Seen> {
        let seen = self.spy.seen.lock().unwrap_or_else(|e| e.into_inner());
        let copy: Vec<Seen> = seen
            .iter()
            .map(|s| Seen {
                method: s.method,
                target: s.target.clone(),
                headers: s.headers.clone(),
            })
            .collect();
        for request in &copy {
            assert!(
                request.method == Method::Get,
                "a non-GET request reached the Http seam"
            );
            assert!(
                !request
                    .headers
                    .iter()
                    .any(|(n, _)| n.eq_ignore_ascii_case("next-action")),
                "a Next-Action request reached the Http seam"
            );
        }
        copy
    }

    /// Both replays saw exactly what was recorded, and every session opened was closed.
    fn assert_finished(&self, case: &str) {
        if let Err(why) = self.replay.finish() {
            panic!("case {case}: Http replay: {why}");
        }
        if let Err(why) = self.action.finish() {
            panic!("case {case}: action replay: {why}");
        }
        assert_eq!(
            self.action.opens(),
            self.action.closes(),
            "case {case}: opens and closes differ"
        );
        self.http_requests();
        self.assert_no_secret_in_logs(case);
    }

    fn assert_no_secret_in_logs(&self, case: &str) {
        for line in self.log.0.lock().unwrap().iter() {
            assert!(
                !line.contains(LIVE_COOKIE_SECRET),
                "case {case}: a log line carries the cookie"
            );
            for word in [
                "gamekey=",
                "key=",
                "cookie",
                "Cookie",
                "?page=",
                "/home/library",
            ] {
                assert!(
                    !line.contains(word),
                    "case {case}: a log line carries `{word}`"
                );
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------
// The wire headers
// ------------------------------------------------------------------------------------------------

/// Which `transport: "http"` entry of WIRE_HEADERS.json a GET belongs to.
fn wire_kind(target: &str) -> &'static str {
    if target.starts_with("/api/auth/session-status") {
        "session-status"
    } else if target.starts_with("/_next/static/") {
        "chunk"
    } else {
        "library-page"
    }
}

/// Every Rust GET carries the header set the TypeScript sent for its kind: the same names (the
/// transport's own `Host` and `Connection` aside), the same fixed values, and the cookie only where the
/// TypeScript sent one. `Accept-Encoding` is the one value that differs: the TypeScript's list also named
/// `compress`, a coding reqwest cannot decode, so the Rust list is the decodable subset.
fn assert_wire_get(seen: &Seen) {
    let wire = wire_headers();
    let kind = wire_kind(&seen.target);
    let entry = &wire[kind];
    assert_eq!(entry["transport"], "http", "{kind}");
    let mut wanted: Vec<String> = entry["headerNames"]
        .as_array()
        .expect("headerNames")
        .iter()
        .map(|n| n.as_str().expect("a name").to_ascii_lowercase())
        .filter(|n| n != "host" && n != "connection")
        .collect();
    wanted.sort();
    let mut got: Vec<String> = seen
        .headers
        .iter()
        .map(|(n, _)| n.to_ascii_lowercase())
        .collect();
    got.sort();
    assert_eq!(got, wanted, "{kind}: the header names");
    for (name, value) in entry["fixedHeaders"].as_object().expect("fixedHeaders") {
        let sent = seen
            .headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str());
        if name.eq_ignore_ascii_case("accept-encoding") {
            assert_eq!(sent, Some(ACCEPT_ENCODING), "{kind}: accept-encoding");
            // The evidence the decision rests on: the TS asked for compression and was answered with it.
            assert_eq!(entry["responseCompression"], "gzip", "{kind}");
        } else {
            assert_eq!(sent, value.as_str(), "{kind}: {name}");
        }
    }
    let has_cookie = seen
        .headers
        .iter()
        .any(|(n, _)| n.eq_ignore_ascii_case("cookie"));
    assert_eq!(
        has_cookie,
        entry["cookiePresent"].as_bool().expect("cookiePresent"),
        "{kind}: the cookie"
    );
}

// ------------------------------------------------------------------------------------------------
// Task 1: session-status over the pinned HTTP seam
// ------------------------------------------------------------------------------------------------

/// A session-status golden's expected word, where Rust differs from the TypeScript: a 401 and a 302 to
/// the auth host are `Expired` here (Pitfall 5: the end of the session is told apart), and `unknown`
/// there (the TypeScript returned the undecided word for any non-200).
const SESSION_EXPIRED_WHERE_TS_SAID_UNKNOWN: [&str; 2] = [
    "session-status-401",
    "session-status-redirect-to-auth-host-not-followed",
];

fn status_word(status: SessionStatus) -> &'static str {
    match status {
        SessionStatus::Authenticated => "authenticated",
        SessionStatus::Anonymous => "anonymous",
        SessionStatus::Unknown => "unknown",
        SessionStatus::Expired => "expired",
    }
}

#[tokio::test(start_paused = true)]
async fn session_status_goldens_replay_with_the_pinned_wire_headers() {
    let ids = golden_ids("session-status-");
    assert_eq!(ids.len(), 8, "the session-status goldens");
    for id in ids {
        let case = golden(&id);
        assert_eq!(
            case.get("fn").and_then(JsValue::as_str),
            Some("getSessionStatus")
        );
        let recorded_cookie = case
            .get("input")
            .and_then(|i| i.get("cookie"))
            .and_then(JsValue::as_str)
            .expect("the golden's cookie");
        let rig = Rig::adapter_case(&id);
        let status = session_status_of(&rig.ctx, &live_cookie(recorded_cookie))
            .await
            .unwrap_or_else(|e| panic!("case {id}: {e}"));
        let expected = case
            .get("result")
            .and_then(JsValue::as_str)
            .expect("a word");
        if status == SessionStatus::Expired {
            assert!(
                SESSION_EXPIRED_WHERE_TS_SAID_UNKNOWN.contains(&id.as_str()),
                "case {id}: Expired where the TypeScript did not say unknown"
            );
            assert_eq!(expected, "unknown", "case {id}");
        } else {
            assert_eq!(status_word(status), expected, "case {id}");
        }
        let seen = rig.http_requests();
        assert_eq!(seen.len(), 1, "case {id}");
        assert_wire_get(&seen[0]);
        rig.assert_finished(&id);
    }
}

#[tokio::test(start_paused = true)]
async fn session_status_replays_the_real_capture() {
    let dir = fixtures().join("recorded/real/sync");
    let exchanges: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("exchanges.json")).expect("exchanges.json"),
    )
    .expect("JSON");
    let first = &exchanges[0]["request"];
    assert_eq!(first["target"], "/api/auth/session-status");
    let recorded_cookie = first["headers"]
        .as_array()
        .expect("headers")
        .iter()
        .find(|h| {
            h[0].as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case("cookie"))
        })
        .and_then(|h| h[1].as_str())
        .expect("the recorded cookie header");
    // Only the session-status exchange is replayed here (the discovery tests replay the rest).
    let replay = Replay::from_recorded(&dir).expect("the capture loads");
    let rig = Rig::over(replay, ActionReplay::none());
    let status = session_status_of(&rig.ctx, &live_cookie(recorded_cookie))
        .await
        .unwrap_or_else(|e| panic!("the real session-status: {e}"));
    assert_eq!(status, SessionStatus::Authenticated);
    let seen = rig.http_requests();
    assert_eq!(seen.len(), 1);
    assert_wire_get(&seen[0]);
    rig.assert_no_secret_in_logs("real session-status");
}

#[tokio::test]
async fn session_status_without_a_stored_session_is_anonymous_and_makes_no_request() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("exchanges.json"), "[]").unwrap();
    let rig = Rig::over(
        Replay::from_recorded(dir.path()).unwrap(),
        ActionReplay::none(),
    );
    let status = session_status(&rig.ctx).await.expect("no error");
    assert_eq!(status, SessionStatus::Anonymous);
    assert!(rig.http_requests().is_empty());
}

#[tokio::test(start_paused = true)]
async fn session_status_failures_are_fixed_words_that_carry_no_cookie() {
    // A recording with no twin: the request fails, and the error says so without a value.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("exchanges.json"), "[]").unwrap();
    let rig = Rig::over(
        Replay::from_recorded(dir.path()).unwrap(),
        ActionReplay::none(),
    );
    let error = session_status_of(&rig.ctx, LIVE_COOKIE_SECRET)
        .await
        .expect_err("an unmatched request fails");
    for text in [error.to_string(), format!("{error:?}")] {
        assert!(!text.contains(LIVE_COOKIE_SECRET), "{text}");
        assert!(!text.contains("humblebundle"), "{text}");
    }
    // The replay's own record of the failure names no value either.
    let finished = rig.replay.finish().unwrap_err();
    assert!(!finished.contains(LIVE_COOKIE_SECRET), "{finished}");
}

// ------------------------------------------------------------------------------------------------
// Task 1: the action seam tracer
// ------------------------------------------------------------------------------------------------

/// A tracer: the library golden with its action id seeded in the cache opens `/home/library` on the action
/// seam, posts page 1 through the [`ActionReplay`], parses its items, and after the guard drops counts one
/// open and one close with zero `next-action` requests on the replayed `Http`.
#[tokio::test(start_paused = true)]
async fn action_seam_posts_page_one_through_the_replay_and_closes_its_session() {
    let case = "library-cached-action-id-skips-discovery";
    let golden_case = golden(case);
    let primed = golden_case
        .get("input")
        .and_then(|i| i.get("primedLibraryAction"))
        .expect("a primed id");
    let id = primed.get("id").and_then(JsValue::as_str).expect("id");
    let chunk = primed
        .get("chunk")
        .and_then(JsValue::as_str)
        .expect("chunk");
    let rig = Rig::adapter_case(case);
    rig.ctx.action_ids.set(
        ServerAction::Library,
        Some(ActionIdEntry {
            id: id.to_string(),
            chunk: chunk.to_string(),
        }),
    );

    let guard = ActionSessionGuard::open(
        rig.ctx.action.clone(),
        "https://www.humblebundle.com/home/library".to_string(),
    )
    .await
    .ok()
    .expect("the open succeeds");
    let outcome = library_page(&rig.ctx, &guard, id, 1, 1)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    let PageOutcome::Ok(page) = outcome else {
        panic!("page 1 is a page");
    };
    let expected_items = golden_case
        .get("result")
        .and_then(|r| r.get("data"))
        .map(|d| match d {
            JsValue::Array(items) => items.len(),
            _ => 0,
        })
        .expect("the golden's data");
    assert_eq!(page.results.len(), expected_items);
    assert_eq!(page.page, Some(1.0));
    assert_eq!(page.total_pages, 1.0);
    assert_eq!(
        rig.action.opened_urls(),
        ["https://www.humblebundle.com/home/library"]
    );
    assert_eq!(
        rig.action.closes(),
        0,
        "the session is open while the guard lives"
    );
    drop(guard);
    assert_eq!((rig.action.opens(), rig.action.closes()), (1, 1));
    assert!(
        rig.http_requests().is_empty(),
        "no GET was recorded for this case"
    );
    rig.assert_finished(case);
}

/// The post the tracer builds reaches the replay with only the headers the shell admits, and the replay
/// refuses one it would not (a header outside the allowlist, a wrong field order).
#[tokio::test(start_paused = true)]
async fn action_seam_refuses_a_post_the_shell_would_refuse() {
    let case = "library-cached-action-id-skips-discovery";
    let rig = Rig::adapter_case(case);
    let guard = ActionSessionGuard::open(
        rig.ctx.action.clone(),
        "https://www.humblebundle.com/home/library".to_string(),
    )
    .await
    .ok()
    .expect("the open succeeds");
    let mut post: ActionPost = gamelib_humble::adapter::library_action::library_post(
        guard.session_id(),
        &"a".repeat(42),
        1,
        1,
    );
    post.headers.push(("cookie".to_string(), "x".to_string()));
    let outcome = guard.post(post).await;
    assert!(outcome.is_err());
    drop(guard);
    let finished = rig.action.finish().unwrap_err();
    assert!(finished.contains("not one the shell admits"), "{finished}");
}

// ------------------------------------------------------------------------------------------------
// Task 2: the library run, the action-id discovery and the item mapping
// ------------------------------------------------------------------------------------------------

use std::collections::BTreeMap;

use gamelib_humble::action::{
    ActionError, ActionFuture, ActionOpened, ActionReply, ActionReplyKind, HumbleActionTransport,
};
use gamelib_humble::adapter::action_ids::{discover_action_id, Discovery};
use gamelib_humble::adapter::flight::{item_to_order_detail, to_json};
use gamelib_humble::adapter::library_action::get_library_orders;
use gamelib_humble::adapter::{AdapterError, Fetched, ServerCall};
use serde_json::json;

fn recorded_exchanges(case: &str) -> Vec<Value> {
    let text = std::fs::read_to_string(
        fixtures()
            .join("recorded/adapter")
            .join(case)
            .join("exchanges.json"),
    )
    .unwrap_or_else(|e| panic!("recording {case}: {}", e.kind()));
    serde_json::from_str(&text).expect("exchanges.json is JSON")
}

fn is_post(exchange: &Value) -> bool {
    exchange["request"]["headers"]
        .as_array()
        .is_some_and(|headers| {
            headers.iter().any(|h| {
                h[0].as_str()
                    .is_some_and(|n| n.eq_ignore_ascii_case("next-action"))
            })
        })
}

fn location_of(exchange: &Value) -> Option<String> {
    exchange["response"]["headers"]
        .as_array()?
        .iter()
        .find(|h| {
            h[0].as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case("location"))
        })
        .and_then(|h| h[1].as_str())
        .map(str::to_string)
}

/// The POST cases whose behaviour changes because a page script cannot read a manual redirect's
/// `Location`: a 3xx answer to a post, to anywhere but the auth host. Computed from the recordings.
fn expected_delta_cases() -> Vec<String> {
    let mut cases = Vec::new();
    let mut dirs: Vec<String> = std::fs::read_dir(fixtures().join("recorded/adapter"))
        .expect("recorded/adapter")
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    dirs.sort();
    for case in dirs {
        let elsewhere = recorded_exchanges(&case).iter().any(|e| {
            is_post(e)
                && (300..400).contains(&e["response"]["status"].as_u64().unwrap_or(0))
                && !location_of(e).is_some_and(|l| l.contains("auth.humblebundle.com"))
        });
        if elsewhere {
            cases.push(case);
        }
    }
    cases
}

fn deltas() -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(fixtures().join("golden/adapter/deltas.json"))
        .expect("golden/adapter/deltas.json");
    serde_json::from_str(&text).expect("deltas.json is a case id to reason map")
}

/// The exchange ids that come after the first redirect-elsewhere post: the TypeScript made them, the
/// Rust run stops at the redirect.
fn ids_after_redirect(case: &str) -> Vec<String> {
    let exchanges = recorded_exchanges(case);
    let at = exchanges
        .iter()
        .position(|e| {
            is_post(e)
                && (300..400).contains(&e["response"]["status"].as_u64().unwrap_or(0))
                && !location_of(e).is_some_and(|l| l.contains("auth.humblebundle.com"))
        })
        .expect("a delta case has a redirect-elsewhere post");
    exchanges[at + 1..]
        .iter()
        .map(|e| e["id"].to_string().trim_matches('"').to_string())
        .collect()
}

fn entry_of(value: Option<&JsValue>) -> Option<ActionIdEntry> {
    let value = value?;
    Some(ActionIdEntry {
        id: value.get("id")?.as_str()?.to_string(),
        chunk: value.get("chunk")?.as_str()?.to_string(),
    })
}

impl Rig {
    fn adapter_case_ts_only(case: &str, ids: &[String]) -> Rig {
        let (replay, action) = split_recorded(&fixtures().join("recorded/adapter").join(case))
            .unwrap_or_else(|e| panic!("case {case}: {e}"));
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        Rig::over(
            replay.with_ts_only(&refs),
            action
                .with_ts_only(&refs)
                .with_library_part_zero(&library_part_zero()),
        )
    }

    /// A rig with nothing recorded (the item mapping reads only the host zone).
    fn bare() -> Rig {
        let dir = tempfile::tempdir().expect("a temp dir");
        std::fs::write(dir.path().join("exchanges.json"), "[]").expect("write");
        Rig::over(
            Replay::from_recorded(dir.path()).expect("an empty recording loads"),
            ActionReplay::none(),
        )
    }
}

/// The status, text and payload of a library run, in the shape of a golden's `result`.
fn library_view(got: &Result<Fetched<Vec<JsValue>>, AdapterError>) -> (Value, Option<String>) {
    match got {
        Ok(Fetched::Ok(orders)) => (
            json!({"status": "ok"}),
            Some(to_json(&JsValue::Array(orders.clone()))),
        ),
        Ok(Fetched::SessionExpired) => (json!({"status": "session_expired"}), None),
        Ok(Fetched::AccessDenied) => (json!({"status": "access_denied"}), None),
        Ok(Fetched::SchemaError(Some(raw))) => {
            (json!({"status": "schema_error", "raw": raw}), None)
        }
        Ok(Fetched::SchemaError(None)) => (json!({"status": "schema_error"}), None),
        Err(e) => (json!({"threw": e.to_string()}), None),
    }
}

/// A golden's `result` as the same pair.
fn golden_view(id: &str) -> (Value, Option<String>) {
    let mut result =
        serde_json::from_str::<Value>(&golden_text(id)).expect("JSON")["result"].clone();
    let data = golden(id)
        .get("result")
        .and_then(|r| r.get("data"))
        .map(to_json);
    if let Some(object) = result.as_object_mut() {
        object.remove("data");
    }
    (result, data)
}

async fn run_library(id: &str) -> (Rig, Result<Fetched<Vec<JsValue>>, AdapterError>, JsValue) {
    let case = golden(id);
    assert_eq!(
        case.get("fn").and_then(JsValue::as_str),
        Some("getLibraryOrders")
    );
    let delta = deltas().contains_key(id);
    let rig = if delta {
        Rig::adapter_case_ts_only(id, &ids_after_redirect(id))
    } else {
        Rig::adapter_case(id)
    };
    let input = case.get("input").expect("input");
    if let Some(entry) = entry_of(input.get("primedLibraryAction")) {
        rig.ctx.action_ids.set(ServerAction::Library, Some(entry));
    }
    let cookie = live_cookie(
        input
            .get("cookie")
            .and_then(JsValue::as_str)
            .expect("cookie"),
    );
    let got = get_library_orders(&rig.ctx, &cookie).await;
    (rig, got, case)
}

#[tokio::test(start_paused = true)]
async fn every_library_golden_replays_through_the_two_seams() {
    let ids = golden_ids("library-");
    assert_eq!(ids.len(), 33, "the library goldens");
    let deltas = deltas();
    for id in &ids {
        let (rig, got, case) = run_library(id).await;
        if deltas.contains_key(id) {
            // A page script cannot read a manual redirect's Location: the Rust answer is session
            // expired where the TypeScript told the auth host from another one.
            assert!(
                matches!(got, Ok(Fetched::SessionExpired)),
                "case {id}: a redirect elsewhere is session expired here"
            );
            assert_ne!(golden_view(id).0["status"], "session_expired", "case {id}");
        } else {
            let (view, data) = library_view(&got);
            let (golden_result, golden_data) = golden_view(id);
            assert_eq!(view, golden_result, "case {id}: result");
            assert_eq!(data, golden_data, "case {id}: data");
            // The cache ends as the TypeScript's did.
            let want = entry_of(case.get("actionIds").and_then(|a| a.get("library")));
            assert_eq!(
                rig.ctx.action_ids.get(ServerAction::Library),
                want,
                "case {id}: cache"
            );
        }
        rig.assert_finished(id);
        for request in rig.http_requests() {
            assert_wire_get(&request);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn the_delta_file_names_exactly_the_post_cases_whose_redirect_the_page_cannot_read() {
    let deltas = deltas();
    assert!(!deltas.is_empty());
    let mut keys: Vec<String> = deltas.keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, expected_delta_cases());
    for (case, reason) in &deltas {
        assert!(
            fixtures()
                .join(format!("golden/adapter/{case}.json"))
                .exists(),
            "{case}"
        );
        assert!(reason.contains("humble-library-cloudflare-403"), "{case}");
    }
}

#[test]
fn every_item_golden_maps_to_the_same_order_detail_in_the_same_key_order() {
    let rig = Rig::bare();
    let ids = golden_ids("item-");
    assert_eq!(ids.len(), 23, "the item goldens");
    for id in ids {
        let case = golden(&id);
        let input = case.get("input").expect("input");
        let want = match case.get("output") {
            Some(JsValue::Null) | None => None,
            Some(output) => Some(to_json(output)),
        };
        let got = item_to_order_detail(&rig.ctx, input).map(|o| to_json(&o));
        assert_eq!(got, want, "case {id}");
    }
}

// ---- the webview's own replies --------------------------------------------------------------

/// A transport that answers every post with one scripted reply.
struct Scripted {
    reply: Mutex<Option<ActionReply>>,
    opens: Mutex<usize>,
    closes: Mutex<usize>,
}

impl Scripted {
    fn answering(body: &str) -> Arc<Scripted> {
        Scripted::replying(200, "text/x-component", body)
    }

    fn replying(status: u16, content_type: &str, body: &str) -> Arc<Scripted> {
        Arc::new(Scripted {
            reply: Mutex::new(Some(ActionReply {
                status,
                body: body.to_string(),
                content_type: Some(content_type.to_string()),
                redirected: false,
                kind: ActionReplyKind::Basic,
            })),
            opens: Mutex::new(0),
            closes: Mutex::new(0),
        })
    }
}

impl HumbleActionTransport for Scripted {
    fn open(&self, _page_url: String) -> ActionFuture<'_, ActionOpened> {
        *self.opens.lock().unwrap() += 1;
        Box::pin(async {
            Ok(ActionOpened {
                session_id: "scripted".to_string(),
            })
        })
    }
    fn post(&self, _post: ActionPost) -> ActionFuture<'_, ActionReply> {
        let reply = self.reply.lock().unwrap().take();
        Box::pin(async move { reply.ok_or(ActionError::FetchFailed) })
    }
    fn close(&self, _session_id: &str) -> bool {
        *self.closes.lock().unwrap() += 1;
        true
    }
}

/// What a real WKWebView received for an anonymous library post from a page that stayed on the www
/// origin (debug `humble-library-cloudflare-403`, Evidence 06:42): status 200, `text/x-component`, a
/// flight reply whose result row carries `"success":false,"error":"not_authenticated"`.
const NOT_AUTHENTICATED_REPLY: &str = "0:{\"a\":\"$@1\",\"q\":\"\",\"i\":false,\"b\":\"LdSvyxdf81Zauy5e4Jt8u\"}\n1:{\"results\":[],\"bundlesCount\":0,\"pagination\":{\"page\":1,\"totalPages\":1,\"totalDocs\":0},\"requestId\":\"1\",\"success\":false,\"error\":\"not_authenticated\",\"retryable\":false}\n";

async fn page_one_over(transport: Arc<Scripted>) -> (PageOutcome, Arc<Scripted>) {
    let rig = Rig::bare();
    let ctx = rig.ctx.with_action(transport.clone());
    let guard = ActionSessionGuard::open(
        ctx.action.clone(),
        "https://www.humblebundle.com/home/library".to_string(),
    )
    .await
    .ok()
    .expect("open");
    let outcome = library_page(&ctx, &guard, &"a".repeat(42), 1, 1)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    drop(guard);
    (outcome, transport)
}

#[tokio::test]
async fn a_not_authenticated_reply_is_session_expired_and_never_a_page() {
    let (outcome, transport) = page_one_over(Scripted::answering(NOT_AUTHENTICATED_REPLY)).await;
    assert!(matches!(outcome, PageOutcome::SessionExpired));
    assert_eq!(*transport.opens.lock().unwrap(), 1);
    assert_eq!(*transport.closes.lock().unwrap(), 1);
}

#[tokio::test]
async fn a_failed_row_with_any_other_error_is_a_schema_error_and_never_a_page() {
    let other = NOT_AUTHENTICATED_REPLY.replace("not_authenticated", "something_else");
    let (outcome, _) = page_one_over(Scripted::answering(&other)).await;
    assert!(matches!(outcome, PageOutcome::SchemaError(_)));
    // And a failed row with no error at all is never an empty library either.
    let bare = NOT_AUTHENTICATED_REPLY.replace(",\"error\":\"not_authenticated\"", "");
    let (outcome, _) = page_one_over(Scripted::answering(&bare)).await;
    assert!(matches!(outcome, PageOutcome::SchemaError(_)));
}

#[tokio::test(start_paused = true)]
async fn an_open_that_lands_on_the_auth_host_is_session_expired_with_no_post() {
    let rig = Rig::over(
        Replay::from_recorded(
            &fixtures().join("recorded/adapter/library-cached-action-id-skips-discovery"),
        )
        .expect("loads"),
        ActionReplay::none(),
    );
    rig.ctx.action_ids.set(
        ServerAction::Library,
        Some(ActionIdEntry {
            id: "a".repeat(42),
            chunk: "/_next/static/chunks/bbb.js".to_string(),
        }),
    );
    rig.action.script_open(ActionError::Redirected {
        host: "auth.humblebundle.com".to_string(),
    });
    let got = get_library_orders(&rig.ctx, &live_cookie("ory_session_fake=REDACTED")).await;
    assert!(matches!(got, Ok(Fetched::SessionExpired)));
    assert_eq!((rig.action.opens(), rig.action.closes()), (0, 0));
    assert!(rig.http_requests().is_empty());
}

// ---- the real capture ------------------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn the_chunk_scan_finds_filter_user_library_in_the_real_chunks() {
    let dir = fixtures().join("recorded/real/sync");
    let rig = Rig::over(
        Replay::from_recorded(&dir).expect("the capture loads"),
        ActionReplay::none(),
    );
    let exchanges: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("exchanges.json")).expect("exchanges.json"),
    )
    .expect("JSON");
    let cookie = exchanges[1]["request"]["headers"]
        .as_array()
        .expect("headers")
        .iter()
        .find(|h| {
            h[0].as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case("cookie"))
        })
        .and_then(|h| h[1].as_str())
        .expect("a cookie header")
        .to_string();
    // The capture's first exchange is the session-status request; the scan starts at the second.
    let status = session_status_of(&rig.ctx, &live_cookie(&cookie))
        .await
        .expect("status");
    assert_eq!(status, SessionStatus::Authenticated);
    let found = discover_action_id(
        &rig.ctx,
        &live_cookie(&cookie),
        "/home/library",
        ServerAction::Library,
        None,
    )
    .await
    .expect("the scan runs");
    let Discovery::Found(entry) = found else {
        panic!("the real chunks name filterUserLibrary");
    };
    assert_eq!(entry.id.len(), 42);
    assert!(entry.chunk.starts_with("/_next/static/"));
    // 36 GETs: the status, the page, and the 34 chunks the scan fetched before the hit.
    assert_eq!(rig.http_requests().len(), 36);
    for request in rig.http_requests() {
        assert_wire_get(&request);
    }
    rig.replay
        .finish()
        .expect("every recorded GET was requested");
}

/// The HAR the operator's browser recorded: four library posts (pages 1, 1 again, 2, 3 of 10). Against a
/// browser capture the pinned fields are the path and query, accept, next-action and the `_1_*` parts;
/// the router-state tree, part `0` and any header only the browser sent are reported, not failed.
#[tokio::test(start_paused = true)]
async fn the_hars_library_posts_replay_and_parse_to_the_recorded_pagination() {
    let (_gets, action) = split_recorded(&fixtures().join("recorded/real/har")).expect("loads");
    let action = action.browser_capture();
    let rig = Rig::over(
        Replay::from_recorded(&fixtures().join("recorded/real/har"))
            .expect("loads")
            .without_header_pins(),
        action,
    );
    let exchanges: Value = serde_json::from_str(
        &std::fs::read_to_string(fixtures().join("recorded/real/har/exchanges.json"))
            .expect("read"),
    )
    .expect("JSON");
    let action_id = exchanges[0]["request"]["headers"]
        .as_array()
        .expect("headers")
        .iter()
        .find(|h| h[0].as_str() == Some("next-action"))
        .and_then(|h| h[1].as_str())
        .expect("the HAR's action id")
        .to_string();
    let guard = ActionSessionGuard::open(
        rig.ctx.action.clone(),
        "https://www.humblebundle.com/home/library".to_string(),
    )
    .await
    .ok()
    .expect("open");
    let mut counts = Vec::new();
    for (index, page) in [1u32, 1, 2, 3].into_iter().enumerate() {
        let request_id = index as u32 + 1;
        let outcome = library_page(&rig.ctx, &guard, &action_id, page, request_id)
            .await
            .unwrap_or_else(|e| panic!("page {page}: {e}"));
        let PageOutcome::Ok(parsed) = outcome else {
            panic!("page {page} is a page");
        };
        assert_eq!(parsed.total_pages, 10.0);
        assert_eq!(parsed.total_docs, Some(47.0));
        assert_eq!(parsed.page, Some(f64::from(page)));
        counts.push(parsed.results.len());
    }
    assert_eq!(counts, [5, 5, 5, 5]);
    drop(guard);
    assert_eq!((rig.action.opens(), rig.action.closes()), (1, 1));
    rig.action
        .finish()
        .expect("every recorded post was made and matched");
    // What only the browser controls is listed, never a value.
    for report in rig.action.reports() {
        assert!(!report.contains(LIVE_COOKIE_SECRET), "{report}");
    }
    rig.http_requests();
}

/// 98.5-25 (gap `test: 50`, evidence class S: every live sync answered page 1 with 200 and page 2 with a
/// 93-byte 500). The page requests this app builds are compared with the browser's recorded posts, field
/// by field: the address and referrer, the three caller headers, the request id and every multipart
/// part. EQUAL EXCEPT FOR part `0` of the recorded pages 2 on (98.5-31, `98.5-HUMBLE-EVIDENCE-2.md`,
/// class `state`, variant `initial-state`): the browser of 2026-12-07 posted the previous page's result
/// row there, and live, in 2026-12, Humble answers that echo with a 500 and the client's initial state
/// with a 200. Every page this app posts carries the initial state in part `0`; the recorded part `0`
/// of a later page is checked to be the previous state the evidence says is rejected, so the difference
/// stays the one the evidence names.
#[test]
fn the_page_requests_equal_the_hars_recorded_posts_except_for_the_previous_state() {
    use gamelib_humble::adapter::library_action::library_post;

    let har = fixtures().join("recorded/real/har");
    let exchanges: Value =
        serde_json::from_str(&std::fs::read_to_string(har.join("exchanges.json")).expect("read"))
            .expect("JSON");
    let header = |request: &Value, name: &str| -> String {
        request["headers"]
            .as_array()
            .expect("headers")
            .iter()
            .find(|h| h[0].as_str() == Some(name))
            .and_then(|h| h[1].as_str())
            .unwrap_or_else(|| panic!("the recording has {name}"))
            .to_string()
    };
    let initial_root = library_part_zero();
    // (exchange, page, request id): the HAR's pages 1, 1 again, 2.
    let cases = [(0usize, 1u32, 1u32), (1, 1, 2), (2, 2, 3)];
    for (index, page, request_id) in cases {
        let recorded = &exchanges[index]["request"];
        let action_id = header(recorded, "next-action");
        let post = library_post("session", &action_id, page, request_id);

        let target = recorded["target"].as_str().expect("target");
        assert_eq!(post.path, target, "exchange {index}: the address");
        assert_eq!(
            post.referrer.as_deref(),
            Some(header(recorded, "referer").trim_start_matches("https://www.humblebundle.com")),
            "exchange {index}: the referrer"
        );
        for name in ["accept", "next-action", "next-router-state-tree"] {
            let ours = post
                .headers
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.clone());
            assert_eq!(
                ours,
                Some(header(recorded, name)),
                "exchange {index}: {name}"
            );
        }
        let gamelib_humble::action::ActionBody::Multipart(parts) = &post.body else {
            panic!("a multipart body");
        };
        let rec_parts = recorded["multipart"].as_array().expect("multipart");
        assert_eq!(parts.len(), rec_parts.len(), "exchange {index}: part count");
        for (i, (name, value)) in parts.iter().enumerate() {
            assert_eq!(
                Some(name.as_str()),
                rec_parts[i]["name"].as_str(),
                "exchange {index} part {i}"
            );
            let recorded_value = rec_parts[i]["value"].as_str().expect("a value");
            if name == "0" {
                // The one named difference: ours is the initial state on every page.
                assert_eq!(value, &initial_root, "exchange {index}: part 0 is initial");
                if index == 0 {
                    assert_eq!(recorded_value, initial_root, "exchange 0 posted it too");
                } else {
                    assert_ne!(
                        recorded_value, initial_root,
                        "exchange {index}: the browser echoed the previous state"
                    );
                }
            } else {
                assert_eq!(value, recorded_value, "exchange {index} part {i} ({name})");
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------
// Task 3: the redeem action, and the adapter's error and log hygiene
// ------------------------------------------------------------------------------------------------

use gamelib_humble::adapter::redeem::{redeem_entitlement, RedeemResult};

fn redeem_view(got: &Result<RedeemResult, AdapterError>) -> Value {
    match got {
        Ok(RedeemResult::Ok { key }) => json!({"status": "ok", "key": key}),
        Ok(RedeemResult::RejectedByServer) => json!({"status": "rejected_by_server"}),
        Ok(RedeemResult::SessionExpired) => json!({"status": "session_expired"}),
        Ok(RedeemResult::AccessDenied) => json!({"status": "access_denied"}),
        Ok(RedeemResult::SchemaError(Some(raw))) => {
            json!({"status": "schema_error", "raw": raw})
        }
        Ok(RedeemResult::SchemaError(None)) => json!({"status": "schema_error"}),
        Err(e) => json!({"threw": e.to_string()}),
    }
}

/// A reveal golden's `result` in the same shape (`data.key` folded in).
fn redeem_golden_view(id: &str) -> Value {
    let mut result =
        serde_json::from_str::<Value>(&golden_text(id)).expect("JSON")["result"].clone();
    if let Some(object) = result.as_object_mut() {
        if let Some(data) = object.remove("data") {
            object.insert("key".to_string(), data["key"].clone());
        }
    }
    result
}

/// The input's `keyindex` as the text the post carries (a number is posted as a string).
fn keyindex_text(input: &JsValue) -> String {
    match input.get("keyindex") {
        Some(JsValue::String(text)) => text.clone(),
        Some(JsValue::Number(n)) => gamelib_humble::js_value::js_number_to_string(*n),
        other => panic!("a keyindex is a string or a number, not {other:?}"),
    }
}

async fn run_reveal(id: &str) -> (Rig, Result<RedeemResult, AdapterError>, JsValue) {
    let case = golden(id);
    assert_eq!(case.get("fn").and_then(JsValue::as_str), Some("revealKey"));
    let rig = if deltas().contains_key(id) {
        Rig::adapter_case_ts_only(id, &ids_after_redirect(id))
    } else {
        Rig::adapter_case(id)
    };
    let input = case.get("input").expect("input");
    // The oracle primes the redeem slot with `b` x 42 and the first chunk path (a flag in the golden).
    if input.get("primedRedeemAction") == Some(&JsValue::Bool(true)) {
        rig.ctx.action_ids.set(
            ServerAction::Redeem,
            Some(ActionIdEntry {
                id: "b".repeat(42),
                chunk: "/_next/static/chunks/aaa.js".to_string(),
            }),
        );
    }
    let text = |key: &str| {
        input
            .get(key)
            .and_then(JsValue::as_str)
            .unwrap_or_else(|| panic!("input.{key}"))
            .to_string()
    };
    let got = redeem_entitlement(
        &rig.ctx,
        &live_cookie(&text("cookie")),
        &text("gamekey"),
        &text("machineName"),
        &keyindex_text(input),
    )
    .await;
    (rig, got, case)
}

#[tokio::test(start_paused = true)]
async fn every_reveal_golden_replays_through_the_two_seams() {
    let ids = golden_ids("reveal-");
    assert_eq!(ids.len(), 25, "the reveal goldens");
    let deltas = deltas();
    for id in &ids {
        let (rig, got, case) = run_reveal(id).await;
        if deltas.contains_key(id) {
            assert!(
                matches!(got, Ok(RedeemResult::SessionExpired)),
                "case {id}: a redirect elsewhere is session expired here"
            );
        } else {
            assert_eq!(redeem_view(&got), redeem_golden_view(id), "case {id}");
            let want = entry_of(case.get("actionIds").and_then(|a| a.get("redeem")));
            assert_eq!(
                rig.ctx.action_ids.get(ServerAction::Redeem),
                want,
                "case {id}: cache"
            );
        }
        rig.assert_finished(id);
        for request in rig.http_requests() {
            assert_wire_get(&request);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn the_reveal_session_is_opened_on_the_keys_own_page_after_the_discovery() {
    let (rig, got, _) = run_reveal("reveal-gamekey-is-percent-encoded-in-the-path").await;
    assert!(matches!(got, Ok(RedeemResult::Ok { .. })));
    let opened = rig.action.opened_urls();
    assert_eq!(opened.len(), 1);
    assert!(
        opened[0].starts_with("https://www.humblebundle.com/home/library/"),
        "{opened:?}"
    );
    assert!(
        opened[0].contains('%'),
        "the gamekey is percent-encoded: {opened:?}"
    );
    // The discovery GETs come first: every recorded GET precedes the post in the global order.
    assert!(!rig.http_requests().is_empty());
}

/// A Cloudflare block page is told by its own markers (never by the word "blocked", never by the
/// requester's address); the status and the byte count are all the log carries. The golden's 403 body
/// is a short challenge stub with no marker, so it classifies as not an edge block; a body with the
/// real page's markers is served by a scripted transport.
#[tokio::test(start_paused = true)]
async fn a_cloudflare_style_403_is_access_denied_and_logged_as_an_edge_block_by_its_markers() {
    // The recorded 403s: access denied, one diagnostic line each, no edge-block claim without markers.
    for id in ["reveal-403-cloudflare-style-html", "reveal-403-json"] {
        let (rig, got, _) = run_reveal(id).await;
        assert!(matches!(got, Ok(RedeemResult::AccessDenied)), "{id}");
        let lines = rig.log.0.lock().unwrap().clone();
        let denied: Vec<&String> = lines
            .iter()
            .filter(|l| l.contains("HTTP failure diagnostic"))
            .collect();
        assert_eq!(denied.len(), 1, "{id}: {lines:?}");
        assert!(denied[0].contains("status=403"), "{}", denied[0]);
        assert!(denied[0].contains("edgeBlock=false"), "{}", denied[0]);
        assert!(denied[0].contains("bodyBytes="), "{}", denied[0]);
        rig.assert_finished(id);
    }
    // A body with the block page's markers: an edge block, the same access denied, nothing retried.
    let page = "<html><body><div class=\"cf-error-details\"><h1>Sorry, you have been blocked</h1>\
                <p>Cloudflare Ray ID: 0123456789abcdef</p><p>Your IP: 203.0.113.9</p></div></body></html>";
    let transport = Scripted::replying(403, "text/html; charset=UTF-8", page);
    let rig = Rig::bare();
    let ctx = rig.ctx.with_action(transport.clone());
    ctx.action_ids.set(
        ServerAction::Redeem,
        Some(ActionIdEntry {
            id: "b".repeat(42),
            chunk: "/_next/static/chunks/aaa.js".to_string(),
        }),
    );
    let got = redeem_entitlement(
        &ctx,
        &live_cookie("ory_session_fake=REDACTED"),
        "gk",
        "m",
        "steam",
    )
    .await;
    assert!(matches!(got, Ok(RedeemResult::AccessDenied)));
    let lines = rig.log.0.lock().unwrap().clone();
    let denied: Vec<&String> = lines
        .iter()
        .filter(|l| l.contains("HTTP failure diagnostic"))
        .collect();
    assert_eq!(denied.len(), 1, "{lines:?}");
    assert!(
        denied[0].contains("status=403") && denied[0].contains("edgeBlock=true"),
        "{}",
        denied[0]
    );
    assert!(
        denied[0].contains(&format!("bodyBytes={}", page.len())),
        "{}",
        denied[0]
    );
    for banned in [
        "203.0.113.9",
        "0123456789abcdef",
        "cf-error-details",
        "blocked",
    ] {
        assert!(
            !lines.iter().any(|l| l.contains(banned)),
            "a log line carries `{banned}`"
        );
    }
    assert_eq!(
        (
            *transport.opens.lock().unwrap(),
            *transport.closes.lock().unwrap()
        ),
        (1, 1)
    );
}

/// The order page the browser loaded (`har/`) replays on the unpinned `Http`; the HAR holds the page and
/// none of the chunks it names, so the discovery cannot reach `redeemEntitlementAction` here (the live
/// check owed to 94-29/94-32 finds it).
#[tokio::test(start_paused = true)]
async fn the_hars_order_page_is_served_and_names_no_chunk_the_har_holds() {
    let dir = fixtures().join("recorded/real/har");
    let rig = Rig::over(
        Replay::from_recorded(&dir)
            .expect("loads")
            .without_header_pins(),
        ActionReplay::none(),
    );
    let found = discover_action_id(
        &rig.ctx,
        &live_cookie("ory_session_fake=REDACTED"),
        "/home/library/REDACTED",
        ServerAction::Redeem,
        None,
    )
    .await;
    assert!(
        !matches!(found, Ok(Discovery::Found(_))),
        "the HAR holds no chunk that names the redeem action"
    );
    let seen = rig.http_requests();
    assert_eq!(seen[0].target, "/home/library/REDACTED");
    assert!(
        seen.len() >= 2,
        "the page was served and its first chunk asked for"
    );
}

// ---- hygiene ---------------------------------------------------------------------------------

/// Every `ActionError` variant, as the fixed word and as the adapter error built from it: no URL, query,
/// path, header, cookie, token, gamekey or key value, and no way to print a value that is not there.
#[test]
fn every_action_error_renders_as_a_fixed_word_without_a_url_or_a_value() {
    let all = [
        ActionError::Redirected {
            host: "auth.humblebundle.com".to_string(),
        },
        ActionError::PageTimeout,
        ActionError::OriginMismatch,
        ActionError::Busy,
        ActionError::NoSession,
        ActionError::Timeout,
        ActionError::FetchFailed,
        ActionError::TooLarge,
        ActionError::Closed,
        ActionError::Shutdown,
        ActionError::Unavailable,
        ActionError::Refused("an-allowlist-word"),
    ];
    for error in &all {
        let word = gamelib_humble::adapter::action_error_word(error);
        let rendered = [
            word.to_string(),
            AdapterError::Action(word).to_string(),
            format!("{:?}", AdapterError::Action(word)),
        ];
        for text in rendered {
            for banned in [
                "http",
                "humble",
                "/",
                "?",
                "=",
                "cookie",
                "ory_",
                "REDACTED",
                "allowlist",
            ] {
                assert!(!text.contains(banned), "`{text}` carries `{banned}`");
            }
        }
    }
}

/// Over every adapter case: no log line, error text or replay record carries the cookie, a gamekey, a
/// machine name, a key value, a query, a path or a header name.
#[tokio::test(start_paused = true)]
async fn no_log_line_or_error_of_any_case_carries_a_value() {
    let mut cases: Vec<(String, bool)> = golden_ids("library-")
        .into_iter()
        .map(|i| (i, false))
        .collect();
    cases.extend(golden_ids("reveal-").into_iter().map(|i| (i, true)));
    for (id, reveal) in cases {
        let (rig, error_text, secrets) = if reveal {
            let (rig, got, case) = run_reveal(&id).await;
            let text = got.err().map(|e| e.to_string());
            let input = case.get("input").expect("input");
            let secrets = vec![
                input
                    .get("gamekey")
                    .and_then(JsValue::as_str)
                    .unwrap_or("")
                    .to_string(),
                input
                    .get("machineName")
                    .and_then(JsValue::as_str)
                    .unwrap_or("")
                    .to_string(),
            ];
            (rig, text, secrets)
        } else {
            let (rig, got, _) = run_library(&id).await;
            (rig, got.err().map(|e| e.to_string()), Vec::new())
        };
        let mut texts: Vec<String> = rig.log.0.lock().unwrap().clone();
        texts.extend(error_text);
        texts.extend(rig.action.reports());
        for text in &texts {
            for banned in [
                LIVE_COOKIE_SECRET,
                "ory_session",
                "REDACTED",
                "fake-gamekey",
                "next-action",
                "csrf",
                "CSRF",
                "/home/",
                "?page",
                "humblebundle.com",
                "keyFormatted",
            ] {
                assert!(
                    !text.contains(banned),
                    "case {id}: `{text}` carries `{banned}`"
                );
            }
            for secret in secrets.iter().filter(|s| !s.is_empty()) {
                assert!(
                    !text.contains(secret.as_str()),
                    "case {id}: `{text}` carries an input value"
                );
            }
        }
    }
}

#[test]
fn the_three_families_of_goldens_are_the_whole_manifest() {
    let manifest: Value = serde_json::from_str(
        &std::fs::read_to_string(fixtures().join("golden/adapter/MANIFEST.json"))
            .expect("MANIFEST"),
    )
    .expect("JSON");
    let total = golden_ids("item-").len()
        + golden_ids("session-status-").len()
        + golden_ids("library-").len()
        + golden_ids("reveal-").len();
    assert_eq!(total as u64, manifest["count"].as_u64().expect("count"));
}

// ---- 98.5-31: pages after the first post the initial state (HUMBLE-EVIDENCE-2, class `state`) ----

/// 98.5-31, from `98.5-HUMBLE-EVIDENCE-2.md` (class `state`, variant `initial-state`): on the live site
/// page 1 answered 200, page 2 answered a 93-byte 500 to page 1's result row posted back as the previous
/// state, and 200 to the client's initial state, as did page 3. This Humble does the same, with made-up
/// values: a page from 2 on answers 500 to any part `0` that is not the initial state. The whole run
/// must complete, post the initial state on every page, and keep the request ids counting up.
#[tokio::test(start_paused = true)]
async fn pages_after_the_first_post_the_initial_state_and_the_run_completes() {
    struct InitialOnly {
        posts: Mutex<Vec<(u32, String, String)>>,
    }
    impl HumbleActionTransport for InitialOnly {
        fn open(&self, _page_url: String) -> ActionFuture<'_, ActionOpened> {
            Box::pin(async {
                Ok(ActionOpened {
                    session_id: "initial-only".to_string(),
                })
            })
        }
        fn post(&self, post: ActionPost) -> ActionFuture<'_, ActionReply> {
            let gamelib_humble::action::ActionBody::Multipart(parts) = &post.body else {
                panic!("a multipart post");
            };
            let part = |name: &str| {
                parts
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default()
            };
            let page: u32 = part("_1_page").parse().expect("a page number");
            let root = part("0");
            self.posts
                .lock()
                .unwrap()
                .push((page, part("_1_requestId"), root.clone()));
            let accepted = page == 1 || root == library_part_zero();
            Box::pin(async move {
                if !accepted {
                    return Ok(ActionReply {
                        status: 500,
                        body: "x".repeat(93),
                        content_type: Some("text/x-component".to_string()),
                        redirected: false,
                        kind: ActionReplyKind::Basic,
                    });
                }
                let first = (page - 1) * 5;
                let count = if page == 3 { 2 } else { 5 };
                let items: Vec<String> = (first..first + count)
                    .map(|n| format!("{{\"id\":\"made-up-{n}\",\"note\":\"$undefined\"}}"))
                    .collect();
                Ok(ActionReply {
                    status: 200,
                    body: format!(
                        "1:{{\"results\":[{}],\"pagination\":{{\"page\":{page},\"totalPages\":3,\"totalDocs\":12}},\"success\":true,\"requestId\":\"{page}\"}}\n",
                        items.join(",")
                    ),
                    content_type: Some("text/x-component".to_string()),
                    redirected: false,
                    kind: ActionReplyKind::Basic,
                })
            })
        }
        fn close(&self, _session_id: &str) -> bool {
            true
        }
    }
    let transport = Arc::new(InitialOnly {
        posts: Mutex::new(Vec::new()),
    });
    let rig = Rig::bare();
    let ctx = rig.ctx.with_action(transport.clone());
    ctx.action_ids.set(
        ServerAction::Library,
        Some(ActionIdEntry {
            id: "a".repeat(42),
            chunk: "/_next/static/chunks/bbb.js".to_string(),
        }),
    );
    let got = get_library_orders(&ctx, "cookie").await;
    assert!(
        matches!(got, Ok(Fetched::Ok(_))),
        "the run completes, got {:?}",
        got.as_ref().err()
    );
    let posts = transport.posts.lock().unwrap().clone();
    let initial_root = library_part_zero();
    assert_eq!(
        posts.iter().map(|(p, _, _)| *p).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(
        posts
            .iter()
            .map(|(_, id, _)| id.as_str())
            .collect::<Vec<_>>(),
        ["1", "2", "3"],
        "the request ids keep counting up"
    );
    for (page, _, root) in &posts {
        assert_eq!(root, &initial_root, "page {page} posts the initial state");
    }
    let lines = rig.log.0.lock().unwrap().clone();
    assert!(
        lines.iter().any(|l| l.contains("pagesFetched=3")),
        "{lines:?}"
    );
}

// ---- 98.5-31: a failed later page ends the refresh with no partial library ----

/// 98.5-31: a page after the first that still answers 500 ends the refresh as it did, with the server
/// error and nothing committed (page 1's items are not returned as a library).
#[tokio::test(start_paused = true)]
async fn a_later_page_that_still_answers_500_fails_the_run_and_returns_no_partial_library() {
    struct Twice {
        posts: Mutex<usize>,
    }
    impl HumbleActionTransport for Twice {
        fn open(&self, _page_url: String) -> ActionFuture<'_, ActionOpened> {
            Box::pin(async {
                Ok(ActionOpened {
                    session_id: "twice".to_string(),
                })
            })
        }
        fn post(&self, _post: ActionPost) -> ActionFuture<'_, ActionReply> {
            let n = {
                let mut posts = self.posts.lock().unwrap();
                *posts += 1;
                *posts
            };
            Box::pin(async move {
                let (status, body) = if n == 1 {
                    (
                        200,
                        "1:{\"results\":[{\"id\":\"one\"}],\"pagination\":{\"page\":1,\"totalPages\":3,\"totalDocs\":12},\"success\":true,\"requestId\":\"1\"}\n".to_string(),
                    )
                } else {
                    (500, "x".repeat(93))
                };
                Ok(ActionReply {
                    status,
                    body,
                    content_type: Some("text/x-component".to_string()),
                    redirected: false,
                    kind: ActionReplyKind::Basic,
                })
            })
        }
        fn close(&self, _session_id: &str) -> bool {
            true
        }
    }
    let transport = Arc::new(Twice {
        posts: Mutex::new(0),
    });
    let rig = Rig::bare();
    let ctx = rig.ctx.with_action(transport.clone());
    ctx.action_ids.set(
        ServerAction::Library,
        Some(ActionIdEntry {
            id: "a".repeat(42),
            chunk: "/_next/static/chunks/bbb.js".to_string(),
        }),
    );
    let got = get_library_orders(&ctx, "cookie").await;
    assert!(matches!(
        got,
        Err(AdapterError::Server {
            call: ServerCall::LibraryAction,
            status: 500
        })
    ));
    assert_eq!(*transport.posts.lock().unwrap(), 2);
}

// ---- 98.5-39: a hung library page is asked for once more in a fresh session (G-98.5-18) ----

/// The recorded three page run, with its primed action id and cookie, as `run_library` sets them up.
fn three_page_rig() -> (Rig, String) {
    let id = "library-three-pages-threads-prev-state-and-request-id";
    let case = golden(id);
    let rig = Rig::adapter_case(id);
    let input = case.get("input").expect("input");
    if let Some(entry) = entry_of(input.get("primedLibraryAction")) {
        rig.ctx.action_ids.set(ServerAction::Library, Some(entry));
    }
    let cookie = live_cookie(
        input
            .get("cookie")
            .and_then(JsValue::as_str)
            .expect("cookie"),
    );
    (rig, cookie)
}

/// One page that never answers, then answers on the second try: the refresh ends with every page, two
/// sessions were opened and both closed, and only that page was posted twice.
#[tokio::test(start_paused = true)]
async fn a_hung_page_answered_on_the_second_try_completes_the_refresh() {
    let (rig, cookie) = three_page_rig();
    rig.action.script_hang(2, 1);
    let got = get_library_orders(&rig.ctx, &cookie).await;
    let (view, data) = library_view(&got);
    let id = "library-three-pages-threads-prev-state-and-request-id";
    let (golden_result, golden_data) = golden_view(id);
    assert_eq!(view, golden_result, "the full library comes back");
    assert_eq!(data, golden_data);
    assert_eq!(rig.action.opens(), 2, "a fresh session was opened");
    assert_eq!(rig.action.closes(), 2, "and both were closed");
    assert_eq!(rig.action.posts_of_page(1), 1);
    assert_eq!(rig.action.posts_of_page(2), 2, "the hung page twice");
    assert_eq!(rig.action.posts_of_page(3), 1);
    let lines = rig.log.0.lock().unwrap().clone();
    assert!(
        lines.iter().any(|l| l.contains(
            "Humble library: page 2 got no answer after 8 s, asking again in a fresh page"
        )),
        "{lines:?}"
    );
    rig.assert_finished(id);
}

/// A page that never answers twice fails the run with the timeout class the caller shows as the network
/// banner, at most 20 seconds after that page was first asked for, with nothing partial returned.
#[tokio::test(start_paused = true)]
async fn a_page_that_hangs_twice_fails_the_run_within_twenty_seconds_and_returns_nothing() {
    let (rig, cookie) = three_page_rig();
    rig.action.script_hang(1, 2);
    let started = tokio::time::Instant::now();
    let got = get_library_orders(&rig.ctx, &cookie).await;
    let elapsed = started.elapsed();
    assert_eq!(got.as_ref().err(), Some(&AdapterError::Action("timeout")));
    assert!(
        elapsed <= Duration::from_secs(20),
        "gave up after {elapsed:?}"
    );
    assert!(elapsed >= Duration::from_secs(8), "waited {elapsed:?}");
    assert_eq!(rig.action.posts_of_page(1), 2);
    assert_eq!(rig.action.posts_of_page(2), 0, "no page after the hang");
    assert_eq!(
        rig.action.opens(),
        rig.action.closes(),
        "opens equal closes"
    );
    assert_eq!(rig.action.opens(), 2);
    let lines = rig.log.0.lock().unwrap().clone();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("Humble library: page 1 failed: action failed: timeout")),
        "{lines:?}"
    );
}

/// A second page that hangs later in the run is retried too; a third hung page in one run is not.
#[tokio::test(start_paused = true)]
async fn two_hung_pages_in_one_run_are_retried_and_a_third_is_not() {
    let (rig, cookie) = three_page_rig();
    rig.action.script_hang(1, 1);
    rig.action.script_hang(2, 1);
    let got = get_library_orders(&rig.ctx, &cookie).await;
    assert!(matches!(got, Ok(Fetched::Ok(_))), "two hangs recover");
    assert_eq!(rig.action.opens(), 3);
    assert_eq!(rig.action.opens(), rig.action.closes());
    assert_eq!(rig.action.posts_of_page(1), 2);
    assert_eq!(rig.action.posts_of_page(2), 2);
    assert_eq!(rig.action.posts_of_page(3), 1);

    let (rig, cookie) = three_page_rig();
    rig.action.script_hang(1, 1);
    rig.action.script_hang(2, 1);
    rig.action.script_hang(3, 1);
    let got = get_library_orders(&rig.ctx, &cookie).await;
    assert_eq!(got.as_ref().err(), Some(&AdapterError::Action("timeout")));
    assert_eq!(
        rig.action.posts_of_page(3),
        1,
        "the third hung page is not retried"
    );
    assert_eq!(rig.action.opens(), 3);
    assert_eq!(
        rig.action.opens(),
        rig.action.closes(),
        "opens equal closes"
    );
}

/// A shutdown during the wait for a hung page ends the run as Shutdown at once and closes the session.
#[tokio::test(start_paused = true)]
async fn a_shutdown_during_a_hung_page_ends_the_run_and_closes_the_session() {
    let (rig, cookie) = three_page_rig();
    rig.action.script_hang(1, 2);
    let token = rig.ctx.shutdown.token();
    let canceller = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(1)).await;
        token.cancel();
    });
    let started = tokio::time::Instant::now();
    let got = get_library_orders(&rig.ctx, &cookie).await;
    canceller.await.expect("the canceller runs");
    assert_eq!(got.as_ref().err(), Some(&AdapterError::Shutdown));
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(rig.action.opens(), rig.action.closes());
    assert_eq!(rig.action.opens(), 1, "no second session after shutdown");
}

/// A shutdown during the reopen (the second wait) also ends the run as Shutdown.
#[tokio::test(start_paused = true)]
async fn a_shutdown_during_the_second_wait_ends_the_run_as_shutdown() {
    let (rig, cookie) = three_page_rig();
    rig.action.script_hang(1, 2);
    let token = rig.ctx.shutdown.token();
    let canceller = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(10)).await;
        token.cancel();
    });
    let got = get_library_orders(&rig.ctx, &cookie).await;
    canceller.await.expect("the canceller runs");
    assert_eq!(got.as_ref().err(), Some(&AdapterError::Shutdown));
    assert_eq!(rig.action.opens(), 2);
    assert_eq!(rig.action.opens(), rig.action.closes());
}

/// A page answered with an error that is not a missing answer is not retried: the offline answer and a
/// server error each post once and open one session.
#[tokio::test(start_paused = true)]
async fn an_offline_answer_and_a_server_error_are_not_retried() {
    struct Failing {
        posts: Mutex<usize>,
        opens: Mutex<usize>,
        answer: fn() -> Result<ActionReply, ActionError>,
    }
    impl HumbleActionTransport for Failing {
        fn open(&self, _page_url: String) -> ActionFuture<'_, ActionOpened> {
            *self.opens.lock().unwrap() += 1;
            Box::pin(async {
                Ok(ActionOpened {
                    session_id: "failing".to_string(),
                })
            })
        }
        fn post(&self, _post: ActionPost) -> ActionFuture<'_, ActionReply> {
            *self.posts.lock().unwrap() += 1;
            let answer = self.answer;
            Box::pin(async move { answer() })
        }
        fn close(&self, _session_id: &str) -> bool {
            true
        }
    }
    let answers: [fn() -> Result<ActionReply, ActionError>; 2] = [
        || Err(ActionError::Offline),
        || {
            Ok(ActionReply {
                status: 500,
                body: "x".repeat(93),
                content_type: Some("text/x-component".to_string()),
                redirected: false,
                kind: ActionReplyKind::Basic,
            })
        },
    ];
    for answer in answers {
        let transport = Arc::new(Failing {
            posts: Mutex::new(0),
            opens: Mutex::new(0),
            answer,
        });
        let rig = Rig::bare();
        let ctx = rig.ctx.with_action(transport.clone());
        ctx.action_ids.set(
            ServerAction::Library,
            Some(ActionIdEntry {
                id: "a".repeat(42),
                chunk: "/_next/static/chunks/bbb.js".to_string(),
            }),
        );
        let got = get_library_orders(&ctx, "cookie").await;
        assert!(got.is_err());
        assert_eq!(*transport.posts.lock().unwrap(), 1, "posted once");
        assert_eq!(*transport.opens.lock().unwrap(), 1, "one session");
    }
}
