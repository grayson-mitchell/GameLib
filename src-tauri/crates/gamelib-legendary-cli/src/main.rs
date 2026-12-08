//! Headless front end over `gamelib_legendary`. It never reads the real profile: every directory the
//! crate sees is derived from `--user-data`, and the crate has no `keyring` dependency.
//!
//! `ops`
//!     print the op names, one per line (the ops with an app channel, then the CLI-only ones)
//! `op <name> <json-args> --user-data <dir> [--home <dir>] [--public <dir>]`
//!     run one op through `dispatch_sync` over a context rooted in `<dir>` (the app folder; the tools
//!     directory is `<dir>/tools`, legendary's config lives under `<dir>/legendaryConfig/legendary`) and
//!     print the JSON result. `<json-args>` is a JSON array of the op's arguments. An op error prints on
//!     stderr and exits 2. `--home <dir>` is the operator's home directory the ops see (default
//!     `<dir>/home`: the real profile is never read). An op that runs legendary (the runner ops) is
//!     handed the runner host as its trailing argument, built here from this process's environment with the
//!     home and config variables pointed at the fake profile (the crate never reads the environment); pass
//!     the op's own arguments only. To run a stand-in binary, set `altLegendaryBin` in `<dir>/config.json`.
//! anything else: usage on stderr (exit 64); bad input (arguments that are not a JSON array) exits 2.

use std::path::PathBuf;
use std::process::exit;
use std::sync::Arc;

use gamelib_core::clock::SystemClock;
use gamelib_core::shutdown::Shutdown;
use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
use gamelib_info::http::ReqwestHttp;
use gamelib_knownfix::ctx::KnownFixCtx;
use gamelib_launch::ctx::LaunchCtx;
use gamelib_legendary::ctx::{LegendaryCtx, LegendaryPaths, Platform};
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
    "legendary_launch_options",
    "legendary_list_updateable",
    "legendary_login",
    "legendary_logout",
    "legendary_probe",
    "legendary_refresh",
    "legendary_repair",
    "legendary_sync_saves",
    "legendary_uninstall",
    "legendary_update",
];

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

const USAGE: &str = "usage: gamelib-legendary-cli ops\n       gamelib-legendary-cli op <name> <json-args> --user-data <dir> [--home <dir>] [--public <dir>]";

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

fn run_op(args: &[String]) {
    let [name, json_args, rest @ ..] = args else {
        usage()
    };
    let user_data = PathBuf::from(flag(rest, "--user-data"));
    let mut op_args: Vec<serde_json::Value> = match serde_json::from_str(json_args) {
        Ok(serde_json::Value::Array(items)) => items,
        _ => bad("<json-args> must be a JSON array"),
    };
    let home = match opt_flag(rest, "--home") {
        Some(dir) => PathBuf::from(dir),
        None => user_data.join("home"),
    };
    if RUNNER_OPS.contains(&name.as_str()) {
        op_args.push(runner_host(&home));
    }
    let bundled = opt_flag(rest, "--public").map(|dir| PathBuf::from(dir).join("fixes"));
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
    let engine = Arc::new(EngineCtx::new(
        Arc::new(StoreHost::new()),
        Arc::new(SystemClock),
        engine_platform(),
        EnginePaths {
            app_folder: user_data.clone(),
            tools_path: tools_path.clone(),
            user_home: home.clone(),
            temp: user_data.join("temp"),
            user_data: user_data.clone(),
        },
        Shutdown::new(),
    ));
    let knownfix = Arc::new(KnownFixCtx::new(
        engine.clone(),
        bundled,
        relay_url,
        app_version,
    ));
    let wine = Arc::new(WineCtx::new(engine.clone(), tools_path.join("runtimes")));
    let launch = Arc::new(LaunchCtx::new(engine, knownfix, wine, info));
    let paths = LegendaryPaths::derive(&user_data, &tools_path, None);
    let ctx = LegendaryCtx::new(launch, paths, platform(), false);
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
