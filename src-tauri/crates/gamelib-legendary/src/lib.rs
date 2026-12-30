//! The Epic Games services over the legendary runner (Phase 91, STO-01): the config-directory layout, the
//! legendary-state readers and the runner flows, ported from the TypeScript sidecar. Each plan adds its
//! modules and ops here.
//!
//! Tauri-free, no environment reads, no `keyring`, and a child process only ever through `gamelib-launch`'s
//! runner (so through `gamelib-proc`). Everything an op needs arrives in [`ctx::LegendaryCtx`]. Every op goes
//! through [`dispatch`], which answers `unknown op: <op>` for a name in neither [`OPS`] nor [`CLI_ONLY_OPS`].
//!
//! This crate may depend on `gamelib-launch`, `gamelib-proc`, `gamelib-store`, `gamelib-core`,
//! `gamelib-engine` and `gamelib-info`; none of them ever depends on it (`cargo tree -i gamelib-legendary`
//! lists only the CLI).

pub mod auth;
pub mod census;
pub mod command;
pub mod ctx;
pub mod disk;
pub mod eos;
pub mod extra;
pub mod game;
pub mod launch;
pub mod library;
pub mod parse;
pub mod progress_sink;
pub mod runner;
pub mod stores;
#[cfg(feature = "testing")]
pub mod testing;
pub mod version;
pub mod watch;

use ctx::LegendaryCtx;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_log::Level;
use gamelib_store::json::Json;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value;
use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::pin::Pin;
use std::sync::OnceLock;
use std::task::{Context, Poll};
use tokio::runtime::{Builder, Handle, Runtime};

/// Ops that have an app channel (README section 2). Keep sorted. Install and update are here for the channels 91-19
/// adds (the TS download manager reaches them through the D-12 shims); an op moves from [`CLI_ONLY_OPS`] to here in
/// the commit that gives it an app channel.
pub const OPS: &[&str] = &[
    "legendary_apply_mac_arch",
    "legendary_change_install_path",
    "legendary_cleanup",
    "legendary_clear_cache",
    "legendary_extra_info",
    "legendary_force_uninstall",
    "legendary_game_info",
    "legendary_games_list",
    "legendary_get_install_info",
    "legendary_import",
    "legendary_install",
    "legendary_is_logged_in",
    "legendary_launch_options",
    "legendary_library_init",
    "legendary_library_snapshot",
    "legendary_list_updateable",
    "legendary_move_install",
    "legendary_probe",
    "legendary_refresh",
    "legendary_refresh_installed",
    "legendary_repair",
    "legendary_sync_saves",
    "legendary_uninstall",
    "legendary_update",
];

/// Ops reachable only from the CLI, tests and the shell's native channels (the shell calls these in-process, so none has a `rustInvoke`
/// channel): `legendary_default_save_path` joined them in 92.3-11, when `getDefaultSavePath` went native, and `legendary_login` and
/// `legendary_logout` in 92.3-15, when `login` and `logoutLegendary` did.
/// `legendary_version` joined them in 98.1-11, when `getLegendaryVersion` went native.
/// Keep sorted, and disjoint from [`OPS`].
pub const CLI_ONLY_OPS: &[&str] = &[
    "legendary_default_save_path",
    "legendary_egl_sync",
    "legendary_eos_disable",
    "legendary_eos_enable",
    "legendary_eos_install",
    "legendary_eos_is_enabled",
    "legendary_eos_latest_version",
    "legendary_eos_remove",
    "legendary_eos_status",
    "legendary_eos_update_info",
    "legendary_game_override",
    "legendary_game_sdl",
    "legendary_login",
    "legendary_logout",
    "legendary_user_info",
    "legendary_version",
];

/// The ops whose arguments end in the runner host (`RunnerHost`): the shell appends it for its app channels and the
/// CLI for every op listed here. Keep sorted, and a subset of [`OPS`] plus [`CLI_ONLY_OPS`]. `tests/scaffold.rs`
/// scans `route` and fails when an arm that decodes a `RunnerHost` is missing here, or when a listed op's arm does
/// not decode one.
pub const RUNNER_HOST_OPS: &[&str] = &[
    "legendary_change_install_path",
    "legendary_cleanup",
    "legendary_default_save_path",
    "legendary_egl_sync",
    "legendary_eos_disable",
    "legendary_eos_enable",
    "legendary_eos_install",
    "legendary_eos_is_enabled",
    "legendary_eos_latest_version",
    "legendary_eos_remove",
    "legendary_eos_update_info",
    "legendary_force_uninstall",
    "legendary_get_install_info",
    "legendary_import",
    "legendary_install",
    "legendary_launch_options",
    "legendary_list_updateable",
    "legendary_login",
    "legendary_logout",
    "legendary_move_install",
    "legendary_probe",
    "legendary_refresh",
    "legendary_repair",
    "legendary_sync_saves",
    "legendary_uninstall",
    "legendary_update",
    "legendary_version",
];

/// Ops that exist only for the dispatch-contract tests (`testing` feature). Never part of a release list.
#[cfg(feature = "testing")]
pub const TEST_OPS: &[&str] = &["legendary_test_echo", "legendary_test_panic"];

fn test_ops() -> &'static [&'static str] {
    #[cfg(feature = "testing")]
    {
        TEST_OPS
    }
    #[cfg(not(feature = "testing"))]
    {
        &[]
    }
}

/// Runs `op` over `args`. `Err` is only an unknown op, bad arguments, a shutdown, a wrong thread, a panic
/// (`<op>:panic`) or an op's own failure text (`<op>:failed` where the TypeScript threw an exception of the JS
/// engine's, the TS thrown message of `legendary_get_install_info` and `legendary_launch_options`, the fixed text of
/// a run that could not start).
pub async fn dispatch(op: &str, args: &[Value], ctx: &LegendaryCtx) -> Result<Value, String> {
    let Some(name) = OPS
        .iter()
        .copied()
        .chain(CLI_ONLY_OPS.iter().copied())
        .chain(test_ops().iter().copied())
        .find(|o| *o == op)
    else {
        return Err(format!("unknown op: {op}"));
    };
    guarded(name, ctx, route(name, args, ctx)).await
}

