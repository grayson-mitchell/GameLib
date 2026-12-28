//! The native channels of the Amazon sign-in (Phase 92.3, 92.3-15, STO-03, D-21): the channels that only Amazon has, answered by the
//! shell from Rust over the installed `NileCtx`. The sidecar registers none of them (one owner, D-12).
//!
//! `getAmazonLoginData` is the PKCE login data the login window needs (the crate's `nile_login_data`). When nile says a stored
//! session is in the way (including a token it can no longer decrypt, the `amazon-sign-in-dead-end` todo) the crate removes the
//! stale `current_user.json` and asks nile again, so the window opens instead of dead-ending.
//!
//! `authAmazon` (`nile_login`) registers the device with the data the window captured: the four register values (strict, each 1 to
//! 4096 UTF-16 units) go to the crate and nothing else, and every failure is `{ status: "failed" }` as the TypeScript answered. A
//! completed sign-in writes the two-field `userData` and the crate's `signedIn` frame reaches the sign-in owner through the tap
//! (`signin_dispatch`), so this file notes nothing. `logoutAmazon` (`nile_logout`) is the crate's sign-out, including the macOS
//! cookie wipe over the shell's login window; a sign-out that left credentials or cookies behind rejects with the crate's fixed word.
//! `getAmazonUserInfo` (`nile_user_data`) is `{ name, user_id }` or `null`, and `getNileVersion` (`nile_version`) is nile's version.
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
use serde_json::{json, Value};

use crate::gog_native::check_text;
use crate::launch_dispatch::runner_host;
use crate::native_router::{invalid_args, NativeCtx, NativeFuture};
use crate::nile_dispatch::nile_ctx;

/// D-53: the line logged, once per boot, the first time a channel answers on the native path, so the app log shows the answer came
/// from Rust and not the sidecar. The text is fixed: the channel name and nothing the answer holds.
const GET_AMAZON_LOGIN_DATA_NOTE: &str = "getAmazonLoginData answered on the native path";
const AUTH_AMAZON_NOTE: &str = "authAmazon answered on the native path";
const LOGOUT_AMAZON_NOTE: &str = "logoutAmazon answered on the native path";
const GET_AMAZON_USER_INFO_NOTE: &str = "getAmazonUserInfo answered on the native path";
const GET_NILE_VERSION_NOTE: &str = "getNileVersion answered on the native path";

/// Whether each channel has logged its note line in this process.
static GET_AMAZON_LOGIN_DATA_NOTED: AtomicBool = AtomicBool::new(false);
static AUTH_AMAZON_NOTED: AtomicBool = AtomicBool::new(false);
static LOGOUT_AMAZON_NOTED: AtomicBool = AtomicBool::new(false);
static GET_AMAZON_USER_INFO_NOTED: AtomicBool = AtomicBool::new(false);
static GET_NILE_VERSION_NOTED: AtomicBool = AtomicBool::new(false);

/// The most UTF-16 units a register value may hold (`nonEmptyString(4096)`, the renderer's schema).
const REGISTER_VALUE_MAX_UTF16: usize = 4096;

/// The four members of the register data the login window captured (`NileRegisterData`), in the order the TypeScript checked them.
const REGISTER_KEYS: [(&str, &str); 4] = [
    ("code", "0.code"),
    ("code_verifier", "0.code_verifier"),
    ("serial", "0.serial"),
    ("client_id", "0.client_id"),
];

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

