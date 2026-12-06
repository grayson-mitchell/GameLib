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

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_humble::action::{split_recorded, ActionPost, ActionReplay, ActionSessionGuard};
use gamelib_humble::adapter::action_ids::{ActionIdEntry, ServerAction};
use gamelib_humble::adapter::flight::initial_library_state;
use gamelib_humble::adapter::library_action::{library_page, PageOutcome};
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
        Rig::over(replay, action)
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
    let outcome = library_page(&rig.ctx, &guard, id, 1, &initial_library_state())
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
        &initial_library_state(),
    );
    post.headers.push(("cookie".to_string(), "x".to_string()));
    let outcome = guard.post(post).await;
    assert!(outcome.is_err());
    drop(guard);
    let finished = rig.action.finish().unwrap_err();
    assert!(finished.contains("not one the shell admits"), "{finished}");
}