/// Each plan adds its arms here, in step with `OPS` and `CLI_ONLY_OPS` (and `RUNNER_HOST_OPS` for an arm that
/// takes a runner host). A bad argument is the fixed
/// `<op>:bad-args` and never echoes what was sent.
async fn route(op: &str, args: &[Value], ctx: &LegendaryCtx) -> Result<Value, String> {
    #[cfg(feature = "testing")]
    if let Some(done) = test_route(op, args) {
        return done;
    }
    match op {
        // `LegendaryUser.isLoggedIn`: `existsSync(<config>/user.json)`. Arguments `[]`. Answers a boolean.
        "legendary_is_logged_in" => {
            decode::<NoArgs>(op, args)?;
            Ok(Value::Bool(disk::user::is_logged_in(&ctx.paths)))
        }
        // `LegendaryUser.login(code)` up to its answer (`noteSignInSucceeded` stays with the TS handler, D-25): `legendary
        // auth --code <code>`, then on success the `expired` flag deleted and the account read and stored. Arguments `[{
        // code, osUser }, host]`; `osUser` is the OS user name the stored account carries. Answers `{ status: "done" |
        // "failed", data }`, `data` the account or `null`. An empty code answers `failed` without a runner call. The code
        // never appears in a log line, an event or an answer.
        "legendary_login" => {
            let (a, host) = decode::<(LoginWire, RunnerHost)>(op, args)?;
            let outcome = auth::login::login(ctx, &host, &a.code, &a.os_user).await;
            serde_json::to_value(&outcome).map_err(|_| format!("{op}:failed"))
        }
        // `probeLegendarySession`: `legendary status --json` (abort id `signin-probe-legendary`, prefix `Sign-in probe`),
        // its output captured and classified as `classifyLegendaryStatus` does. Arguments `[host]`. Answers `"healthy"`,
        // `"expired"` or `"unknown"` (never an error: a run that could not start is `"unknown"`). The probe's bound is
        // the caller's: it ends the run by its abort id.
        "legendary_probe" => {
            let (host,) = decode::<(RunnerHost,)>(op, args)?;
            serde_json::to_value(auth::probe::probe(ctx, &host).await)
                .map_err(|_| format!("{op}:failed"))
        }
        // `LegendaryUser.getUserInfo()`: the account of `user.json`, stored as `userInfo`. Arguments `[{ osUser }]`.
        // Answers `{ account_id, displayName, user }`, or `null` for a signed-out account (the stored one is deleted)
        // or a `user.json` that does not parse (logged).
        "legendary_user_info" => {
            let a = decode_one::<UserInfoArgs>(op, args)?;
            Ok(auth::user_info::get_user_info(ctx, &a.os_user)
                .map_or(Value::Null, |info| info.to_value()))
        }
        // `getLegendaryVersion`: `legendary --version` under one bound for the whole probe. Arguments `[host]`. Answers
        // `<version> <codename>`, or `"invalid"` when the run could not start, failed, ran past the bound or printed
        // something else. It logs nothing of its own and never the output.
        "legendary_version" => {
            let (host,) = decode::<(RunnerHost,)>(op, args)?;
            Ok(Value::String(version::version(ctx, &host).await))
        }
        // `LegendaryLibraryManager.init`: `loadGamesInAccount`, then `refreshInstalled`, then the Mac arch sweep
        // (`library::mac_arch_sweep`, a no-op until the shell installs a probe, and on any host but a Mac). Arguments
        // `[]`. Answers `null`. No file is loaded until a game is asked for. The init and the sweep run under
        // `LIBRARY_INIT_TIMEOUT` and the shutdown token, as the shell boot does (shutdown contract rule 4, G-91.1-4). A cut
        // sweep answers `null` like a finished one (the TS init never waited on its sweep) and logs. An exit still answers
        // `<op>:shutdown` through `guarded`.
        "legendary_library_init" => {
            decode::<NoArgs>(op, args)?;
            if library::init_and_sweep_bounded(ctx, library::LIBRARY_INIT_TIMEOUT).await
                == library::InitEnd::TimedOut
            {
                ctx.log(
                    Level::Warning,
                    &format!(
                        "the library init and Mac arch sweep did not finish in {}s; the rest waits for the next init",
                        library::LIBRARY_INIT_TIMEOUT.as_secs()
                    ),
                );
            }
            Ok(Value::Null)
        }
        // `applyLegendaryMacArch(appName, verdict)`: a native Mac build's arch verdict into the in-memory entry and the
        // stored library list, pushed to the renderer. Arguments `[{ appName, verdict }]`, `verdict` `"32"` or `"64"`
        // (anything else is `<op>:bad-args`). Answers `null`; a title in neither the library nor the store changes nothing.
        "legendary_apply_mac_arch" => {
            let (a,) = decode::<(ApplyMacArchArgs,)>(op, args)?;
            let Some(verdict) = ctx::MacArchVerdict::parse(&a.verdict) else {
                return Err(format!("{op}:bad-args"));
            };
            if !disk::is_safe_app_name(&a.app_name) {
                return Err(format!("{op}:bad-args"));
            }
            library::apply_mac_arch(ctx, &a.app_name, verdict);
            Ok(Value::Null)
        }
        // The whole library state at its current `rev` (91.1-14): `{ rev, allGames, games, installed }` in the state's
        // own order, `installed` as `{ appName, info }` pairs. Arguments `[]`.
        "legendary_library_snapshot" => {
            decode::<NoArgs>(op, args)?;
            Ok(library::snapshot(ctx).to_value())
        }
        // `getGameInfo(appName, forceReload)`. Arguments `[{ appName, forceReload? }]`. Answers the
        // `LegendaryGameInfo`, or `null` for a game that is not in the account (with the TS warning) or whose
        // file is skipped or unreadable and was never loaded. A metadata file the TS threw on (it lacks
        // `metadata`, `categories` or `releaseInfo`) answers `<op>:failed`.
        "legendary_game_info" => {
            let a = decode_one::<GameInfoArgs>(op, args)?;
            if !disk::is_safe_app_name(&a.app_name) {
                return Err(format!("{op}:bad-args"));
            }
            match library::game_info(ctx, &a.app_name, a.force_reload.unwrap_or(false)) {
                Ok(Some(info)) => Ok(info.to_value()),
                Ok(None) => Ok(Value::Null),
                Err(disk::Thrown) => Err(format!("{op}:failed")),
            }
        }
        // `LegendaryGame.getExtraInfo()`: the game page's description, requirements and store link, from the
        // `legendary_gameinfo` cache by namespace, else the store-content API, else the GraphQL sandbox. Arguments
        // `[{ appName }]`. Answers `{ about, reqs, releaseDate?, storeUrl }` (the empty info offline, for a title
        // with no namespace or when every fetch failed). The native channel is 91.1 (D-22; the generic
        // `getExtraInfo` goes through the stub there).
        "legendary_extra_info" => {
            let (a,) = decode::<(AppArgs,)>(op, args)?;
            if !disk::is_safe_app_name(&a.app_name) {
                return Err(format!("{op}:bad-args"));
            }
            extra::extra_info(ctx, &a.app_name)
                .await
                .map(|info| info.to_value())
                // A request, or the fetches together, past their bound answers `<op>:timeout` (91.2 D-51).
                .map_err(|error| error.answer(op))
        }
        // `LegendaryLibraryManager.getGameOverride()`: the overrides document from the `legendary_games_override` cache
        // (seven days) else `heroic.legendary.gl`. Arguments `[]`. Answers the document (or `null` when the answer had
        // no `game_overrides`); a failed fetch answers `<op>:failed` after a warning. The native channel is 91.1.
        "legendary_game_override" => {
            decode::<NoArgs>(op, args)?;
            extra::game_override(ctx)
                .await
                .map(|overrides| overrides.map_or(Value::Null, |o| o.to_value()))
                .map_err(|disk::Thrown| format!("{op}:failed"))
        }
        // `LegendaryLibraryManager.getGameSdl(appName)`: the selective-download list of a title. Arguments
        // `[{ appName }]`. Answers an array of `{ name, description, tags, required? }`, empty for a title with no
        // document or a failed fetch. An app name that would change the request's URL is `<op>:bad-args`.
        "legendary_game_sdl" => {
            let (a,) = decode::<(AppArgs,)>(op, args)?;
            if !is_url_safe_app_name(&a.app_name) {
                return Err(format!("{op}:bad-args"));
            }
            Ok(Value::Array(
                extra::game_sdl(ctx, &a.app_name)
                    .await
                    .iter()
                    .map(Json::to_value)
                    .collect(),
            ))
        }
        // `refreshInstalled`: `installed.json` then the third-party list into the installed map. Arguments
        // `[]`. Answers `null`.
        "legendary_refresh_installed" => {
            decode::<NoArgs>(op, args)?;
            library::refresh_installed(ctx);
            Ok(Value::Null)
        }
        // `Array.from(library.values())`, the list `refresh` persists and `getListOfGames` answers. Arguments
        // `[]`. Answers an array of `LegendaryGameInfo`.
        "legendary_games_list" => {
            decode::<NoArgs>(op, args)?;
            Ok(Value::Array(
                library::games_list(ctx)
                    .iter()
                    .map(Json::to_value)
                    .collect(),
            ))
        }
        // `getLaunchOptions(appName)`: the options of the install info (`getInstallInfo`: the cached entry, else
        // `legendary info <app> --json --platform <platform>`, 91.1-13). Arguments `[{ appName }, host]` (`host` is
        // the runner host the shell or the CLI appends). Answers the launch options array (empty for a title that
        // is not installed or is managed by a third-party launcher), or the thrown message of `getInstallInfo`
        // (`Failed to parse install info for <app> with: ...`, the fixed text of a run that could not start); an
        // exception the TS let escape answers `<op>:failed`.
        "legendary_launch_options" => {
            let (a, host) = decode::<(AppArgs, RunnerHost)>(op, args)?;
            if !disk::is_safe_app_name(&a.app_name) {
                return Err(format!("{op}:bad-args"));
            }
            match library::launch_options(ctx, &host, &a.app_name).await {
                Ok(options) => Ok(Value::Array(options.iter().map(Json::to_value).collect())),
                Err(library::LaunchOptionsError::InstallInfo(message)) => Err(message),
                Err(library::LaunchOptionsError::Thrown) => Err(format!("{op}:failed")),
            }
        }
        // `getInstallInfo(appName, installPlatform)`: the cached install info with a manifest, else `legendary
        // info <app> --json --platform <platform>` (with `--offline` when Epic is). Arguments `[{ appName,
        // installPlatform }, host]` (`host` is the runner host the shell or the CLI appends). Answers the install
        // info, or the thrown message (`Failed to parse install info for <app> with: ...`) when legendary's answer
        // is not usable after the three retries (a manifest-less answer is asked for up to four times, then the error).
        "legendary_get_install_info" => {
            let (a, host) = decode::<(InstallInfoArgs, RunnerHost)>(op, args)?;
            if !is_run_safe_app_name(&a.app_name)
                || !matches!(a.install_platform.as_str(), "Win32" | "Windows" | "Mac")
            {
                return Err(format!("{op}:bad-args"));
            }
            library::get_install_info(ctx, &host, &a.app_name, &a.install_platform)
                .await
                .map(|info| info.to_value())
        }
        // `refresh()`: legendary's account list and every title's metadata into the library, persisted to the
        // `legendary_library` store. Arguments `[host]`. Answers `{ stderr: "", stdout: "" }` (the TS default
        // result: a not-signed-in account answers it without running anything).
        "legendary_refresh" => {
            let (host,) = decode::<(RunnerHost,)>(op, args)?;
            library::refresh(ctx, &host)
                .await
                .map_err(|e| e.text().to_string())?;
            Ok(serde_json::json!({ "stderr": "", "stdout": "" }))
        }
        // `listUpdateableGames()`: the games with a newer build than the installed one. Arguments `[host]`.
        // Answers an array of `{ appName, target }`, the version on offer or null (empty when signed out, offline, aborted or
        // failed).
        "legendary_list_updateable" => {
            let (host,) = decode::<(RunnerHost,)>(op, args)?;
            match library::list_updateable(ctx, &host).await {
                Ok(games) => serde_json::to_value(games).map_err(|error| error.to_string()),
                Err(library::UpdateCheckError::Run(e)) => Err(e.text().to_string()),
                Err(library::UpdateCheckError::Thrown) => Err(format!("{op}:failed")),
            }
        }
        // `LegendaryUser.logout()` (91.1-09, D-10): `auth --delete`, the storage step and the cookie step of the shell's login
        // window, then the credential cleanup on every path. Arguments `[host]`. Answers `null`. A cookie-step failure answers
        // the verdict's text (or the window's fixed word), `<op>:credentials-remain` for a failed `auth --delete` that left
        // `user.json`, `<op>:cancelled` for a shutdown mid-wipe. The wipe runs in a task of its own, so the guard's shutdown
        // race does not drop it before the credential cleanup ran: it holds its own `legendary-logout` registrant.
        "legendary_logout" => {
            let (host,) = decode::<(RunnerHost,)>(op, args)?;
            let ctx = ctx.clone();
            // Taken before the spawn: an exit that begins before the task's first poll must still wait for the wipe.
            let registrant = ctx.launch.engine.shutdown.register("legendary-logout");
            let task = tokio::spawn(async move {
                let _registrant = registrant;
                auth::logout::logout(&ctx, &host).await
            });
            match task.await {
                Ok(Ok(_)) => Ok(Value::Null),
                Ok(Err(error)) => Err(error.text()),
                Err(_) => Err(format!("{op}:panic")),
            }
        }
        // `clearCache(deps, 'legendary')` (91.2-10, research gap 2): empties the Epic caches Rust owns. Arguments `[scope]`; `all`
        // empties the install info, the library and the game info, `gameinfo` the game info only. Answers `null`. Any other
        // scope is `<op>:bad-args` and touches nothing; a cache that could not be emptied is `<op>:store-unavailable`.
        "legendary_clear_cache" => {
            let (scope,) = decode::<(String,)>(op, args)?;
            library::clear_cache(ctx, &scope)?;
            Ok(Value::Null)
        }
        // `startLegendaryCleanup` (91.2-10, research gap 2): `legendary cleanup` under the logout's abort id `legandary-cleanup`
        // and an idle bound. Arguments `[host]`. Answers `null` when the run ended (whatever legendary's exit code), or the
        // runner's fixed text when it could not start or went silent.
        "legendary_cleanup" => {
            let (host,) = decode::<(RunnerHost,)>(op, args)?;
            library::cleanup(ctx, &host).await?;
            Ok(Value::Null)
        }
        // `LegendaryGame.install({ path, sdlList, platformToInstall })` up to its result (the TS shortcuts and macOS
        // post-steps stay with the TS caller until 91.1). Arguments `[{ appName, path, sdlList?, platformToInstall },
        // host]`. Answers `{ status: "done" | "error" | "abort", error? }`; progress reaches the renderer as
        // `progressUpdate` and the download queue's watchdog through the install observer. Where the TS rejected the answer is an error text
        // (`<op>:failed`, the thrown install info message, `<op>:<category>` of an installer that could not start).
        "legendary_install" => {
            let (a, host) = decode::<(InstallWire, RunnerHost)>(op, args)?;
            let install_args = a.validated().ok_or_else(|| format!("{op}:bad-args"))?;
            game::install::install(ctx, &host, &install_args)
                .await
                .map(|status| status.to_value())
        }
        // `LegendaryGame.update()` up to its result. Arguments `[{ appName }, host]`. Answers `{ status: "done" |
        // "error" }`; the renderer is sent `gameStatusUpdate` `updating` then `done`, and progress as for install.
        "legendary_update" => {
            let (a, host) = decode::<(AppArgs, RunnerHost)>(op, args)?;
            if !is_run_safe_app_name(&a.app_name) {
                return Err(format!("{op}:bad-args"));
            }
            game::update::update(ctx, &host, &a.app_name)
                .await
                .map(|status| status.to_value())
        }
        // `LegendaryGame.repair()`: `legendary repair <app> -y --skip-sdl` under the app name's abort id. Arguments
        // `[{ appName }, host]`. Answers the run's `{ stdout, stderr, error?, abort? }`; a failed run is logged. A
        // `maxWorkers` setting the TS rejects, or a run that could not start, answers an error text.
        "legendary_repair" => {
            let (a, host) = decode::<(AppArgs, RunnerHost)>(op, args)?;
            if !is_run_safe_app_name(&a.app_name) {
                return Err(format!("{op}:bad-args"));
            }
            game::repair::repair(ctx, &host, &a.app_name)
                .await
                .map(|res| game::exec_value(&res))
        }
        // `LegendaryGame.uninstall()`: a third-party title leaves `third-party-installed.json`; any other runs `legendary
        // uninstall <app> -y` under the app name's abort id, marks the title not installed in the library when the
        // run neither failed nor was aborted, and tells the renderer to refresh the library. The TS shortcut removals
        // stay with the TS caller until 91.1. Arguments `[{ appName }, host]`. Answers the run's `{ stdout, stderr,
        // error?, abort? }`. Rust deletes no file. An exception the TS let escape answers `<op>:failed`.
        "legendary_uninstall" => {
            let (a, host) = decode::<(AppArgs, RunnerHost)>(op, args)?;
            if !is_run_safe_app_name(&a.app_name) {
                return Err(format!("{op}:bad-args"));
            }
            game::uninstall::uninstall(ctx, &host, &a.app_name)
                .await
                .map(|res| game::exec_value(&res))
        }
        // `LegendaryGame.forceUninstall()`: `legendary uninstall <app> -y --keep-files`, then the renderer refresh.
        // Arguments `[{ appName }, host]`. Answers `null`; the 91.1 `ManagerHooks` implementation calls it.
        "legendary_force_uninstall" => {
            let (a, host) = decode::<(AppArgs, RunnerHost)>(op, args)?;
            if !is_run_safe_app_name(&a.app_name) {
                return Err(format!("{op}:bad-args"));
            }
            game::uninstall::force_uninstall(ctx, &host, &a.app_name).await;
            Ok(Value::Null)
        }
        // `LegendaryGame.importGame(folderPath, platform)` up to its result (the TS shortcut step stays with the TS
        // caller until 91.1). Arguments `[{ appName, folderPath, platform }, host]`. Answers the run's `{ stdout,
        // stderr, error, abort? }` with the `ERROR:` lines of stderr appended to `error` (an empty text for a clean
        // import).
        "legendary_import" => {
            let (a, host) = decode::<(ImportWire, RunnerHost)>(op, args)?;
            if !is_run_safe_app_name(&a.app_name)
                || !is_bounded_path(&a.folder_path)
                || !game::is_rooted(&a.folder_path)
                || !matches!(a.platform.as_str(), "Win32" | "Windows" | "Mac")
            {
                return Err(format!("{op}:bad-args"));
            }
            game::import::import_game(ctx, &host, &a.app_name, &a.folder_path, &a.platform)
                .await
                .map(|res| game::exec_value(&res))
        }
        // `LegendaryGame.syncSaves(arg, path)`: `legendary sync-saves <app> <arg> --save-path <path> -y`. Arguments
        // `[{ appName, arg, path }, host]`; `arg` is one of the five sync options, `path` is empty or absolute. Answers
        // everything legendary printed, or `No path provided.` for an empty path. The renderer's `syncSaves` channel and
        // the launch funnel's hook reach it in 91.1 (`ManagerHooks`).
        "legendary_sync_saves" => {
            let (a, host) = decode::<(SyncSavesWire, RunnerHost)>(op, args)?;
            if !is_run_safe_app_name(&a.app_name)
                || !game::sync_saves::is_sync_flag(&a.arg)
                || !is_bounded_path(&a.path)
                || !(a.path.is_empty() || game::is_rooted(&a.path))
            {
                return Err(format!("{op}:bad-args"));
            }
            game::sync_saves::sync_saves(ctx, &host, &a.app_name, &a.arg, &a.path)
                .await
                .map(Value::String)
        }
        // `getDefaultLegendarySavePath(appName)` (`save_sync.ts`): the save path legendary computes for a title, by
        // `legendary sync-saves <app> --skip-upload --skip-download --accept-path` under the abort id `<app>-savePath`.
        // A stored path is discarded first (the one write this crate makes to `installed.json`), and a title that is
        // not native has its Wine prefix checked and runs with its Wine environment. Arguments `[{ appName }, host]`.
        // Answers the path, or an empty text when legendary stored none. Its renderer channel is `RUST_LEGENDARY_DEFAULT_SAVE_PATH` (91.2-09).
        "legendary_default_save_path" => {
            let (a, host) = decode::<(AppArgs, RunnerHost)>(op, args)?;
            if !is_run_safe_app_name(&a.app_name) {
                return Err(format!("{op}:bad-args"));
            }
            game::save_path::default_save_path(ctx, &host, &a.app_name)
                .await
                .map(Value::String)
        }
        // `LegendaryLibraryManager.toggleGamesSync(path_or_action)` (the TS `egsSync`): `legendary egl-sync -y` with
        // `--unlink`, or `--enable-sync` and off Windows `--egl-wine-prefix <path>`. Arguments `[{ pathOrAction }, host]`.
        // Answers `Error`, or `<stdout> - <stderr>`. Its native channel is 91.1.
        "legendary_egl_sync" => {
            let (a, host) = decode::<(EglSyncWire, RunnerHost)>(op, args)?;
            if !is_bounded_path(&a.path_or_action) {
                return Err(format!("{op}:bad-args"));
            }
            game::egl_sync::egl_sync(ctx, &host, &a.path_or_action)
                .await
                .map(Value::String)
        }
        // `LegendaryLibraryManager.changeGameInstallPath(appName, newPath)`: the in-memory library takes the new path and
        // `legendary move <app> <dirname(newPath)> --skip-move` tells legendary. Arguments `[{ appName, newPath },
        // host]`; `newPath` is absolute. Answers `null`. Nothing is moved (91-16 moves the files).
        "legendary_change_install_path" => {
            let (a, host) = decode::<(ChangePathWire, RunnerHost)>(op, args)?;
            if !is_run_safe_app_name(&a.app_name)
                || !is_bounded_path(&a.new_path)
                || !game::is_rooted(&a.new_path)
            {
                return Err(format!("{op}:bad-args"));
            }
            library::change_install_path(ctx, &host, &a.app_name, &a.new_path)
                .await
                .map_err(|e| e.text().to_string())?;
            Ok(Value::Null)
        }
        // `LegendaryGame.moveInstall(newInstallPath)`: the install moves into `newInstallPath` (rsync, `mv -f` as the
        // fallback, or robocopy on Windows) and the new path is recorded as `legendary_change_install_path` does. The old
        // folder is removed through gamelib-safety (D-30), not `rm -rf`. Arguments `[{ appName, newInstallPath,
        // knownInstalls, knownTitles?, protectedRoots? }, host]`; `newInstallPath` is the absolute parent folder, `knownInstalls`
        // every store's installs but this title's own (`null`: a store could not be listed, and the delete is refused),
        // `knownTitles` their titles by key and `protectedRoots` the caller's folders no delete may take or contain (98.2-19). When legendary
        // cannot record the new path the files are moved back and the op answers `error`. Answers `{ status: "done" |
        // "error", error? }`; the renderer is sent `progressUpdate` messages with status `moving`. A program that could not be started answers
        // `<op>:could-not-start`.
        "legendary_move_install" => {
            let (a, host) = decode::<(MoveInstallWire, RunnerHost)>(op, args)?;
            if !is_run_safe_app_name(&a.app_name)
                || !is_bounded_path(&a.new_install_path)
                || !game::is_rooted(&a.new_install_path)
            {
                return Err(format!("{op}:bad-args"));
            }
            game::move_install::move_install(
                ctx,
                &host,
                &a.app_name,
                &a.new_install_path,
                a.known_installs,
                a.known_titles,
                a.protected_roots,
            )
            .await
            .map(|status| status.to_value())
        }
        // `eos_overlay.getStatus()`: whether the overlay is installed and, when it is, legendary's recorded version and
        // install path (a path other than `<toolsPath>/eos_overlay` is logged as a warning). Arguments `[]`. Answers
        // `{ isInstalled, version?, install_path? }`; a state file the TS threw on answers `<op>:failed`. The native
        // channels of the eight EOS ops are 91.1 (D-22).
        "legendary_eos_status" => {
            decode::<NoArgs>(op, args)?;
            eos::status(ctx).map_err(|e| e.text(op))
        }
        // `eos_overlay.getLatestVersion()`: `buildVersion` of `overlay_version.json`, refreshed once with legendary's
        // `status` when the overlay is installed and the file is missing. Arguments `[host]`. Answers the version, or
        // an empty text.
        "legendary_eos_latest_version" => {
            let (host,) = decode::<(RunnerHost,)>(op, args)?;
            eos::latest_version(ctx, &host)
                .await
                .map_err(|e| e.text(op))
        }
        // `eos_overlay.updateInfo()`: runs `legendary status` (only when the overlay is installed). Arguments `[host]`.
        // Answers `null`.
        "legendary_eos_update_info" => {
            let (host,) = decode::<(RunnerHost,)>(op, args)?;
            eos::update_info(ctx, &host)
                .await
                .map(|()| Value::Null)
                .map_err(|e| e.text(op))
        }
        // `eos_overlay.install()`: the overlay's size probe (ended from its output handler) then the `-y` install of
        // `<toolsPath>/eos_overlay` through the install progress sink; the renderer is sent `gameStatusUpdate`
        // `installing` (`updating` when installed) then `done`. Arguments `[host]`. Answers the install run's error
        // text, or `null`.
        "legendary_eos_install" => {
            let (host,) = decode::<(RunnerHost,)>(op, args)?;
            eos::install(ctx, &host)
                .await
                .map(|error| error.map_or(Value::Null, Value::String))
                .map_err(|e| e.text(op))
        }
        // `eos_overlay.remove(confirmed)`: `eos-overlay remove -y`, only for the confirmation `true`. Arguments
        // `[{ confirmed }, host]`; `confirmed` is the renderer's raw answer and is compared with the boolean `true`,
        // never tested for truthiness (T-35-122): `"true"`, `1`, an object, `null` or nothing refuse with a warning.
        // Answers whether the overlay was removed.
        "legendary_eos_remove" => {
            let (a, host) = decode::<(EosRemoveWire, RunnerHost)>(op, args)?;
            eos::remove(ctx, &host, a.confirmed.as_ref())
                .await
                .map(Value::Bool)
                .map_err(|e| e.text(op))
        }
        // `eos_overlay.enable(appName)`: `eos-overlay enable`, with `--prefix` on Linux for a valid Wine prefix (D-07).
        // Arguments `[{ appName }, host]`. Answers `{ wasEnabled, installNow? }`; a Linux lookup with no settings seam
        // answers `<op>:settings-unavailable`, a game with no Wine version `<op>:failed`.
        "legendary_eos_enable" => {
            let (a, host) = decode::<(AppArgs, RunnerHost)>(op, args)?;
            if !is_run_safe_app_name(&a.app_name) {
                return Err(format!("{op}:bad-args"));
            }
            eos::enable(ctx, &host, &a.app_name)
                .await
                .map_err(|e| e.text(op))
        }
        // `eos_overlay.disable(appName)`: `eos-overlay disable`, with `--prefix` on Linux; nothing runs without a valid
        // prefix. Arguments `[{ appName }, host]`. Answers `null`.
        "legendary_eos_disable" => {
            let (a, host) = decode::<(AppArgs, RunnerHost)>(op, args)?;
            if !is_run_safe_app_name(&a.app_name) {
                return Err(format!("{op}:bad-args"));
            }
            eos::disable(ctx, &host, &a.app_name)
                .await
                .map(|()| Value::Null)
                .map_err(|e| e.text(op))
        }
        // `eos_overlay.isEnabled(appName?)`: `eos-overlay info` read until its `Overlay enabled` line and then ended from
        // the output handler. Arguments `[{ appName? }, host]` (the app name only matters on Linux). Answers a boolean.
        "legendary_eos_is_enabled" => {
            let (a, host) = decode::<(EosOptionalAppWire, RunnerHost)>(op, args)?;
            if let Some(name) = &a.app_name {
                if !disk::is_safe_app_name(name) {
                    return Err(format!("{op}:bad-args"));
                }
            }
            eos::is_enabled(ctx, &host, a.app_name.as_deref())
                .await
                .map(Value::Bool)
                .map_err(|e| e.text(op))
        }
        _ => Err(format!("unknown op: {op}")),
    }
}

