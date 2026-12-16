//! The one seam every nile command runs through (Phase 92.2, D-02, D-17): [`NileRunner`] is the port, and
//! [`CallRunnerSeam`] its production implementation over `gamelib_launch::runner::call_runner::call_runner`, so a run is
//! a `SpawnClass::Helper` child of `gamelib-proc` (own process group, the reaper, the kill-on-close Job) and shares the
//! launch context's tables: the abort table (the TS abort registry's forward to `launch_runner_abort` reaches a Rust
//! nile run by its abort id) and the in-flight table. Nothing in this crate spawns a process any other way.
//!
//! [`run_nile`] is `NileLibraryManager.runRunnerCommand` (library.ts 598-622) in Rust: it takes the argv, the abort id,
//! the log message prefix, the log sanitizer and the observe flag from the [`NileCommand`] (the TS call sites passed the
//! same words, `golden/runner` pins them), resolves the binary (the `altNileBin` global setting first, else the bundled
//! one: `gamelib_info::sysinfo::versions::resolve_runner_bin`, the TS `getNileBin`), sets `NILE_CONFIG_PATH` to the
//! parent of nile's config folder (nile appends `nile` to it) and hands the call to the context's [`NileRunner`]. Every
//! nile run is a helper except `launch`, which is the one `SpawnClass::Game` run (92.2-19). The run never logs stdout.
//!
//! The runner host (the environment a child inherits and the `PATH`) is never read here: the shell or the CLI appends
//! it to the op's arguments.

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;

use gamelib_core::process::Pipe;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{
    app_name_from_command_parts, call_runner, join_path, run_abort, with_registered_id, EnvList,
    ExecResult, RunnerCallArgs, RunnerHost, RunnerProps, SpawnClassArg,
};
use gamelib_launch::runner::redact::reduce_in_text;
use gamelib_launch::runner::stream::{LogHandOff, NullSink, OutputSink};
use gamelib_launch::runner::RunnerName;
use serde_json::Value;
use tokio::time::Instant;

use crate::command::NileCommand;
use crate::ctx::{NileCtx, Platform};
use crate::{decode, OpSlice, RouteFuture};

/// A boxed future the seam answers with, so it can be a trait object.
pub type SeamFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Runs one prepared nile call and answers its result. It never fails: a spawn failure, a signal and a non-zero exit
/// are the result's `error`, a cancellation its `abort` (the `call_runner` contract).
pub trait NileRunner: Send + Sync {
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

impl NileRunner for CallRunnerSeam {
    fn run<'a>(
        &'a self,
        args: RunnerCallArgs,
        host: &'a RunnerHost,
        sink: Arc<dyn OutputSink>,
    ) -> SeamFuture<'a, ExecResult> {
        Box::pin(call_runner(&self.launch, args, host, sink))
    }
}

/// What a caller sets on one run beyond what the command itself says (the argv, abort id, log message prefix, log
/// sanitizer and observe flag follow the [`NileCommand`], never the caller). The observer of the stream is the `sink`
/// argument of [`run_nile`] (the TS `onOutput`).
#[derive(Debug, Clone, Default)]
pub struct RunOptions {
    /// The caller's log writers.
    pub log_targets: Vec<LogHandOff>,
    /// Variables the run adds to the child's environment, before `NILE_CONFIG_PATH` (the TS `options.env`; a later
    /// entry for the same name replaces the earlier one in place, as assigning an object key does).
    pub env: Vec<(String, String)>,
    /// The wrapper words the runner logs and the TS passed to `callRunner`.
    pub wrappers: Vec<String>,
    /// The longest the child may print nothing before the run is ended through the abort seam and answers
    /// [`RunError::IdleTimeout`] (D-17). `None` is the TS behaviour: no bound. It measures silence, not total time, so
    /// a child that keeps printing is never cut off, and it is per run (each run of a retrying op gets its own
    /// window). No op sets a bound in 92.2: whoever does owes a named `deltas.json` key.
    pub idle_timeout: Option<Duration>,
}

/// Why a run could not even start, or was ended for silence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// The nile binary could not be resolved; the text is the resolver's fixed one, never a path.
    Binary(String),
    /// The child printed nothing for the run's idle bound and was ended (D-17). The fixed text is
    /// `nile_<subcommand>:idle-timeout`: no path and no argument.
    IdleTimeout(String),
}

