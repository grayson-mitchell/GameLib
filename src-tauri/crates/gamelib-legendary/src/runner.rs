//! The one seam every legendary command runs through (Phase 91, D-17): `LegendaryLibraryManager.runRunnerCommand`
//! (library.ts 775-801) in Rust.
//!
//! [`run_legendary`] builds the argv with [`crate::command::LegendaryCommand::to_argv`], resolves the binary
//! (the `altLegendaryBin` global setting first, else the bundled one: `gamelib_info::sysinfo::versions::
//! resolve_runner_bin`, the TS `getLegendaryBin`), sets `LEGENDARY_CONFIG_PATH` to the config directory unless
//! the shell said it runs under snap, and hands the call to a [`LegendaryRunner`].
//!
//! The production runner, [`CallRunnerSeam`], calls `gamelib_launch::runner::call_runner::call_runner` over the
//! shell's one `LaunchCtx`, so a run is a `SpawnClass::Helper` child of `gamelib-proc` (own process group, the
//! reaper, the kill-on-close Job) and shares the launch context's tables: the abort table (the TS abort
//! registry's forward to `launch_runner_abort` reaches a Rust legendary run by its abort id) and the in-flight
//! table (two identical unobserved runs share one spawn). Nothing in this crate spawns a process any other way.
//!
//! The runner host (the environment a child inherits and the `PATH`) is never read here: the shell or the CLI
//! appends it to the op's arguments (`launch_dispatch.rs` `runner_call_over` does the same for a launch).

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::prepare::epic::{epic_service_offline, EpicService};
use gamelib_launch::runner::call_runner::{
    call_runner, join_path, run_abort, EnvList, ExecResult, RunnerCallArgs, RunnerHost,
    RunnerProps, SpawnClassArg,
};
use gamelib_launch::runner::redact::reduce_in_text;
use gamelib_launch::runner::stream::{LogHandOff, OutputSink};
use gamelib_launch::runner::RunnerName;
use gamelib_log::Level;

use crate::command::{ArgvRefusal, LegendaryCommand};
use crate::ctx::{LegendaryCtx, Platform};

/// A boxed future the seams answer with, so they can be trait objects.
pub type SeamFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Runs one prepared legendary call and answers its result. It never fails: a spawn failure, a signal and a
/// non-zero exit are the result's `error`, a cancellation its `abort` (the `call_runner` contract).
pub trait LegendaryRunner: Send + Sync {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult>;

    /// Ends the run registered under `abort_id` (the TS `aborts.call(id)` an output handler makes on the run it is
    /// watching): the run answers `{ abort: true }`. The production answer is the launch crate's `run_abort` over the
    /// shared abort table; a scripted runner ends the run it is delivering. `false` when nothing is registered.
    fn abort_run(&self, launch: &LaunchCtx, abort_id: &str) -> bool {
        run_abort(launch, abort_id)
    }
}

/// The production runner: `call_runner` over the shell's `LaunchCtx`.
pub struct CallRunnerSeam {
    launch: Arc<LaunchCtx>,
}

impl CallRunnerSeam {
    pub fn new(launch: Arc<LaunchCtx>) -> CallRunnerSeam {
        CallRunnerSeam { launch }
    }
}

impl LegendaryRunner for CallRunnerSeam {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(call_runner(&self.launch, args, host, sink))
    }
}

/// `isEpicServiceOffline(deps)` for the Epic Games Store (the default service).
pub trait EpicStatus: Send + Sync {
    /// Whether Epic is offline: `true` when the app is not online, when the status page says so, or when the page
    /// cannot be reached (the launch crate's one check; it shows its own notification and logs its own lines).
    fn offline(&self) -> SeamFuture<'_, bool>;
}

/// The production check: the launch crate's `epic_service_offline`.
pub struct LaunchEpicStatus {
    launch: Arc<LaunchCtx>,
}

impl LaunchEpicStatus {
    pub fn new(launch: Arc<LaunchCtx>) -> LaunchEpicStatus {
        LaunchEpicStatus { launch }
    }
}

impl EpicStatus for LaunchEpicStatus {
    fn offline(&self) -> SeamFuture<'_, bool> {
        Box::pin(epic_service_offline(
            &self.launch,
            EpicService::EpicGamesStore,
        ))
    }
}

/// What a caller sets on one run (the TS `CallRunnerOptions` the legendary flows use).
#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    /// The id the TS abort registry (and so `launch_runner_abort`) ends the run by.
    pub abort_id: Option<String>,
    /// The first word of the `Running command:` line (`Running command` when absent).
    pub log_message_prefix: Option<String>,
    /// The caller's log writers.
    pub log_targets: Vec<LogHandOff>,
    /// The caller watches the stream: the call neither joins nor registers as joinable (49-REVIEW WR-01, Pitfall
    /// 14). True exactly when the caller handed an observer.
    pub observe: bool,
    /// The runner's own failure handling is skipped: a failed run is the caller's to read (the sign-in probe classifies
    /// the output, and the error handler would pop a dialog for a proven expiry).
    pub skip_error_handler: bool,
    /// Variables the run adds to the child's environment, after `LEGENDARY_CONFIG_PATH` (the TS `env` of
    /// `runRunnerCommand`'s options; a later entry for the same name wins).
    pub env: Vec<(String, String)>,
    /// The wrapper words the runner logs and the TS passed to `callRunner` (`legendary launch` takes the same wrappers
    /// through `--wrapper`, in its own argv).
    pub wrappers: Vec<String>,
    /// Which spawn class the run asks for: a store CLI is a `Helper` (the default); the game itself is a `Game`, the
    /// user's own process, which outlives GameLib (D-05).
    pub spawn_class: SpawnClassArg,
}

