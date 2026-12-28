//! The one seam every gogdl and comet command runs through (Phase 92, D-17): [`GogRunner`] is the port, and
//! [`CallRunnerSeam`] its production implementation over `gamelib_launch::runner::call_runner::call_runner`, so a run
//! is a `SpawnClass::Helper` child of `gamelib-proc` (own process group, the reaper, the kill-on-close Job) and
//! shares the launch context's tables: the abort table (the TS abort registry's forward to `launch_runner_abort`
//! reaches a Rust gogdl run by its abort id) and the in-flight table. Nothing in this crate spawns a process any
//! other way.
//!
//! [`run_gogdl`] is `GOGLibraryManager.runRunnerCommand` (library.ts 1734-1752) in Rust: it builds the argv with
//! [`GogdlCommand::to_argv`] behind the two words the runner prepends (`--auth-config-path <auth.json>`), resolves
//! the binary (the `altGogdlBin` global setting first, else the bundled one: `gamelib_info::sysinfo::versions::
//! resolve_runner_bin`, the TS `getGOGdlBin`), sets `GOGDL_CONFIG_PATH` to the gogdl config root and hands the call
//! to the context's [`GogRunner`]. The spawn class and the log sanitizer follow the command, never the caller's
//! options: only `launch` is the user's own process (`SpawnClass::Game`), and only `auth` prints credentials
//! (`LogSanitizer::GogAuth`, D-10). The run never logs stdout.
//!
//! The runner host (the environment a child inherits and the `PATH`) is never read here: the shell or the CLI
//! appends it to the op's arguments.

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use gamelib_core::helper_output::gogdl;
use gamelib_core::process::Pipe;

use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{
    app_name_from_command_parts, call_runner, join_path, run_abort, with_registered_id, EnvList,
    ExecResult, RunnerCallArgs, RunnerHost, RunnerProps, SpawnClassArg,
};
use gamelib_launch::runner::redact::reduce_in_text;
use gamelib_launch::runner::sanitize::LogSanitizer;
use gamelib_launch::runner::stream::{LogHandOff, OutputSink};
use gamelib_launch::runner::RunnerName;
use gamelib_log::{Level, Prefix};
use tokio::time::Instant;

use crate::command::{ArgvRefusal, GogdlCommand};
use crate::ctx::{GogCtx, Platform};

/// A boxed future the seams answer with, so they can be trait objects.
pub type SeamFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Runs one prepared gogdl call and answers its result. It never fails: a spawn failure, a signal and a non-zero
/// exit are the result's `error`, a cancellation its `abort` (the `call_runner` contract).
pub trait GogRunner: Send + Sync {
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

impl GogRunner for CallRunnerSeam {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(call_runner(&self.launch, args, host, sink))
    }
}

/// What a caller sets on one run (the TS `CallRunnerOptions` the gogdl flows use). The spawn class and the sanitizer
/// are not here: they follow the command ([`spawn_class_for`], [`sanitizer_for`]).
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
    /// The runner's own failure handling is skipped: a failed run is the caller's to read.
    pub skip_error_handler: bool,
    /// Variables the run adds to the child's environment, before `GOGDL_CONFIG_PATH` (the TS `options.env`; a later
    /// entry for the same name replaces the earlier one in place, as assigning an object key does).
    pub env: Vec<(String, String)>,
    /// The wrapper words the runner logs and the TS passed to `callRunner`.
    pub wrappers: Vec<String>,
    /// The longest the child may print nothing before the run is ended through the abort seam and answers
    /// [`RunError::IdleTimeout`] (D-13). `None` is the TS behaviour: no bound. It measures silence, not total time, so
    /// a child that keeps printing is never cut off, and it is per run (each run of a retrying op gets its own
    /// window). No op sets a bound in 92-14: whoever does owes a named `deltas.json` key.
    pub idle_timeout: Option<Duration>,
}

