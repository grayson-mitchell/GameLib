//! The 92-17 half of the `golden/auth` replay: sign-in (`login--`), its channel guard and the sign-out send (`channel--`)
//! and sign-out (`logout--`), through `gamelib_gog::auth`, over the same rig as 92-15's cases.
//!
//! **The seam.** The recording scripted the login-window seam per case (`cookieSeam(census, cleared)` in the oracle); the
//! scripts are repeated here by case name. [`Window`] answers them and records each call with the label and the domain, and,
//! like every JavaScript `await`, it yields once before it answers, so a sign-out whose first window call is made before its
//! first yield is seen as the TS saw it: every credential step before the first await.
//!
//! **The timeline.** The recorded timeline is projected onto the events a Rust run can show in the same words (a runner
//! call, an `users.gog.com` request, a window call, a `gogSignInChanged` frame for each note the TS made, the point the
//! sign-out's first yield returns to its caller), each sampled with whether `auth.json` was present and the credential cache
//! fresh at that moment. The TS-only events (a store call, `credentials.put`) are not events of the Rust run; their effects
//! are compared as the stores' state.
//!
//! **Not compared, and why.** `signIn.pushed` is what the TS note handlers pushed to the renderer (the TS listener's own
//! effect once 92.1 wires `gogSignInChanged`); `signIn.notes` is compared as the frames Rust sent.

use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::Poll;

use gamelib_core::login_window::{
    CookieRead, LoginCookie, LoginFuture, LoginWindow, LoginWindowError, NavEvent,
    StorageClearReport,
};
use gamelib_engine::sinks::EngineUi;
use gamelib_gog::auth::logout::{logout, LogoutError};

use super::*;

/// The prefixes the sign-in and sign-out cases carry.
pub const PREFIXES: &[&str] = &["login--", "channel--", "logout--"];

pub fn is_sign_in_case(name: &str) -> bool {
    PREFIXES.iter().any(|prefix| name.starts_with(prefix))
}

/// The recorded `Error: <message>` texts a cookie seam call raised, which Rust words as the seam's fixed word.
pub const SEAM_FIXED_WORD: &str = "failed";

// ---------------------------------------------------------------------------------------------------------
// The trace: what happened, in order, and the state it happened in
// ---------------------------------------------------------------------------------------------------------

/// The events of one case, each with `auth.json=present|absent | cache=fresh|empty` sampled when it is noted.
pub struct Trace {
    events: Mutex<Vec<String>>,
    bound: Mutex<Option<GogCtx>>,
}

impl Trace {
    pub fn new() -> Arc<Trace> {
        Arc::new(Trace {
            events: Mutex::new(Vec::new()),
            bound: Mutex::new(None),
        })
    }

    /// The context the state is sampled from. The context holds the UI that holds this trace, so [`Trace::unbind`] ends the
    /// cycle when the case is done.
    pub fn bind(&self, ctx: &GogCtx) {
        *self.bound.lock().unwrap() = Some(ctx.clone());
    }

    pub fn unbind(&self) {
        *self.bound.lock().unwrap() = None;
    }

    pub fn note(&self, what: &str) {
        let state = match self.bound.lock().unwrap().as_ref() {
            Some(ctx) => format!(
                "auth.json={} | cache={}",
                if ctx.paths.auth_json.exists() {
                    "present"
                } else {
                    "absent"
                },
                if credentials::is_fresh(ctx) {
                    "fresh"
                } else {
                    "empty"
                }
            ),
            None => "unbound".to_string(),
        };
        self.events
            .lock()
            .unwrap()
            .push(format!("{what} | {state}"));
    }

    pub fn events(&self) -> Vec<String> {
        self.events.lock().unwrap().clone()
    }
}

// ---------------------------------------------------------------------------------------------------------
// The UI: the frames Rust sent
// ---------------------------------------------------------------------------------------------------------

pub struct SamplingUi {
    trace: Arc<Trace>,
    frames: Mutex<Vec<(String, Vec<Value>)>>,
}

