//! The sideload launch (92.2-14, D-13, D-17): `launchGame` (`storeManagerCommon/games.ts`) and `SideloadGame.stop`
//! (`sideload/games.ts`) in Rust, over the launcher steps of [`steps`]. The game runs as a `SpawnClass::Game` child (D-05: it
//! outlives GameLib's helpers).
//!
//! `launch` composes the run in the TS order: the entry, the per-game settings (`targetExe` replaces the executable), the
//! browser-game refusal, the launch settings the engine overlays, the launcher arguments, the store prepare step, the wine
//! prepare step for a game that is not native, the wrappers, the `playing` status and the run: the native path (the permission
//! probe, the environment, the wrapper shift, `callRunner`, the permission change) or the wine path (the window raise on macOS
//! and `runWineCommand`).
//!
//! A step that fails (the TS threw) is the launch's exception path, not a refusal: the error is logged once in the general log
//! and twice in the game's own launch log (`An exception occurred when launching the game:`, then the error), and the launch
//! answers `false`. The answer is `{ launched, rotated }`: `rotated` is whether this writer took the rotation, so the funnel
//! never rotates a log the manager already rotated.
//!
//! **An app the library lacks** is refused with the fixed [`UNKNOWN_APP_REFUSAL`] (delta `sideload-launch-refuses-an-unknown-app`;
//! the TS answered `{}` from `getGameInfo` and threw a `TypeError` at the destructure of `install`): `launch_facts` fails and
//! `launch` answers `launched: false` before it opens a log or starts anything.
//!
//! The wine prepare step's success is checked (delta `sideload-launch-checks-wine-prepare`): a prepare that failed ends the launch
//! with `launched: false`, before a window is raised or a command runs.
//!
//! The result of a native game's run is read (delta `sideload-launch-reads-the-run-result`): a run that failed to start answers
//! `launched: false` with one fixed line, where the TS answered `launched: true` whatever the run said. A game that ran and then
//! exited non-zero or was ended by a signal did start (92.3 WR-03): it answers `launched: true` and its exit code or signal is
//! logged in fixed words ([`run_ended_line`]), never as "the run did not start".
//!
//! The program file of a game under Wine is looked for before anything starts (delta `sideload-launch-checks-the-program-is-there`,
//! decided in 98.5-36): an absolute path that the disk says is not there ends the launch with `launched: false` and one fixed
//! line, before the store prepare, the Wine prepare, the `playing` status, the window raise and the Wine command. Nothing is
//! guessed from how Wine or the game ended: a path that is not absolute, or whose presence cannot be read, goes on as before, and
//! a game that ran and ended with any exit code stays launched. The TS started Wine whatever the file, so a link to a game whose
//! `.exe` was gone opened GameLib and closed it again with no message; now the link rule's box follows from the answer. A native
//! game is not asked: its permission step already fails on a missing file.
//!
//! **Apple's own apps** (delta `sideload-launch-opens-a-system-app-through-macos`, quick 261224-eqy): a native game on a Mac
//! whose program, the one that would run, really lies inside an `.app` under `/System` is not executed: macOS kills such a
//! program when another app runs it. It runs as `/usr/bin/open -W -n -a <bundle> --args ...` ([`system_app`]), wrapped by the
//! wrapper commands as any program is, with no executable probe and no permission change (`/System` is read-only). `open`
//! stays for as long as the app does and exits 0 however the app ended, so a non-zero exit is a run that did not start and a
//! signal means GameLib lost track of the app. The app is no child of `open`, so the run is given the bundle and a kill
//! through the registry ends the app too.
//!
//! **Quirk kept on purpose (parity):** a game whose entry has a `browserUrl` throws `Browser games are not supported in this
//! build`.

pub mod hooks;
pub mod steps;
mod system_app;

use gamelib_engine::config::global_settings;
use gamelib_engine::jsutil::js_truthy;
use gamelib_engine::key::engine_key_for;
use gamelib_knownfix::launch::read_launch_overrides;
use gamelib_knownfix::reader::read_known_fixes;
use gamelib_knownfix::types::Runner;
use gamelib_launch::builders::wrappers::split as shlex_split;
use gamelib_launch::runner::call_runner::{
    EnvList, RunnerCallArgs, RunnerHost, RunnerProps, SpawnClassArg,
};
use gamelib_launch::runner::stream::LogHandOff;
use gamelib_launch::runner::RunnerName;
use gamelib_launch::wine_shutdown::{self, ShutdownFuture, WineShutdownSteps};
use gamelib_log::{Level, Prefix};
use gamelib_safety::safe_path::{fold_key, is_strictly_inside};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::path::{Component, Path, PathBuf};

pub use hooks::{launch_request, LaunchSource, SideloadHooks, WineScope};
pub use steps::{
    CommandOutput, GameLogWriter, GamelibLaunchSteps, LaunchError, LaunchHosts, LaunchSteps,
    PrepareResult, WineGameRun, WineHelperRun, WinePrepareResult,
};

use crate::ctx::{Platform, SideloadCtx};
use crate::library::{game_info, js_dirname};

