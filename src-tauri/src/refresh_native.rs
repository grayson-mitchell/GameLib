//! The production Rust library refresh (98.2-15, ROADMAP 98.2 SC2): `gamelib_app::refresh` over the shell's ports.
//!
//! One body, [`refresh_with`]: the settings barrier, then the whole orchestration on a plain thread (the store refreshes
//! drive the runtime themselves) holding a `Shutdown` registrant until it returns. Every call into the rest of the shell
//! goes through [`RefreshShell`], so a test reaches no store. [`refresh_in_process`] is the body over the running app,
//! and [`refresh_library`] is the renderer's `refreshLibrary` invoke over it (98.2-16).
//!
//! Each store's refresh is the shell's own `rustInvoke` body, called in process, so both routes build the same
//! arguments. In the all-runners branch each store has its own thread. No log line carries renderer text except the
//! unknown runner's, as the TypeScript wrote it.

use super::*;

use gamelib_app::refresh::{exec_reply, Level as LineLevel, Line, RefreshPorts};
use gamelib_app::uninstall::Runner;
use gamelib_core::shutdown::Shutdown;
use gamelib_log::{Level, Prefix};
use serde_json::{json, Value};

use crate::native_router::{invalid_args, on_plain_thread, NativeCtx, NativeFuture};
use crate::settings_native::settings_barrier;

/// The registrant one refresh holds from before its thread starts until the body returns.
const REGISTRANT: &str = "app-refresh";

/// What a refresh answers once exit has begun: no store run starts then.
const SHUTTING_DOWN: &str = "refresh:shutting-down";

/// What a refresh calls in the rest of the shell. Production is [`ProdShell`]; a test records the calls.
pub(crate) trait RefreshShell: Send + Sync {
    /// `steamsvc_note_refresh_trigger` with `{ runner, origin }`.
    fn note_trigger(&self, trigger: &Value) -> Result<(), String>;
    /// One store's refresh op, answering its reply.
    fn run_store_op(&self, op: &'static str) -> Result<Value, String>;
    /// `humble_recompute_ownership`.
    fn recompute_humble(&self) -> Result<(), String>;
}

/// The GOG refresh over a given context and host: the `rustInvoke` arm's own body, whose `prepare_call` builds
/// `[{ disableLogs }]` from the stored setting and appends the runner host.
pub(crate) fn gog_refresh_over(
    ctx: Option<&Arc<gamelib_gog::ctx::GogCtx>>,
    host: impl FnOnce() -> Value,
) -> Result<Value, String> {
    gog_dispatch::rpc_gog_op_over(ctx, "gog_refresh", &[], host)
}

/// The shell's own bodies.
struct ProdShell;

impl RefreshShell for ProdShell {
    fn note_trigger(&self, trigger: &Value) -> Result<(), String> {
        steamsvc_dispatch::rpc_steamsvc_note_refresh_trigger(std::slice::from_ref(trigger))
            .map(|_| ())
    }

    fn run_store_op(&self, op: &'static str) -> Result<Value, String> {
        match op {
            "gog_refresh" => {
                gog_refresh_over(gog_dispatch::gog_ctx(), launch_dispatch::runner_host)
            }
            "legendary_refresh" => legendary_dispatch::rpc_legendary_op(op, &[]),
            "nile_refresh" => nile_dispatch::rpc_nile_op(op, &[]),
            // Takes no argument: Rust reads the folders and the apps in flight itself (98.2-14), from the disk.
            "steamsvc_refresh" => steamsvc_dispatch::rpc_steamsvc_refresh(&[]),
            _ => Err(format!("refresh: no store op {op}")),
        }
    }

    fn recompute_humble(&self) -> Result<(), String> {
        humble_dispatch::rpc_humble_recompute_ownership(&[]).map(|_| ())
    }
}

/// What a refresh runs over.
pub(crate) struct RefreshEnv {
    /// Every call into the shell.
    pub(crate) shell: Arc<dyn RefreshShell>,
    /// The native context the settings barrier waits on; without one there is nothing to wait for.
    pub(crate) native: Option<Arc<NativeCtx>>,
    /// Where the registrant is held: `global()` in the app.
    pub(crate) shutdown: Shutdown,
}

/// `RefreshPorts` over the shell.
struct ProdPorts<'a> {
    shell: &'a dyn RefreshShell,
}