impl SamplingUi {
    pub fn new(trace: Arc<Trace>) -> SamplingUi {
        SamplingUi {
            trace,
            frames: Mutex::new(Vec::new()),
        }
    }

    pub fn frames(&self) -> Vec<(String, Vec<Value>)> {
        self.frames.lock().unwrap().clone()
    }
}

impl EngineUi for SamplingUi {
    fn notify(&self, _title: &str, _body: &str) {}

    fn show_dialog(&self, _title: &str, _body: &str, _kind: &str, _ack_id: &str) -> bool {
        false
    }

    fn raise_main_window(&self) {}

    fn send_shell_frame(&self, channel: &str, args: Vec<Value>) {
        let kind = args
            .first()
            .and_then(|payload| payload["kind"].as_str())
            .unwrap_or("?")
            .to_string();
        self.trace.note(&format!("frame {kind}"));
        self.frames
            .lock()
            .unwrap()
            .push((channel.to_string(), args));
    }
}

// ---------------------------------------------------------------------------------------------------------
// The login window: the oracle's `cookieSeam(census, cleared)`
// ---------------------------------------------------------------------------------------------------------

/// One scripted answer: a count, or the seam rejecting the call. A census count is a jar of that many cookies, all gog.com's
/// (no recording holds another domain's).
#[derive(Debug, Clone, Copy)]
enum Answer {
    Count(u64),
    Fails,
}

/// The census and clear answers of a case, each answered in turn with the last repeating.
pub struct Script {
    census: Vec<Answer>,
    clears: Vec<Answer>,
}

/// The seam script of a case. `Ok(None)` is no window installed (the TS's `seam-missing`, and every case that makes no
/// window call). An unknown sign-out variant is an error naming it.
pub fn script_of(name: &str) -> Result<Option<Script>, String> {
    use Answer::{Count, Fails};
    let script = |census: Vec<Answer>, clears: Vec<Answer>| Ok(Some(Script { census, clears }));
    let parts: Vec<&str> = name.split("--").collect();
    let variant = parts.last().copied().unwrap_or_default();
    match (parts[0], variant) {
        ("login", _) => Ok(None),
        ("channel", "logout-send") => script(vec![Count(3)], vec![Count(3)]),
        ("channel", _) => Ok(None),
        ("logout", "cookies-cleared" | "wiki-clear-rejects" | "auth-config-absent") => {
            script(vec![Count(3)], vec![Count(3)])
        }
        ("logout", "no-cookie-step") => script(vec![Count(3)], vec![Count(3)]),
        ("logout", "clear-removes-nothing") => script(vec![Count(3)], vec![Count(0)]),
        ("logout", "clean-jar") => script(vec![Count(0)], vec![Count(0)]),
        ("logout", "census-fails") => script(vec![Fails], vec![Count(3)]),
        ("logout", "clear-throws") => script(vec![Count(3)], vec![Fails]),
        ("logout", "seam-missing") => Ok(None),
        ("logout", "twice") => script(vec![Count(3), Count(0)], vec![Count(3), Count(0)]),
        ("probe", _) if name == SIGN_OUT_CASE => script(vec![Count(0)], vec![Count(0)]),
        ("logout", other) => Err(format!("{name}: no seam script for the variant {other}")),
        _ => Ok(None),
    }
}

/// The recording window: answers [`Script`], records each call as the oracle did (`{method, args}`) and notes it on the
/// trace when it is MADE.
pub struct Window {
    script: Script,
    census_calls: AtomicUsize,
    clear_calls: AtomicUsize,
    calls: Mutex<Vec<Value>>,
    trace: Arc<Trace>,
}

impl Window {
    pub fn new(script: Script, trace: Arc<Trace>) -> Window {
        Window {
            script,
            census_calls: AtomicUsize::new(0),
            clear_calls: AtomicUsize::new(0),
            calls: Mutex::new(Vec::new()),
            trace,
        }
    }

    pub fn calls(&self) -> Vec<Value> {
        self.calls.lock().unwrap().clone()
    }

    fn record(&self, method: &str, args: Value, trace: &str) {
        self.calls
            .lock()
            .unwrap()
            .push(json!({ "method": method, "args": args }));
        self.trace.note(trace);
    }
}