/// What a funnel `launch` call carries (the shell's own frame), with the process facts the crate may not read itself.
#[derive(Debug, Clone)]
pub struct LaunchRequest {
    pub app_name: String,
    /// The arguments the caller passed, verbatim.
    pub args: Vec<String>,
    /// The launch option the player picked (`launchArguments`), when the funnel carried one. A launch from a source with no
    /// option (the CLI) has none.
    pub launch_arguments: Option<LaunchArguments>,
    /// `isCLINoGui`: the process was started with `--no-gui`.
    pub no_gui: bool,
    /// The log hand-off the funnel sent: the target, the writer's switch and whether the rotation is still owed.
    pub log: LogHandOff,
    /// The process environment (`process.env`) and `PATH`.
    pub host: RunnerHost,
}

/// A launch option the renderer picked (`LaunchOption`): a plain list of parameters, a DLC or an alternative executable. The
/// shape the GOG crate reads for the same frame.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchArguments {
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub parameters: Option<String>,
    #[serde(default)]
    pub executable: Option<String>,
}

impl LaunchArguments {
    /// An alternative executable (`type: 'altExe'`).
    pub fn is_alt_exe(&self) -> bool {
        self.kind.as_deref() == Some("altExe")
    }

    /// `type === undefined || type === 'basic'`: the option's `parameters` are extra arguments.
    pub fn carries_parameters(&self) -> bool {
        matches!(self.kind.as_deref(), None | Some("basic"))
    }
}

/// `{ launched, rotated }`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaunchOutcome {
    pub launched: bool,
    pub rotated: bool,
}

impl LaunchOutcome {
    pub fn to_value(self) -> Value {
        json!({ "launched": self.launched, "rotated": self.rotated })
    }
}

// ---------------------------------------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------------------------------------

fn log_backend(ctx: &SideloadCtx, level: Level, text: &str) {
    ctx.log(Prefix::Backend, level, text);
}

/// Sets `env[key]`, keeping the position an earlier assignment gave the key (a JS object spread).
fn upsert(env: &mut Vec<(String, String)>, key: String, value: String) {
    match env.iter_mut().find(|(k, _)| *k == key) {
        Some(entry) => entry.1 = value,
        None => env.push((key, value)),
    }
}

fn merge(env: &mut Vec<(String, String)>, more: Vec<(String, String)>) {
    for (key, value) in more {
        upsert(env, key, value);
    }
}

/// `path.basename`: the last segment (both separators on a Windows host). The host's, as the TS's `path` was and as
/// [`js_dirname`] is, not the context's platform: the folder and the name of one path are cut by the same rule.
fn js_basename(path: &str) -> String {
    let is_sep = |c: char| c == '/' || (cfg!(windows) && c == '\\');
    path.trim_end_matches(is_sep)
        .rsplit(is_sep)
        .next()
        .unwrap_or_default()
        .to_string()
}

fn text_of<'a>(info: &'a Value, key: &str) -> Option<&'a str> {
    info.get(key).and_then(Value::as_str)
}

/// `showDialogBoxModalAuto(deps, { title, message, type: 'ERROR' })`: the main window is raised, then the in-app dialog is sent
/// with no buttons and no acknowledgement id. A context with no UI (the CLI) shows nothing.
fn show_error_dialog(ctx: &SideloadCtx, title: &str, message: &str) {
    let Some(ui) = ctx.ui() else {
        return;
    };
    ui.raise_main_window();
    ui.show_dialog(title, message, "ERROR", "");
}

/// The dialog of a launch that was refused for `message`.
fn dialog_launch_aborted(ctx: &SideloadCtx, message: &str) {
    let title = ctx.launch.engine.i18n.t(
        "box.error.launchAborted",
        "Launch aborted",
        &Map::<String, Value>::new(),
    );
    show_error_dialog(ctx, &title, message);
}

/// The one line an app the library lacks is refused with (delta `sideload-launch-refuses-an-unknown-app`): the TS read a field of
/// the missing entry and threw the V8 `TypeError`. The line is fixed: it names no app, no path and no argument.
pub const UNKNOWN_APP_REFUSAL: &str = "the game is not in the sideload library";

/// The refusal of a step that needs an app the library lacks.
fn unknown_game() -> LaunchError {
    LaunchError::new(format!("Error: {UNKNOWN_APP_REFUSAL}"))
}

/// The line of a native game whose run did not start (delta `sideload-launch-reads-the-run-result`), in the general log and the
/// game's own launch log. It carries nothing the run said: no path and no argument.
const RUN_FAILED_LINE: &str = "Error launching game: the run did not start";

/// The line of a game under Wine whose program file is not there (delta `sideload-launch-checks-the-program-is-there`), in the
/// general log and the game's own launch log. Fixed: it names no path.
const PROGRAM_MISSING_LINE: &str = "Error launching game: the program file is not there";

/// The line of a native game that ran and ended badly (92.3 WR-03): `settle` in `gamelib-launch`'s `call_runner` words a
/// non-zero exit as `Process exited with code <n>` and a signal death as `Process terminated with signal <NAME>`, both fixed text
/// with no path. Only those two shapes are recognised (the number must be an integer, the signal name alphanumeric); anything else
/// is a run that did not start and keeps [`RUN_FAILED_LINE`].
fn run_ended_line(error: &str) -> Option<String> {
    if let Some(code) = error.strip_prefix("Process exited with code ") {
        let digits = code.strip_prefix('-').unwrap_or(code);
        if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
            return Some(format!("The game exited with code {code}"));
        }
    }
    if let Some(signal) = error.strip_prefix("Process terminated with signal ") {
        if !signal.is_empty() && signal.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Some(format!("The game was ended by signal {signal}"));
        }
    }
    None
}

