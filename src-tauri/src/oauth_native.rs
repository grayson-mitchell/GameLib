//! `oauthCaptureLogin`, the sign-in capture of Epic, GOG and Amazon, as a native invoke (98.4-10, D-08).
//!
//! The decisions (the request check, the per-runner redirect matcher, the user agent, the poll loop and its single settle) are
//! `gamelib_app::oauth_capture`, pinned to the TypeScript's recording by 98.4-04. This file is the shell's half: [`OAuthShellPorts`]
//! implements [`OAuthPorts`] over the context's host (the login window opens and closes through [`AppOp`]s), the window's own event
//! queue, the real clock and the shutdown flag. The sidecar's state is not named here: the capture runs with no sidecar at all.
//!
//! **Rust shutdown contract.** The capture waits on a person for up to 300 s, so it holds no `Registrant` (an exit must not wait on
//! them). It watches the global shutdown token instead: when exit begins it settles `cancelled` (reason `shutdown`) and closes its
//! window once. It runs on a plain thread of its own, never a slice worker or the main thread, and sleeps in short slices so the
//! token is seen within 25 ms. A native invoke has no transport timeout, so the 300 s wait is the capture's own deadline.
//!
//! Logging (T-98.4-28): only lines `oauth_capture` writes (runner, label, host, an origin on a nile mismatch, an override's length,
//! status). Never a code and never a full URL.

use crate::native_router::{
    invalid_args, on_plain_thread, AppOp, NativeCtx, NativeFuture, NativeHost,
};
use gamelib_app::oauth_capture::{
    self, CaptureRequest, LogLevel, LoginEvent, OAuthPorts, OAuthRunner, Outcome, Taken,
};
use gamelib_app::Platform;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::{Duration, Instant};

const CHANNEL: &str = "oauthCaptureLogin";

/// The longest URL the renderer may hand over, in UTF-16 code units (the sidecar's `urlArg`).
const URL_MAX_UTF16: usize = 8192;

/// How often a sleeping capture looks at the shutdown flag.
const SLEEP_SLICE: Duration = Duration::from_millis(25);

/// The capture's two timings: the whole wait and the interval between event drains.
#[derive(Debug, Clone, Copy)]
struct Timing {
    deadline_ms: u64,
    poll_ms: u64,
}

impl Timing {
    const PRODUCTION: Timing = Timing {
        deadline_ms: oauth_capture::DEFAULT_DEADLINE_MS,
        poll_ms: oauth_capture::DEFAULT_POLL_MS,
    };
}

/// A line writer the capture logs through; production writes the backend log, a test collects.
type LogLine = Arc<dyn Fn(LogLevel, &str) + Send + Sync>;

/// Whether the app is shutting down.
type ShutdownProbe = Arc<dyn Fn() -> bool + Send + Sync>;

/// What an [`OAuthPorts`] needs from the shell: the host for the two window operations, the clock's origin, the shutdown probe and
/// the log writer.
struct OAuthShellPorts {
    host: Arc<dyn NativeHost>,
    started: Instant,
    shutdown: ShutdownProbe,
    log: LogLine,
}

impl OAuthPorts for OAuthShellPorts {
    fn open(&self, url: &str, user_agent: &str) -> Result<String, String> {
        match self.host.app_call(
            AppOp::LoginWindowOpen,
            vec![json!(url), json!(true), json!(user_agent)],
        )? {
            Value::String(label) => Ok(label),
            _ => Err("oauthCaptureLogin: the login window answered no label".to_string()),
        }
    }

    fn take_events(&self, label: &str, _deadline_ms: u64) -> Taken {
        // The queue is the window's own static one; draining it needs no app and never blocks, so the deadline needs no watching.
        match crate::login_window::rpc_humble_login_take_events(&[json!(label)]) {
            Ok(Value::Array(events)) => Taken::Events(
                events
                    .iter()
                    .filter_map(|event| {
                        Some(LoginEvent {
                            event: event.get("event")?.as_str()?.to_string(),
                            url: event
                                .get("url")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string(),
                        })
                    })
                    .collect(),
            ),
            Ok(_) => {
                Taken::Failed("oauthCaptureLogin: the event queue answered no list".to_string())
            }
            Err(error) => Taken::Failed(error),
        }
    }