fn log_prefix(store: Option<Runner>) -> Prefix {
    match store {
        None => Prefix::Backend,
        Some(Runner::Legendary) => Prefix::Legendary,
        Some(Runner::Gog) => Prefix::Gog,
        Some(Runner::Nile) => Prefix::Nile,
        Some(Runner::Sideload) => Prefix::Sideload,
        Some(Runner::Steam) => Prefix::Steam,
    }
}

impl ProdPorts<'_> {
    /// One store's op and the check of its `{ stdout, stderr }`.
    fn store_op(&self, op: &'static str) -> Result<(), String> {
        let reply = self.shell.run_store_op(op)?;
        exec_reply(op, Some(&reply))
    }
}

impl RefreshPorts for ProdPorts<'_> {
    fn note_trigger(&self, runner: Option<&str>, origin: Option<&str>) {
        let trigger = json!({ "runner": runner, "origin": origin });
        // No grant armed is a deferred Steam Refresh, never a failed refresh of another store. The error is a fixed word.
        if let Err(error) = self.shell.note_trigger(&trigger) {
            gamelib_log::log(
                Prefix::Steam,
                Level::Warning,
                &format!("Steam: noting the refresh trigger failed ({error})"),
            );
        }
    }

    fn refresh(&self, runner: Runner) -> Result<(), String> {
        match runner {
            Runner::Sideload => {
                gamelib_log::log(
                    Prefix::General,
                    Level::Warning,
                    "refresh not implemented on Sideload Library Manager",
                );
                Ok(())
            }
            Runner::Legendary => {
                gamelib_log::log(Prefix::Legendary, Level::Info, "Refreshing library...");
                self.store_op("legendary_refresh")
            }
            Runner::Gog => self.store_op("gog_refresh"),
            Runner::Nile => self.store_op("nile_refresh"),
            Runner::Steam => {
                let reply = self.shell.run_store_op("steamsvc_refresh")?;
                exec_reply("steamsvc_refresh", reply.get("exec"))
            }
        }
    }

    fn refresh_together(&self, runners: &[Runner]) -> Vec<Result<(), String>> {
        thread::scope(|scope| {
            let runs: Vec<_> = runners
                .iter()
                .map(|runner| scope.spawn(|| self.refresh(*runner)))
                .collect();
            runs.into_iter()
                // A store that panicked is one failed store, not a failed call.
                .map(|run| {
                    run.join()
                        .unwrap_or_else(|_| Err("refresh: panic".to_string()))
                })
                .collect()
        })
    }

    fn recompute_humble(&self) -> Result<(), String> {
        self.shell.recompute_humble()
    }

    fn log(&self, line: &Line) {
        let level = match line.level {
            LineLevel::Info => Level::Info,
            LineLevel::Warning => Level::Warning,
        };
        let text = match &line.error {
            Some(error) => format!("{} {error}", line.message),
            None => line.message.clone(),
        };
        gamelib_log::log(log_prefix(line.store), level, &text);
    }
}

// ---------------------------------------------------------------------------------------------
// The body
// ---------------------------------------------------------------------------------------------

/// One refresh over `env`: the settings barrier, then the orchestration on a plain thread holding a registrant until it
/// returns.
pub(crate) async fn refresh_with(
    env: RefreshEnv,
    runner: Option<String>,
    origin: Option<String>,
) -> Result<(), String> {
    if let Some(native) = &env.native {
        settings_barrier(native).await?;
    }
    let registrant = env.shutdown.register(REGISTRANT);
    if env.shutdown.token().is_cancelled() {
        return Err(SHUTTING_DOWN.to_string());
    }
    on_plain_thread("refresh", move || {
        let _held = registrant;
        let ports = ProdPorts {
            shell: env.shell.as_ref(),
        };
        gamelib_app::refresh::refresh(runner.as_deref(), origin.as_deref(), &ports)
    })
    .await?
}

/// The native context the boot built.
static NATIVE: OnceLock<Arc<NativeCtx>> = OnceLock::new();

/// Keeps the native context for [`refresh_in_process`]. Called once from `run_setup`; a second call is ignored.
pub(crate) fn install(native: Arc<NativeCtx>) {
    let _ = NATIVE.set(native);
}