/// The line of an alternative executable that was not honoured (delta `sideload-launch-honours-launch-arguments`): fixed, it names
/// no path.
const ALT_EXE_IGNORED_LINE: &str =
    "Ignoring the alternative executable: it is not inside the game's install folder";

/// `path` with its `.` and `..` segments resolved by name alone (no file is touched), or `None` when a `..` would climb above
/// the root.
fn lexical(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    Some(out)
}

/// `child` lies strictly inside `parent`, compared by component (never by string prefix), case-folded when `insensitive`. The
/// Windows verbatim prefix (`\\?\`) is stripped first, so a resolved path compares against a plain one.
fn is_inside(child: &Path, parent: &Path, insensitive: bool) -> bool {
    is_strictly_inside(
        &fold_key(child, insensitive),
        &fold_key(parent, insensitive),
    )
}

/// An alternative executable the launch may run: `candidate` (absolute, or relative to `folder`) resolved by name, when it lies
/// strictly inside `folder`, the game's install folder. Anything else (an empty or NUL-bearing value, a relative `folder`, a path
/// that climbs out through `..`, the folder itself) is `None`, so a launch option from a protocol link or another window can
/// never name a program elsewhere on the disk (T-92.3-09).
///
/// Two checks, both needed (92.3 IN-06). By name: the resolved path lies inside the folder as stored, or inside the folder's real
/// path (another spelling of the same folder, such as macOS `/var` for `/private/var`). By real path: when the candidate exists,
/// its real path must lie inside the folder's real path, so a link in the folder that leads out of it is refused. A candidate that
/// is not there (not-found) has nothing to run: the by-name answer stands and the launch's missing-program check handles it. Any
/// other error (a path below a plain file, a permission) refuses. The answer is the by-name path, so a link keeps its own spelling.
/// A link swapped in between this check and the start is not defended against: whoever can do that can already replace the
/// game's own program (T-m5k-04). On macOS and Linux a Windows-style candidate such as `C:\x.exe` is one relative name that names
/// nothing.
fn alt_executable_inside(folder: &str, candidate: &str) -> Option<String> {
    if candidate.is_empty() || candidate.contains('\0') || folder.is_empty() {
        return None;
    }
    let root = Path::new(folder);
    if !root.is_absolute() {
        return None;
    }
    let root = lexical(root)?;
    let wanted = Path::new(candidate);
    let full = if wanted.is_absolute() {
        lexical(wanted)?
    } else {
        lexical(&root.join(wanted))?
    };
    let insensitive = cfg!(windows);
    let real_root = std::fs::canonicalize(&root).ok();
    let by_name = is_inside(&full, &root, insensitive)
        || real_root
            .as_deref()
            .is_some_and(|real| is_inside(&full, real, insensitive));
    if !by_name {
        return None;
    }
    match std::fs::canonicalize(&full) {
        Ok(real) => {
            if !is_inside(&real, real_root.as_deref()?, insensitive) {
                return None;
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return None,
    }
    Some(full.to_string_lossy().into_owned())
}

/// The entry's `install` object: an app the library lacks (an empty entry) has none.
fn install_of(info: &Value) -> Option<&Value> {
    info.get("install").filter(|i| i.is_object())
}

// ---------------------------------------------------------------------------------------------------------
// What the funnel asks before a launch
// ---------------------------------------------------------------------------------------------------------

/// `resolveTitleForGame(game, appName)`: the library's title for the app, the app name when the library has none (an unknown app
/// is `{}`, which the TS read quietly).
pub fn game_title(ctx: &SideloadCtx, app_name: &str) -> String {
    let info = game_info(ctx, app_name);
    match text_of(&info, "title") {
        Some(title) if !title.is_empty() => title.to_string(),
        _ => app_name.to_string(),
    }
}

/// `SideloadGame.isNative`: a browser game, any game on a Windows host, a Mac game on a Mac host and a Linux game (the platform
/// compared in lower case) on a Linux host. An app the library lacks is refused (see [`UNKNOWN_APP_REFUSAL`]).
pub fn is_native(ctx: &SideloadCtx, app_name: &str) -> Result<bool, LaunchError> {
    let info = game_info(ctx, app_name);
    let Some(install) = install_of(&info) else {
        return Err(unknown_game());
    };
    let Some(platform) = text_of(install, "platform").filter(|p| !p.is_empty()) else {
        return Ok(false);
    };
    Ok(platform == "Browser"
        || ctx.platform == Platform::Windows
        || (ctx.platform == Platform::Mac && platform == "Mac")
        || (ctx.platform == Platform::Linux && platform.to_lowercase() == "linux"))
}

/// What the funnel asks about a game before it launches (`launch_facts`): the game's entry, its stored settings, whether it is
/// native, the four global flags the funnel reads and whether the process runs without a window.
#[derive(Debug, Clone, PartialEq)]
pub struct LaunchFacts {
    pub game_info: Value,
    pub settings: Value,
    pub is_native: bool,
    pub minimize_on_launch: bool,
    pub no_tray_icon: bool,
    pub disable_logs: bool,
    pub disable_playtime_sync: bool,
    pub cli_no_gui: bool,
}

impl LaunchFacts {
    /// The shape the funnel's `launch_facts` reply has on the wire.
    pub fn to_value(&self) -> Value {
        json!({
            "gameInfo": self.game_info,
            "settings": self.settings,
            "isNative": self.is_native,
            "global": {
                "minimizeOnLaunch": self.minimize_on_launch,
                "noTrayIcon": self.no_tray_icon,
                "disableLogs": self.disable_logs,
                "disablePlaytimeSync": self.disable_playtime_sync,
            },
            "cliNoGui": self.cli_no_gui,
        })
    }
}

/// `answerFunnelHook`'s `launch_facts` arm: `getGameInfo`, `getSettings`, `isNative` (which reads the entry again) and the global
/// settings, in that order. An app the library lacks is refused in `isNative`.
pub fn launch_facts(
    ctx: &SideloadCtx,
    steps: &dyn LaunchSteps,
    app_name: &str,
    cli_no_gui: bool,
) -> Result<LaunchFacts, LaunchError> {
    let info = game_info(ctx, app_name);
    let settings = steps.game_settings(app_name);
    let native = is_native(ctx, app_name)?;
    let global = global_settings(&ctx.launch.engine);
    let flag = |key: &str| global.get(key).is_some_and(js_truthy);
    Ok(LaunchFacts {
        game_info: info,
        settings,
        is_native: native,
        minimize_on_launch: flag("minimizeOnLaunch"),
        no_tray_icon: flag("noTrayIcon"),
        disable_logs: flag("disableLogs"),
        disable_playtime_sync: flag("disablePlaytimeSync"),
        cli_no_gui,
    })
}

/// The two known-fix reads a sideload launch relies on (`readKnownFixes` and `readKnownFixLaunchOverridesSync`), as the oracle
/// recorded them: `{ tier1, overrides: { launchArgs, exeOverride? } }`. A sideload has no fix file, so both are empty.
pub fn known_fix_facts(ctx: &SideloadCtx, app_name: &str, install_path: Option<&str>) -> Value {
    let tier1 = read_known_fixes(&ctx.launch.knownfix, app_name, Runner::Sideload)
        .and_then(|fix| serde_json::to_value(fix).ok())
        .unwrap_or(Value::Null);
    let overrides = read_launch_overrides(
        &ctx.launch.knownfix,
        app_name,
        Runner::Sideload,
        install_path,
    );
    let mut out = Map::new();
    out.insert("launchArgs".into(), json!(overrides.launch_args));
    if let Some(exe) = overrides.exe_override {
        out.insert("exeOverride".into(), Value::String(exe));
    }
    json!({ "tier1": tier1, "overrides": Value::Object(out) })
}

/// `resolveLaunchUmuId(deps, appName, 'sideload')`: best effort. A lookup that fails is logged and answers no id, so a launch
/// goes on without a `GAMEID`.
pub async fn resolve_launch_umu_id(
    ctx: &SideloadCtx,
    steps: &dyn LaunchSteps,
    app_name: &str,
) -> Option<String> {
    match steps.umu_id(app_name).await {
        Ok(id) => id.filter(|id| !id.is_empty()),
        Err(error) => {
            log_backend(
                ctx,
                Level::Warning,
                &format!(
                    "umu id lookup for {app_name} failed, launching without GAMEID: {}",
                    error.general
                ),
            );
            None
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// The launch
// ---------------------------------------------------------------------------------------------------------

/// `launchGame` behind the funnel's `launch` arm: the launch, with a throw out of it logged and answered `false`. An app the
/// library lacks is refused before a log is opened or anything starts: one fixed line in the general log, `launched: false`.
pub async fn launch(
    ctx: &SideloadCtx,
    steps: &dyn LaunchSteps,
    request: LaunchRequest,
) -> LaunchOutcome {
    if install_of(&game_info(ctx, &request.app_name)).is_none() {
        log_backend(
            ctx,
            Level::Warning,
            &format!("Launch refused: {UNKNOWN_APP_REFUSAL}"),
        );
        return LaunchOutcome {
            launched: false,
            rotated: false,
        };
    }
    let writer = GameLogWriter::from_hand_off(ctx.launch.log_sink.clone(), &request.log);
    let launched = match launch_inner(ctx, steps, &request, &writer).await {
        Ok(launched) => launched,
        Err(error) => {
            log_backend(ctx, Level::Error, &error.general);
            writer.error("An exception occurred when launching the game:");
            writer.error(&error.writer);
            false
        }
    };
    LaunchOutcome {
        launched,
        rotated: writer.rotation_claimed(),
    }
}

/// Whether the launch changes the permissions of `executable`: on Linux always, on a Mac for anything but an app bundle (the TS:
/// the bundle gives an error, but scripts need it).
fn changes_permissions(ctx: &SideloadCtx, executable: &str) -> bool {
    ctx.platform == Platform::Linux
        || (ctx.platform == Platform::Mac && !executable.ends_with(".app"))
}

async fn launch_inner(
    ctx: &SideloadCtx,
    steps: &dyn LaunchSteps,
    request: &LaunchRequest,
    writer: &GameLogWriter,
) -> Result<bool, LaunchError> {
    let app_name = request.app_name.as_str();

    let info = game_info(ctx, app_name);
    let Some(install) = install_of(&info) else {
        return Err(unknown_game());
    };
    let mut executable = text_of(install, "executable")
        .unwrap_or_default()
        .to_string();
    let browser_url = text_of(&info, "browserUrl").is_some_and(|url| !url.is_empty());

    let stored = steps.game_settings(app_name);
    if let Some(target) = text_of(&stored, "targetExe").filter(|t| !t.is_empty()) {
        executable = target.to_string();
    }
    if browser_url {
        return Err(LaunchError::new(
            "Error: Browser games are not supported in this build",
        ));
    }

    // The player's alternative executable beats the game's own `targetExe` setting, as for the other runners; it runs only from
    // inside the game's install folder (delta `sideload-launch-honours-launch-arguments`).
    if let Some(alt) = request
        .launch_arguments
        .as_ref()
        .filter(|arguments| arguments.is_alt_exe())
    {
        let folder = text_of(install, "install_path")
            .filter(|folder| !folder.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| js_dirname(text_of(install, "executable").unwrap_or_default()));
        match alt_executable_inside(&folder, alt.executable.as_deref().unwrap_or_default()) {
            Some(inside) => executable = inside,
            None => log_backend(ctx, Level::Warning, ALT_EXE_IGNORED_LINE),
        }
    }

    let runner = text_of(&info, "runner").unwrap_or("sideload");
    let key = engine_key_for(runner, app_name);
    let settings = steps.launch_settings(key.as_deref(), &stored);

    // The order the shared funnel gives GOG: the picked option's parameters, the launcher arguments, then the caller's.
    let mut extra_args = match request
        .launch_arguments
        .as_ref()
        .filter(|arguments| arguments.carries_parameters())
        .and_then(|arguments| arguments.parameters.as_deref())
    {
        Some(text) => shlex_split(text)
            .map_err(|error| LaunchError::new(format!("Error: {}", error.message())))?,
        None => Vec::new(),
    };
    extra_args.extend(match settings.get("launcherArgs").and_then(Value::as_str) {
        Some(text) => shlex_split(text)
            .map_err(|error| LaunchError::new(format!("Error: {}", error.message())))?,
        None => Vec::new(),
    });
    extra_args.extend(request.args.iter().cloned());
    let extra_joined = extra_args.join(" ");

    if executable.is_empty() {
        return Ok(false);
    }
    let native = is_native(ctx, app_name)?;
    // The bundle of an Apple system app (delta `sideload-launch-opens-a-system-app-through-macos`): asked for the program that
    // would run, and only for a native game on a Mac.
    let system_app = (native && ctx.platform == Platform::Mac)
        .then(|| steps.real_path(&executable))
        .flatten()
        .and_then(|real| system_app::system_app_bundle(&real));

    // A program that is certainly not there is not started (delta `sideload-launch-checks-the-program-is-there`). `executable` is
    // the one that would run: `targetExe` and the player's alternative executable have replaced the stored one by now.
    if !native && steps.program_missing(&executable) {
        log_backend(ctx, Level::Error, PROGRAM_MISSING_LINE);
        writer.error(PROGRAM_MISSING_LINE);
        return Ok(false);
    }

    let prepared = steps.prepare_launch(&settings, writer, &info).await?;
    if !prepared.success {
        writer.error(&format!(
            "Launch aborted: {}",
            prepared.failure_reason.as_deref().unwrap_or("undefined")
        ));
        dialog_launch_aborted(ctx, prepared.failure_reason.as_deref().unwrap_or_default());
        return Ok(false);
    }

    // The sideload path does not merge tier-1 envVariables (unchanged), so it opts out of tier-1 in the overlay base and log.
    let wine = if native {
        None
    } else {
        let wine = steps.prepare_wine_launch(app_name, writer).await?;
        // The prepare's success is checked (delta `sideload-launch-checks-wine-prepare`; the TS ignored it and went on to run the
        // game in a prefix that was not ready), as the store launches check it: the reason is the game's own log's, and the
        // dialog shows it when there is one.
        if !wine.success {
            writer.error(&format!(
                "Launch aborted: {}",
                wine.failure_reason.as_deref().unwrap_or("undefined")
            ));
            if let Some(reason) = wine.failure_reason.as_deref().filter(|r| !r.is_empty()) {
                dialog_launch_aborted(ctx, reason);
            }
            return Ok(false);
        }
        Some(wine)
    };

    let wrappers = steps
        .wrappers(
            &settings,
            prepared.mango_hud_command.as_deref(),
            prepared.game_mode_bin.as_deref(),
            prepared.game_scope_command.as_deref(),
        )
        .await?;

    ctx.send(
        "gameStatusUpdate",
        vec![json!({ "appName": app_name, "runner": runner, "status": "playing" })],
    );

    if native {
        log_backend(
            ctx,
            Level::Info,
            &format!("launching native sideloaded game: {executable} {extra_joined}"),
        );
        if system_app.is_some() {
            log_backend(ctx, Level::Info, system_app::OPENED_LINE);
            writer.info(system_app::OPENED_LINE);
        } else if !steps.is_executable(&executable) {
            log_backend(
                ctx,
                Level::Warning,
                "File not executable, changing permissions temporarily",
            );
            // On Mac, it gives an error when changing the permissions of the file inside the app bundle. But we need it for
            // other executables like scripts.
            if changes_permissions(ctx, &executable) {
                steps.make_executable(&executable)?;
            }
        }

        let mut env: Vec<(String, String)> = Vec::new();
        merge(&mut env, steps.wrapper_env(app_name).await?);
        let install_path = text_of(install, "install_path");
        merge(&mut env, steps.env(&settings, install_path).await?);
        merge(&mut env, steps.known_fix_env(app_name).await?);

        // The game's own path, kept for the permissions restore after the run: the wrapper shift below makes `executable` the
        // first wrapper (delta `sideload-launch-restores-the-games-own-permissions`).
        let game_path = executable.clone();
        // A system app is not executed: `open` is the program from here on, and the app's bundle its argument.
        if let Some(bundle) = &system_app {
            extra_args = system_app::open_arguments(bundle, extra_args);
            executable = system_app::OPEN.to_string();
        }
        if !wrappers.is_empty() {
            if system_app.is_some() {
                log_backend(ctx, Level::Warning, system_app::WRAPPERS_LINE);
                writer.warning(system_app::WRAPPERS_LINE);
            }
            let mut shifted = wrappers.clone();
            shifted.push(executable);
            shifted.extend(extra_args);
            executable = shifted.remove(0);
            extra_args = shifted;
        }

        let args = RunnerCallArgs {
            stream_id: String::new(),
            command_parts: extra_args,
            runner: RunnerProps {
                name: RunnerName::Sideload,
                bin: js_basename(&executable),
                dir: Some(js_dirname(&executable)),
                log_prefix: "Backend".to_string(),
            },
            env: EnvList(env),
            wrappers,
            log_message_prefix: Some("Backend".to_string()),
            log_targets: writer.hand_off().into_iter().collect(),
            log_sanitizer: None,
            abort_id: None,
            track_key: Some(app_name.to_string()),
            cwd: None,
            skip_error_handler: false,
            observe: false,
            // D-05: the game outlives GameLib's helpers, so it is a `SpawnClass::Game` process.
            spawn_class: SpawnClassArg::Game,
            // The runner is the game itself.
            game_program: None,
        };
        // The run's result is read (delta `sideload-launch-reads-the-run-result`; the TS dropped it, so a game that failed to
        // start still answered `launched: true`): an abort is the player ending the game, an error a game that did not run.
        let opened = system_app.is_some();
        let run = steps.run_game(args, &request.host, system_app).await;

        // TODO (as the TS): check and revert to previous permissions. Delta `sideload-launch-restores-the-games-own-permissions`
        // (92.3 WR-02): the TS chmodded the shifted `executable`, which is the first wrapper (`gamemoderun`, a system path) when
        // wrappers are on, and a refusal there threw over the run's own result. Rust restores the game's own path, best effort:
        // a permissions restore never replaces what the run answered.
        if !opened && changes_permissions(ctx, &game_path) {
            let _ = steps.make_executable(&game_path);
        }
        if run.abort.unwrap_or(false) {
            return Ok(true);
        }
        if let Some(error) = &run.error {
            // A game that ran and ended badly started all the same (92.3 WR-03): its exit code or signal, in fixed words. For a
            // system app the result is `open`'s: it exits 0 however the app ended, so a code means the app did not start, and a
            // signal is about `open` alone.
            let ended = if opened {
                run_ended_line(error)
                    .filter(|_| error.starts_with("Process terminated with signal "))
                    .map(|_| system_app::LOST_TRACK_LINE.to_string())
            } else {
                run_ended_line(error)
            };
            if let Some(line) = ended {
                log_backend(ctx, Level::Warning, &line);
                writer.error(&line);
                return Ok(true);
            }
            // Fixed text: a spawn failure's own error can carry a path or an argument.
            log_backend(ctx, Level::Error, RUN_FAILED_LINE);
            writer.error(RUN_FAILED_LINE);
            return Ok(false);
        }
        return Ok(true);
    }

    // The Godot default (`gamelib_knownfix::godot`).
    gamelib_knownfix::godot::apply_launch_default(
        &ctx.launch.knownfix,
        app_name,
        gamelib_knownfix::types::Runner::Sideload,
        &settings,
        Some(std::path::Path::new(&executable)),
    )
    .await;

    log_backend(
        ctx,
        Level::Info,
        &format!("launching non-native sideloaded: {executable} {extra_joined}"),
    );

    // quick/261024-g3m: fire before the await, because the wine command resolves only at game exit. The folder is matched, not
    // the executable's name: the executable can be a launcher stub whose child owns the window (quick 261224-854).
    if ctx.platform == Platform::Mac {
        steps.raise_window(&format!("sideload:{app_name}"), &js_dirname(&executable));
    }

    let mut parts = vec![executable.clone()];
    parts.extend(extra_args);
    let run = steps
        .run_wine_game(WineGameRun {
            app_name,
            command_parts: parts,
            settings: with_known_fix_env(
                &settings,
                wine.map(|w| w.known_fix_env).unwrap_or_default(),
            ),
            start_folder: js_dirname(&executable),
            wrappers: &wrappers,
            log: writer,
        })
        .await?;
    // A wine program that could not be started is not a launch (98.5-18; the TS answered `launched: true` here, as it did for
    // a native run before the delta above). Fixed text, as the native branch: a spawn error can carry a path or an argument.
    // A game that ran and ended with any exit code did start, and stays launched.
    if run.spawn_failed {
        log_backend(ctx, Level::Error, RUN_FAILED_LINE);
        writer.error(RUN_FAILED_LINE);
        return Ok(false);
    }
    Ok(true)
}

/// `withKnownFixEnv(gameSettings, env)`: the settings with the known fixes' variables added to `enviromentOptions` (the TS
/// key, misspelling and all), or the settings as they are when there are none.
fn with_known_fix_env(settings: &Value, env: Vec<(String, String)>) -> Value {
    if env.is_empty() {
        return settings.clone();
    }
    let mut out = settings.clone();
    if let Some(object) = out.as_object_mut() {
        let mut options = object
            .get("enviromentOptions")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        options.extend(
            env.into_iter()
                .map(|(key, value)| json!({ "key": key, "value": value })),
        );
        object.insert("enviromentOptions".to_string(), Value::Array(options));
    }
    out
}

// ---------------------------------------------------------------------------------------------------------
// Stop
// ---------------------------------------------------------------------------------------------------------

/// `bestEffortTrackedKill`: a kill that fails is logged and stopping goes on.
async fn best_effort_kill(ctx: &SideloadCtx, steps: &dyn LaunchSteps, runner: &str, key: &str) {
    if let Err(error) = steps.tracked_kill(runner, key).await {
        ctx.log(
            Prefix::Sideload,
            Level::Warning,
            &format!("Ending the tracked run failed; stopping goes on: {error}"),
        );
    }
}

/// `SideloadGame.stop`: ends the tracked run of the game and, for a game under wine, the wine run and the wineserver. A game with
/// no executable has nothing to stop. Every step is best effort: a failure is logged and stopping goes on.
///
/// For an Apple system app the run's registry entry knows the app that was opened, so the tracked kill ends it, whatever
/// `install.executable` says.
pub async fn stop(ctx: &SideloadCtx, steps: &dyn LaunchSteps, app_name: &str) {
    let info = game_info(ctx, app_name);
    let executable = info
        .get("install")
        .and_then(|install| text_of(install, "executable"))
        .unwrap_or_default();
    if executable.is_empty() {
        return;
    }
    // Phase 72 D-13: keys match the trackKey passed at the launch spawn sites.
    best_effort_kill(ctx, steps, "sideload", app_name).await;
    if is_native(ctx, app_name).unwrap_or(true) {
        return;
    }
    best_effort_kill(ctx, steps, "wine", app_name).await;
    let stored = steps.game_settings(app_name);
    let runner = text_of(&info, "runner").unwrap_or("sideload");
    let key = engine_key_for(runner, app_name);
    let settings = steps.launch_settings(key.as_deref(), &stored);
    shutdown_wine(ctx, steps, &settings).await;
}

/// The shared shutdown ([`wine_shutdown`]) over this launch's steps.
struct StepsShutdown<'a> {
    ctx: &'a SideloadCtx,
    steps: &'a dyn LaunchSteps,
}

impl WineShutdownSteps for StepsShutdown<'_> {
    fn kill_bottle_wineserver<'a>(
        &'a self,
        bottle: &'a str,
        wineserver: &'a str,
    ) -> ShutdownFuture<'a, bool> {
        self.steps.kill_bottle_wineserver(bottle, wineserver)
    }

    fn spawn_wineserver<'a>(
        &'a self,
        wineserver: &'a str,
        wine_prefix: &'a str,
    ) -> ShutdownFuture<'a, bool> {
        Box::pin(async move {
            self.steps
                .spawn_wineserver(wineserver, wine_prefix)
                .await
                .is_ok_and(|result| result.timed_out)
        })
    }

    fn run_wine_helper<'a>(
        &'a self,
        settings: &'a Value,
        command_parts: Vec<String>,
        proton_verb: &'static str,
    ) -> ShutdownFuture<'a, ()> {
        Box::pin(async move {
            let _ = self
                .steps
                .run_wine_helper(WineHelperRun {
                    settings,
                    command_parts,
                    proton_verb,
                })
                .await;
        })
    }

    fn warn(&self, message: &str) {
        log_backend(self.ctx, Level::Warning, message);
    }
}