/// An app name that may go on a legendary command line: a metadata-safe name that does not start with `-`, which
/// legendary would read as an option of its own (the TS `LegendaryAppName` is a bare string).
fn is_run_safe_app_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('-') && disk::is_safe_app_name(name)
}

/// An app name that may become part of the `heroic.legendary.gl` SDL URL as the TS builds it (`.../sdl/${appName}.json`,
/// no encoding): a metadata-safe name with no character that would change the request's path, query or fragment.
fn is_url_safe_app_name(name: &str) -> bool {
    disk::is_safe_app_name(name)
        && !name.contains(['?', '#', '%'])
        && !name.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// The first argument of `legendary_get_install_info`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct InstallInfoArgs {
    app_name: String,
    install_platform: String,
}

/// The first argument of `legendary_install` (`InstallArgs` and the app name), as the renderer's queue sends it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct InstallWire {
    app_name: String,
    path: String,
    sdl_list: Option<Vec<String>>,
    platform_to_install: String,
}

impl InstallWire {
    /// What reaches legendary's command line is held to what the TS schemas accept, and a little more (Rule 2): the
    /// platform is one of `LegendaryPlatform`, the base path is rooted (`Path`, `path.parse(p).root`), every SDL tag
    /// is non-empty (`NonEmptyString`), and neither the app name nor a tag starts with `-`, which legendary would
    /// read as an option of its own.
    fn validated(self) -> Option<game::install::InstallArgs> {
        let rooted = game::is_rooted(&self.path);
        let tags_ok = self
            .sdl_list
            .iter()
            .flatten()
            .all(|tag| !tag.is_empty() && !tag.starts_with('-'));
        (is_run_safe_app_name(&self.app_name)
            && matches!(
                self.platform_to_install.as_str(),
                "Win32" | "Windows" | "Mac"
            )
            && rooted
            && !self.path.contains('\0')
            && tags_ok)
            .then_some(game::install::InstallArgs {
                app_name: self.app_name,
                path: self.path,
                sdl_list: self.sdl_list,
                platform_to_install: self.platform_to_install,
            })
    }
}