/// [`refresh_with`] over the running app. `runner` is one store's name, `"all"` or none; `origin` is the label of what
/// asked, which Steam's own allow-list reads (D-66.3-13).
pub(crate) async fn refresh_in_process(
    runner: Option<String>,
    origin: Option<String>,
) -> Result<(), String> {
    let env = RefreshEnv {
        shell: Arc::new(ProdShell),
        native: NATIVE.get().cloned(),
        shutdown: gamelib_core::shutdown::global().clone(),
    };
    refresh_with(env, runner, origin).await
}

// ---------------------------------------------------------------------------------------------
// The channel
// ---------------------------------------------------------------------------------------------

/// The longest runner argument and the longest origin label, in UTF-16 units (`nativeChannels.json`).
const RUNNER_MAX_UTF16: usize = 64;
const ORIGIN_MAX_UTF16: usize = 256;

/// The runner and the origin of one `refreshLibrary` call.
type ChannelRequest = (Option<String>, Option<String>);

/// Decodes `[library?, origin?]`: two optional bounded strings. A JSON `null` is an absent argument (the renderer's
/// "every store" call arrives as `[null, ...]`). Which store names exist is the body's, so an unknown one is named there.
fn refresh_channel_request(args: &[Value]) -> Result<ChannelRequest, (&'static str, &'static str)> {
    if args.len() > 2 {
        return Err(("(args)", "too_big"));
    }
    let text = |index: usize, path: &'static str, max: usize| match args.get(index) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(word)) if word.encode_utf16().count() <= max => Ok(Some(word.clone())),
        Some(Value::String(_)) => Err((path, "too_big")),
        Some(_) => Err((path, "invalid_type")),
    };
    Ok((
        text(0, "0", RUNNER_MAX_UTF16)?,
        text(1, "1", ORIGIN_MAX_UTF16)?,
    ))
}

/// `refreshLibrary` over the body `run`: decode, run, answer nothing.
async fn refresh_channel<F>(
    args: &[Value],
    run: impl FnOnce(Option<String>, Option<String>) -> F,
) -> Result<Value, String>
where
    F: std::future::Future<Output = Result<(), String>>,
{
    let (runner, origin) = refresh_channel_request(args)
        .map_err(|(path, code)| invalid_args("refreshLibrary", &[path], &[code]))?;
    run(runner, origin).await?;
    Ok(Value::Null)
}