impl RunError {
    /// A fixed text for a log line or an answer.
    pub fn text(&self) -> &str {
        match self {
            RunError::Binary(message) | RunError::IdleTimeout(message) => message,
        }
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

/// `alt` (a non-empty setting) wins, else the bundled binary under `public_dir`.
///
/// With no public directory (`None`: the gamelib-nile-cli context has none) only the alternative can answer, and with
/// none the call is the fixed `runner binary not found`, with `exists` never called: a fallback that probed
/// `bin/<arch>/<os>/nile` relative to the working directory would be a planted-binary vector for a CLI run from an
/// untrusted checkout (the gamelib-gog WR-04 finding).
fn resolve_in(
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
                "nile",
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
        "nile",
        alt,
        public_dir,
        info_platform(platform),
        arch,
        exists,
    )
    .map_err(RunError::Binary)?;
    Ok(split_path_and_name(&path))
}

/// `getNileBin` then `splitPathAndName`: the directory and file name of the nile binary. The setting `altNileBin`
/// wins when it is a non-empty string.
pub fn resolve_nile_bin(ctx: &NileCtx) -> Result<(Option<String>, String), RunError> {
    let settings = gamelib_engine::config::global_settings(&ctx.launch.engine);
    let alt = settings
        .get("altNileBin")
        .and_then(Value::as_str)
        .map(str::to_string);
    resolve_in(
        alt.as_deref(),
        ctx.launch.info.paths.public_dir.as_deref(),
        ctx.platform,
        node_arch(),
        &|p: &Path| p.exists(),
    )
}

/// The spawn class a nile command runs as: `Helper` for every command but `launch`. A helper dies with GameLib (D-17);
/// `launch` starts the user's game, which must outlive GameLib's helpers (D-05, D-17), so it is `Game`.
pub fn spawn_class_for(command: &NileCommand) -> SpawnClassArg {
    match command {
        NileCommand::Launch { .. } => SpawnClassArg::Game,
        _ => SpawnClassArg::Helper,
    }
}

/// `env.NAME = value` on an object: an existing name keeps its place and takes the new value, a new one is appended.
fn set_env(env: &mut Vec<(String, String)>, name: String, value: String) {
    match env.iter_mut().find(|(k, _)| *k == name) {
        Some(entry) => entry.1 = value,
        None => env.push((name, value)),
    }
}

/// The call arguments `runRunnerCommand` hands `callRunner`: the argv, the runner, the env (the caller's, then
/// `NILE_CONFIG_PATH`) and the options.
pub fn call_args(
    ctx: &NileCtx,
    command: &NileCommand,
    options: RunOptions,
) -> Result<RunnerCallArgs, RunError> {
    let (dir, bin) = resolve_nile_bin(ctx)?;
    let mut env: Vec<(String, String)> = Vec::new();
    for (name, value) in options.env {
        set_env(&mut env, name, value);
    }
    // A custom, GameLib-specific location, so changes the user made to nile's own config do not affect GameLib.
    set_env(
        &mut env,
        "NILE_CONFIG_PATH".to_string(),
        ctx.paths.config_dir.to_string_lossy().into_owned(),
    );
    Ok(RunnerCallArgs {
        stream_id: String::new(),
        command_parts: command.argv(),
        runner: RunnerProps {
            name: RunnerName::Nile,
            bin,
            dir,
            log_prefix: "Nile".to_string(),
        },
        env: EnvList(env),
        wrappers: options.wrappers,
        log_message_prefix: command.log_prefix(),
        log_targets: options.log_targets,
        log_sanitizer: command.sanitizer(),
        abort_id: Some(command.abort_id()),
        track_key: None,
        cwd: None,
        skip_error_handler: command.skips_error_handler(),
        observe: command.observes(),
        spawn_class: spawn_class_for(command),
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
/// The key is a hash and never the argv text: the argv carries the `register` code, verifier and serial, and a
/// process-static table that held the joined words would keep them in memory for as long as a run lasts. Two different
/// argv colliding on 64 bits would share one watch, which only shares an idle bound between two runs of one owner.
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
    ctx: &NileCtx,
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

/// The number of runs the table holds a live record for (test seam).
#[cfg(feature = "testing")]
#[doc(hidden)]
pub fn activity_records_live() -> usize {
    let table = ACTIVITY.lock().unwrap_or_else(|e| e.into_inner());
    table
        .iter()
        .filter(|(_, _, weak)| weak.strong_count() > 0)
        .count()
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

/// The fixed text of an idle timeout: `nile_<subcommand>:idle-timeout`, the command's first word without its dashes
/// (never a path or an argument).
fn idle_timeout_text(command: &NileCommand) -> String {
    let argv = command.argv();
    let word = argv.first().map_or("", String::as_str);
    format!("nile_{}:idle-timeout", word.trim_start_matches('-'))
}

/// `runRunnerCommand`: runs `command` through the context's runner. `sink` watches the stream (the TS `onOutput`); a
/// caller that does not watch passes [`NullSink`]. Whether the call observes follows the command
/// ([`NileCommand::observes`]), so identical unobserved runs in flight share one spawn.
///
/// With `options.idle_timeout` set, the run is also timed for silence (D-17): the watch is one more arm of the
/// `select!` that awaits the run, in this call's own future, so nothing outlives the op's `guarded` registrant (the
/// Rust shutdown contract). Silence ends the child through the runner's abort seam, the one way a run is ended here,
/// and the call answers [`RunError::IdleTimeout`]. Calls that joined the same run share the record the spawner's
/// output stamps, so a joined caller neither ends a busy run nor outlives a silent one.
pub async fn run_nile(
    ctx: &NileCtx,
    command: &NileCommand,
    options: RunOptions,
    host: &RunnerHost,
    sink: Arc<dyn OutputSink>,
) -> Result<ExecResult, RunError> {
    let idle = options.idle_timeout;
    let mut args = call_args(ctx, command, options)?;
    let observe = args.observe;
    // A failed run's text can name the binary by its path (a spawn failure): it reaches a log and the caller, so it
    // carries the file name only, as the launch crate's own `Error running command` line does.
    let program = match args.runner.dir.as_deref().filter(|d| !d.is_empty()) {
        Some(dir) => join_path(ctx.platform == Platform::Windows, dir, &args.runner.bin),
        None => args.runner.bin.clone(),
    };

    // The id `call_runner` registers the run under: the command's own, else the app name in the argv.
    let app_name = app_name_from_command_parts(&args.command_parts, RunnerName::Nile);
    let mut abort_id = args
        .abort_id
        .clone()
        .filter(|id| !id.is_empty())
        .or_else(|| (!app_name.is_empty()).then_some(app_name));
    if abort_id.is_none() && idle.is_some() {
        let id = format!(
            "nile-idle-{}",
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
    if let Some(error) = result.error.as_mut() {
        *error = reduce_in_text(error, &program);
        result.stderr = reduce_in_text(&result.stderr, &program);
    }
    Ok(result)
}

pub const SLICE: OpSlice = OpSlice {
    module: "runner",
    ops: &["nile_version"],
    cli_only_ops: &[],
    runner_host_ops: &["nile_version"],
    route,
};

/// Answers this slice's ops. A name no arm routes answers the fixed `<op>:unrouted`.
pub fn route<'a>(op: &'a str, args: &'a [Value], ctx: &'a NileCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            // `getNileVersion`: `nile --version`, under the abort id `nile-version`. Arguments `[host]`. Answers nile's
            // trimmed stdout, or `"invalid"` when the run failed or could not start (no binary). It logs nothing of its
            // own and never the output.
            "nile_version" => {
                let (host,) = decode::<(RunnerHost,)>(op, args)?;
                let answer = match run_nile(
                    ctx,
                    &NileCommand::Version,
                    RunOptions::default(),
                    &host,
                    Arc::new(NullSink),
                )
                .await
                {
                    Ok(result) if result.error.is_none() => {
                        crate::parse::lines::version_text(&result.stdout).to_string()
                    }
                    _ => "invalid".to_string(),
                };
                Ok(Value::String(answer))
            }
            _ => Err(format!("{op}:unrouted")),
        }
    })
}