/// The one argument of `authAmazon`, as `z.tuple([z.strictObject({ code, code_verifier, serial, client_id })])` checked it, each member
/// a non-empty text of at most [`REGISTER_VALUE_MAX_UTF16`] units. Answers the object to hand the crate. The values are credentials, so a
/// rejection names a fixed path and the zod code, never a value.
fn parse_auth_amazon(args: &[Value]) -> Result<Value, String> {
    let channel = "authAmazon";
    let data = match args {
        [data] => data,
        [] => return Err(invalid_args(channel, &["(args)"], &["invalid_type"])),
        _ => return Err(invalid_args(channel, &["(args)"], &["too_big"])),
    };
    let Value::Object(fields) = data else {
        return Err(invalid_args(channel, &["0"], &["invalid_type"]));
    };
    if fields
        .keys()
        .any(|key| !REGISTER_KEYS.iter().any(|(name, _)| key == name))
    {
        return Err(invalid_args(channel, &["0"], &["unrecognized_keys"]));
    }
    let mut checked = serde_json::Map::new();
    for (name, path) in REGISTER_KEYS {
        let Some(value) = fields.get(name) else {
            return Err(invalid_args(channel, &[path], &["invalid_type"]));
        };
        check_text(channel, path, value, 1, REGISTER_VALUE_MAX_UTF16)?;
        checked.insert(name.to_string(), value.clone());
    }
    Ok(Value::Object(checked))
}

/// The failure a sign-in answers: `{ status: "failed" }` (the TypeScript's `{ status: 'failed', user: undefined }`, whose `user` is
/// absent in JSON).
fn failed_answer() -> Value {
    json!({ "status": "failed" })
}

/// A crate failure text reduced to its fixed word (`nile_login:<word>`), or `unknown`: nothing else of a failure reaches a log line.
fn failure_word(error: &str, op: &str) -> String {
    match error
        .strip_prefix(op)
        .and_then(|rest| rest.strip_prefix(':'))
    {
        Some(word)
            if !word.is_empty() && word.chars().all(|c| c.is_ascii_lowercase() || c == '-') =>
        {
            format!("{op}:{word}")
        }
        _ => "unknown".to_string(),
    }
}

/// The body of the native `authAmazon` handler over a given context and runner host: validates the register data (strict, bounded),
/// then runs the crate's `nile_login` (`[data, RunnerHost]`) and answers its `{ status: "done" | "failed", user? }`. Any failure of
/// the call itself (a shutdown, a panic) is `{ status: "failed" }` with one fixed line; a refused code is the crate's own `failed`
/// answer. No register value reaches a log line, an answer or an error.
async fn auth_amazon_over(
    ctx: Option<Arc<NileCtx>>,
    host: impl FnOnce() -> Value,
    args: Vec<Value>,
) -> Result<Value, String> {
    let data = parse_auth_amazon(&args)?;
    let ctx = ctx.ok_or_else(|| "authAmazon:not-ready".to_string())?;
    match gamelib_nile::dispatch("nile_login", &[data, host()], &ctx).await {
        Ok(answer) => Ok(answer),
        Err(error) => {
            let line = format!(
                "authAmazon: the sign-in call failed: {}",
                failure_word(&error, "nile_login")
            );
            ctx.launch
                .log_sink
                .general(Prefix::Nile, Level::Warning, &line);
            Ok(failed_answer())
        }
    }
}

/// [`auth_amazon_over`] with the D-53 once-per-boot line, logged on the first completed sign-in (`status` is `done`), not on a refusal.
async fn auth_amazon_noting(
    ctx: Option<Arc<NileCtx>>,
    host: impl FnOnce() -> Value,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    let result = auth_amazon_over(ctx.clone(), host, args).await;
    if let (Ok(answer), Some(ctx)) = (&result, ctx) {
        if answer.get("status") == Some(&json!("done")) && !noted.swap(true, Ordering::SeqCst) {
            ctx.launch
                .log_sink
                .general(Prefix::Nile, Level::Info, AUTH_AMAZON_NOTE);
        }
    }
    result
}

/// The native `authAmazon` handler (slice `nile`, D-21): signs in with the register data the login window captured.
pub(crate) fn auth_amazon(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(auth_amazon_noting(
        nile_ctx().cloned(),
        runner_host,
        &AUTH_AMAZON_NOTED,
        args,
    ))
}