/// Why a run could not even start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// The launch options could not be split into words (an open quote or a trailing backslash); the fixed text of
    /// [`ArgvRefusal`].
    Argv(String),
    /// The gogdl binary could not be resolved; the text is the resolver's fixed one, never a path.
    Binary(String),
    /// The child printed nothing for the run's idle bound and was ended (D-13). The fixed text is
    /// `gog_<subcommand>:idle-timeout`: no path and no argument.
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
        RunError::Argv(refusal.message())
    }
}

/// `process.arch` of the build. No environment is read: the compile-time architecture says it.
fn node_arch() -> &'static str {
    if cfg!(target_arch = "x86_64") {
        "x64"
    } else if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86") {
        "ia32"
    } else {
        "other"
    }
}

fn info_platform(platform: Platform) -> gamelib_info::ctx::Platform {
    match platform {
        Platform::Mac => gamelib_info::ctx::Platform::Mac,
        Platform::Windows => gamelib_info::ctx::Platform::Windows,
        Platform::Linux => gamelib_info::ctx::Platform::Linux,
    }
}

/// `splitPathAndName` over a resolved binary path: the directory and the file name. A bare name has the directory
/// `.`.
fn split_path_and_name(path: &Path) -> (Option<String>, String) {
    let bin = path.file_name().map_or_else(
        || path.to_string_lossy().into_owned(),
        |n| n.to_string_lossy().into_owned(),
    );
    let dir = path
        .parent()
        .map(|d| d.to_string_lossy().into_owned())
        .map(|d| if d.is_empty() { ".".to_string() } else { d });
    (dir, bin)
}

/// The resolution both binaries share: `alt` (a non-empty setting) wins, else the bundled binary under `public_dir`.
///
/// With no public directory (`None`: the gamelib-gog-cli context has none) only the alternative can answer, and with
/// none the call is the fixed `runner binary not found`, with `exists` never called. The old fallback probed
/// `bin/<arch>/<os>/gogdl` relative to the working directory, a planted-binary vector for a CLI run from an untrusted
/// checkout (WR-04). The info crate's `resolve_runner_bins` reads `None` the same way.
fn resolve_in(
    name: &str,
    alt: Option<&str>,
    public_dir: Option<&Path>,
    platform: Platform,
    arch: &str,
    exists: &dyn Fn(&Path) -> bool,
) -> Result<(Option<String>, String), RunError> {
    let Some(public_dir) = public_dir else {
        return match alt.filter(|alt| !alt.is_empty()) {
            // `resolve_runner_bin` answers an alternative before it reads the public directory or probes anything.
            Some(alt) => gamelib_info::sysinfo::versions::resolve_runner_bin(
                name,
                Some(alt),
                Path::new(""),
                info_platform(platform),
                arch,
                &|_: &Path| false,
            )
            .map(|path| split_path_and_name(&path))
            .map_err(RunError::Binary),
            None => Err(RunError::Binary("runner binary not found".to_string())),
        };
    };
    let path = gamelib_info::sysinfo::versions::resolve_runner_bin(
        name,
        alt,
        public_dir,
        info_platform(platform),
        arch,
        exists,
    )
    .map_err(RunError::Binary)?;
    Ok(split_path_and_name(&path))
}

fn resolve_bin(
    ctx: &GogCtx,
    name: &str,
    setting: &str,
) -> Result<(Option<String>, String), RunError> {
    let settings = gamelib_engine::config::global_settings(&ctx.launch.engine);
    let alt = settings
        .get(setting)
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    resolve_in(
        name,
        alt.as_deref(),
        ctx.launch.info.paths.public_dir.as_deref(),
        ctx.platform,
        node_arch(),
        &|p: &Path| p.exists(),
    )
}

/// `getGOGdlBin` then `splitPathAndName`: the directory and file name of the gogdl binary. The setting `altGogdlBin`
/// wins when it is a non-empty string.
pub fn resolve_gogdl_bin(ctx: &GogCtx) -> Result<(Option<String>, String), RunError> {
    resolve_bin(ctx, "gogdl", "altGogdlBin")
}

