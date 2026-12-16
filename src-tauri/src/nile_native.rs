//! The native channels of the Amazon sign-in (Phase 92.3, 92.3-15, STO-03, D-21): the channels that only Amazon has, answered by the
//! shell from Rust over the installed `NileCtx`. The sidecar registers none of them (one owner, D-12).
//!
//! `getAmazonLoginData` is the PKCE login data the login window needs (the crate's `nile_login_data`). When nile says a stored
//! session is in the way (including a token it can no longer decrypt, the `amazon-sign-in-dead-end` todo) the crate removes the
//! stale `current_user.json` and asks nile again, so the window opens instead of dead-ending.
//!
//! Each handler validates its arguments first, so a bad call is rejected the same way before and after the context is installed,
//! then answers `<channel>:not-ready` until [`nile_dispatch::install`] has run. The renderer's arguments never reach a log line or
//! an error: a rejected call is the fixed invalid-args marker, and no register value, login-data field, token or account is
//! logged or echoed (T-92.3-45).

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use gamelib_log::{Level, Prefix};
use gamelib_nile::ctx::NileCtx;
use serde_json::Value;

use crate::launch_dispatch::runner_host;
use crate::native_router::{invalid_args, NativeCtx, NativeFuture};
use crate::nile_dispatch::nile_ctx;

/// D-53: the line logged, once per boot, the first time a channel answers on the native path, so the app log shows the answer came
/// from Rust and not the sidecar. The text is fixed: the channel name and nothing the answer holds.
const GET_AMAZON_LOGIN_DATA_NOTE: &str = "getAmazonLoginData answered on the native path";

/// Whether each channel has logged its note line in this process.
static GET_AMAZON_LOGIN_DATA_NOTED: AtomicBool = AtomicBool::new(false);

/// Awaits `answer` and, when it is a successful answer (not a rejected argument, a not-ready context or a failure) and `noted` has
/// not been set, sets it and logs `line` at Info under the Nile prefix through the context. Only the first answer of a process
/// logs; a call with no installed context logs nothing.
async fn noting_first_answer<F>(
    ctx: Option<Arc<NileCtx>>,
    noted: &AtomicBool,
    line: &str,
    answer: F,
) -> Result<Value, String>
where
    F: Future<Output = Result<Value, String>>,
{
    let result = answer.await;
    if result.is_ok() {
        if let Some(ctx) = ctx {
            if !noted.swap(true, Ordering::SeqCst) {
                ctx.launch.log_sink.general(Prefix::Nile, Level::Info, line);
            }
        }
    }
    result
}

/// A channel that takes no argument.
fn parse_no_args(channel: &'static str, args: &[Value]) -> Result<(), String> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(invalid_args(channel, &["(args)"], &["too_big"]))
    }
}

/// The body of the native `getAmazonLoginData` handler over a given context and runner host: no argument, then the crate's
/// `nile_login_data` (`[RunnerHost]`) answers `{ url, code_verifier, serial, client_id }`, or a fixed `nile_login_data:<word>`
/// when nile could not give it (a session that stayed in the way, a run that failed). `host` is the shell's own facts, taken only
/// once the context is there.
async fn login_data_over(
    ctx: Option<Arc<NileCtx>>,
    host: impl FnOnce() -> Value,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("getAmazonLoginData", &args)?;
    let ctx = ctx.ok_or_else(|| "getAmazonLoginData:not-ready".to_string())?;
    gamelib_nile::dispatch("nile_login_data", &[host()], &ctx).await
}

/// [`login_data_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn login_data_noting(
    ctx: Option<Arc<NileCtx>>,
    host: impl FnOnce() -> Value,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    noting_first_answer(
        ctx.clone(),
        noted,
        GET_AMAZON_LOGIN_DATA_NOTE,
        login_data_over(ctx, host, args),
    )
    .await
}