/// The body of the native `logoutAmazon` handler over a given context and runner host: no argument, then the crate's `nile_logout`
/// (`[RunnerHost]`) runs the whole sign-out (nile, the account file, the caches, the macOS cookie wipe). It answers `null`, or the
/// crate's fixed word (`nile_logout:cookies-remain`, `credentials-remain`, `cancelled`) after the cleanup ran, which rejects: a
/// sign-out never reports success with Amazon credentials or cookies known to remain.
async fn logout_amazon_over(
    ctx: Option<Arc<NileCtx>>,
    host: impl FnOnce() -> Value,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("logoutAmazon", &args)?;
    let ctx = ctx.ok_or_else(|| "logoutAmazon:not-ready".to_string())?;
    gamelib_nile::dispatch("nile_logout", &[host()], &ctx).await
}

/// [`logout_amazon_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn logout_amazon_noting(
    ctx: Option<Arc<NileCtx>>,
    host: impl FnOnce() -> Value,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    noting_first_answer(
        ctx.clone(),
        noted,
        LOGOUT_AMAZON_NOTE,
        logout_amazon_over(ctx, host, args),
    )
    .await
}

/// The native `logoutAmazon` handler (slice `nile`, D-21): signs out of Amazon.
pub(crate) fn logout_amazon(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(logout_amazon_noting(
        nile_ctx().cloned(),
        runner_host,
        &LOGOUT_AMAZON_NOTED,
        args,
    ))
}

/// The body of the native `getAmazonUserInfo` handler over a given context: no argument, then the crate's `nile_user_data` answers
/// `{ name, user_id }` from `current_user.json`, or `null` (the TypeScript's `undefined`) for no account. No runner host, no run.
async fn user_info_over(ctx: Option<Arc<NileCtx>>, args: Vec<Value>) -> Result<Value, String> {
    parse_no_args("getAmazonUserInfo", &args)?;
    let ctx = ctx.ok_or_else(|| "getAmazonUserInfo:not-ready".to_string())?;
    gamelib_nile::dispatch("nile_user_data", &[], &ctx).await
}

/// [`user_info_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn user_info_noting(
    ctx: Option<Arc<NileCtx>>,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    noting_first_answer(
        ctx.clone(),
        noted,
        GET_AMAZON_USER_INFO_NOTE,
        user_info_over(ctx, args),
    )
    .await
}

/// The native `getAmazonUserInfo` handler (slice `nile`, D-21): the signed-in Amazon account's name and id, or `null`.
pub(crate) fn get_amazon_user_info(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(user_info_noting(
        nile_ctx().cloned(),
        &GET_AMAZON_USER_INFO_NOTED,
        args,
    ))
}

/// The body of the native `getNileVersion` handler over a given context and runner host: no argument, then the crate's `nile_version`
/// (`[RunnerHost]`) answers `nile --version`'s trimmed text, or `invalid` when the run failed or could not start.
async fn nile_version_over(
    ctx: Option<Arc<NileCtx>>,
    host: impl FnOnce() -> Value,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("getNileVersion", &args)?;
    let ctx = ctx.ok_or_else(|| "getNileVersion:not-ready".to_string())?;
    gamelib_nile::dispatch("nile_version", &[host()], &ctx).await
}

/// [`nile_version_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn nile_version_noting(
    ctx: Option<Arc<NileCtx>>,
    host: impl FnOnce() -> Value,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    noting_first_answer(
        ctx.clone(),
        noted,
        GET_NILE_VERSION_NOTE,
        nile_version_over(ctx, host, args),
    )
    .await
}