/// The renderer's bound on a path or action text (`pathString`: at most 4096 characters, no NUL).
fn is_bounded_path(text: &str) -> bool {
    text.chars().count() <= 4096 && !text.contains('\0')
}

/// The first argument of `legendary_import`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ImportWire {
    app_name: String,
    folder_path: String,
    platform: String,
}

/// The first argument of `legendary_sync_saves`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct SyncSavesWire {
    app_name: String,
    arg: String,
    path: String,
}

/// The first argument of `legendary_egl_sync`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct EglSyncWire {
    path_or_action: String,
}

/// The first argument of `legendary_change_install_path`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ChangePathWire {
    app_name: String,
    new_path: String,
}

/// The first argument of `legendary_move_install`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct MoveInstallWire {
    app_name: String,
    new_install_path: String,
    /// Every store's installs but this title's own; `null` (or absent) is "could not be listed", and the old folder
    /// is then not deleted. Joined with this crate's own legendary installs.
    known_installs: Option<Vec<gamelib_launch::move_install::Known>>,
    /// The title of each known install by its key, for a refusal that names the other game.
    #[serde(default)]
    known_titles: std::collections::BTreeMap<String, String>,
    /// The caller's protected roots, added to the home and app folders. Absent from the TypeScript's request.
    #[serde(default)]
    protected_roots: Vec<String>,
}

