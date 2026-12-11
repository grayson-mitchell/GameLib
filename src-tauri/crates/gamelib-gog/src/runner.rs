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
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::call_runner::{
    call_runner, join_path, run_abort, EnvList, ExecResult, RunnerCallArgs, RunnerHost,
    RunnerProps, SpawnClassArg,
};
use gamelib_launch::runner::redact::reduce_in_text;
use gamelib_launch::runner::sanitize::LogSanitizer;
use gamelib_launch::runner::stream::{LogHandOff, OutputSink};
use gamelib_launch::runner::RunnerName;
use gamelib_log::{Level, Prefix};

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
fn resolve_with(
    name: &str,
    alt: Option<&str>,
    public_dir: &Path,
    platform: Platform,
    arch: &str,
    exists: &dyn Fn(&Path) -> bool,
) -> Result<(Option<String>, String), RunError> {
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
    let public_dir: PathBuf = ctx.launch.info.paths.public_dir.clone().unwrap_or_default();
    resolve_with(
        name,
        alt.as_deref(),
        &public_dir,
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
    })
}

/// `runRunnerCommand`: runs `command` through the context's runner. `sink` watches the stream (the TS `onOutput`); a
/// caller that does not watch passes [`gamelib_launch::runner::stream::NullSink`] and leaves `observe` false, so
/// identical runs in flight share one spawn.
pub async fn run_gogdl(
    ctx: &GogCtx,
    command: &GogdlCommand,
    options: RunOptions,
    host: &RunnerHost,
    sink: Arc<dyn OutputSink>,
) -> Result<ExecResult, RunError> {
    let args = call_args(ctx, command, options)?;
    // A failed run's text can name the binary by its path (a spawn failure): it reaches a log and the caller, so it
    // carries the file name only, as the launch crate's own `Error running command` line does.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{LaunchArgv, Secret};

    fn exists_only(paths: Vec<PathBuf>) -> impl Fn(&Path) -> bool {
        move |p: &Path| paths.iter().any(|q| q == p)
    }

    fn resolved(
        name: &str,
        alt: Option<&str>,
        platform: Platform,
        arch: &str,
        present: &[&str],
    ) -> Result<(Option<String>, String), RunError> {
        let present: Vec<PathBuf> = present.iter().map(PathBuf::from).collect();
        resolve_with(
            name,
            alt,
            Path::new("/pub"),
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
            &["/pub/bin/arm64/darwin/gogdl/gogdl"],
        );
        assert_eq!(
            got,
            Ok((
                Some("/pub/bin/arm64/darwin/gogdl".to_string()),
                "gogdl".to_string()
            ))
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
                &["/pub/bin/x64/win32/gogdl.exe"]
            ),
            Ok((
                Some("/pub/bin/x64/win32".to_string()),
                "gogdl.exe".to_string()
            ))
        );
        assert_eq!(
            resolved(
                "gogdl",
                None,
                Platform::Linux,
                "x64",
                &["/pub/bin/x64/linux/gogdl"]
            ),
            Ok((Some("/pub/bin/x64/linux".to_string()), "gogdl".to_string()))
        );
    }

    #[test]
    fn an_arm_build_without_its_own_binary_falls_back_to_x64() {
        let got = resolved(
            "gogdl",
            None,
            Platform::Linux,
            "arm64",
            &["/pub/bin/x64/linux/gogdl"],
        );
        assert_eq!(
            got,
            Ok((Some("/pub/bin/x64/linux".to_string()), "gogdl".to_string()))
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
    fn the_alternative_wins_and_an_empty_one_is_ignored() {
        let got = resolved(
            "gogdl",
            Some("/opt/alt/gogdl"),
            Platform::Linux,
            "x64",
            &["/pub/bin/x64/linux/gogdl"],
        );
        assert_eq!(got, Ok((Some("/opt/alt".to_string()), "gogdl".to_string())));
        let empty = resolved(
            "gogdl",
            Some(""),
            Platform::Linux,
            "x64",
            &["/pub/bin/x64/linux/gogdl"],
        );
        assert_eq!(
            empty,
            Ok((Some("/pub/bin/x64/linux".to_string()), "gogdl".to_string()))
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
            &["/pub/bin/arm64/darwin/comet"],
        );
        assert_eq!(
            got,
            Ok((
                Some("/pub/bin/arm64/darwin".to_string()),
                "comet".to_string()
            ))
        );
        // The nested spelling is not looked for.
        let nested = resolved(
            "comet",
            None,
            Platform::Mac,
            "arm64",
            &["/pub/bin/arm64/darwin/comet/comet"],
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
}