/// `getCometBin` then `splitPathAndName`: the comet binary, by `altCometBin` first.
pub fn resolve_comet_bin(ctx: &GogCtx) -> Result<(Option<String>, String), RunError> {
    resolve_bin(ctx, "comet", "altCometBin")
}

/// The spawn class a command runs as: `Game` only for `launch` (the user's own process outlives GameLib, D-05), a
/// `Helper` for everything else (a helper dies with GameLib, D-17).
pub fn spawn_class_for(command: &GogdlCommand) -> SpawnClassArg {
    match command {
        GogdlCommand::Launch(_) => SpawnClassArg::Game,
        _ => SpawnClassArg::Helper,
    }
}

/// The sanitizer a command's log text goes through: `GogAuth` for the two commands that print credentials (`auth`
/// and `auth --code`, D-10), none for the rest.
pub fn sanitizer_for(command: &GogdlCommand) -> Option<LogSanitizer> {
    match command {
        GogdlCommand::Auth | GogdlCommand::AuthCode { .. } => Some(LogSanitizer::GogAuth),
        _ => None,
    }
}

/// A line for `gamelib.log` under the `Gog` prefix. The text is fixed, never a path, a URL or an argument.
fn log(ctx: &GogCtx, level: Level, message: &str) {
    ctx.launch.log_sink.general(Prefix::Gog, level, message);
}

/// `env.NAME = value` on an object: an existing name keeps its place and takes the new value, a new one is appended.
fn set_env(env: &mut Vec<(String, String)>, name: String, value: String) {
    match env.iter_mut().find(|(k, _)| *k == name) {
        Some(entry) => entry.1 = value,
        None => env.push((name, value)),
    }
}