/// The first argument of `legendary_eos_remove`: the renderer's raw confirmation, kept as the JSON it sent so the gate
/// can compare it with the boolean `true` (an absent key and `null` both read as no confirmation).
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct EosRemoveWire {
    confirmed: Option<Value>,
}

/// The first argument of `legendary_eos_is_enabled`: the app name is optional and only read on Linux.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct EosOptionalAppWire {
    app_name: Option<String>,
}

/// The arguments of `legendary_login`. The code is a credential: this type has no `Debug`, so it can never be formatted
/// into a log line or an error.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct LoginWire {
    code: String,
    os_user: String,
}

/// The argument of `legendary_user_info`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct UserInfoArgs {
    os_user: String,
}

/// The argument of `legendary_launch_options`: an app name, held to the same rule as `GameInfoArgs`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct AppArgs {
    app_name: String,
}

/// The argument of `legendary_apply_mac_arch`. The verdict stays text here so a wrong one is `<op>:bad-args`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ApplyMacArchArgs {
    app_name: String,
    verdict: String,
}

/// The argument of `legendary_game_info`. An app name with a path separator or a NUL is `<op>:bad-args`, so it
/// can never become part of a metadata path (T-91-27; the TS `LegendaryAppName` is a bare string).
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct GameInfoArgs {
    app_name: String,
    force_reload: Option<bool>,
}

