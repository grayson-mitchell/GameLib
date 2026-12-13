//! The native channels of the `gog` slice (Phase 92.1, 92.1-04, D-21): the GOG-only channels that need no GOG library state,
//! answered by the shell from Rust over the installed `GogCtx`. The sidecar registers none of them (one owner, D-12).
//!
//! `getGogdlVersion` is `gogdl --version` (the crate's `gog_version`).
//!
//! The slice is invoke-only for now, so it has no FIFO worker (92.1-13 adds the sign-in sends). Each handler validates its arguments
//! first, so a bad call is rejected the same way before and after the context is installed, then answers `<op>:not-ready` until
//! [`gog_dispatch::install`] has run. The renderer's arguments never reach a log line or an error: a rejected call is the fixed
//! invalid-args marker (T-92.1-11).

use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use gamelib_gog::ctx::GogCtx;
use gamelib_log::{Level, Prefix};
use serde_json::Value;

use crate::gog_dispatch::gog_ctx;
use crate::launch_dispatch::runner_host;
use crate::native_router::{invalid_args, NativeCtx, NativeFuture};

/// D-53: the line logged, once per boot, the first time a channel answers on the native path, so the app log shows the answer came
/// from Rust and not the sidecar. The text is fixed: the channel name and nothing the answer holds.
const GET_GOGDL_VERSION_NOTE: &str = "getGogdlVersion answered on the native path";
/// Whether the channel has logged its note line in this process.
static GET_GOGDL_VERSION_NOTED: AtomicBool = AtomicBool::new(false);
/// Awaits `answer` and, when it is a successful answer (not a rejected argument, a not-ready context or a failure) and `noted` has
/// not been set, sets it and logs `line` at Info under the Gog prefix through the context. Only the first answer of a process logs;
/// a call with no installed context logs nothing.
async fn noting_first_answer<F>(
    ctx: Option<Arc<GogCtx>>,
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
                ctx.launch.log_sink.general(Prefix::Gog, Level::Info, line);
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

/// The body of the native `getGogdlVersion` handler over a given context and runner host: `gogdl --version`, through the crate's
/// `gog_version` op. Takes no argument. Answers gogdl's output as printed (as the TypeScript did), or `invalid` when the run failed or could not start. `host` is the
/// shell's own facts, taken only once the context is there.
async fn gogdl_version_over(
    ctx: Option<Arc<GogCtx>>,
    host: impl FnOnce() -> Value,
    args: Vec<Value>,
) -> Result<Value, String> {
    parse_no_args("getGogdlVersion", &args)?;
    let ctx = ctx.ok_or_else(|| "gog_version:not-ready".to_string())?;
    gamelib_gog::dispatch("gog_version", &[host()], &ctx).await
}

/// [`gogdl_version_over`] with the D-53 once-per-boot line, over the given once-flag.
async fn gogdl_version_noting(
    ctx: Option<Arc<GogCtx>>,
    host: impl FnOnce() -> Value,
    noted: &AtomicBool,
    args: Vec<Value>,
) -> Result<Value, String> {
    noting_first_answer(
        ctx.clone(),
        noted,
        GET_GOGDL_VERSION_NOTE,
        gogdl_version_over(ctx, host, args),
    )
    .await
}

/// The native `getGogdlVersion` handler (slice `gog`, D-21): the version `gogdl --version` prints.
pub(crate) fn get_gogdl_version(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(gogdl_version_noting(
        gog_ctx().cloned(),
        runner_host,
        &GET_GOGDL_VERSION_NOTED,
        args,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::atomic::AtomicUsize;
    use std::sync::Mutex;

    use gamelib_gog::ctx::Platform;
    use gamelib_gog::runner::{GogRunner, SeamFuture};
    use gamelib_launch::runner::call_runner::{ExecResult, RunnerCallArgs, RunnerHost};
    use gamelib_launch::runner::stream::{LaunchLogSink, OutputSink};
    use gamelib_testutil::FakeHome;
    use serde_json::json;
    use tauri::async_runtime::block_on;

    use crate::gog_dispatch::build_ctx;
    use crate::gog_dispatch::tests::bare_ctx;
    use crate::legendary_dispatch::tests::launch_over;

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

    /// A runner that answers every gogdl call with `stdout` and counts the calls.
    struct CountingRunner {
        stdout: String,
        calls: AtomicUsize,
    }

    impl GogRunner for CountingRunner {
        fn run<'a>(
            &'a self,
            _args: RunnerCallArgs,
            _host: &'a RunnerHost,
            _sink: Arc<dyn OutputSink>,
        ) -> SeamFuture<'a, ExecResult> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let stdout = self.stdout.clone();
            Box::pin(async move {
                ExecResult {
                    stdout,
                    stderr: String::new(),
                    full_command: String::new(),
                    error: None,
                    abort: None,
                }
            })
        }
    }

    /// A context over a fake home whose log sink is `sink` and whose gogdl runner is `runner`.
    fn test_ctx(
        home: &FakeHome,
        sink: &Arc<RecordingLogSink>,
        runner: Arc<CountingRunner>,
    ) -> Arc<GogCtx> {
        // The gogdl binary the runner is asked for: the alternative-binary setting names one, so no bundled binary is looked for.
        std::fs::write(
            home.root().join("config.json"),
            json!({ "version": "v0", "defaultSettings": { "altGogdlBin": "/opt/gogdl/gogdl" } })
                .to_string(),
        )
        .unwrap();
        let launch = Arc::try_unwrap(launch_over(home.root()))
            .ok()
            .expect("the launch context has one owner")
            .with_log_sink(sink.clone());
        Arc::new(build_ctx(Arc::new(launch), Platform::Linux).with_runner(runner))
    }

    fn runner(stdout: &str) -> Arc<CountingRunner> {
        Arc::new(CountingRunner {
            stdout: stdout.to_string(),
            calls: AtomicUsize::new(0),
        })
    }

    fn host() -> Value {
        json!({ "env": { "GAMELIB_TEST": "1" }, "path": "/host/bin" })
    }

    fn never_host() -> Value {
        panic!("a rejected call takes no runner host")
    }

    #[test]
    fn gogdl_version_is_rejected_with_an_argument_and_is_not_ready_before_install() {
        let secret = "SECRET-gogdl-version-argument-5";
        let home = FakeHome::new("gog-native-installed-");
        let installed = bare_ctx(&home);
        for ctx in [None, Some(Arc::clone(&installed))] {
            for args in [vec![json!(secret)], vec![json!({ "x": secret })]] {
                let err = block_on(gogdl_version_over(ctx.clone(), never_host, args)).unwrap_err();
                assert!(err.contains("getGogdlVersion"), "{err}");
                assert!(err.contains("too_big"), "{err}");
                assert!(!err.contains(secret), "{err}");
            }
        }
        assert_eq!(
            block_on(gogdl_version_over(None, never_host, vec![])),
            Err("gog_version:not-ready".to_string())
        );
    }

    #[test]
    fn gogdl_version_answers_the_runs_text_and_logs_the_native_path_line_once() {
        let home = FakeHome::new("gog-native-version-");
        let sink = Arc::new(RecordingLogSink::default());
        let fake = runner("1.3.0\n");
        let ctx = test_ctx(&home, &sink, fake.clone());
        let noted = AtomicBool::new(false);
        for _ in 0..2 {
            let answer = block_on(gogdl_version_noting(
                Some(Arc::clone(&ctx)),
                host,
                &noted,
                vec![],
            ))
            .unwrap();
            assert_eq!(answer, json!("1.3.0\n"));
        }
        assert_eq!(fake.calls.load(Ordering::SeqCst), 2);
        assert_eq!(
            *sink.lines.lock().unwrap(),
            vec![GET_GOGDL_VERSION_NOTE.to_string()],
            "once per boot, not once per call"
        );
    }

    #[test]
    fn a_rejected_or_not_ready_answer_logs_no_native_path_line() {
        let home = FakeHome::new("gog-native-no-note-");
        let sink = Arc::new(RecordingLogSink::default());
        let ctx = test_ctx(&home, &sink, runner(""));
        let noted = AtomicBool::new(false);
        // A rejected argument.
        assert!(block_on(gogdl_version_noting(
            Some(Arc::clone(&ctx)),
            never_host,
            &noted,
            vec![json!(1)]
        ))
        .is_err());
        // No installed context.
        assert!(block_on(gogdl_version_noting(None, never_host, &noted, vec![])).is_err());
        assert!(sink.lines.lock().unwrap().is_empty());
        assert!(!noted.load(Ordering::SeqCst), "the flag stays unset");
    }

    #[test]
    fn the_production_source_never_formats_an_argument_into_a_log_line() {
        let source = include_str!("gog_native.rs");
        let production = &source[..source.find("#[cfg(test)]").unwrap()];
        assert!(!production.contains("format!("));
        assert!(!production.contains("shell_log"));
        assert!(!production.contains("println!"));
        // The answer is the crate's op over the shell's own runner host.
        assert!(production.contains("gamelib_gog::dispatch(\"gog_version\", &[host()], &ctx)"));
    }
}
