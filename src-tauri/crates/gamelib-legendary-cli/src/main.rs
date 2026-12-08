//! Headless front end over `gamelib_legendary`. It never reads the real profile: every directory the
//! crate sees is derived from `--user-data`, and the crate has no `keyring` dependency.
//!
//! `ops`
//!     print the op names, one per line (the ops with an app channel, then the CLI-only ones)
//! `op <name> <json-args> --user-data <dir> [--home <dir>] [--public <dir>] [--offline]`
//!     run one op through `dispatch_sync` over a context rooted in `<dir>` (the app folder; the tools
//!     directory is `<dir>/tools`, legendary's config lives under `<dir>/legendaryConfig/legendary`) and
//!     print the JSON result. `<json-args>` is a JSON array of the op's arguments. An op error prints on
//!     stderr and exits 2. Each invocation first loads the Epic library from disk, as the
//!     `legendary_library_init` op does (the TS `LegendaryLibraryManager.init` without its Mac arch sweep: the
//!     account's metadata names, then `installed.json` and the third-party list). Each run is a fresh process
//!     with an empty library, so without the load an op that looks a title up finds nothing. The load runs no
//!     legendary and opens no socket; `legendary_library_init` itself skips the extra load. A corrupt
//!     `installed.json` is reported on stderr by every op. `--home <dir>` is the operator's home directory the
//!     ops see (default `<dir>/home`: the real profile is never read). An op that runs legendary (the runner ops) is
//!     handed the runner host as its trailing argument, built here from this process's environment with the
//!     home and config variables pointed at the fake profile (the crate never reads the environment); pass
//!     the op's own arguments only. To run a stand-in binary, set `altLegendaryBin` in `<dir>/config.json`.
//!     The engine starts online, as the app's does when its online monitor reports a connection. So an
//!     online-gated op runs for real: the Epic status check fetches Epic's status page, `legendary_refresh`
//!     runs `legendary list --third-party`, and `legendary_list_updateable` checks for updates. `--offline`
//!     (no value, anywhere after `<json-args>`) starts it offline. Those ops then answer as the app does
//!     without a connection: the refresh skips `legendary list`, the update check answers `[]`, and the
//!     status check makes no request. It does not keep every op off the network: `legendary_install` and the
//!     like still run legendary, which this flag is not passed to.
//!     Log lines go to stderr, one per line, and stdout carries only the op's JSON result. The per-game log
//!     batches are not printed.
//! anything else: usage on stderr (exit 64); bad input (arguments that are not a JSON array) exits 2.

use std::path::PathBuf;
use std::process::exit;
use std::sync::Arc;

use gamelib_core::clock::{Clock, SystemClock};
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_engine::sinks::EngineLog;
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_launch::runner::stream::{GamelibLogSink, LaunchLogSink};
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
use gamelib_log::{Level, Prefix, TargetBatch};
use gamelib_store::host::StoreHost;
use gamelib_wine::ctx::WineCtx;

/// The ops that run legendary: their last argument is the runner host, appended by this front end (the shell
/// appends it for the app channels).
const RUNNER_OPS: &[&str] = &[
    "legendary_change_install_path",
    "legendary_egl_sync",
    "legendary_force_uninstall",
    "legendary_get_install_info",
    "legendary_import",
    "legendary_install",
    "legendary_list_updateable",
    "legendary_refresh",
    "legendary_repair",
    "legendary_sync_saves",
    "legendary_uninstall",
    "legendary_update",
];

/// The op that loads the Epic library from disk. Every other op runs it first (see [`loads_library_first`]).
const LIBRARY_INIT_OP: &str = "legendary_library_init";

/// Whether `op` is preceded by the library load: every op but [`LIBRARY_INIT_OP`], which is the load and would
/// run it twice. The ops that never read the library load too: the load is a folder listing and two small file
/// reads, and a skip list would be one more list to keep in step.
fn loads_library_first(op: &str) -> bool {
    op != LIBRARY_INIT_OP
}

/// The variables that name a profile (the two-profile rule: the CLI's default is the fake one).
const PROFILE_VARIABLES: &[&str] = &[
    "HOME",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "XDG_CONFIG_HOME",
    "XDG_STATE_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
];

/// The runner host: the environment a legendary child inherits and the `PATH`, with `HOME` and `USERPROFILE` set
/// to the fake home and the other profile variables dropped, so a run never sees the operator's real profile.
fn runner_host(home: &std::path::Path) -> serde_json::Value {
    let mut env = serde_json::Map::new();
    for (key, value) in std::env::vars_os() {
        let key = key.to_string_lossy().into_owned();
        if PROFILE_VARIABLES.contains(&key.as_str()) {
            continue;
        }
        env.insert(
            key,
            serde_json::Value::String(value.to_string_lossy().into_owned()),
        );
    }
    let home_text = home.to_string_lossy().into_owned();
    for key in ["HOME", "USERPROFILE"] {
        env.insert(
            key.to_string(),
            serde_json::Value::String(home_text.clone()),
        );
    }
    let path = std::env::var("PATH").unwrap_or_default();
    serde_json::json!({ "env": env, "path": path })
}