/// An op that takes no argument: exactly `[]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArgs {}

/// The arguments of an op decoded strictly: the whole argument list is the JSON array a struct (or tuple
/// struct) with `deny_unknown_fields` reads, so a missing, extra or mistyped argument fails. The error is the
/// fixed `<op>:bad-args`: what the renderer or the CLI sent never reaches it.
fn decode<T: DeserializeOwned>(op: &str, args: &[Value]) -> Result<T, String> {
    serde_json::from_value(Value::Array(args.to_vec())).map_err(|_| format!("{op}:bad-args"))
}

/// The one object argument of an op, decoded strictly (the arg structs deny unknown fields).
fn decode_one<T: DeserializeOwned>(op: &str, args: &[Value]) -> Result<T, String> {
    let [arg] = args else {
        return Err(format!("{op}:bad-args"));
    };
    serde_json::from_value(arg.clone()).map_err(|_| format!("{op}:bad-args"))
}

#[cfg(feature = "testing")]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EchoArgs {
    n: u64,
}

/// The test-only arms: `echo` proves the strict decode and a success, `panic` the `<op>:panic` arm.
#[cfg(feature = "testing")]
fn test_route(op: &str, args: &[Value]) -> Option<Result<Value, String>> {
    match op {
        "legendary_test_echo" => Some(decode_one::<EchoArgs>(op, args).map(|a| Value::from(a.n))),
        "legendary_test_panic" => panic!("test panic"),
        _ => None,
    }
}