/// The call arguments `runRunnerCommand` hands `callRunner`: the argv behind `--auth-config-path <auth.json>`, the
/// runner, the env (the caller's, then `GOGDL_CONFIG_PATH`) and the options.
pub fn call_args(
    ctx: &GogCtx,
    command: &GogdlCommand,
    options: RunOptions,
) -> Result<RunnerCallArgs, RunError> {
    let (dir, bin) = resolve_gogdl_bin(ctx)?;
    // Launch options that do not split are refused with a fixed, logged text before anything runs.
    let tail = command.to_argv().map_err(|refusal| {
        log(ctx, Level::Error, &refusal.log_line());
        RunError::from(refusal)
    })?;
    let mut command_parts = vec![
        "--auth-config-path".to_string(),
        ctx.paths.auth_json.to_string_lossy().into_owned(),
    ];
    command_parts.extend(tail);
    let mut env: Vec<(String, String)> = Vec::new();
    for (name, value) in options.env {
        set_env(&mut env, name, value);
    }
    set_env(
        &mut env,
        "GOGDL_CONFIG_PATH".to_string(),
        ctx.paths.gogdl_config_root.to_string_lossy().into_owned(),
    );
    Ok(RunnerCallArgs {
        stream_id: String::new(),
        command_parts,
        runner: RunnerProps {
            name: RunnerName::Gog,
            bin,
            dir,
            log_prefix: "Gog".to_string(),
        },
        env: EnvList(env),
        wrappers: options.wrappers,
        log_message_prefix: options.log_message_prefix,
        log_targets: options.log_targets,
        log_sanitizer: sanitizer_for(command),
        abort_id: options.abort_id,
        track_key: None,
        cwd: None,
        skip_error_handler: options.skip_error_handler,
        observe: options.observe,
        spawn_class: spawn_class_for(command),
        game_program: match command {
            GogdlCommand::Launch(launch) => crate::launch::program::launch_program(launch),
            _ => None,
        },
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
    /// The id the run was registered under, reported by the runner call that spawned it. Unset for a scripted runner,
    /// which registers nothing.
    registered_as: Arc<OnceLock<String>>,
    /// The silence bound ended the run.
    fired: AtomicBool,
    /// The spawning call returned; a later identical call is a new run and starts a new record.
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
/// one process never share a record) and a 64-bit hash of the argv, with the record held weakly. A record leaves with
/// its last caller.
///
/// The key is a hash and never the argv text: the argv carries a sign-in `--code` and a branch `--password`, and a
/// process-static table that held the joined words would keep them in memory for as long as a run lasts (WR-06, and the
/// secret cost of IN-01). Two different argv colliding on 64 bits would share one watch, which only shares an idle
/// bound between two runs of one owner.
///
/// The table is on for every unobserved run, not only a bounded one: the runner shares one spawn between identical
/// calls, and a caller with an idle bound that joins an unbounded spawner must find the record that spawner's output
/// stamps.
type ActivityTable = Mutex<Vec<(usize, u64, Weak<RunActivity>)>>;
static ACTIVITY: ActivityTable = Mutex::new(Vec::new());

/// A hash of the argv words, in order. `str`'s `Hash` ends each word, so `["a", "bc"]` and `["ab", "c"]` differ.
fn argv_key(parts: &[String]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for part in parts {
        part.hash(&mut hasher);
    }
    hasher.finish()
}

/// The record for a run of `parts`, and whether this call created it: the one an identical unobserved run in flight
/// already has (the call joins it, `false`), else a new one (`true`). An observing call never joins, so it never shares.
fn activity_for(
    ctx: &GogCtx,
    parts: &[String],
    observe: bool,
    abort_id: Option<String>,
) -> (Arc<RunActivity>, bool) {
    if observe {
        return (RunActivity::new(abort_id), true);
    }
    let owner = Arc::as_ptr(&ctx.launch) as usize;
    let key = argv_key(parts);
    let mut table = ACTIVITY.lock().unwrap_or_else(|e| e.into_inner());
    table.retain(|(_, _, weak)| weak.strong_count() > 0);
    for (o, k, weak) in table.iter() {
        if *o == owner && *k == key {
            if let Some(found) = weak.upgrade() {
                if !found.finished.load(Ordering::Acquire) {
                    return (found, false);
                }
            }
        }
    }
    let fresh = RunActivity::new(abort_id);
    table.push((owner, key, Arc::downgrade(&fresh)));
    (fresh, true)
}

/// The number of runs the table holds a live record for (test seam, WR-06).
#[cfg(feature = "testing")]
#[doc(hidden)]
pub fn activity_records_live() -> usize {
    let table = ACTIVITY.lock().unwrap_or_else(|e| e.into_inner());
    table
        .iter()
        .filter(|(_, _, weak)| weak.strong_count() > 0)
        .count()
}

/// The table as `Debug` text: the owner, the key and how many callers hold each record (test seam, WR-06: the text
/// must hold no argument).
#[cfg(feature = "testing")]
#[doc(hidden)]
pub fn activity_table_dump() -> String {
    let table = ACTIVITY.lock().unwrap_or_else(|e| e.into_inner());
    let rows: Vec<_> = table
        .iter()
        .map(|(owner, key, weak)| (*owner, key, weak.strong_count()))
        .collect();
    format!("{rows:?}")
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

/// Marks the record finished when the call that created it returns or is dropped. A call that only joined the record
/// holds none, so a joined caller that is cancelled cannot mark a run finished while another call still awaits it.
struct FinishOnDrop(Arc<RunActivity>);

impl Drop for FinishOnDrop {
    fn drop(&mut self) {
        self.0.finished.store(true, Ordering::Release);
    }
}

/// How long a run ended for silence may take to answer before the call answers the timeout without it. The abort ends
/// the child at once; this only keeps a call whose run could not be found from waiting forever.
const IDLE_ABORT_GRACE: Duration = Duration::from_secs(5);

/// Ids for a bounded run that has none of its own (no app name in the command), so the watch can end it.
static IDLE_ABORT_SEQ: AtomicU64 = AtomicU64::new(0);

/// The fixed text of an idle timeout: `gog_<subcommand>:idle-timeout`, the subcommand's word without its dashes (never
/// a path or an argument).
fn idle_timeout_text(command: &GogdlCommand) -> String {
    let word = command.subcommand();
    let word = if word.starts_with("--") {
        word.trim_start_matches('-')
    } else {
        word
    };
    format!("gog_{word}:idle-timeout")
}

/// The error of a run gogdl reported as failed: fixed, so it holds no path and none of gogdl's output.
pub(crate) const REPORTED_FAILURE: &str = "gogdl reported a failed download";

/// The error of an install or update run that ended with exit code 0, printed nothing and wrote no manifest. gogdl prints
/// what it is doing before it downloads anything, so such a run never started. On Windows this is the only sign of it: the
/// exit code read there is that of PowerShell's `Start-Process -Wait`, which is 0 whatever gogdl's was.
pub(crate) const SILENT_RUN: &str = "gogdl ended without doing anything";

/// Whether `stderr` holds a line by which gogdl reports a run it gave up on ([`gogdl::WRITER_FAILED`],
/// [`gogdl::NO_GAME_DATA`]). Its exit code is no proof of anything there. This reads a result's window: the runs that are
/// watched as they stream (install, update) are also read by their own [`gamelib_launch::runner::watched::WatchedSink`].
fn reports_failure(stderr: &str) -> bool {
    stderr
        .split(['\n', '\r'])
        .any(|line| line.starts_with(gogdl::WRITER_FAILED) || line.starts_with(gogdl::NO_GAME_DATA))
}

/// Makes an error of a downloading run that answered neither an abort nor an error and that gogdl reported as failed.
fn mark_reported_failure(command: &GogdlCommand, result: &mut ExecResult) {
    let downloads = matches!(
        command,
        GogdlCommand::Download(_)
            | GogdlCommand::Update(_)
            | GogdlCommand::Repair(_)
            | GogdlCommand::Redist(_)
    );
    if downloads
        && result.abort != Some(true)
        && result.error.is_none()
        && reports_failure(&result.stderr)
    {
        result.error = Some(REPORTED_FAILURE.to_string());
    }
}

/// `runRunnerCommand`: runs `command` through the context's runner. `sink` watches the stream (the TS `onOutput`); a
/// caller that does not watch passes [`gamelib_launch::runner::stream::NullSink`] and leaves `observe` false, so
/// identical runs in flight share one spawn.
///
/// With `options.idle_timeout` set, the run is also timed for silence (D-13): the watch is one more arm of the
/// `select!` that awaits the run, in this call's own future, so nothing outlives the op's `guarded` registrant (the
/// Rust shutdown contract). Silence ends the child through the runner's abort seam, the one way a run is ended here,
/// and the call answers [`RunError::IdleTimeout`]. Calls that joined the same run share the record the spawner's
/// output stamps, so a joined caller neither ends a busy run nor outlives a silent one.
pub async fn run_gogdl(
    ctx: &GogCtx,
    command: &GogdlCommand,
    options: RunOptions,
    host: &RunnerHost,
    sink: Arc<dyn OutputSink>,
) -> Result<ExecResult, RunError> {
    let idle = options.idle_timeout;
    let observe = options.observe;
    let mut args = call_args(ctx, command, options)?;
    // A failed run's text can name the binary by its path (a spawn failure): it reaches a log and the caller, so it
    // carries the file name only, as the launch crate's own `Error running command` line does.
    let program = match args.runner.dir.as_deref().filter(|d| !d.is_empty()) {
        Some(dir) => join_path(ctx.platform == Platform::Windows, dir, &args.runner.bin),
        None => args.runner.bin.clone(),
    };

    // The id `call_runner` registers the run under: the call's own, else the app name in the command.
    let app_name = app_name_from_command_parts(&args.command_parts, RunnerName::Gog);
    let mut abort_id = args
        .abort_id
        .clone()
        .filter(|id| !id.is_empty())
        .or_else(|| (!app_name.is_empty()).then_some(app_name));
    if abort_id.is_none() && idle.is_some() {
        let id = format!(
            "gog-idle-{}",
            IDLE_ABORT_SEQ.fetch_add(1, Ordering::Relaxed)
        );
        args.abort_id = Some(id.clone());
        abort_id = Some(id);
    }
    let timeout_text = idle_timeout_text(command);
    let (activity, created) = activity_for(ctx, &args.command_parts, observe, abort_id);
    let _finish = created.then(|| FinishOnDrop(Arc::clone(&activity)));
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
    mark_reported_failure(command, &mut result);
    if let Some(error) = result.error.as_mut() {
        *error = reduce_in_text(error, &program);
        result.stderr = reduce_in_text(&result.stderr, &program);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::command::{LaunchArgv, Secret};

    fn exists_only(paths: Vec<PathBuf>) -> impl Fn(&Path) -> bool {
        move |p: &Path| paths.iter().any(|q| q == p)
    }

    /// `rest` (slash-separated) joined under `/pub` the way production joins it: with the host's separator.
    fn under_pub(rest: &str) -> PathBuf {
        rest.split('/')
            .fold(PathBuf::from("/pub"), |path, segment| path.join(segment))
    }

    /// [`under_pub`] as the text a resolved directory is reported in.
    fn dir_under_pub(rest: &str) -> Option<String> {
        Some(under_pub(rest).to_string_lossy().into_owned())
    }

    fn resolved(
        name: &str,
        alt: Option<&str>,
        platform: Platform,
        arch: &str,
        present: &[&str],
    ) -> Result<(Option<String>, String), RunError> {
        let present: Vec<PathBuf> = present.iter().map(|rest| under_pub(rest)).collect();
        resolve_in(
            name,
            alt,
            Some(Path::new("/pub")),
            platform,
            arch,
            &exists_only(present),
        )
    }

    #[test]
    fn the_bundled_gogdl_on_macos_is_the_onedir_tree() {
        let got = resolved(
            "gogdl",
            None,
            Platform::Mac,
            "arm64",
            &["bin/arm64/darwin/gogdl/gogdl"],
        );
        assert_eq!(
            got,
            Ok((dir_under_pub("bin/arm64/darwin/gogdl"), "gogdl".to_string()))
        );
    }

    #[test]
    fn the_bundled_gogdl_on_windows_is_an_exe_and_on_linux_a_flat_file() {
        assert_eq!(
            resolved(
                "gogdl",
                None,
                Platform::Windows,
                "x64",
                &["bin/x64/win32/gogdl.exe"]
            ),
            Ok((dir_under_pub("bin/x64/win32"), "gogdl.exe".to_string()))
        );
        assert_eq!(
            resolved(
                "gogdl",
                None,
                Platform::Linux,
                "x64",
                &["bin/x64/linux/gogdl"]
            ),
            Ok((dir_under_pub("bin/x64/linux"), "gogdl".to_string()))
        );
    }

    #[test]
    fn an_arm_build_without_its_own_binary_falls_back_to_x64() {
        let got = resolved(
            "gogdl",
            None,
            Platform::Linux,
            "arm64",
            &["bin/x64/linux/gogdl"],
        );
        assert_eq!(
            got,
            Ok((dir_under_pub("bin/x64/linux"), "gogdl".to_string()))
        );
    }

    #[test]
    fn no_binary_is_a_fixed_text_that_names_no_path() {
        let got = resolved("gogdl", None, Platform::Linux, "x64", &[]);
        assert_eq!(
            got,
            Err(RunError::Binary("runner binary not found".to_string()))
        );
    }

    #[test]
    fn with_no_public_directory_and_no_alternative_nothing_is_probed() {
        // The gamelib-gog-cli context has no public directory: a relative `bin/<arch>/<os>/gogdl` under the working
        // directory must never be looked for (WR-04).
        for alt in [None, Some("")] {
            let probes = std::cell::RefCell::new(Vec::<PathBuf>::new());
            let got = resolve_in("gogdl", alt, None, Platform::Linux, "x64", &|p: &Path| {
                probes.borrow_mut().push(p.to_path_buf());
                true
            });
            assert_eq!(
                got,
                Err(RunError::Binary("runner binary not found".to_string())),
                "alternative {alt:?}"
            );
            assert!(
                probes.borrow().is_empty(),
                "probed {:?} for alternative {alt:?}",
                probes.borrow()
            );
        }
    }

    #[test]
    fn with_no_public_directory_a_non_empty_alternative_still_answers() {
        let probes = std::cell::RefCell::new(0_usize);
        let got = resolve_in(
            "gogdl",
            Some("/opt/alt/gogdl"),
            None,
            Platform::Linux,
            "x64",
            &|_: &Path| {
                *probes.borrow_mut() += 1;
                true
            },
        );
        assert_eq!(got, Ok((Some("/opt/alt".to_string()), "gogdl".to_string())));
        assert_eq!(*probes.borrow(), 0, "an alternative is not probed");
    }

    #[test]
    fn the_alternative_wins_and_an_empty_one_is_ignored() {
        let got = resolved(
            "gogdl",
            Some("/opt/alt/gogdl"),
            Platform::Linux,
            "x64",
            &["bin/x64/linux/gogdl"],
        );
        assert_eq!(got, Ok((Some("/opt/alt".to_string()), "gogdl".to_string())));
        let empty = resolved(
            "gogdl",
            Some(""),
            Platform::Linux,
            "x64",
            &["bin/x64/linux/gogdl"],
        );
        assert_eq!(
            empty,
            Ok((dir_under_pub("bin/x64/linux"), "gogdl".to_string()))
        );
    }

    #[test]
    fn a_bare_alternative_has_the_directory_dot() {
        let got = resolved("comet", Some("comet"), Platform::Linux, "x64", &[]);
        assert_eq!(got, Ok((Some(".".to_string()), "comet".to_string())));
    }

    #[test]
    fn comet_is_never_nested_on_macos() {
        let got = resolved(
            "comet",
            None,
            Platform::Mac,
            "arm64",
            &["bin/arm64/darwin/comet"],
        );
        assert_eq!(
            got,
            Ok((dir_under_pub("bin/arm64/darwin"), "comet".to_string()))
        );
        // The nested spelling is not looked for.
        let nested = resolved(
            "comet",
            None,
            Platform::Mac,
            "arm64",
            &["bin/arm64/darwin/comet/comet"],
        );
        assert!(nested.is_err());
    }

    #[test]
    fn only_launch_is_a_game_and_only_auth_is_sanitized() {
        let launch = GogdlCommand::Launch(LaunchArgv {
            install_path: "/g".to_string(),
            override_exe: None,
            app_id: "1".to_string(),
            wine_flags: Vec::new(),
            platform: "osx".to_string(),
            launch_options: String::new(),
            known_fix_args: Vec::new(),
            launcher_args: String::new(),
            caller_args: Vec::new(),
            prefer_task: false,
        });
        assert_eq!(spawn_class_for(&launch), SpawnClassArg::Game);
        assert_eq!(
            spawn_class_for(&GogdlCommand::Version),
            SpawnClassArg::Helper
        );
        assert_eq!(spawn_class_for(&GogdlCommand::Auth), SpawnClassArg::Helper);
        assert_eq!(sanitizer_for(&launch), None);
        assert_eq!(sanitizer_for(&GogdlCommand::Version), None);
        assert_eq!(
            sanitizer_for(&GogdlCommand::Auth),
            Some(LogSanitizer::GogAuth)
        );
        let code = GogdlCommand::AuthCode {
            code: Secret::new("c"),
        };
        assert_eq!(sanitizer_for(&code), Some(LogSanitizer::GogAuth));
    }

    #[test]
    fn the_idle_timeout_text_names_the_subcommand_word_only() {
        assert_eq!(
            idle_timeout_text(&GogdlCommand::Version),
            "gog_version:idle-timeout"
        );
        assert_eq!(
            idle_timeout_text(&GogdlCommand::Auth),
            "gog_auth:idle-timeout"
        );
        assert_eq!(
            idle_timeout_text(&GogdlCommand::Import {
                folder: "/secret/path".to_string()
            }),
            "gog_import:idle-timeout"
        );
    }

    #[test]
    fn a_same_name_env_pair_is_replaced_in_place() {
        let mut env = vec![
            ("A".to_string(), "1".to_string()),
            ("GOGDL_CONFIG_PATH".to_string(), "old".to_string()),
            ("B".to_string(), "2".to_string()),
        ];
        set_env(&mut env, "GOGDL_CONFIG_PATH".to_string(), "new".to_string());
        set_env(&mut env, "C".to_string(), "3".to_string());
        assert_eq!(
            env,
            vec![
                ("A".to_string(), "1".to_string()),
                ("GOGDL_CONFIG_PATH".to_string(), "new".to_string()),
                ("B".to_string(), "2".to_string()),
                ("C".to_string(), "3".to_string()),
            ]
        );
    }

    #[test]
    fn a_reported_failure_is_the_head_of_a_stderr_line() {
        for line in [gogdl::WRITER_FAILED, gogdl::NO_GAME_DATA] {
            for stderr in [
                line.to_string(),
                format!("{line}. More of the line\r\n"),
                format!("[V2] INFO: before\r\n{line}\r\n[V2] INFO: after\r\n"),
            ] {
                assert!(reports_failure(&stderr), "{stderr:?}");
            }
        }
        for stderr in [
            "",
            "[V2] INFO: the log says [TASK_EXEC] CRITICAL: Task writer failed somewhere",
            "[TASK_EXEC] INFO: Task writer failed",
            "[LINUX] INFO: Could not fetch game data. Check your connection or auth.",
        ] {
            assert!(!reports_failure(stderr), "{stderr:?}");
        }
    }

    #[test]
    fn only_a_downloading_run_is_failed_by_what_it_printed() {
        let printed = || ExecResult {
            stdout: String::new(),
            stderr: gogdl::WRITER_FAILED.to_string(),
            full_command: String::new(),
            error: None,
            abort: None,
        };
        let redist = GogdlCommand::Redist(crate::command::RedistArgs {
            ids: Vec::new(),
            path: "/r".to_string(),
            max_workers: None,
        });
        let mut result = printed();
        mark_reported_failure(&redist, &mut result);
        assert_eq!(result.error.as_deref(), Some(REPORTED_FAILURE));

        let mut aborted = ExecResult {
            abort: Some(true),
            ..printed()
        };
        mark_reported_failure(&redist, &mut aborted);
        assert_eq!(aborted.error, None);

        let mut failed = ExecResult {
            error: Some("Process exited with code 1".to_string()),
            ..printed()
        };
        mark_reported_failure(&redist, &mut failed);
        assert_eq!(failed.error.as_deref(), Some("Process exited with code 1"));

        let others = [
            GogdlCommand::Info(crate::command::InfoArgs {
                app: "1".to_string(),
                os: "osx".to_string(),
                branch: None,
                build: None,
                password: None,
            }),
            GogdlCommand::Import {
                folder: "/g".to_string(),
            },
            GogdlCommand::Auth,
            GogdlCommand::Launch(LaunchArgv {
                install_path: "/g".to_string(),
                override_exe: None,
                app_id: "1".to_string(),
                wine_flags: Vec::new(),
                platform: "osx".to_string(),
                launch_options: String::new(),
                known_fix_args: Vec::new(),
                launcher_args: String::new(),
                caller_args: Vec::new(),
                prefer_task: false,
            }),
        ];
        for command in others {
            let mut result = printed();
            mark_reported_failure(&command, &mut result);
            assert_eq!(result.error, None, "{command:?}");
        }
    }
}