    fn close(&self, label: &str) -> Result<(), String> {
        self.host
            .app_call(AppOp::LoginWindowClose, vec![json!(label)])
            .map(|_| ())
    }

    fn now_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn sleep(&self, ms: u64) {
        let until = Instant::now() + Duration::from_millis(ms);
        loop {
            if (self.shutdown)() {
                return;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            std::thread::sleep(left.min(SLEEP_SLICE));
        }
    }

    fn shutdown_requested(&self) -> bool {
        (self.shutdown)()
    }

    fn log(&self, level: LogLevel, message: &str) {
        (self.log)(level, message);
    }
}

/// The platform this process runs on, as the pure crate names it.
fn platform() -> Platform {
    if cfg!(target_os = "macos") {
        Platform::Mac
    } else if cfg!(windows) {
        Platform::Windows
    } else {
        Platform::Linux
    }
}

/// The diagnostic per-runner agent override (`GAMELIB_OAUTH_UA_<RUNNER>`), read here and handed in.
fn ua_override_from_env(runner: OAuthRunner) -> Option<String> {
    std::env::var(runner.override_variable()).ok()
}

fn level_of(level: LogLevel) -> gamelib_log::Level {
    match level {
        LogLevel::Debug => gamelib_log::Level::Debug,
        LogLevel::Info => gamelib_log::Level::Info,
        LogLevel::Warning => gamelib_log::Level::Warning,
        LogLevel::Error => gamelib_log::Level::Error,
    }
}

fn log_backend(level: LogLevel, line: &str) {
    if let Some(launch) = crate::launch_dispatch::launch_ctx() {
        launch
            .log_sink
            .general(gamelib_log::Prefix::Backend, level_of(level), line);
    }
}

/// The structural check at the router's edge: one object holding exactly a string `runner` and a string `url` of at most 8192 UTF-16
/// units. Which runner and whether the URL is https are the capture's own typed answers ([`oauth_capture::validate`]), not wire
/// errors, so a renderer sees the same two messages as before. A refusal is the fixed invalid-args marker naming the path and the zod
/// code, never the value.
fn parse_args(args: &[Value]) -> Result<(), String> {
    let [params] = args else {
        return Err(if args.len() > 1 {
            invalid_args(CHANNEL, &["(args)"], &["too_big"])
        } else {
            invalid_args(CHANNEL, &["0"], &["invalid_type"])
        });
    };
    let Value::Object(map) = params else {
        return Err(invalid_args(CHANNEL, &["0"], &["invalid_type"]));
    };
    if map.keys().any(|key| key != "runner" && key != "url") {
        return Err(invalid_args(CHANNEL, &["0"], &["unrecognized_keys"]));
    }
    for key in ["runner", "url"] {
        if !map.get(key).is_some_and(Value::is_string) {
            return Err(invalid_args(CHANNEL, &["0", key], &["invalid_type"]));
        }
    }
    let url = map.get("url").and_then(Value::as_str).unwrap_or_default();
    if url.encode_utf16().count() > URL_MAX_UTF16 {
        return Err(invalid_args(CHANNEL, &["0", "url"], &["too_big"]));
    }
    Ok(())
}

/// `oauthCaptureLogin` (invoke, slice `app-shell`): opens the sign-in window and answers the typed outcome. Never rejects once the
/// arguments are well-formed: every failure is an outcome.
pub(crate) fn capture(ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move {
        capture_over(
            Arc::clone(&ctx.host),
            args,
            Timing::PRODUCTION,
            Arc::new(|| gamelib_core::shutdown::global().token().is_cancelled()),
            Arc::new(log_backend),
            ua_override_from_env,
        )
        .await
    })
}