/// The op wrapper (D-17): `work` runs holding a `Shutdown` registrant for exactly its lifetime and is raced
/// against the shutdown token, answering `<op>:shutdown` when cancelled and `<op>:panic` when it panics. Once
/// shutdown has begun, `work` is not started at all.
pub async fn guarded<F>(op: &str, ctx: &LegendaryCtx, work: F) -> Result<Value, String>
where
    F: Future<Output = Result<Value, String>>,
{
    let shutdown = &ctx.launch.engine.shutdown;
    let _registrant = shutdown.register("legendary");
    let token = shutdown.token();
    let work = std::pin::pin!(work);
    let mut work = CatchUnwind(work);
    tokio::select! {
        biased;
        _ = token.cancelled() => Err(format!("{op}:shutdown")),
        done = &mut work => match done {
            Ok(result) => result,
            Err(()) => Err(format!("{op}:panic")),
        },
    }
}

/// `futures::FutureExt::catch_unwind` for one future, without the crate: a panic in `poll` is an
/// `Err(())` and the future is never polled again.
struct CatchUnwind<'a, F>(Pin<&'a mut F>);

impl<F: Future> Future for CatchUnwind<'_, F> {
    type Output = Result<F::Output, ()>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.get_mut();
        match catch_unwind(AssertUnwindSafe(|| this.0.as_mut().poll(cx))) {
            Ok(Poll::Ready(value)) => Poll::Ready(Ok(value)),
            Ok(Poll::Pending) => Poll::Pending,
            Err(_) => Poll::Ready(Err(())),
        }
    }
}