/// The native `getAmazonLoginData` handler (slice `nile`, D-21): the login data the Amazon sign-in window needs.
pub(crate) fn get_amazon_login_data(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(login_data_noting(
        nile_ctx().cloned(),
        runner_host,
        &GET_AMAZON_LOGIN_DATA_NOTED,
        args,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::VecDeque;
    use std::sync::Mutex;

    use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
    use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
    use gamelib_nile::runner::{NileRunner, SeamFuture};
    use gamelib_testutil::FakeHome;
    use serde_json::json;
    use tauri::async_runtime::block_on;

    use crate::ipc_contract::IPC_INVALID_ARGS_MARKER;
    use crate::legendary_dispatch::tests::launch_over;
    use crate::nile_dispatch::build_ctx;

    /// What a context logged, as the message text only.
    #[derive(Default)]
    struct RecordingLogSink {
        lines: Mutex<Vec<String>>,
    }

    impl LaunchLogSink for RecordingLogSink {
        fn stamp(&self) -> (u64, i32) {
            (0, 0)
        }
        fn submit(&self, _batches: Vec<gamelib_log::TargetBatch>) {}
        fn general(&self, _prefix: Prefix, _level: Level, msg: &str) {
            self.lines.lock().unwrap().push(msg.to_string());
        }
    }

    impl RecordingLogSink {
        fn all(&self) -> Vec<String> {
            self.lines.lock().unwrap().clone()
        }

        fn count_of(&self, line: &str) -> usize {
            self.all().iter().filter(|l| l.as_str() == line).count()
        }
    }

    /// One scripted nile run: what it prints.
    struct Reply {
        stdout: String,
        stderr: String,
    }

    /// A runner that answers each nile call with the next scripted reply and records the argv it was asked for.
    struct ScriptedRunner {
        replies: Mutex<VecDeque<Reply>>,
        argv: Mutex<Vec<Vec<String>>>,
    }

    impl ScriptedRunner {
        fn new(replies: Vec<(&str, &str)>) -> Arc<ScriptedRunner> {
            Arc::new(ScriptedRunner {
                replies: Mutex::new(
                    replies
                        .into_iter()
                        .map(|(stdout, stderr)| Reply {
                            stdout: stdout.to_string(),
                            stderr: stderr.to_string(),
                        })
                        .collect(),
                ),
                argv: Mutex::new(Vec::new()),
            })
        }

        fn calls(&self) -> Vec<Vec<String>> {
            self.argv.lock().unwrap().clone()
        }
    }

    impl NileRunner for ScriptedRunner {
        fn run<'a>(
            &'a self,
            args: RunnerCallArgs,
            _host: &'a RunnerHost,
            _sink: Arc<dyn OutputSink>,
        ) -> SeamFuture<'a, ExecResult> {
            self.argv.lock().unwrap().push(args.command_parts);
            let reply = self.replies.lock().unwrap().pop_front();
            Box::pin(async move {
                let (stdout, stderr, error) = match reply {
                    Some(reply) => (reply.stdout, reply.stderr, None),
                    None => (String::new(), String::new(), Some("no reply".to_string())),
                };
                ExecResult {
                    stdout,
                    stderr,
                    full_command: String::new(),
                    error,
                    abort: None,
                }
            })
        }
    }

    /// A context over a fake home whose log sink is `sink` and whose nile runner is `runner`. The alternative-binary setting names a
    /// binary, so no bundled one is looked for.
    fn test_ctx(
        home: &FakeHome,
        sink: &Arc<RecordingLogSink>,
        runner: Arc<ScriptedRunner>,
    ) -> Arc<NileCtx> {
        std::fs::write(
            home.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altNileBin": "/opt/nile/nile" } })
                .to_string(),
        )
        .unwrap();
        let launch = Arc::try_unwrap(launch_over(home.root()))
            .ok()
            .expect("the launch context has one owner")
            .with_log_sink(sink.clone());
        Arc::new(
            build_ctx(Arc::new(launch), gamelib_nile::ctx::Platform::Linux).with_runner(runner),
        )
    }

    fn host() -> Value {
        json!({ "env": { "GAMELIB_TEST": "1" }, "path": "/host/bin" })
    }

    fn never_host() -> Value {
        panic!("a rejected or not-ready call asks for no runner host")
    }

    /// The login data nile prints (synthetic values).
    fn login_data_text() -> String {
        json!({
            "url": "https://example.invalid/ap/signin?challenge=synthetic",
            "code_verifier": "synthetic-verifier-0001",
            "serial": "synthetic-serial",
            "client_id": "synthetic-client",
        })
        .to_string()
    }

    const STALE_STDERR: &str = "ERROR [CLI]: You are already logged in";

    #[test]
    fn get_amazon_login_data_rejects_an_argument_and_is_not_ready_before_install() {
        for args in [vec![json!(1)], vec![json!("x")], vec![Value::Null]] {
            let err = block_on(login_data_over(None, never_host, args)).unwrap_err();
            assert!(err.starts_with(IPC_INVALID_ARGS_MARKER), "{err}");
            assert!(!err.contains("\"x\""), "{err}");
        }
        assert_eq!(
            block_on(login_data_over(None, never_host, Vec::new())).unwrap_err(),
            "getAmazonLoginData:not-ready"
        );
    }

    #[test]
    fn get_amazon_login_data_over_a_stale_session_removes_current_user_json_and_answers_login_data()
    {
        let home = FakeHome::new("nile-native-stale-");
        let sink = Arc::new(RecordingLogSink::default());
        // The first run says a stored session is in the way (nothing on stdout), the second gives the data.
        let runner = ScriptedRunner::new(vec![("", STALE_STDERR), (&login_data_text(), "")]);
        let ctx = test_ctx(&home, &sink, runner.clone());
        std::fs::create_dir_all(&ctx.paths.nile_config).unwrap();
        std::fs::write(&ctx.paths.user_json, "not decryptable").unwrap();

        let noted = AtomicBool::new(false);
        let answer = block_on(login_data_noting(
            Some(ctx.clone()),
            host,
            &noted,
            Vec::new(),
        ))
        .unwrap();

        assert!(
            !ctx.paths.user_json.exists(),
            "the stale account file stays"
        );
        assert_eq!(answer["client_id"], "synthetic-client");
        assert_eq!(answer["serial"], "synthetic-serial");
        assert!(answer["url"].as_str().unwrap().starts_with("https://"));
        assert_eq!(runner.calls().len(), 2, "nile is asked once more");
        assert_eq!(runner.calls()[0], ["auth", "--login", "--non-interactive"]);
    }

    #[test]
    fn get_amazon_login_data_logs_the_native_path_line_once_and_never_a_login_data_value() {
        let home = FakeHome::new("nile-native-note-");
        let sink = Arc::new(RecordingLogSink::default());
        let runner = ScriptedRunner::new(vec![(&login_data_text(), ""), (&login_data_text(), "")]);
        let ctx = test_ctx(&home, &sink, runner);
        let noted = AtomicBool::new(false);
        for _ in 0..2 {
            block_on(login_data_noting(
                Some(ctx.clone()),
                host,
                &noted,
                Vec::new(),
            ))
            .unwrap();
        }
        assert_eq!(sink.count_of(GET_AMAZON_LOGIN_DATA_NOTE), 1);
        for line in sink.all() {
            for secret in [
                "synthetic-verifier-0001",
                "synthetic-serial",
                "synthetic-client",
            ] {
                assert!(!line.contains(secret), "a log line holds a value: {line}");
            }
        }
    }

    #[test]
    fn a_rejected_or_failed_answer_logs_no_native_path_line() {
        let home = FakeHome::new("nile-native-nonote-");
        let sink = Arc::new(RecordingLogSink::default());
        // Nile prints something that is not the login data.
        let runner = ScriptedRunner::new(vec![("garbage", "")]);
        let ctx = test_ctx(&home, &sink, runner);
        let noted = AtomicBool::new(false);
        let rejected = block_on(login_data_noting(
            Some(ctx.clone()),
            never_host,
            &noted,
            vec![json!(1)],
        ));
        assert!(rejected.is_err());
        let failed = block_on(login_data_noting(Some(ctx), host, &noted, Vec::new()));
        assert_eq!(failed.unwrap_err(), "nile_login_data:not-login-data");
        assert!(!noted.load(Ordering::SeqCst));
        assert_eq!(sink.count_of(GET_AMAZON_LOGIN_DATA_NOTE), 0);
    }
}