/// `refreshLibrary`: the renderer's library refresh (98.2-16). It resolves once every store it named has run.
pub(crate) fn refresh_library(_ctx: Arc<NativeCtx>, args: Vec<Value>) -> NativeFuture {
    Box::pin(async move { refresh_channel(&args, refresh_in_process).await })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// A shell that records every call and answers a clean reply unless the test says otherwise.
    #[derive(Default)]
    struct Recording {
        calls: Mutex<Vec<String>>,
        /// The ops whose call rejects.
        rejects: Vec<&'static str>,
        /// The reply an op answers instead of a clean one.
        replies: Vec<(&'static str, Value)>,
        note_fails: bool,
        humble_fails: bool,
        /// Records who held a registrant while the first store op ran (the drain cancels the token).
        watch: Option<Shutdown>,
        held: Mutex<Vec<String>>,
    }

    impl Recording {
        fn call(&self, call: impl Into<String>) {
            self.calls.lock().unwrap().push(call.into());
        }

        fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl RefreshShell for Recording {
        fn note_trigger(&self, trigger: &Value) -> Result<(), String> {
            self.call(format!("note {trigger}"));
            if self.note_fails {
                Err("steamsvc:not-ready".to_string())
            } else {
                Ok(())
            }
        }

        fn run_store_op(&self, op: &'static str) -> Result<Value, String> {
            self.call(op);
            if let Some(shutdown) = &self.watch {
                let held = shutdown.drain(Duration::from_millis(1));
                *self.held.lock().unwrap() = held.iter().map(ToString::to_string).collect();
            }
            if self.rejects.contains(&op) {
                return Err(format!("{op}:failed"));
            }
            if let Some((_, reply)) = self.replies.iter().find(|(name, _)| *name == op) {
                return Ok(reply.clone());
            }
            let exec = json!({ "stdout": "", "stderr": "" });
            Ok(if op == "steamsvc_refresh" {
                json!({ "exec": exec })
            } else {
                exec
            })
        }

        fn recompute_humble(&self) -> Result<(), String> {
            self.call("humble");
            if self.humble_fails {
                Err("humble_recompute_ownership:not-ready".to_string())
            } else {
                Ok(())
            }
        }
    }

    fn run(
        shell: &Arc<Recording>,
        shutdown: &Shutdown,
        runner: Option<&str>,
    ) -> Result<(), String> {
        let env = RefreshEnv {
            shell: shell.clone(),
            native: None,
            shutdown: shutdown.clone(),
        };
        tauri::async_runtime::block_on(refresh_with(env, runner.map(str::to_string), None))
    }

    const NOTE_ALL: &str = r#"note {"origin":null,"runner":"all"}"#;

    /// The note first, the recompute last, and between them the stores in whatever order their threads ran.
    fn assert_every_store(calls: &[String], note: &str) {
        assert_eq!(calls.first().map(String::as_str), Some(note), "{calls:?}");
        assert_eq!(
            calls.last().map(String::as_str),
            Some("humble"),
            "{calls:?}"
        );
        let mut stores = calls[1..calls.len() - 1].to_vec();
        stores.sort();
        assert_eq!(
            stores,
            [
                "gog_refresh",
                "legendary_refresh",
                "nile_refresh",
                "steamsvc_refresh"
            ]
        );
    }

    #[test]
    fn refresh_native_an_unknown_runner_is_the_typescript_error_and_reaches_no_store() {
        for runner in ["bogus", "", "constructor", "__proto__", "Steam"] {
            let shell = Arc::new(Recording::default());
            assert_eq!(
                run(&shell, &Shutdown::new(), Some(runner)),
                Err(format!("refreshLibrary: unknown runner '{runner}'"))
            );
            let calls = shell.calls();
            assert_eq!(calls.len(), 1, "the note alone: {calls:?}");
            assert!(calls[0].starts_with("note "));
        }
    }

    /// The production entry point, over the production shell: an unknown name reaches no store, so no store context is
    /// needed (the trigger note finds no Steam services in this binary, or arms nothing for a named non-Steam runner).
    #[test]
    fn refresh_native_in_process_rejects_an_unknown_runner() {
        assert_eq!(
            tauri::async_runtime::block_on(refresh_in_process(
                Some("constructor".to_string()),
                None
            )),
            Err("refreshLibrary: unknown runner 'constructor'".to_string())
        );
    }

    #[test]
    fn refresh_native_all_runs_every_store_and_one_failure_still_resolves() {
        let shell = Arc::new(Recording {
            rejects: vec!["gog_refresh"],
            ..Recording::default()
        });
        assert_eq!(run(&shell, &Shutdown::new(), Some("all")), Ok(()));
        assert_every_store(&shell.calls(), NOTE_ALL);

        // No runner is every store too.
        let shell = Arc::new(Recording::default());
        assert_eq!(run(&shell, &Shutdown::new(), None), Ok(()));
        assert_every_store(&shell.calls(), r#"note {"origin":null,"runner":null}"#);
    }

    #[test]
    fn refresh_native_one_store_runs_its_own_op_and_only_steam_is_followed_by_the_recompute() {
        for (runner, ops) in [
            ("sideload", vec![]),
            ("gog", vec!["gog_refresh"]),
            ("legendary", vec!["legendary_refresh"]),
            ("nile", vec!["nile_refresh"]),
            ("steam", vec!["steamsvc_refresh", "humble"]),
        ] {
            let shell = Arc::new(Recording::default());
            assert_eq!(run(&shell, &Shutdown::new(), Some(runner)), Ok(()));
            assert_eq!(shell.calls()[1..], ops, "{runner}");
        }
    }

    #[test]
    fn refresh_native_one_stores_failure_is_the_error_and_skips_the_recompute() {
        for (runner, op) in [
            ("gog", "gog_refresh"),
            ("legendary", "legendary_refresh"),
            ("nile", "nile_refresh"),
            ("steam", "steamsvc_refresh"),
        ] {
            let shell = Arc::new(Recording {
                rejects: vec![op],
                ..Recording::default()
            });
            assert_eq!(
                run(&shell, &Shutdown::new(), Some(runner)),
                Err(format!("{op}:failed"))
            );
            assert_eq!(shell.calls()[1..], [op]);
        }
    }

    #[test]
    fn refresh_native_a_malformed_reply_is_a_refresh_failure() {
        for (runner, op, reply) in [
            (
                "steam",
                "steamsvc_refresh",
                json!({ "stdout": "", "stderr": "" }),
            ),
            ("steam", "steamsvc_refresh", json!({ "exec": null })),
            (
                "steam",
                "steamsvc_refresh",
                json!({ "exec": { "stdout": "" } }),
            ),
            ("gog", "gog_refresh", json!(null)),
            ("nile", "nile_refresh", json!({ "stderr": "" })),
            ("legendary", "legendary_refresh", json!({})),
        ] {
            let shell = Arc::new(Recording {
                replies: vec![(op, reply)],
                ..Recording::default()
            });
            assert_eq!(
                run(&shell, &Shutdown::new(), Some(runner)),
                Err(format!("{op} answered a malformed reply"))
            );
            assert_eq!(shell.calls()[1..], [op], "no recompute");
        }
    }

    #[test]
    fn refresh_native_a_failed_note_or_recompute_never_fails_the_refresh() {
        let shell = Arc::new(Recording {
            note_fails: true,
            humble_fails: true,
            ..Recording::default()
        });
        assert_eq!(run(&shell, &Shutdown::new(), Some("steam")), Ok(()));
        assert_eq!(shell.calls()[1..], ["steamsvc_refresh", "humble"]);
    }

    /// One channel call over a body that records what it was given.
    fn channel(args: &[Value]) -> (Result<Value, String>, Vec<ChannelRequest>) {
        let seen = Mutex::new(Vec::new());
        let answer = tauri::async_runtime::block_on(refresh_channel(args, |runner, origin| {
            seen.lock().unwrap().push((runner, origin));
            async { Ok(()) }
        }));
        (answer, seen.into_inner().unwrap())
    }

    #[test]
    fn refresh_native_the_channel_takes_two_optional_bounded_strings() {
        let some = |word: &str| Some(word.to_string());
        for (args, request) in [
            (json!([]), (None, None)),
            (json!([null]), (None, None)),
            (json!([null, null]), (None, None)),
            (json!(["steam"]), (some("steam"), None)),
            (json!(["all", "startup"]), (some("all"), some("startup"))),
            (json!([null, "startup"]), (None, some("startup"))),
            (json!(["bogus"]), (some("bogus"), None)),
            (
                json!(["o".repeat(64), "o".repeat(256)]),
                (some(&"o".repeat(64)), some(&"o".repeat(256))),
            ),
        ] {
            let (answer, seen) = channel(args.as_array().unwrap());
            assert_eq!(answer, Ok(Value::Null), "{args}");
            assert_eq!(seen, [request], "{args}");
        }
        for args in [
            json!([1]),
            json!([["steam"]]),
            json!(["o".repeat(65)]),
            json!(["steam", 1]),
            json!(["steam", "o".repeat(257)]),
            json!(["steam", "startup", "extra"]),
        ] {
            let (answer, seen) = channel(args.as_array().unwrap());
            let error = answer.expect_err("refused");
            assert!(
                error.starts_with(crate::ipc_contract::IPC_INVALID_ARGS_MARKER),
                "{args}: {error}"
            );
            assert!(!error.contains("ooo"), "no argument is echoed: {error}");
            assert!(seen.is_empty(), "{args}");
        }
    }

    #[test]
    fn refresh_native_the_channel_rejects_with_the_bodys_error() {
        let answer = tauri::async_runtime::block_on(refresh_channel(
            &[json!("bogus")],
            |runner, _origin| async move {
                Err(format!(
                    "refreshLibrary: unknown runner '{}'",
                    runner.unwrap_or_default()
                ))
            },
        ));
        assert_eq!(
            answer,
            Err("refreshLibrary: unknown runner 'bogus'".to_string())
        );
    }

    #[test]
    fn refresh_native_holds_a_registrant_while_a_store_runs_and_starts_nothing_at_exit() {
        let shutdown = Shutdown::new();
        let shell = Arc::new(Recording {
            watch: Some(shutdown.clone()),
            ..Recording::default()
        });
        assert_eq!(run(&shell, &shutdown, Some("gog")), Ok(()));
        assert_eq!(*shell.held.lock().unwrap(), [REGISTRANT]);
        assert!(shutdown.drain(Duration::from_millis(1)).is_empty());

        // The drain above cancelled the token.
        let shell = Arc::new(Recording::default());
        assert_eq!(
            run(&shell, &shutdown, Some("gog")),
            Err(SHUTTING_DOWN.to_string())
        );
        assert!(shell.calls().is_empty());
    }
}
