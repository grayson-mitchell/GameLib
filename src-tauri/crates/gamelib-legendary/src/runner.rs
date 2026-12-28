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
//! The seam also writes the run to `logs/runners/legendary.log` ([`gamelib_launch::runner::runner_log`]): its command
//! line, its game log's name and how it ended. No output of legendary goes into it.
//!
//! The runner host (the environment a child inherits and the `PATH`) is never read here: the shell or the CLI
//! appends it to the op's arguments (`launch_dispatch.rs` `runner_call_over` does the same for a launch).

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use gamelib_core::process::Pipe;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::prepare::epic::{epic_service_offline, EpicService};
use gamelib_launch::runner::call_runner::{
    app_name_from_command_parts, call_runner, join_path, run_abort, with_registered_id, EnvList,
    ExecResult, RunnerCallArgs, RunnerHost, RunnerProps, SpawnClassArg,
};
use gamelib_launch::runner::redact::reduce_in_text;
use gamelib_launch::runner::runner_log;
use gamelib_launch::runner::stream::{LogHandOff, OutputSink};
use gamelib_launch::runner::RunnerName;
use gamelib_log::Level;
use tokio::time::Instant;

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
        let sink = runner_log::over(&self.launch, &args, sink);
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
    /// The longest the child may print nothing before the run is ended through the abort seam and answers
    /// [`RunError::IdleTimeout`] (91.2 D-51, review IN-04). `None` is the TS behaviour: no bound. It measures silence,
    /// not total time, so a child that keeps printing is never cut off, and it is per run (each run of a retrying
    /// op gets its own window). Callers set it from [`crate::library::ReadBounds`].
    pub idle_timeout: Option<Duration>,
    /// The program `legendary launch` starts, when known: it decides whether a Windows launch keeps its console window.
    pub game_program: Option<PathBuf>,
}

/// Why a run could not even start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// The launch options could not be split into words (an open quote or a trailing backslash); the fixed text of
    /// [`ArgvRefusal`] (the TS threw npm shlex's `Error: <message>`, 91.1-13).
    Argv(String),
    /// The legendary binary could not be resolved; the text is the resolver's fixed one, never a path.
    Binary(String),
    /// The child printed nothing for the run's idle bound and was ended (D-51). The fixed text is
    /// `legendary_<subcommand>:idle-timeout`: no path and no argument.
    IdleTimeout(String),
}

impl RunError {
    /// A fixed text for a log line or an answer.
    pub fn text(&self) -> &str {
        match self {
            RunError::Argv(message)
            | RunError::Binary(message)
            | RunError::IdleTimeout(message) => message,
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
        game_program: options.game_program,
    })
}

/// What one run (or the identical runs that joined it) has done: the time of its last output, the abort id its spawner
/// registered, and whether the silence bound ended it. Two identical unobserved calls in flight share one spawn
/// (`call_runner`), so they share one of these, and the joined caller's watch sees the spawner's output.
struct RunActivity {
    last: Mutex<Instant>,
    /// The id the run is ended by: the id the call that spawned it registered. A call that joined it never
    /// registered its own.
    abort_id: Option<String>,
    /// The id the run was registered under, reported by the runner call that spawned it (it differs from `abort_id`
    /// for a run that does not hold its app's claim, WR-01). Unset for a scripted runner, which registers nothing.
    registered_as: Arc<OnceLock<String>>,
    /// The silence bound ended the run.
    fired: AtomicBool,
    /// The call that made the record (the one that spawned the run) returned; a later identical call is a new run and starts a new record.
    finished: AtomicBool,
}

impl RunActivity {
    fn new(abort_id: Option<String>) -> Arc<RunActivity> {
        Arc::new(RunActivity {
            last: Mutex::new(Instant::now()),
            abort_id,
            registered_as: Arc::new(OnceLock::new()),
            fired: AtomicBool::new(false),
            finished: AtomicBool::new(false),
        })
    }

    fn stamp(&self) {
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
    }