/// The body of the invoke over a given host, timing, shutdown probe, log writer and override source, so a test drives a whole capture
/// with a fake host and no sidecar.
async fn capture_over(
    host: Arc<dyn NativeHost>,
    args: Vec<Value>,
    timing: Timing,
    shutdown: ShutdownProbe,
    log: LogLine,
    ua_override: fn(OAuthRunner) -> Option<String>,
) -> Result<Value, String> {
    parse_args(&args)?;
    let valid = match oauth_capture::validate(&args) {
        Ok(valid) => valid,
        Err(message) => return Ok(Outcome::Error(message).to_json()),
    };
    let mut request = CaptureRequest::new(
        valid.runner,
        &valid.url,
        platform(),
        ua_override(valid.runner).as_deref(),
    );
    request.deadline_ms = timing.deadline_ms;
    request.poll_ms = timing.poll_ms;
    let ports = OAuthShellPorts {
        host,
        started: Instant::now(),
        shutdown,
        log,
    };
    let outcome = on_plain_thread("native-oauth-capture", move || {
        oauth_capture::run(&request, &ports)
    })
    .await;
    Ok(match outcome {
        Ok(outcome) => outcome.to_json(),
        Err(message) => Outcome::Error(message).to_json(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::login_window::{login_event_value, push_login_window_event};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::Mutex;

    const SECRET: &str = "FIXTURE-CODE-9f3";

    /// A host that opens a window under a label of its own, scripts the window's events (the same queue the real window feeds) when it
    /// opens, and counts closes. It never touches an app and there is no sidecar anywhere in this file.
    struct FakeHost {
        label: String,
        script: Vec<(&'static str, String)>,
        opens: Mutex<Vec<(String, bool, String)>>,
        closes: AtomicU32,
        open_error: Option<&'static str>,
    }

    impl FakeHost {
        fn new(label: &str, script: Vec<(&'static str, String)>) -> Arc<FakeHost> {
            Arc::new(FakeHost {
                label: label.to_string(),
                script,
                opens: Mutex::new(Vec::new()),
                closes: AtomicU32::new(0),
                open_error: None,
            })
        }
    }

    impl NativeHost for FakeHost {
        fn open_url(&self, _url: String) {}
        fn reveal_path(&self, _path: String) {}
        fn app_call(&self, op: AppOp, args: Vec<Value>) -> Result<Value, String> {
            match op {
                AppOp::LoginWindowOpen => {
                    if let Some(error) = self.open_error {
                        return Err(error.to_string());
                    }
                    self.opens.lock().unwrap().push((
                        args[0].as_str().unwrap().to_string(),
                        args[1].as_bool().unwrap(),
                        args[2].as_str().unwrap().to_string(),
                    ));
                    for (kind, url) in &self.script {
                        push_login_window_event(&self.label, login_event_value(kind, url));
                    }
                    Ok(json!(self.label))
                }
                AppOp::LoginWindowClose => {
                    assert_eq!(args, vec![json!(self.label)]);
                    self.closes.fetch_add(1, Ordering::SeqCst);
                    Ok(json!(true))
                }
                other => panic!("an unexpected app op: {other:?}"),
            }
        }
    }

    fn no_override(_runner: OAuthRunner) -> Option<String> {
        None
    }

    fn never_shutting_down() -> ShutdownProbe {
        Arc::new(|| false)
    }

    fn collecting_log() -> (LogLine, Arc<Mutex<Vec<String>>>) {
        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = Arc::clone(&lines);
        let log: LogLine =
            Arc::new(move |_level, line| sink.lock().unwrap().push(line.to_string()));
        (log, lines)
    }

    fn fast(deadline_ms: u64) -> Timing {
        Timing {
            deadline_ms,
            poll_ms: 5,
        }
    }

    fn request_args(runner: &str, url: &str) -> Vec<Value> {
        vec![json!({ "runner": runner, "url": url })]
    }

    fn run_capture(
        host: &Arc<FakeHost>,
        args: Vec<Value>,
        timing: Timing,
        shutdown: ShutdownProbe,
        log: LogLine,
    ) -> Result<Value, String> {
        let host: Arc<dyn NativeHost> = host.clone();
        tauri::async_runtime::block_on(capture_over(host, args, timing, shutdown, log, no_override))
    }

    fn assert_no_secret_in(lines: &Arc<Mutex<Vec<String>>>) {
        for line in lines.lock().unwrap().iter() {
            assert!(!line.contains(SECRET), "a log line holds the code: {line}");
            assert!(!line.contains("https://"), "a log line holds a URL: {line}");
        }
    }

    #[test]
    fn sidecar_absent_oauth_gog_redirect_is_captured() {
        let redirect = format!("https://embed.gog.com/on_login_success?code={SECRET}");
        let host = FakeHost::new(
            "oauth-test-gog-captured",
            vec![
                ("finished", "https://login.gog.com/auth".to_string()),
                ("finished", redirect.clone()),
            ],
        );
        let (log, lines) = collecting_log();
        let answer = run_capture(
            &host,
            request_args("gog", "https://auth.gog.com/auth?client_id=x"),
            fast(2_000),
            never_shutting_down(),
            log,
        )
        .unwrap();
        assert_eq!(
            answer,
            json!({ "status": "captured", "runner": "gog", "code": SECRET, "redirectUrl": redirect })
        );
        assert_eq!(host.closes.load(Ordering::SeqCst), 1);
        let opens = host.opens.lock().unwrap();
        assert_eq!(opens.len(), 1);
        assert_eq!(opens[0].0, "https://auth.gog.com/auth?client_id=x");
        assert!(opens[0].1, "the sign-in window is visible");
        assert!(
            !opens[0].2.is_empty(),
            "the window carries the runner's agent"
        );
        assert_no_secret_in(&lines);
    }

    #[test]
    fn sidecar_absent_oauth_capture_settles_after_several_polls_with_no_router_timeout() {
        // The window reports nothing for a while, then the redirect: the invoke answers normally after the polls, because a native
        // invoke has no transport timeout of its own.
        let host = FakeHost::new("oauth-test-slow", Vec::new());
        let label = host.label.clone();
        let pusher = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            push_login_window_event(
                &label,
                login_event_value(
                    "finished",
                    &format!("https://embed.gog.com/on_login_success?code={SECRET}"),
                ),
            );
        });
        let (log, lines) = collecting_log();
        let answer = run_capture(
            &host,
            request_args("gog", "https://auth.gog.com/auth"),
            fast(5_000),
            never_shutting_down(),
            log,
        )
        .unwrap();
        pusher.join().unwrap();
        assert_eq!(answer["status"], "captured");
        assert_eq!(host.closes.load(Ordering::SeqCst), 1);
        assert_no_secret_in(&lines);
    }

    #[test]
    fn sidecar_absent_oauth_closed_window_is_cancelled() {
        let host = FakeHost::new("oauth-test-closed", vec![("closed", String::new())]);
        let (log, lines) = collecting_log();
        let answer = run_capture(
            &host,
            request_args("legendary", "https://www.epicgames.com/id/login"),
            fast(2_000),
            never_shutting_down(),
            log,
        )
        .unwrap();
        assert_eq!(answer, json!({ "status": "cancelled" }));
        assert_eq!(host.closes.load(Ordering::SeqCst), 1);
        assert!(lines
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .ends_with("status=cancelled reason=window-closed"));
    }

    #[test]
    fn sidecar_absent_oauth_shutdown_cancels_and_closes() {
        let host = FakeHost::new("oauth-test-shutdown", Vec::new());
        let stop = Arc::new(AtomicBool::new(false));
        let probe: ShutdownProbe = {
            let stop = Arc::clone(&stop);
            Arc::new(move || stop.load(Ordering::SeqCst))
        };
        let raiser = std::thread::spawn({
            let stop = Arc::clone(&stop);
            move || {
                std::thread::sleep(Duration::from_millis(60));
                stop.store(true, Ordering::SeqCst);
            }
        });
        let (log, lines) = collecting_log();
        let began = Instant::now();
        // The production deadline: only the shutdown can end this run in test time.
        let answer = run_capture(
            &host,
            request_args("nile", "https://www.amazon.com/ap/signin"),
            Timing {
                deadline_ms: oauth_capture::DEFAULT_DEADLINE_MS,
                poll_ms: 20,
            },
            probe,
            log,
        )
        .unwrap();
        raiser.join().unwrap();
        assert_eq!(answer, json!({ "status": "cancelled" }));
        assert!(began.elapsed() < Duration::from_secs(5));
        assert_eq!(host.closes.load(Ordering::SeqCst), 1);
        assert!(lines
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .ends_with("status=cancelled reason=shutdown"));
    }

    #[test]
    fn sidecar_absent_oauth_the_deadline_settles_a_timeout_and_closes_once() {
        let host = FakeHost::new("oauth-test-timeout", Vec::new());
        let (log, _lines) = collecting_log();
        let answer = run_capture(
            &host,
            request_args("gog", "https://auth.gog.com/auth"),
            fast(120),
            never_shutting_down(),
            log,
        )
        .unwrap();
        assert_eq!(answer, json!({ "status": "timeout" }));
        assert_eq!(host.closes.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn sidecar_absent_oauth_a_window_that_will_not_open_is_an_error_outcome() {
        let host = Arc::new(FakeHost {
            label: "oauth-test-no-open".to_string(),
            script: Vec::new(),
            opens: Mutex::new(Vec::new()),
            closes: AtomicU32::new(0),
            open_error: Some("app:not-ready"),
        });
        let (log, _lines) = collecting_log();
        let answer = run_capture(
            &host,
            request_args("gog", "https://auth.gog.com/auth"),
            fast(2_000),
            never_shutting_down(),
            log,
        )
        .unwrap();
        assert_eq!(
            answer,
            json!({ "status": "error", "message": "app:not-ready" })
        );
        assert_eq!(host.closes.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn sidecar_absent_oauth_rejects_an_unknown_runner_and_a_non_https_url() {
        let host = FakeHost::new("oauth-test-rejected", Vec::new());
        let ask = |args: Vec<Value>| {
            let (log, _lines) = collecting_log();
            run_capture(&host, args, fast(2_000), never_shutting_down(), log).unwrap()
        };
        assert_eq!(
            ask(request_args("steam", "https://x.test/")),
            json!({
                "status": "error",
                "message": "oauthCaptureLogin: unknown runner (expected one of legendary, gog, nile)"
            })
        );
        assert_eq!(
            ask(request_args("gog", "http://x.test/")),
            json!({
                "status": "error",
                "message": "oauthCaptureLogin: url must be a non-empty https URL"
            })
        );
        assert_eq!(
            ask(request_args("gog", "not a url")),
            json!({
                "status": "error",
                "message": "oauthCaptureLogin: url must be a non-empty https URL"
            })
        );
        // Neither opened a window.
        assert!(host.opens.lock().unwrap().is_empty());
        assert_eq!(host.closes.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn sidecar_absent_oauth_a_malformed_request_is_the_invalid_args_marker() {
        let host = FakeHost::new("oauth-test-malformed", Vec::new());
        let long_url = format!("https://x.test/{}", "a".repeat(URL_MAX_UTF16));
        for args in [
            vec![],
            vec![json!(null)],
            vec![json!("gog")],
            vec![json!({ "runner": "gog" })],
            vec![json!({ "url": "https://x.test/" })],
            vec![json!({ "runner": 1, "url": "https://x.test/" })],
            vec![json!({ "runner": "gog", "url": "https://x.test/", "extra": 1 })],
            vec![json!({ "runner": "gog", "url": long_url })],
            vec![
                json!({ "runner": "gog", "url": "https://x.test/" }),
                json!(2),
            ],
        ] {
            let (log, _lines) = collecting_log();
            let error = run_capture(&host, args.clone(), fast(2_000), never_shutting_down(), log)
                .expect_err("a malformed request is refused");
            assert!(
                error.starts_with(crate::ipc_contract::IPC_INVALID_ARGS_MARKER),
                "{args:?}: {error}"
            );
            assert!(error.contains(CHANNEL), "{error}");
        }
        assert!(host.opens.lock().unwrap().is_empty());
    }

    #[test]
    fn the_capture_names_no_sidecar_and_holds_no_shutdown_registrant() {
        let source = include_str!("oauth_native.rs");
        let production = source.split("#[cfg(test)]").next().unwrap();
        assert!(!production.contains(&["Sidecar", "State"].concat()));
        // It watches the token; it never registers (an exit must not wait on a person).
        assert!(!production.contains(".register("));
        assert!(production.contains("global().token().is_cancelled()"));
    }
}