fn nth(list: &[Answer], at: usize) -> Answer {
    list[at.min(list.len() - 1)]
}

/// A future that yields once, as an `await` of a settled value does, then answers.
fn settle<T: Send + 'static>(answer: Result<T, LoginWindowError>) -> LoginFuture<T> {
    Box::pin(async move {
        tokio::task::yield_now().await;
        answer
    })
}

impl LoginWindow for Window {
    fn open(&self, url: String, visible: bool, _user_agent: String) -> LoginFuture<String> {
        self.record("open", json!([url, visible]), "seam.open");
        settle(Err(LoginWindowError("failed")))
    }

    fn cookies(&self, label: String, host: String, _names: Vec<String>) -> LoginFuture<CookieRead> {
        self.record("cookies", json!([label, host]), "seam.cookies");
        settle(Err(LoginWindowError("failed")))
    }

    fn cookies_for_domain(
        &self,
        label: String,
        domain: String,
        names: Vec<String>,
    ) -> LoginFuture<CookieRead> {
        let at = self.census_calls.fetch_add(1, Ordering::SeqCst);
        self.record(
            "cookiesForDomain",
            json!([label, domain, names]),
            "seam.cookiesForDomain",
        );
        settle(match nth(&self.script.census, at) {
            Answer::Count(total) => Ok(CookieRead {
                total,
                matched: (0..total)
                    .map(|i| LoginCookie {
                        name: format!("c{i}"),
                        domain: Some(domain.clone()),
                        value: String::new(),
                    })
                    .collect(),
            }),
            Answer::Fails => Err(LoginWindowError(SEAM_FIXED_WORD)),
        })
    }

    fn take_events(&self, label: String) -> LoginFuture<Vec<NavEvent>> {
        self.record("takeEvents", json!([label]), "seam.takeEvents");
        settle(Err(LoginWindowError("failed")))
    }

    fn close(&self, label: String) -> LoginFuture<bool> {
        self.record("close", json!([label]), "seam.close");
        settle(Err(LoginWindowError("failed")))
    }

    fn clear_cookies(&self, label: String, domain: String) -> LoginFuture<u64> {
        let at = self.clear_calls.fetch_add(1, Ordering::SeqCst);
        self.record("clearCookies", json!([label, domain]), "seam.clearCookies");
        settle(match nth(&self.script.clears, at) {
            Answer::Count(deleted) => Ok(deleted),
            Answer::Fails => Err(LoginWindowError(SEAM_FIXED_WORD)),
        })
    }

    fn clear_storage(
        &self,
        origin: String,
        _user_agent: String,
    ) -> LoginFuture<StorageClearReport> {
        self.record("clearStorage", json!([origin]), "seam.clearStorage");
        settle(Err(LoginWindowError("failed")))
    }
}

// ---------------------------------------------------------------------------------------------------------
// The harness a case runs in
// ---------------------------------------------------------------------------------------------------------

/// What a case adds to the context: the trace, the UI that sends to it and the window (when the case has a seam).
pub struct Harness {
    pub trace: Arc<Trace>,
    pub ui: Arc<SamplingUi>,
    pub window: Option<Arc<Window>>,
}

pub fn harness(name: &str) -> Result<Harness, String> {
    let trace = Trace::new();
    let ui = Arc::new(SamplingUi::new(trace.clone()));
    let window = script_of(name)?.map(|script| Arc::new(Window::new(script, trace.clone())));
    Ok(Harness { trace, ui, window })
}

/// The runner host an op is handed: the default (the stub scripts what a child would print).
fn host_value() -> Value {
    json!({ "env": {}, "path": "" })
}

/// How many times a case signs out.
pub fn logout_runs(name: &str, case: &Value) -> usize {
    let family = name.split("--").next().unwrap_or_default();
    let signs_out =
        family == "logout" || name == SIGN_OUT_CASE || name == "channel--darwin--logout-send";
    if !signs_out {
        return 0;
    }
    case["input"]["args"]["steps"].as_u64().unwrap_or(1) as usize
}