async fn shutdown_wine(ctx: &SideloadCtx, steps: &dyn LaunchSteps, settings: &Value) {
    wine_shutdown::shutdown_wine(&StepsShutdown { ctx, steps }, settings).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> String {
        std::env::temp_dir()
            .join("gamelib-alt-exe")
            .join("game")
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn an_alternative_executable_must_lie_strictly_inside_the_folder() {
        let root = folder();
        let inside = |c: &str| alt_executable_inside(&root, c);
        let base = Path::new(&root);
        assert_eq!(
            inside("bin/alt.sh"),
            Some(
                base.join("bin")
                    .join("alt.sh")
                    .to_string_lossy()
                    .into_owned()
            )
        );
        assert_eq!(
            inside("./bin/../alt.sh"),
            Some(base.join("alt.sh").to_string_lossy().into_owned())
        );
        let absolute = base.join("a").join("b");
        assert_eq!(
            inside(&absolute.to_string_lossy()),
            Some(absolute.to_string_lossy().into_owned())
        );
        for refused in ["", ".", "..", "../x", "a/../../x", "bin/../..", "nul\0byte"] {
            assert_eq!(inside(refused), None, "{refused:?}");
        }
        // A sibling that merely shares the folder's name as a prefix is outside it.
        let sibling = format!("{root}-other");
        assert_eq!(inside(&format!("{sibling}/game")), None);
        // No folder, or a relative one, names nothing to be inside of.
        assert_eq!(alt_executable_inside("", "bin/x"), None);
        assert_eq!(alt_executable_inside("relative/dir", "bin/x"), None);
    }

    /// A real file at `dir/rel`, folders made on the way.
    #[cfg(unix)]
    fn touch(dir: &Path, rel: &str) -> PathBuf {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "#!/bin/sh\n").unwrap();
        path
    }

    fn text(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    /// 92.3 IN-06: a link inside the folder that leads out of it is not inside it.
    #[cfg(unix)]
    #[test]
    fn a_link_inside_the_folder_to_a_file_outside_it_is_refused() {
        let tmp = tempfile::TempDir::new().unwrap();
        let game = tmp.path().join("game");
        std::fs::create_dir_all(&game).unwrap();
        let outside = touch(tmp.path(), "outside/evil.sh");
        std::os::unix::fs::symlink(&outside, game.join("alt.sh")).unwrap();
        // A link to the outside folder, then a file below it.
        std::os::unix::fs::symlink(outside.parent().unwrap(), game.join("out")).unwrap();

        assert_eq!(alt_executable_inside(&text(&game), "alt.sh"), None);
        assert_eq!(alt_executable_inside(&text(&game), "out/evil.sh"), None);
    }

    /// A link inside the folder to a file inside it is fine, and the answer keeps the link's own spelling.
    #[cfg(unix)]
    #[test]
    fn a_link_inside_the_folder_to_a_file_inside_it_is_accepted_by_its_own_path() {
        let tmp = tempfile::TempDir::new().unwrap();
        let game = tmp.path().join("game");
        let real = touch(&game, "bin/real.sh");
        std::os::unix::fs::symlink(&real, game.join("alias.sh")).unwrap();

        assert_eq!(
            alt_executable_inside(&text(&game), "alias.sh"),
            Some(text(&game.join("alias.sh")))
        );
    }

    /// The folder is itself a link (macOS `/var` is `/private/var`): a relative candidate is accepted spelled through the
    /// link, and so is a candidate given in the resolved spelling.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_is_a_link_or_is_spelled_differently_still_runs_what_is_inside_it() {
        let tmp = tempfile::TempDir::new().unwrap();
        let real_folder = tmp.path().join("real");
        let file = touch(&real_folder, "bin/x.sh");
        let linked_folder = tmp.path().join("linked");
        std::os::unix::fs::symlink(&real_folder, &linked_folder).unwrap();

        assert_eq!(
            alt_executable_inside(&text(&linked_folder), "bin/x.sh"),
            Some(text(&linked_folder.join("bin").join("x.sh")))
        );
        let resolved = std::fs::canonicalize(&file).unwrap();
        assert_eq!(
            alt_executable_inside(&text(&linked_folder), &text(&resolved)),
            Some(text(&resolved))
        );
    }

    /// A candidate below a plain file fails with an error other than not-found: refused.
    #[cfg(unix)]
    #[test]
    fn a_candidate_below_a_plain_file_is_refused() {
        let tmp = tempfile::TempDir::new().unwrap();
        let game = tmp.path().join("game");
        touch(&game, "file.txt");

        assert_eq!(alt_executable_inside(&text(&game), "file.txt/child"), None);
    }

    /// A file that is not there is still accepted by name: the launch's own missing-program check answers for it (the golden
    /// `the_program_checked_is_the_one_that_would_run` relies on it).
    #[test]
    fn a_missing_file_inside_the_folder_is_accepted_by_name() {
        let tmp = tempfile::TempDir::new().unwrap();
        let game = tmp.path().join("game");
        std::fs::create_dir_all(&game).unwrap();

        assert_eq!(
            alt_executable_inside(&text(&game), "bin/missing.sh"),
            Some(text(&game.join("bin").join("missing.sh")))
        );
    }

    #[test]
    fn the_comparison_is_by_component_and_case_only_when_asked() {
        let folder = Path::new("/games/foo");
        let child = Path::new("/Games/Foo/bin/x");
        assert!(is_inside(child, folder, true));
        assert!(!is_inside(child, folder, false));
        assert!(is_inside(Path::new("/games/foo/bin/x"), folder, false));
        // Equal is not inside, and a sibling that shares a prefix is not inside.
        assert!(!is_inside(folder, folder, true));
        assert!(!is_inside(Path::new("/games/foo-other/x"), folder, true));
    }

    #[cfg(windows)]
    #[test]
    fn a_verbatim_prefix_path_is_compared_with_a_plain_one() {
        assert!(is_inside(
            Path::new(r"\\?\C:\Games\Foo\bin\x.exe"),
            Path::new(r"C:\games\foo"),
            true
        ));
    }

    #[test]
    fn only_basic_or_untyped_options_carry_parameters() {
        let option = |kind: Option<&str>| LaunchArguments {
            kind: kind.map(str::to_string),
            parameters: Some("-x".into()),
            executable: None,
        };
        assert!(option(None).carries_parameters());
        assert!(option(Some("basic")).carries_parameters());
        assert!(!option(Some("dlc")).carries_parameters());
        assert!(!option(Some("altExe")).carries_parameters());
        assert!(option(Some("altExe")).is_alt_exe());
    }
}