/// Why a run could not even start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// The launch options could not be split into words (an open quote or a trailing backslash); the fixed text of
    /// [`ArgvRefusal`] (the TS threw npm shlex's `Error: <message>`, 91.1-13).
    Argv(String),
    /// The legendary binary could not be resolved; the text is the resolver's fixed one, never a path.
    Binary(String),
}

impl RunError {
    /// A fixed text for a log line or an answer.
    pub fn text(&self) -> &str {
        match self {
            RunError::Argv(message) | RunError::Binary(message) => message,
        }
    }
}

impl From<ArgvRefusal> for RunError {
    fn from(refusal: ArgvRefusal) -> RunError {
        RunError::Argv(refusal.message().to_string())
    }
}

/// `process.arch` of the build.
fn node_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        "x86" => "ia32",
        other => other,
    }
}

/// `getLegendaryBin` then `splitPathAndName`: the directory and file name of the binary. The setting
/// `altLegendaryBin` wins when it is a non-empty string.
pub fn resolve_legendary_bin(ctx: &LegendaryCtx) -> Result<(Option<String>, String), RunError> {
    let settings = gamelib_engine::config::global_settings(&ctx.launch.engine);
    let alt = settings
        .get("altLegendaryBin")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let platform = match ctx.platform {
        Platform::Mac => gamelib_info::ctx::Platform::Mac,
        Platform::Windows => gamelib_info::ctx::Platform::Windows,
        Platform::Linux => gamelib_info::ctx::Platform::Linux,
    };
    let public_dir: PathBuf = ctx.launch.info.paths.public_dir.clone().unwrap_or_default();
    let path = gamelib_info::sysinfo::versions::resolve_runner_bin(
        "legendary",
        alt.as_deref(),
        &public_dir,
        platform,
        node_arch(),
        &|p: &Path| p.exists(),
    )
    .map_err(RunError::Binary)?;
    // `dirname` and `basename`: a bare name has the directory `.`.
    let bin = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let dir = path
        .parent()
        .map(|d| d.to_string_lossy().into_owned())
        .map(|d| if d.is_empty() { ".".to_string() } else { d });
    Ok((dir, bin))
}

/// The call arguments `runRunnerCommand` hands `callRunner`: the argv, the runner, the env and the options.
pub fn call_args(
    ctx: &LegendaryCtx,
    command: &LegendaryCommand,
    options: RunOptions,
) -> Result<RunnerCallArgs, RunError> {
    let (dir, bin) = resolve_legendary_bin(ctx)?;
    // Launch options that do not split are refused with a fixed, logged text before anything runs (T-91.1-29).
    let command_parts = command.to_argv().map_err(|refusal| {
        ctx.log(Level::Error, refusal.log_line());
        RunError::from(refusal)
    })?;
    // Set LEGENDARY_CONFIG_PATH to a GameLib-specific location so user-made changes to Legendary's own config
    // file do not affect us; under snap the shell's XDG_CONFIG_HOME already is that location.
    let mut env = Vec::new();
    if !ctx.snap {
        env.push((
            "LEGENDARY_CONFIG_PATH".to_string(),
            ctx.paths.config_dir.to_string_lossy().into_owned(),
        ));
    }
    env.extend(options.env);
    Ok(RunnerCallArgs {
        stream_id: String::new(),
        command_parts,
        runner: RunnerProps {
            name: RunnerName::Legendary,
            bin,
            dir,
            log_prefix: "Legendary".to_string(),
        },
        env: EnvList(env),
        wrappers: options.wrappers,
        log_message_prefix: options.log_message_prefix,
        log_targets: options.log_targets,
        log_sanitizer: None,
        abort_id: options.abort_id,
        track_key: None,
        cwd: None,
        skip_error_handler: options.skip_error_handler,
        observe: options.observe,
        spawn_class: options.spawn_class,
    })
}

/// `runRunnerCommand`: runs `command` through the context's runner. `sink` watches the stream (the TS
/// `onOutput`); a caller that does not watch passes [`gamelib_launch::runner::stream::NullSink`] and leaves
/// `observe` false, so identical runs in flight share one spawn.
pub async fn run_legendary(
    ctx: &LegendaryCtx,
    command: &LegendaryCommand,
    options: RunOptions,
    host: &RunnerHost,
    sink: Arc<dyn OutputSink>,
) -> Result<ExecResult, RunError> {
    let args = call_args(ctx, command, options)?;
    // A failed run's text can name the binary by its path (a spawn failure): it reaches a log and the caller, so
    // it carries the file name only, as the launch crate's own `Error running command` line does.
    let program = match args.runner.dir.as_deref().filter(|d| !d.is_empty()) {
        Some(dir) => join_path(ctx.platform == Platform::Windows, dir, &args.runner.bin),
        None => args.runner.bin.clone(),
    };
    let mut result = ctx.runner().run(args, host, sink).await;
    if let Some(error) = result.error.as_mut() {
        *error = reduce_in_text(error, &program);
        result.stderr = reduce_in_text(&result.stderr, &program);
    }
    Ok(result)
}