    fn last(&self) -> Instant {
        *self.last.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The runs in flight that carry an activity record: the context (by its launch context's address, so two contexts in
/// one process never share a record) and the argv, with the record held weakly. A record leaves with its last caller.
type ActivityTable = Mutex<Vec<(usize, String, Weak<RunActivity>)>>;
static ACTIVITY: ActivityTable = Mutex::new(Vec::new());

/// The record for a run of `parts`: the one an identical unobserved run in flight already has (the call joins it), else a
/// new one. An observing call never joins, so it never shares. The guard comes only with a new record: a call that joined
/// may end early (its own timeout) while the run goes on, and must not mark it finished (91.2 review WR-05).
fn activity_for(
    owner: usize,
    parts: &[String],
    observe: bool,
    abort_id: Option<String>,
) -> (Arc<RunActivity>, Option<FinishOnDrop>) {
    let fresh = |abort_id| {
        let record = RunActivity::new(abort_id);
        let finish = FinishOnDrop(Arc::clone(&record));
        (record, Some(finish))
    };
    if observe {
        return fresh(abort_id);
    }
    let key = parts.join("\u{1}");
    let mut table = ACTIVITY.lock().unwrap_or_else(|e| e.into_inner());
    table.retain(|(_, _, weak)| weak.strong_count() > 0);
    for (o, k, weak) in table.iter() {
        if *o == owner && *k == key {
            if let Some(found) = weak.upgrade() {
                if !found.finished.load(Ordering::Acquire) {
                    return (found, None);
                }
            }
        }
    }
    let (record, finish) = fresh(abort_id);
    table.push((owner, key, Arc::downgrade(&record)));
    (record, finish)
}

/// Stamps the run's activity on every chunk, before the caller's own sink sees it, so a caller that does not watch
/// (`observe` false, a `NullSink`) stays joinable while its run is still timed.
struct StampingSink {
    inner: Arc<dyn OutputSink>,
    activity: Arc<RunActivity>,
}

impl OutputSink for StampingSink {
    fn chunk(&self, pipe: Pipe, text: &str) {
        self.activity.stamp();
        self.inner.chunk(pipe, text);
    }

    fn spawned(&self, pid: u32) {
        self.inner.spawned(pid);
    }
}

/// Marks the record finished when the call that spawned it returns or is dropped.
struct FinishOnDrop(Arc<RunActivity>);

impl Drop for FinishOnDrop {
    fn drop(&mut self) {
        self.0.finished.store(true, Ordering::Release);
    }
}

/// How long a run ended for silence may take to answer before the call answers the timeout without it. The abort
/// ends the child at once; this only keeps a call whose run could not be found from waiting forever.
const IDLE_ABORT_GRACE: Duration = Duration::from_secs(5);

/// Ids for a bounded run that has none of its own (no app name in the command), so the watch can end it.
static IDLE_ABORT_SEQ: AtomicU64 = AtomicU64::new(0);

/// The fixed text of an idle timeout: `legendary_<subcommand>:idle-timeout`, the subcommand only when it is a plain word
/// (never a path or an argument).
fn idle_timeout_text(parts: &[String]) -> String {
    let word = parts
        .first()
        .filter(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'))
        .map_or("run", String::as_str);
    format!("legendary_{word}:idle-timeout")
}

/// `runRunnerCommand`: runs `command` through the context's runner. `sink` watches the stream (the TS
/// `onOutput`); a caller that does not watch passes [`gamelib_launch::runner::stream::NullSink`] and leaves
/// `observe` false, so identical runs in flight share one spawn.
///
/// With `options.idle_timeout` set, the run is also timed for silence (D-51): the watch is one more arm of the
/// `select!` that awaits the run, in this call's own future, so nothing outlives the op's `guarded` registrant (the
/// Rust shutdown contract). Silence ends the child through the runner's abort seam, the one way a run is ended
/// here, and the call answers [`RunError::IdleTimeout`]. Calls that joined the same run share the record the
/// spawner's output stamps, so a joined caller neither ends a busy run nor outlives a silent one.
pub async fn run_legendary(
    ctx: &LegendaryCtx,
    command: &LegendaryCommand,
    options: RunOptions,
    host: &RunnerHost,
    sink: Arc<dyn OutputSink>,
) -> Result<ExecResult, RunError> {
    let idle = options.idle_timeout;
    let observe = options.observe;
    let mut args = call_args(ctx, command, options)?;
    // A failed run's text can name the binary by its path (a spawn failure): it reaches a log and the caller, so
    // it carries the file name only, as the launch crate's own `Error running command` line does.
    let program = match args.runner.dir.as_deref().filter(|d| !d.is_empty()) {
        Some(dir) => join_path(ctx.platform == Platform::Windows, dir, &args.runner.bin),
        None => args.runner.bin.clone(),
    };

    // The id `call_runner` registers the run under: the call's own, else the app name in the command.
    let app_name = app_name_from_command_parts(&args.command_parts, RunnerName::Legendary);
    let mut abort_id = args
        .abort_id
        .clone()
        .filter(|id| !id.is_empty())
        .or_else(|| (!app_name.is_empty()).then_some(app_name));
    if abort_id.is_none() && idle.is_some() {
        let id = format!(
            "legendary-idle-{}",
            IDLE_ABORT_SEQ.fetch_add(1, Ordering::Relaxed)
        );
        args.abort_id = Some(id.clone());
        abort_id = Some(id);
    }
    let timeout_text = idle_timeout_text(&args.command_parts);
    let owner = Arc::as_ptr(&ctx.launch) as usize;
    let (activity, _finish) = activity_for(owner, &args.command_parts, observe, abort_id);
    let sink: Arc<dyn OutputSink> = Arc::new(StampingSink {
        inner: sink,
        activity: Arc::clone(&activity),
    });

    let run = with_registered_id(
        Arc::clone(&activity.registered_as),
        ctx.runner().run(args, host, sink),
    );
    let mut result = match idle {
        None => run.await,
        Some(bound) => {
            let token = ctx.launch.engine.shutdown.token();
            tokio::pin!(run);
            loop {
                let deadline = activity.last() + bound;
                tokio::select! {
                    biased;
                    // An exit that has begun stops the watch; the op's own guard answers `<op>:shutdown`.
                    _ = token.cancelled() => break (&mut run).await,
                    done = &mut run => break done,
                    _ = tokio::time::sleep_until(deadline) => {
                        // The record may have been stamped between the deadline being read and now.
                        if activity.last() + bound > Instant::now() {
                            continue;
                        }
                        activity.fired.store(true, Ordering::Release);
                        // By the id the run was registered under; a scripted runner reports none, so the id asked for.
                        let id = activity
                            .registered_as
                            .get()
                            .map(String::as_str)
                            .or(activity.abort_id.as_deref());
                        let ended = id.is_some_and(|id| ctx.runner().abort_run(&ctx.launch, id));
                        if ended {
                            break (&mut run).await;
                        }
                        // Nothing was registered to end (the run had just returned, or it has no id): give it a
                        // moment to answer, then answer the timeout without it.
                        match tokio::time::timeout(IDLE_ABORT_GRACE, &mut run).await {
                            Ok(done) => break done,
                            Err(_) => return Err(RunError::IdleTimeout(timeout_text)),
                        }
                    }
                }
            }
        }
    };
    if idle.is_some() && activity.fired.load(Ordering::Acquire) && result.abort == Some(true) {
        return Err(RunError::IdleTimeout(timeout_text));
    }
    if let Some(error) = result.error.as_mut() {
        *error = reduce_in_text(error, &program);
        result.stderr = reduce_in_text(&result.stderr, &program);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 91.2 review WR-05: with the joined call gone, a third identical call must still join the run's own record. A record
    /// of its own would never be stamped, and would time a busy run out.
    #[test]
    fn a_joined_call_that_ends_early_leaves_the_record_to_the_run() {
        let parts = vec!["list".to_string(), "a-joined-call-test".to_string()];
        let (spawner, spawner_guard) = activity_for(1, &parts, false, Some("id".to_string()));
        assert!(spawner_guard.is_some());

        let (joined, joined_guard) = activity_for(1, &parts, false, None);
        assert!(Arc::ptr_eq(&spawner, &joined));
        assert!(joined_guard.is_none());
        drop((joined, joined_guard));

        let (third, _third_guard) = activity_for(1, &parts, false, None);
        assert!(Arc::ptr_eq(&spawner, &third));

        // The run itself has ended: the next identical call is a new run, even with a joined call still holding the record.
        drop(spawner_guard);
        let (next, next_guard) = activity_for(1, &parts, false, None);
        assert!(!Arc::ptr_eq(&spawner, &next));
        assert!(next_guard.is_some());
    }
}