const USAGE: &str = "usage: gamelib-legendary-cli ops\n       gamelib-legendary-cli op <name> <json-args> --user-data <dir> [--home <dir>] [--public <dir>] [--offline]";

fn usage() -> ! {
    eprintln!("{USAGE}");
    exit(64)
}

fn bad(message: &str) -> ! {
    eprintln!("{message}");
    exit(2)
}

/// The value of `--flag <value>` in `args`, or a usage exit.
fn flag<'a>(args: &'a [String], name: &str) -> &'a str {
    match args.iter().position(|a| a == name) {
        Some(i) => match args.get(i + 1) {
            Some(v) => v,
            None => usage(),
        },
        None => usage(),
    }
}

/// The value of `--flag <value>` when the flag is present.
fn opt_flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).map(|i| {
        args.get(i + 1)
            .map(String::as_str)
            .unwrap_or_else(|| usage())
    })
}

fn platform() -> Platform {
    if cfg!(target_os = "macos") {
        Platform::Mac
    } else if cfg!(windows) {
        Platform::Windows
    } else {
        Platform::Linux
    }
}

fn engine_platform() -> EnginePlatform {
    match platform() {
        Platform::Mac => EnginePlatform::Mac,
        Platform::Windows => EnginePlatform::Windows,
        Platform::Linux => EnginePlatform::Linux,
    }
}

fn info_platform() -> InfoPlatform {
    match platform() {
        Platform::Mac => InfoPlatform::Mac,
        Platform::Windows => InfoPlatform::Windows,
        Platform::Linux => InfoPlatform::Linux,
    }
}

/// One stderr line: `<LEVEL> [<prefix>] <msg>`, or `<LEVEL> <msg>` for the general prefix. A CR or LF in `msg`
/// is escaped, so one call is one line.
fn stderr_line(level: Level, prefix: Prefix, msg: &str) -> String {
    let msg = msg.replace('\r', "\\r").replace('\n', "\\n");
    match prefix.as_str() {
        "" => format!("{} {msg}", level.as_str()),
        name => format!("{} [{name}] {msg}", level.as_str()),
    }
}

/// The log sink and the engine log of a CLI run: lines go to stderr so stdout stays the op's JSON result.
/// Per-game log batches go where the app's sink sends them, the never-started `gamelib-log` writer, so they
/// are dropped, not printed.
struct StderrLog {
    inner: GamelibLogSink,
}

impl StderrLog {
    fn new(clock: Arc<dyn Clock>) -> StderrLog {
        StderrLog {
            inner: GamelibLogSink::new(clock),
        }
    }
}

impl LaunchLogSink for StderrLog {
    fn stamp(&self) -> (u64, i32) {
        self.inner.stamp()
    }

    fn submit(&self, batches: Vec<TargetBatch>) {
        self.inner.submit(batches);
    }

    fn general(&self, prefix: Prefix, level: Level, msg: &str) {
        eprintln!("{}", stderr_line(level, prefix, msg));
    }
}

impl EngineLog for StderrLog {
    fn info(&self, line: &str) {
        eprintln!("{}", stderr_line(Level::Info, Prefix::General, line));
    }

    fn warn(&self, line: &str) {
        eprintln!("{}", stderr_line(Level::Warning, Prefix::General, line));
    }

    fn error(&self, line: &str) {
        eprintln!("{}", stderr_line(Level::Error, Prefix::General, line));
    }
}

/// What the flags of an `op` run say.
struct CliOptions {
    user_data: PathBuf,
    home: PathBuf,
    bundled_fixes: Option<PathBuf>,
    /// `false` only with `--offline`.
    online: bool,
}

/// Read `--user-data` (required), `--home`, `--public` and the bare `--offline` out of the arguments after
/// `<json-args>`.
fn parse_options(rest: &[String]) -> CliOptions {
    let user_data = PathBuf::from(flag(rest, "--user-data"));
    let home = match opt_flag(rest, "--home") {
        Some(dir) => PathBuf::from(dir),
        None => user_data.join("home"),
    };
    let bundled_fixes = opt_flag(rest, "--public").map(|dir| PathBuf::from(dir).join("fixes"));
    CliOptions {
        user_data,
        home,
        bundled_fixes,
        online: !rest.iter().any(|a| a == "--offline"),
    }
}