/// The native `getNileVersion` handler (slice `nile`, D-21): the version `nile --version` prints.
pub(crate) fn get_nile_version(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(nile_version_noting(
        nile_ctx().cloned(),
        runner_host,
        &GET_NILE_VERSION_NOTED,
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
    use crate::legendary_dispatch::tests::{launch_over, launch_over_with};
    use crate::nile_dispatch::build_ctx;
    use crate::signin_dispatch::tests::ActiveTap;
    use crate::signin_dispatch::Forward;
    use gamelib_engine::sinks::EngineUi;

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
        // A file nile reads: its token is the one it cannot decrypt, so it answers "already logged in" (a file nile cannot
        // parse at all crashes it, and is removed before the first run: the next test).
        write_account(&ctx);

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
            "the stale account file is removed"
        );
        assert_eq!(answer["client_id"], "synthetic-client");
        assert_eq!(answer["serial"], "synthetic-serial");
        assert!(answer["url"].as_str().unwrap().starts_with("https://"));
        assert_eq!(runner.calls().len(), 2, "nile is asked once more");
        assert_eq!(runner.calls()[0], ["auth", "--login", "--non-interactive"]);
    }

    #[test]
    fn get_amazon_login_data_over_a_damaged_account_file_removes_it_before_nile_runs() {
        let home = FakeHome::new("nile-native-damaged-");
        let sink = Arc::new(RecordingLogSink::default());
        // One scripted answer: nile is asked once, because the file it would crash on is gone before the first run.
        let runner = ScriptedRunner::new(vec![(&login_data_text(), "")]);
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
            "the damaged account file is removed"
        );
        assert_eq!(answer["client_id"], "synthetic-client");
        assert_eq!(runner.calls().len(), 1, "nile runs once");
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

    /// The register data a login window captures (synthetic credentials).
    fn register_data() -> Value {
        json!({
            "code": "SECRET-code-31337",
            "code_verifier": "SECRET-verifier-31337",
            "serial": "SECRET-serial-31337",
            "client_id": "SECRET-client-31337",
        })
    }

    const REGISTER_SECRETS: [&str; 4] = [
        "SECRET-code-31337",
        "SECRET-verifier-31337",
        "SECRET-serial-31337",
        "SECRET-client-31337",
    ];

    const REGISTER_SUCCESS: &str =
        "INFO [AUTH_MANAGER]: Succesfully registered a device\nINFO [CLI]: done";

    fn write_account(ctx: &NileCtx) {
        std::fs::create_dir_all(&ctx.paths.nile_config).unwrap();
        std::fs::write(
            &ctx.paths.user_json,
            json!({ "name": "Player One", "user_id": "amzn-1" }).to_string(),
        )
        .unwrap();
        // The token file of a signed-in account: `<md5("amzn-1")>.enc`.
        std::fs::write(
            ctx.paths
                .nile_config
                .join("b8d45d7b098ab72c365099d2b2b25b0f.enc"),
            "never read",
        )
        .unwrap();
    }

    #[test]
    fn auth_amazon_rejects_every_malformed_payload_with_the_marker_and_never_echoes_a_value() {
        let big = "x".repeat(REGISTER_VALUE_MAX_UTF16 + 1);
        let with = |key: &str, value: Value| {
            let mut data = register_data();
            data[key] = value;
            vec![data]
        };
        let without = |key: &str| {
            let mut data = register_data();
            data.as_object_mut().unwrap().remove(key);
            vec![data]
        };
        let mut extra = register_data();
        extra["extra"] = json!(1);
        let cases: Vec<(&str, Vec<Value>)> = vec![
            ("no argument", vec![]),
            ("null", vec![Value::Null]),
            ("a text", vec![json!("SECRET-code-31337")]),
            ("two arguments", vec![register_data(), register_data()]),
            ("a missing code", without("code")),
            ("a missing verifier", without("code_verifier")),
            ("a missing serial", without("serial")),
            ("a missing client", without("client_id")),
            ("an empty code", with("code", json!(""))),
            ("an empty client", with("client_id", json!(""))),
            ("a number", with("serial", json!(7))),
            ("an over-long code", with("code", json!(big.clone()))),
            ("an over-long client", with("client_id", json!(big))),
            ("an extra member", vec![extra]),
        ];
        let home = FakeHome::new("nile-native-auth-bad-");
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = test_ctx(&home, &sink, ScriptedRunner::new(vec![]));
        for (label, args) in cases {
            for ctx in [None, Some(ctx.clone())] {
                let err = block_on(auth_amazon_over(ctx, never_host, args.clone())).unwrap_err();
                assert!(err.starts_with(IPC_INVALID_ARGS_MARKER), "{label}: {err}");
                for secret in REGISTER_SECRETS {
                    assert!(!err.contains(secret), "{label}: the answer echoed a value");
                }
            }
        }
        // A payload at the bound (4096 UTF-16 units) is valid and, with no context, not ready.
        let mut at_bound = register_data();
        at_bound["code"] = json!("x".repeat(REGISTER_VALUE_MAX_UTF16));
        assert_eq!(
            block_on(auth_amazon_over(None, never_host, vec![at_bound])).unwrap_err(),
            "authAmazon:not-ready"
        );
        assert!(sink.all().is_empty(), "a rejected call logged");
    }

    #[test]
    fn auth_amazon_signs_in_over_a_scripted_register_and_logs_the_native_path_line_once_without_a_value(
    ) {
        let home = FakeHome::new("nile-native-auth-");
        let sink = Arc::new(RecordingLogSink::default());
        let runner = ScriptedRunner::new(vec![("", REGISTER_SUCCESS), ("", REGISTER_SUCCESS)]);
        let ctx = test_ctx(&home, &sink, runner.clone());
        write_account(&ctx);
        let noted = AtomicBool::new(false);
        for _ in 0..2 {
            let answer = block_on(auth_amazon_noting(
                Some(ctx.clone()),
                host,
                &noted,
                vec![register_data()],
            ))
            .unwrap();
            assert_eq!(answer["status"], "done");
            assert_eq!(answer["user"]["user_id"], "amzn-1");
            assert_eq!(answer["user"]["name"], "Player One");
        }
        assert_eq!(sink.count_of(AUTH_AMAZON_NOTE), 1);
        assert_eq!(runner.calls().len(), 2);
        // The register values reach the run (as arguments), and nothing that was logged or answered holds one.
        for line in sink.all() {
            for secret in REGISTER_SECRETS {
                assert!(!line.contains(secret), "a log line holds a value: {line}");
            }
        }
    }

    #[test]
    fn auth_amazon_answers_failed_for_a_refused_register_and_logs_no_native_path_line() {
        let home = FakeHome::new("nile-native-auth-refused-");
        let sink = Arc::new(RecordingLogSink::default());
        // Nile refuses the code and echoes it.
        let runner = ScriptedRunner::new(vec![(
            "",
            "ERROR [AUTH_MANAGER]: invalid code SECRET-code-31337",
        )]);
        let ctx = test_ctx(&home, &sink, runner);
        let noted = AtomicBool::new(false);
        let answer = block_on(auth_amazon_noting(
            Some(ctx),
            host,
            &noted,
            vec![register_data()],
        ))
        .unwrap();
        assert_eq!(answer["status"], "failed");
        assert!(answer.get("user").is_none());
        assert!(!noted.load(Ordering::SeqCst));
        assert_eq!(sink.count_of(AUTH_AMAZON_NOTE), 0);
        for line in sink.all() {
            for secret in REGISTER_SECRETS {
                assert!(!line.contains(secret), "a log line holds a value: {line}");
            }
        }
    }

    #[test]
    fn logout_amazon_rejects_an_argument_is_not_ready_before_install_and_signs_out_over_a_scripted_run(
    ) {
        for args in [vec![json!(1)], vec![json!("x")], vec![Value::Null]] {
            let err = block_on(logout_amazon_over(None, never_host, args)).unwrap_err();
            assert!(err.starts_with(IPC_INVALID_ARGS_MARKER), "{err}");
        }
        assert_eq!(
            block_on(logout_amazon_over(None, never_host, Vec::new())).unwrap_err(),
            "logoutAmazon:not-ready"
        );

        let home = FakeHome::new("nile-native-logout-");
        let sink = Arc::new(RecordingLogSink::default());
        let runner = ScriptedRunner::new(vec![("", "")]);
        let ctx = test_ctx(&home, &sink, runner.clone());
        write_account(&ctx);
        let noted = AtomicBool::new(false);
        let answer = block_on(logout_amazon_noting(
            Some(ctx.clone()),
            host,
            &noted,
            Vec::new(),
        ))
        .unwrap();
        assert_eq!(answer, Value::Null);
        assert!(!ctx.paths.user_json.exists(), "the account file stays");
        assert_eq!(
            runner.calls(),
            vec![vec!["auth".to_string(), "--logout".to_string()]]
        );
        assert_eq!(sink.count_of(LOGOUT_AMAZON_NOTE), 1);
    }

    #[test]
    fn get_amazon_user_info_answers_the_stored_account_or_null_and_rejects_an_argument() {
        for args in [vec![json!(1)], vec![json!("x")], vec![Value::Null]] {
            let err = block_on(user_info_over(None, args)).unwrap_err();
            assert!(err.starts_with(IPC_INVALID_ARGS_MARKER), "{err}");
        }
        assert_eq!(
            block_on(user_info_over(None, Vec::new())).unwrap_err(),
            "getAmazonUserInfo:not-ready"
        );
        let home = FakeHome::new("nile-native-userinfo-");
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = test_ctx(&home, &sink, ScriptedRunner::new(vec![]));
        let noted = AtomicBool::new(false);
        // No account: null.
        let none = block_on(user_info_noting(Some(ctx.clone()), &noted, Vec::new())).unwrap();
        assert_eq!(none, Value::Null);
        write_account(&ctx);
        let some = block_on(user_info_noting(Some(ctx), &noted, Vec::new())).unwrap();
        assert_eq!(some, json!({ "name": "Player One", "user_id": "amzn-1" }));
        assert_eq!(sink.count_of(GET_AMAZON_USER_INFO_NOTE), 1);
    }

    #[test]
    fn get_nile_version_answers_the_trimmed_version_or_invalid_and_rejects_an_argument() {
        for args in [vec![json!(1)], vec![json!("x")], vec![Value::Null]] {
            let err = block_on(nile_version_over(None, never_host, args)).unwrap_err();
            assert!(err.starts_with(IPC_INVALID_ARGS_MARKER), "{err}");
        }
        assert_eq!(
            block_on(nile_version_over(None, never_host, Vec::new())).unwrap_err(),
            "getNileVersion:not-ready"
        );
        let home = FakeHome::new("nile-native-version-");
        let sink = Arc::new(RecordingLogSink::default());
        let runner = ScriptedRunner::new(vec![("1.2.0\n", "")]);
        let ctx = test_ctx(&home, &sink, runner.clone());
        let noted = AtomicBool::new(false);
        let answer = block_on(nile_version_noting(
            Some(ctx.clone()),
            host,
            &noted,
            Vec::new(),
        ))
        .unwrap();
        assert_eq!(answer, json!("1.2.0"));
        assert_eq!(runner.calls(), vec![vec!["--version".to_string()]]);
        assert_eq!(sink.count_of(GET_NILE_VERSION_NOTE), 1);
        // A run that fails answers `invalid`, as the TypeScript did.
        let failing = block_on(nile_version_over(Some(ctx), host, Vec::new())).unwrap();
        assert_eq!(failing, json!("invalid"));
    }

    /// What the crate's frames meet in the shell, the sign-in owner's tap exactly as `engine_dispatch::observe_shell_frame` does: a frame
    /// the owner consumes goes no further, the rest is recorded as forwarded.
    struct TapUi {
        tap: Arc<ActiveTap>,
        forwarded: Mutex<Vec<String>>,
    }

    impl EngineUi for TapUi {
        fn notify(&self, _title: &str, _body: &str) {}
        fn show_dialog(&self, _title: &str, _body: &str, _kind: &str, _ack_id: &str) -> bool {
            false
        }
        fn raise_main_window(&self) {}
        fn send_shell_frame(&self, channel: &str, args: Vec<Value>) {
            if self.tap.observe(channel, &args) == Forward::Yes {
                self.forwarded.lock().unwrap().push(channel.to_string());
            }
        }
    }

    /// [`test_ctx`] with `ui` as the engine's UI, so the crate's frames reach it.
    fn test_ctx_with_ui(
        home: &FakeHome,
        sink: &Arc<RecordingLogSink>,
        runner: Arc<ScriptedRunner>,
        ui: Arc<dyn EngineUi>,
    ) -> Arc<NileCtx> {
        std::fs::write(
            home.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altNileBin": "/opt/nile/nile" } })
                .to_string(),
        )
        .unwrap();
        let launch = Arc::try_unwrap(launch_over_with(home.root(), Some(ui)))
            .ok()
            .expect("the launch context has one owner")
            .with_log_sink(sink.clone());
        Arc::new(
            build_ctx(Arc::new(launch), gamelib_nile::ctx::Platform::Linux).with_runner(runner),
        )
    }

    /// 92.3-15 proof, in place of the dev-app check: a native `authAmazon` that succeeds writes the two-field `userData`, and the crate's
    /// `signedIn` frame, sent through the app's own tap, leaves Amazon healthy in the outcome map that the native `getSignInProbeOutcomes`
    /// answers. The frame is consumed (the sidecar is not told twice), and a native `logoutAmazon` drops the entry the same way.
    #[test]
    fn a_native_amazon_sign_in_reaches_the_sign_in_owner_through_the_tap_and_the_native_outcome_answer(
    ) {
        let home = FakeHome::new("nile-native-e2e-");
        let tap = Arc::new(ActiveTap::over(&home));
        let ui = Arc::new(TapUi {
            tap: tap.clone(),
            forwarded: Mutex::new(Vec::new()),
        });
        let sink = Arc::new(RecordingLogSink::default());
        let runner = ScriptedRunner::new(vec![("", REGISTER_SUCCESS), ("", "")]);
        let ctx = test_ctx_with_ui(&home, &sink, runner, ui.clone());
        write_account(&ctx);

        // Before: nothing is recorded for Amazon.
        assert_eq!(tap.outcomes_answer().unwrap(), json!({}));

        let noted = AtomicBool::new(false);
        let answer = block_on(auth_amazon_noting(
            Some(ctx.clone()),
            host,
            &noted,
            vec![register_data()],
        ))
        .unwrap();
        assert_eq!(answer["status"], "done");
        assert_eq!(
            answer["user"],
            json!({ "name": "Player One", "user_id": "amzn-1" })
        );

        // The account copy is exactly the two fields (no token, no email).
        let stored = gamelib_nile::library::stores::config_store(&ctx)
            .ok()
            .and_then(|store| store.get(gamelib_nile::library::stores::USER_DATA_KEY))
            .expect("userData is stored");
        assert_eq!(
            stored,
            gamelib_store::json::Json::from(json!({ "name": "Player One", "user_id": "amzn-1" }))
        );

        // The owner saw the `signedIn` frame: Amazon is healthy, and the native outcome answer says so.
        assert_eq!(tap.outcomes_answer().unwrap(), json!({ "nile": "healthy" }));
        assert!(
            ui.forwarded.lock().unwrap().is_empty(),
            "the owner consumes the Amazon frame"
        );

        // A native sign-out drops the entry through the same tap.
        let out = block_on(logout_amazon_over(Some(ctx), host, Vec::new())).unwrap();
        assert_eq!(out, Value::Null);
        assert_eq!(tap.outcomes_answer().unwrap(), json!({}));
        assert!(ui.forwarded.lock().unwrap().is_empty());
    }

    /// A runner whose one nile run prints `stderr` through the output stream, as a real `library sync` does: the crate's
    /// verdict reads the streamed text, not the settled result.
    struct StreamingRunner {
        stderr: &'static str,
    }

    impl NileRunner for StreamingRunner {
        fn run<'a>(
            &'a self,
            _args: RunnerCallArgs,
            _host: &'a RunnerHost,
            sink: Arc<dyn OutputSink>,
        ) -> SeamFuture<'a, ExecResult> {
            sink.chunk(gamelib_core::process::Pipe::Stderr, self.stderr);
            Box::pin(async move {
                ExecResult {
                    stdout: String::new(),
                    stderr: self.stderr.to_string(),
                    full_command: String::new(),
                    error: None,
                    abort: None,
                }
            })
        }
    }

    /// 92.3 CR-01 proof, end to end: Amazon latched `expired` (the renderer is told so), then the crate's real `nile_refresh`
    /// runs a clean `library sync`. Its `healthy` verdict frame goes through the app's own tap to the sign-in owner, the one
    /// writer, which clears the flag and leaves the renderer's outcome at `healthy`, not `expired`.
    #[test]
    fn a_healthy_library_refresh_after_an_expired_latch_leaves_amazon_healthy_for_the_renderer() {
        let home = FakeHome::new("nile-native-refresh-verdict-");
        // The owner opens Amazon's flag through this context's config store, as production does, so a second writer in the
        // crate would be seen here (the bug: the owner found the flag already cleared and never published `healthy`).
        let slot = Arc::new(std::sync::OnceLock::new());
        let tap = Arc::new(ActiveTap::over_nile(&home, slot.clone()));
        let ui = Arc::new(TapUi {
            tap: tap.clone(),
            forwarded: Mutex::new(Vec::new()),
        });
        let sink = Arc::new(RecordingLogSink::default());
        std::fs::write(
            home.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altNileBin": "/opt/nile/nile" } })
                .to_string(),
        )
        .unwrap();
        let launch = Arc::try_unwrap(launch_over_with(home.root(), Some(ui.clone())))
            .ok()
            .expect("the launch context has one owner")
            .with_log_sink(sink.clone());
        let ctx = Arc::new(
            build_ctx(Arc::new(launch), gamelib_nile::ctx::Platform::Linux).with_runner(Arc::new(
                StreamingRunner {
                    stderr: "INFO [LIBRARY]:\t Synchronizing library\nINFO [LIBRARY]:\t Successfully synced the library\n",
                },
            )),
        );
        assert!(slot.set(ctx.clone()).is_ok());
        write_account(&ctx);

        // The latch, as a probe pass or an earlier sync left it: the renderer reads `nile: expired`.
        let expired = json!({ "kind": "verdict", "outcome": "expired" });
        assert_eq!(tap.observe("nileSignInChanged", &[expired]), Forward::No);
        assert_eq!(tap.flag(gamelib_signin::VerdictStore::Nile), Some(true));
        assert_eq!(tap.outcomes_answer().unwrap(), json!({ "nile": "expired" }));

        block_on(gamelib_nile::dispatch("nile_refresh", &[host()], &ctx)).unwrap();

        assert_eq!(tap.outcomes_answer().unwrap(), json!({ "nile": "healthy" }));
        assert_eq!(tap.flag(gamelib_signin::VerdictStore::Nile), None);
        assert!(!gamelib_nile::library::stores::expired(&ctx));
        assert!(
            ui.forwarded
                .lock()
                .unwrap()
                .iter()
                .all(|c| c != "nileSignInChanged"),
            "the owner consumes the verdict frame"
        );
    }

    /// 92.3-15 proof: a signed-in Amazon account survives a restart. A second context over the same profile (a restarted GameLib) answers
    /// the native `getAmazonUserInfo` with the same two fields, and the crate's `nile_is_logged_in` is true.
    #[test]
    fn a_second_context_over_the_same_profile_answers_the_same_account_and_is_logged_in() {
        let home = FakeHome::new("nile-native-restart-");
        let sink = Arc::new(RecordingLogSink::default());
        let first = test_ctx(
            &home,
            &sink,
            ScriptedRunner::new(vec![("", REGISTER_SUCCESS)]),
        );
        write_account(&first);
        let noted = AtomicBool::new(false);
        let done = block_on(auth_amazon_noting(
            Some(first.clone()),
            host,
            &noted,
            vec![register_data()],
        ))
        .unwrap();
        assert_eq!(done["status"], "done");
        drop(first);

        let second = test_ctx(&home, &sink, ScriptedRunner::new(vec![]));
        let account = block_on(user_info_over(Some(second.clone()), Vec::new())).unwrap();
        assert_eq!(
            account,
            json!({ "name": "Player One", "user_id": "amzn-1" })
        );
        let logged_in =
            block_on(gamelib_nile::dispatch("nile_is_logged_in", &[], &second)).unwrap();
        assert_eq!(logged_in, json!(true));
    }
}