/// The crate-owned runtime the synchronous entry point blocks on. Two workers, like the other service
/// crates': the shell's `rustInvoke` workers may call in concurrently.
fn runtime() -> Result<&'static Runtime, String> {
    static RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("legendary")
                .enable_all()
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// [`dispatch`] for a plain thread: blocks on the crate's own runtime. Called from inside a tokio
/// runtime it answers `<op>:wrong-thread` instead of panicking in `block_on`.
pub fn dispatch_sync(op: &str, args: &[Value], ctx: &LegendaryCtx) -> Result<Value, String> {
    if Handle::try_current().is_ok() {
        return Err(format!("{op}:wrong-thread"));
    }
    runtime()
        .map_err(|e| format!("{op}:no-runtime ({e})"))?
        .block_on(dispatch(op, args, ctx))
}

#[cfg(all(test, feature = "testing"))]
mod tests {
    use super::*;
    use crate::ctx::{LegendaryPaths, Platform};
    use crate::testing::ScriptedRunner;
    use gamelib_core::clock::SystemClock;
    use gamelib_core::shutdown::Shutdown;
    use gamelib_engine::ctx::{EngineCtx, EnginePaths, Platform as EnginePlatform};
    use gamelib_info::ctx::{InfoCtx, InfoPaths, Platform as InfoPlatform};
    use gamelib_info::http::ReqwestHttp;
    use gamelib_knownfix::ctx::KnownFixCtx;
    use gamelib_launch::ctx::LaunchCtx;
    use gamelib_proc::SpecProcRunner;
    use gamelib_store::host::StoreHost;
    use gamelib_wine::ctx::WineCtx;
    use std::path::Path;
    use std::sync::Arc;

    /// A `LaunchCtx` rooted in `root`, built the way `gamelib-launch-cli` builds one: nothing reads the real profile.
    fn launch_ctx(root: &Path) -> Arc<LaunchCtx> {
        let engine = Arc::new(
            EngineCtx::new(
                Arc::new(StoreHost::new()),
                Arc::new(SystemClock),
                EnginePlatform::Linux,
                EnginePaths {
                    app_folder: root.to_path_buf(),
                    user_data: root.to_path_buf(),
                    tools_path: root.join("tools"),
                    user_home: root.join("home"),
                    temp: root.join("temp"),
                },
                Shutdown::new(),
            )
            .with_proc(Arc::new(SpecProcRunner)),
        );
        let knownfix = Arc::new(KnownFixCtx::new(
            engine.clone(),
            None,
            "https://relay.test",
            "1.2.3",
        ));
        let wine = Arc::new(WineCtx::new(engine.clone(), root.join("runtimes")));
        let info = Arc::new(InfoCtx::new(
            Arc::new(StoreHost::new()),
            Arc::new(SystemClock),
            InfoPlatform::Linux,
            InfoPaths {
                app_folder: root.to_path_buf(),
                user_data: root.to_path_buf(),
                temp: root.join("temp"),
                public_dir: None,
            },
            "0.0.0".to_string(),
            Shutdown::new(),
            Arc::new(ReqwestHttp::new()),
        ));
        Arc::new(LaunchCtx::new(engine, knownfix, wine, info))
    }

    /// Every op the crate lists (`OPS` and `CLI_ONLY_OPS`) has a `route` arm: `route` ends in a `_` arm that answers
    /// `unknown op: <op>`, so an op listed but never given an arm would answer that. The call carries three booleans, an
    /// argument list no op accepts, over a context whose runner is unscripted (a run it was asked for would be noted as a miss
    /// and answered with an error, never reach a real legendary), so every op stops at its argument decode.
    #[tokio::test]
    async fn every_listed_op_reaches_its_route() {
        let home = gamelib_testutil::FakeHome::new("legendary-route-reach-");
        let runner = ScriptedRunner::new(Vec::new(), Vec::new());
        let ctx = LegendaryCtx::new(
            launch_ctx(home.root()),
            LegendaryPaths::derive(home.root(), &home.root().join("tools"), None),
            Platform::Linux,
            false,
        )
        .with_runner(runner.clone());
        let nothing_accepts = [Value::Bool(true), Value::Bool(true), Value::Bool(true)];
        let mut reached = 0;
        for op in OPS.iter().chain(CLI_ONLY_OPS.iter()) {
            let answer = dispatch(op, &nothing_accepts, &ctx).await;
            let Err(text) = answer else {
                panic!("{op} accepted an argument list no op accepts: {answer:?}");
            };
            assert!(
                !text.starts_with("unknown op:"),
                "{op} is listed but has no route arm: {text}"
            );
            assert_eq!(text, format!("{op}:bad-args"), "{op}");
            reached += 1;
        }
        assert_eq!(reached, OPS.len() + CLI_ONLY_OPS.len());
        assert!(reached > 0);
        assert!(runner.calls().is_empty(), "no op may run legendary here");
        assert!(runner.misses().is_empty());
        // And the check can fail: a name in neither list is the one answer it looks for.
        assert_eq!(
            dispatch("legendary_not_an_op", &[], &ctx).await,
            Err("unknown op: legendary_not_an_op".to_string())
        );
    }
}