/// What the op answered, in the recording's words: the answer, or the fixed text of its error.
fn answer_value(answer: Result<Value, String>) -> Value {
    match answer {
        Ok(value) => value,
        Err(text) => Value::String(text),
    }
}

/// One sign-out, polled once before it is awaited, so the trace shows what ran before the first `await` (the recorded
/// `logout() returned` point). `Err` is the sign-out's own answer.
pub async fn run_logout(ctx: &GogCtx, trace: &Trace) -> Result<(), LogoutError> {
    let mut run = Box::pin(logout(ctx));
    let first = std::future::poll_fn(|cx| Poll::Ready(run.as_mut().poll(cx))).await;
    trace.note("logout() returned");
    match first {
        Poll::Ready(done) => done,
        Poll::Pending => run.await,
    }
}

/// Drives a sign-in or sign-out case. `None` is a case this module does not drive.
pub async fn drive(
    name: &str,
    case: &Value,
    ctx: &GogCtx,
    harness: &Harness,
) -> Result<Option<Driven>, String> {
    let parts: Vec<&str> = name.split("--").collect();
    let (family, variant) = (parts[0], parts.last().copied().unwrap_or_default());
    let result = match (family, variant) {
        ("login", _) | ("channel", "auth-empty-code" | "auth-non-string-code") => {
            let code = case["input"]["args"]["code"].clone();
            let answer = dispatch("gog_login", &[code, host_value()], ctx).await;
            answer_value(answer)
        }
        ("channel", "logout-send") => answer_value(dispatch("gog_logout", &[], ctx).await),
        ("logout", _) => {
            let mut last = Value::Null;
            for _ in 0..logout_runs(name, case) {
                last = match run_logout(ctx, &harness.trace).await {
                    Ok(()) => Value::Null,
                    Err(error) => Value::String(error.text()),
                };
            }
            last
        }
        _ => return Ok(None),
    };
    Ok(Some(Driven {
        result,
        verdicts: None,
    }))
}

/// The cases whose cookie wipe failed or removed nothing from a jar that held cookies (delta
/// `gog-logout-cookie-failure-answers-error`): the TS resolved, Rust answers [`COOKIES_REMAIN`].
pub const COOKIE_FAILURE_CASES: &[&str] = &[
    "logout--darwin--clear-removes-nothing",
    "logout--darwin--clear-throws",
    "logout--darwin--seam-missing",
];

/// What the op answers for a wipe that did not hold.
pub const COOKIES_REMAIN: &str = "gog_logout:cookies-remain";

/// The cases whose recorded logs hold a JavaScript `Error` text of the seam or the wiki clear (delta
/// `gog-logout-error-fixed-words`).
pub const FIXED_WORD_CASES: &[&str] = &[
    "logout--darwin--census-fails",
    "logout--darwin--clear-throws",
    "logout--darwin--seam-missing",
    "logout--darwin--wiki-clear-rejects",
];

/// The wiki warning's lead, and the fixed text Rust's wiki clear gives for a cache file that is not JSON.
const WIKI_LINE: &str = "Could not clear the wiki game info cache: ";
const WIKI_FIXED_TAIL: &str = "info_wiki_cache_clear:store-unavailable";
/// The seam warnings' leads.
const SEAM_LINES: [&str; 2] = [
    "GOG logout: cookie census failed for gog.com: ",
    "GOG logout: cookie clear failed: ",
];

/// Whether a recorded log line is the JavaScript text of an error the sign-out met.
pub fn is_js_error_log(text: &str) -> bool {
    (SEAM_LINES.iter().any(|lead| text.starts_with(lead)) || text.starts_with(WIKI_LINE))
        && text.contains("Error: ")
}

/// A recorded seam warning in the words Rust logs once the seam's fixed word replaces the JavaScript error.
pub fn fixed_word_log(text: &str) -> String {
    for lead in SEAM_LINES {
        if text.starts_with(lead) {
            let word = if text.contains("getLoginWindowSeamOrThrow()") {
                "no-window"
            } else {
                SEAM_FIXED_WORD
            };
            return format!("{lead}{word}");
        }
    }
    text.to_string()
}