/// The context an op runs over, rooted in the fake profile.
fn build_ctx(options: &CliOptions) -> LegendaryCtx {
    let user_data = options.user_data.clone();
    let home = options.home.clone();
    // Fails closed: a headless run answers `no-relay` and never posts to the deployed relay.
    let relay_url = gamelib_knownfix::report::RELAY_URL_PENDING_SENTINEL;
    let app_version = env!("CARGO_PKG_VERSION");
    let tools_path = user_data.join("tools");
    // The information context, rooted in the same fake profile; its HTTP client is built on first use, so
    // no op that does not need it opens a socket.
    let info = Arc::new(InfoCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        info_platform(),
        InfoPaths {
            app_folder: user_data.clone(),
            user_data: user_data.clone(),
            temp: user_data.join("temp"),
            public_dir: None,
        },
        app_version.to_string(),
        Shutdown::new(),
        Arc::new(ReqwestHttp::new()),
    ));
    let engine = Arc::new(
        EngineCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            engine_platform(),
            EnginePaths {
                app_folder: user_data.clone(),
                tools_path: tools_path.clone(),
                user_home: home,
                temp: user_data.join("temp"),
                user_data: user_data.clone(),
            },
            Shutdown::new(),
        )
        .with_online(options.online)
        .with_log(Arc::new(StderrLog::new(Arc::new(SystemClock)))),
    );
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        options.bundled_fixes.clone(),
        relay_url,
        app_version,
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), tools_path.join("runtimes")));
    let launch = Arc::new(
        LaunchCtx::new(engine, knownfix, wine, info)
            .with_log_sink(Arc::new(StderrLog::new(Arc::new(SystemClock)))),
    );
    let paths = LegendaryPaths::derive(&user_data, &tools_path, None);
    LegendaryCtx::new(launch, paths, platform(), false)
}

fn run_op(args: &[String]) {
    let [name, json_args, rest @ ..] = args else {
        usage()
    };
    let options = parse_options(rest);
    let mut op_args: Vec<serde_json::Value> = match serde_json::from_str(json_args) {
        Ok(serde_json::Value::Array(items)) => items,
        _ => bad("<json-args> must be a JSON array"),
    };
    if RUNNER_OPS.contains(&name.as_str()) {
        op_args.push(runner_host(&options.home));
    }
    let ctx = build_ctx(&options);
    if loads_library_first(name) {
        if let Err(e) = gamelib_legendary::dispatch_sync(LIBRARY_INIT_OP, &[], &ctx) {
            bad(&e);
        }
    }
    match gamelib_legendary::dispatch_sync(name, &op_args, &ctx) {
        Ok(value) => println!("{value}"),
        Err(e) => bad(&e),
    }
}

fn main() {
    // Lossy, not `env::args()`, which panics on a non-Unicode argument.
    let argv: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    match argv.first().map(String::as_str) {
        Some("ops") if argv.len() == 1 => {
            for op in gamelib_legendary::OPS
                .iter()
                .chain(gamelib_legendary::CLI_ONLY_OPS)
            {
                println!("{op}");
            }
        }
        Some("op") => run_op(&argv[1..]),
        _ => usage(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_testutil::FakeHome;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_engine_starts_online_without_the_offline_flag() {
        let home = FakeHome::new("legendary-cli-");
        let user_data = home.root().join("userData");
        let rest = strings(&["--user-data", &user_data.to_string_lossy()]);
        let options = parse_options(&rest);
        let ctx = build_ctx(&options);
        assert!(ctx.launch.engine.is_online());
    }

    #[test]
    fn the_offline_flag_starts_the_engine_offline_wherever_it_sits() {
        let home = FakeHome::new("legendary-cli-");
        let user_data = home.root().join("userData");
        let dir = user_data.to_string_lossy().into_owned();
        for rest in [
            strings(&["--user-data", &dir, "--offline"]),
            strings(&["--offline", "--user-data", &dir]),
        ] {
            let options = parse_options(&rest);
            assert_eq!(options.user_data, user_data, "{rest:?}");
            assert!(!build_ctx(&options).launch.engine.is_online(), "{rest:?}");
        }
    }

    #[test]
    fn every_op_but_library_init_loads_the_library_first() {
        assert!(!loads_library_first("legendary_library_init"));
        for op in gamelib_legendary::OPS
            .iter()
            .chain(gamelib_legendary::CLI_ONLY_OPS)
            .filter(|op| **op != "legendary_library_init")
        {
            assert!(loads_library_first(op), "{op}");
        }
    }

    #[test]
    fn a_log_line_is_one_line_with_its_prefix() {
        assert_eq!(
            stderr_line(Level::Info, Prefix::General, "a\nb\rc"),
            "INFO a\\nb\\rc"
        );
        assert_eq!(
            stderr_line(Level::Warning, Prefix::Legendary, "x"),
            format!("WARNING [{}] x", Prefix::Legendary.as_str())
        );
    }
}