/// The recorded logs of `name` as Rust writes them (delta `gog-logout-error-fixed-words`): each seam warning carries the
/// seam's fixed word, and the wiki warning carries the wiki op's fixed text and comes first. A JavaScript error text in a case
/// no delta names fails.
pub fn fixed_word_logs(
    name: &str,
    logs: Vec<(String, String, String)>,
) -> Result<Vec<(String, String, String)>, String> {
    if !FIXED_WORD_CASES.contains(&name) {
        return match logs.iter().find(|(_, _, text)| is_js_error_log(text)) {
            Some((_, _, text)) => Err(format!(
                "{name}: logs: a JavaScript error text that no delta names: {text}"
            )),
            None => Ok(logs),
        };
    }
    let mut wiki = None;
    let mut out = Vec::new();
    for (level, prefix, text) in logs {
        if text.starts_with(WIKI_LINE) {
            wiki = Some((level, prefix, format!("{WIKI_LINE}{WIKI_FIXED_TAIL}")));
        } else {
            out.push((level, prefix, fixed_word_log(&text)));
        }
    }
    out.splice(0..0, wiki);
    Ok(out)
}

// ---------------------------------------------------------------------------------------------------------
// The facets only a sign-in or a sign-out has
// ---------------------------------------------------------------------------------------------------------

/// The recorded timeline as the events a Rust run shows, in its words.
pub fn projected_timeline(timeline: &Value) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for entry in timeline.as_array().ok_or("timeline")? {
        let entry = entry.as_str().ok_or("a timeline entry")?;
        let (what, state) = entry.split_once(" | ").unwrap_or((entry, ""));
        let what = if what == "signIn.noteSignInSucceeded gog" {
            "frame signedIn"
        } else if what == "signIn.noteSignedOut gog" {
            "frame signedOut"
        } else if what.starts_with("runner ")
            || what.starts_with("http ")
            || what.starts_with("seam.")
            || what == "logout() returned"
        {
            what
        } else {
            continue;
        };
        out.push(format!("{what} | {state}"));
    }
    Ok(out)
}

/// The notes the TS made, as the frames Rust sends.
fn notes_as_frames(notes: &Value) -> Result<Vec<Value>, String> {
    notes
        .as_array()
        .ok_or("signIn.notes")?
        .iter()
        .map(|note| match note["call"].as_str() {
            Some("noteSignInSucceeded") => {
                Ok(json!(["gogSignInChanged", [{ "kind": "signedIn" }]]))
            }
            Some("noteSignedOut") => Ok(json!(["gogSignInChanged", [{ "kind": "signedOut" }]])),
            other => Err(format!("signIn.notes: a {other:?} note has no frame")),
        })
        .collect()
}

/// Compares what a case's sign-in or sign-out did that no 92-15 case does: the window's calls, the frames against the notes
/// (compared for every case, so a 92-15 case sends none), the wiki clears, and for a sign-in or sign-out case the timeline.
pub fn check(name: &str, case: &Value, harness: &Harness) -> Result<(), String> {
    let calls = harness.window.as_ref().map_or_else(Vec::new, |w| w.calls());
    same(
        name,
        "loginWindow",
        json!(calls),
        case["loginWindow"].clone(),
    )?;

    let frames: Vec<Value> = harness
        .ui
        .frames()
        .into_iter()
        .map(|(channel, args)| json!([channel, args]))
        .collect();
    same(
        name,
        "signIn.notes",
        json!(frames),
        json!(notes_as_frames(&case["signIn"]["notes"])?),
    )?;

    // `rust`: the TS asked the Rust wiki op to clear once per sign-out.
    let wiki: Vec<Value> = (0..logout_runs(name, case))
        .map(|_| json!(["info_wiki_cache_clear", [{}]]))
        .collect();
    same(name, "rust", json!(wiki), case["rust"].clone())?;

    if is_sign_in_case(name) {
        same(
            name,
            "timeline",
            json!(harness.trace.events()),
            json!(projected_timeline(&case["timeline"])?),
        )?;
    }
    Ok(())
}
