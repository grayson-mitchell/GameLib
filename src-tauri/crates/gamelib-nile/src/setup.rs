//! The `setup` op slice and Amazon's setup (92.2-18, D-12, D-13, D-17): the port of `nile/setup.ts`. In 92.2 every op here is
//! CLI-only (D-20): a name goes in `cli_only_ops` until 92.3 gives it a shell arm and moves it to `ops`.
//!
//! To add an op, put its name in `cli_only_ops` (and in `runner_host_ops` when its arguments end in the runner host), each list
//! sorted and `nile_`-prefixed, and add its `"nile_..." => {` arm to [`route`]. Nothing outside this module changes: `lib.rs`
//! already lists [`SLICE`], and `tests/scaffold.rs` checks the lists against the arms.
//!
//! **Where each function is in `setup.ts`:**
//!
//! | here | TS |
//! |---|---|
//! | [`setup`], [`setup_in_launch`] | `setup` (default export) |
//! | [`ask_nile_setup_retry`] | `askNileSetupRetry` |
//! | [`run_nile_windows_post_install`] | `runNileWindowsPostInstall` |
//! | `run_nile_setup` | `runNileSetup` |
//! | [`post_install`] | `windowsPostInstall.ts` |
//!
//! **Two hosts.** On Windows each fuel.json `PostInstall` program is started through PowerShell, waited for and judged by its
//! exit code, and a failure asks Try again / Install anyway / Cancel through the dialogs port; the install stall watchdog is
//! paused for the whole run. On macOS and Linux the engine step decides: a refused step skips the setup, a used engine runs it
//! through Wine in the game's own bottle and releases the engine afterwards, and a skipped or legacy step checks Wine first
//! (`Purpose::Setup`). There each program is judged by its exit too, without the question: by the low 8 bits of each valid
//! return, because that is all of the exit that crosses from Wine, and a failed one fails the setup after every program has
//! run (delta `nile-setup-off-windows-judges-each-program`, WR-27). `install` runs the setup on Windows only; the other hosts
//! reach it from the launch hook (92.2-19).
//! Inside a launch ([`setup_in_launch`]) it runs on the engine the launch selected: a second engine step there probes the
//! bottle again and its release drops the launch's selection (G-92.2-2, debug gog-crossover-first-launch-fails-silently).
//!
//! **Bus events.** `installAwaitingUser-<app>` (the install stall watchdog's pause) is an install observer call here
//! (`gamelib_engine::install_observer::awaiting_user`), true before and false after the wait on every path, from a drop guard
//! (delta `nile-progress-and-setup-bus-events-are-observer-calls`). `gameStatusUpdate` goes to the renderer only.
//!
//! **A TypeScript gap, not a quirk.** A `fuel.json` whose `PostInstall` is missing or not a list threw out of the TS
//! (`undefined.length`); here it is "no PostInstall instructions" (delta `nile-setup-fuel-without-post-install-is-no-actions`).

pub mod post_install;

use std::sync::Arc;

use gamelib_engine::config::{game_settings, SettingsFacts};
use gamelib_engine::launch::step::{
    end_engine_launch, select_engine_for_launch, CtxStepDeps, Purpose, SelectArgs, SelectKind,
    SelectReply,
};
use gamelib_launch::builders::env::verify_wine_prefix;
use gamelib_launch::prepare::check_wine::{check_wine_before_launch, CheckWineArgs};
use gamelib_launch::prepare::deps::CtxPrepareDeps;
use gamelib_launch::prepare::dialogs;
use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::{to_settings_bytes, Json};
use gamelib_wine::wine_cmd::command::{run_wine_command, WineCommandArgs};
use gamelib_wine::wine_cmd::env::{EnvSnapshot, GameSettingsView};
use gamelib_wine::wine_cmd::WineHost;
use serde_json::{json, Map, Value};

use crate::ctx::{NileCtx, Platform};
use crate::library::fuel::fetch_fuel_json_ordered;
use crate::library::load::get_game_info;
use crate::library::log;
use crate::runner::SeamFuture;
use crate::{decode, OpSlice, RouteFuture};
use post_install::{
    is_file_on_disk, posix_exit_worked, run_post_install_actions_with_retry, PostInstallAction,
    PostInstallError, PostInstallSpawn, RetryAnswer, SpawnAsyncPostInstall,
};

pub const SLICE: OpSlice = OpSlice {
    module: "setup",
    ops: &[],
    cli_only_ops: &["nile_setup"],
    runner_host_ops: &["nile_setup"],
    route,
};

/// What a setup can fail with. A fixed category: the OS's text can name a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupError {
    /// `powershell` could not be started (the TS rejected out of `setup`).
    Spawn,
    /// A step of the Wine or engine side could not be done (the TS rejected out of `verifyWinePrefix`).
    Wine,
    /// A PostInstall program off Windows did not run or exited outside its `ValidReturns`, compared by the low 8 bits.
    Program,
}

impl SetupError {
    /// The fixed words a log or an answer carries.
    pub fn category(self) -> &'static str {
        match self {
            SetupError::Spawn => "post-install-spawn-failed",
            SetupError::Wine => "wine-step-failed",
            SetupError::Program => "post-install-program-failed",
        }
    }
}

impl std::fmt::Display for SetupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.category())
    }
}

impl std::error::Error for SetupError {}

impl From<PostInstallError> for SetupError {
    fn from(_: PostInstallError) -> SetupError {
        SetupError::Spawn
    }
}

/// What a setup run left unfinished (`NileSetupResult`): the Windows post-install programs that did not start or reported an
/// error, which `install` withdraws the game for. Every path that runs no Windows program is 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetupOutcome {
    pub blocking_failures: usize,
}

const NO_FAILURES: SetupOutcome = SetupOutcome {
    blocking_failures: 0,
};

/// A step of the Wine or engine side could not be done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepFailed;

/// One `runWineCommand` call of the setup (`wait` true, verb `run`, the install and start folder, the prefix check on).
#[derive(Debug, Clone, PartialEq)]
pub struct WineCommand {
    pub command_parts: Vec<String>,
    pub game_settings: Value,
    pub wait: bool,
    pub proton_verb: String,
    pub game_install_path: Option<String>,
    pub skip_prefix_check: bool,
    pub start_folder: Option<String>,
}

/// What the setup asks of the Wine and engine side, one method per TS `deps` call. The production [`GamelibSetupSteps`] calls the
/// real functions; a test scripts them from the recorded calls.
pub trait SetupSteps: Send + Sync {
    /// `deps.gameConfigs.get(appName).config`: the game's stored settings.
    fn game_settings(&self, app_name: &str) -> Value;
    /// `runLaunchEngineStep`: the engine step of this setup (`Purpose::Setup`).
    fn engine_step<'a>(&'a self, args: SelectArgs) -> SeamFuture<'a, SelectReply>;
    /// `launchSettingsFor`: the stored settings under the chosen engine's overlay.
    fn launch_settings(&self, key: &str, stored: &Value) -> Value;
    /// `endEngineLaunch`.
    fn end_engine_launch(&self, key: &str);
    /// `checkWineBeforeLaunch`: whether the game's Wine can run.
    fn check_wine<'a>(&'a self, app_name: &'a str, settings: &'a Value) -> SeamFuture<'a, bool>;
    /// `launcher.verifyWinePrefix`.
    fn verify_wine_prefix<'a>(
        &'a self,
        settings: &'a Value,
    ) -> SeamFuture<'a, Result<(), StepFailed>>;
    /// `commandRunner.runWineCommand`: the program's exit code. `Err` is a program that did not run, was cancelled, timed out
    /// or ended with no code.
    fn run_wine_command<'a>(
        &'a self,
        command: WineCommand,
    ) -> SeamFuture<'a, Result<i32, StepFailed>>;
}

/// The production steps: the real engine, Wine and launch functions over the context.
pub struct GamelibSetupSteps {
    ctx: NileCtx,
    wine_host: WineHost,
}

impl GamelibSetupSteps {
    /// `host` is the runner host the op was handed (the process environment); the Wine host is built from it.
    ///
    /// The Darwin kernel release is the caller's to give ([`GamelibSetupSteps::with_darwin_release`]): this crate asks the OS no
    /// question of its own and has no `libc`. With none, a toolkit is read as "not recent enough" (`WineHost`'s own words).
    pub fn new(ctx: NileCtx, host: &RunnerHost) -> GamelibSetupSteps {
        let wine_host = WineHost {
            env: EnvSnapshot::new(host.env.clone()),
            ..WineHost::default()
        };
        GamelibSetupSteps { ctx, wine_host }
    }

    /// The Darwin kernel release (`os.release()` on macOS) a toolkit is checked against.
    pub fn with_darwin_release(mut self, release: Option<String>) -> GamelibSetupSteps {
        self.wine_host.darwin_release = release;
        self
    }

    fn view(settings: &Value) -> Result<GameSettingsView, StepFailed> {
        serde_json::from_value(settings.clone()).map_err(|_| StepFailed)
    }
}

impl SetupSteps for GamelibSetupSteps {
    fn game_settings(&self, app_name: &str) -> Value {
        Value::Object(game_settings(
            &self.ctx.launch.engine,
            &SettingsFacts::default(),
            app_name,
        ))
    }

    fn engine_step<'a>(&'a self, args: SelectArgs) -> SeamFuture<'a, SelectReply> {
        Box::pin(async move {
            select_engine_for_launch(&self.ctx.launch.engine, &CtxStepDeps, &args).await
        })
    }

    fn launch_settings(&self, key: &str, stored: &Value) -> Value {
        self.ctx.launch.engine.launch_settings.get_launch_settings(
            &self.ctx.launch.engine,
            Some(key),
            stored,
        )
    }

    fn end_engine_launch(&self, key: &str) {
        end_engine_launch(&self.ctx.launch.engine, key);
    }

    fn check_wine<'a>(&'a self, app_name: &'a str, settings: &'a Value) -> SeamFuture<'a, bool> {
        Box::pin(async move {
            let args = serde_json::from_value::<CheckWineArgs>(json!({
                "appName": app_name,
                "runner": "nile",
                "wineVersion": settings.get("wineVersion").cloned().unwrap_or(Value::Null),
                "verboseLogs": settings.get("verboseLogs").and_then(Value::as_bool).unwrap_or(false),
                "disableLogs": false,
            }));
            let Ok(args) = args else { return false };
            let deps = CtxPrepareDeps::new(&self.ctx.launch, &self.wine_host);
            // The reply also says which wine to persist into the game's settings. Writing settings is the shell's (92.3
            // wires it); this answers only whether the setup may run.
            check_wine_before_launch(&self.ctx.launch, &deps, args, &self.wine_host)
                .await
                .is_ok_and(|reply| reply.ok)
        })
    }

    fn verify_wine_prefix<'a>(
        &'a self,
        settings: &'a Value,
    ) -> SeamFuture<'a, Result<(), StepFailed>> {
        Box::pin(async move {
            let view = Self::view(settings)?;
            verify_wine_prefix(&self.ctx.launch, &view, &self.wine_host)
                .await
                .map(|_| ())
                .map_err(|_| StepFailed)
        })
    }

    fn run_wine_command<'a>(
        &'a self,
        command: WineCommand,
    ) -> SeamFuture<'a, Result<i32, StepFailed>> {
        Box::pin(async move {
            let view = Self::view(&command.game_settings)?;
            let args = WineCommandArgs {
                game_settings: Some(view),
                command_parts: command.command_parts,
                wait: command.wait,
                proton_verb: Some(command.proton_verb),
                game_install_path: command.game_install_path,
                start_folder: command.start_folder,
                skip_prefix_check: command.skip_prefix_check,
                ..WineCommandArgs::default()
            };
            // The TS dropped the result; the setup judges it (WR-27). A refusal is a result that did not run.
            let result = run_wine_command(&self.ctx.launch.wine, args, &self.wine_host).await;
            match result.code {
                Some(code) if result.ran && !result.cancelled && !result.timed_out => Ok(code),
                _ => Err(StepFailed),
            }
        })
    }
}

/// What a setup asks of the machine around it, one port each, so a test scripts them: the Wine and engine side, the PowerShell
/// child of the Windows post-install and the disk question its argv builder asks.
#[derive(Clone)]
pub struct SetupPorts {
    pub steps: Arc<dyn SetupSteps>,
    pub spawn: Arc<dyn PostInstallSpawn>,
    /// Whether a resolved command is a file. A replay of a recording made on another host answers from its own table.
    pub is_file: Arc<dyn Fn(&str) -> bool + Send + Sync>,
}

impl SetupPorts {
    /// The ports the CLI and the shell build.
    pub fn production(ctx: &NileCtx, host: &RunnerHost) -> SetupPorts {
        SetupPorts {
            steps: Arc::new(GamelibSetupSteps::new(ctx.clone(), host)),
            spawn: Arc::new(SpawnAsyncPostInstall::new(ctx.launch.clone())),
            is_file: Arc::new(is_file_on_disk),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------
// Texts and frames
// ---------------------------------------------------------------------------------------------------------

/// An i18n key with its English default.
struct Text {
    key: &'static str,
    default: &'static str,
}

const FAILED_TITLE: Text = Text {
    key: "gamelib:box.nile.setupFailed.title",
    default: "Setup didn't finish",
};
const FAILED_MESSAGE: Text = Text {
    key: "gamelib:box.nile.setupFailed.message",
    default: "GameLib couldn't finish setting up {{title}}: one or more of its setup programs didn't start or reported an error, so the game may not run. If Windows asked for permission, choose Try again and then Yes. Install anyway finishes the install without them. Cancel stops the install and keeps the downloaded files, so installing it again runs the setup again.",
};
const FAILED_RETRY: Text = Text {
    key: "gamelib:box.nile.setupFailed.retry",
    default: "Try again",
};
const FAILED_KEEP: Text = Text {
    key: "gamelib:box.nile.setupFailed.keep",
    default: "Install anyway",
};
const CANCEL: Text = Text {
    key: "gamelib:box.cancel",
    default: "Cancel",
};

/// Every key the retry question says, for the test that pins them to the recording and the shipped catalogue.
pub const TEXT_KEYS: [&str; 5] = [
    FAILED_TITLE.key,
    FAILED_MESSAGE.key,
    FAILED_RETRY.key,
    FAILED_KEEP.key,
    CANCEL.key,
];

/// `i18next.t(key, default, { title, interpolation: { escapeValue: false } })`: a plain-text surface (a native dialog), so the
/// title is not HTML-escaped.
fn translate(ctx: &NileCtx, text: &Text, title: Option<&str>) -> String {
    let mut params = Map::new();
    if let Some(title) = title {
        params.insert("title".to_string(), Value::String(title.to_string()));
    }
    ctx.launch
        .engine
        .i18n
        .t_unescaped(text.key, text.default, &params)
}

/// `askNileSetupRetry`: asks what to do after a post-install program did not start or reported an error: Try again, Install
/// anyway or Cancel. Cancel is the safe answer, so Esc, closing the dialog, a failed transport, a button past the three, no
/// dialog at all (headless) and a shutdown all land on it.
pub async fn ask_nile_setup_retry(ctx: &NileCtx, title: &str) -> RetryAnswer {
    let buttons = [
        translate(ctx, &FAILED_RETRY, None),
        translate(ctx, &FAILED_KEEP, None),
        translate(ctx, &CANCEL, None),
    ];
    let answer = dialogs::ask(
        &ctx.launch,
        &translate(ctx, &FAILED_TITLE, None),
        &translate(ctx, &FAILED_MESSAGE, Some(title)),
        &buttons,
    )
    .await;
    match answer {
        Some(0) => RetryAnswer::Retry,
        Some(1) => RetryAnswer::Keep,
        _ => RetryAnswer::Cancel,
    }
}

/// The install stall watchdog's pause: the install observer is told `true` when it begins and `false` when it is dropped,
/// whatever ended the wait (`whileAwaitingUser`'s `finally`).
struct AwaitingUser {
    app_name: String,
}

impl AwaitingUser {
    fn begin(app_name: &str) -> AwaitingUser {
        let guard = AwaitingUser {
            app_name: app_name.to_string(),
        };
        guard.send(true);
        guard
    }

    fn send(&self, awaiting: bool) {
        gamelib_engine::install_observer::awaiting_user(&self.app_name, awaiting);
    }
}

impl Drop for AwaitingUser {
    fn drop(&mut self) {
        self.send(false);
    }
}

/// `sendGameStatusUpdate(..., { status: 'redist', context: 'AMAZON' })`: the renderer's label of what is being set up.
fn send_redist_status(ctx: &NileCtx, app_name: &str) {
    ctx.emitter().emit(
        "gameStatusUpdate",
        vec![json!({
            "appName": app_name,
            "runner": "nile",
            "status": "redist",
            "context": "AMAZON",
        })],
    );
}

// ---------------------------------------------------------------------------------------------------------
// The setup
// ---------------------------------------------------------------------------------------------------------

/// `runNileWindowsPostInstall`: the Windows programs with their Try again / Install anyway / Cancel question. Each program can
/// raise its own UAC prompt and the question waits on the user, all inside the stall-watchdog-wrapped `install()`, so the whole
/// run pauses the watchdog: a question left open past the no-progress window no longer fails the install.
pub async fn run_nile_windows_post_install(
    ctx: &NileCtx,
    ports: &SetupPorts,
    app_name: &str,
    title: &str,
    base_path: &str,
    actions: &[PostInstallAction],
) -> Result<SetupOutcome, SetupError> {
    let _awaiting = AwaitingUser::begin(app_name);
    let is_file = ports.is_file.clone();
    let run = run_post_install_actions_with_retry(
        ctx,
        ports.spawn.as_ref(),
        actions,
        base_path,
        is_file.as_ref(),
        || ask_nile_setup_retry(ctx, title),
    )
    .await?;
    Ok(SetupOutcome {
        blocking_failures: run.blocking_failures,
    })
}

/// `runNileSetup`: the prefix, the status label and the programs.
async fn run_nile_setup(
    ctx: &NileCtx,
    ports: &SetupPorts,
    app_name: &str,
    title: &str,
    base_path: &str,
    post_install: &[Json],
    settings: &Value,
) -> Result<SetupOutcome, SetupError> {
    // Make sure the prefix is initialized correctly.
    if ctx.platform != Platform::Windows && ports.steps.verify_wine_prefix(settings).await.is_err()
    {
        return Err(SetupError::Wine);
    }
    let shown = post_install
        .iter()
        .map(|entry| String::from_utf8_lossy(&to_settings_bytes(entry)).into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    log(ctx, Level::Debug, &format!("PostInstall: {shown}"));
    send_redist_status(ctx, app_name);

    let actions: Vec<PostInstallAction> = post_install
        .iter()
        .map(PostInstallAction::from_json)
        .collect();
    // Windows: each program is waited for and judged by its exit code, and a failure asks Try again / Install anyway / Cancel.
    if ctx.platform == Platform::Windows {
        return run_nile_windows_post_install(ctx, ports, app_name, title, base_path, &actions)
            .await;
    }
    let mut failed = false;
    for action in &actions {
        log(
            ctx,
            Level::Info,
            &format!("Setup: Executing {}", action.display()),
        );
        let mut parts = vec![action.command.clone()];
        parts.extend(action.args.iter().cloned());
        let exit = ports
            .steps
            .run_wine_command(WineCommand {
                command_parts: parts,
                game_settings: settings.clone(),
                wait: true,
                proton_verb: "run".to_string(),
                game_install_path: Some(base_path.to_string()),
                skip_prefix_check: false,
                start_folder: Some(base_path.to_string()),
            })
            .await;
        if !exit.is_ok_and(|code| posix_exit_worked(code, action.valid_returns.as_ref())) {
            failed = true;
            // The exit only: the action's text can carry a path.
            let code = exit.map_or_else(|_| "none".to_string(), |code| code.to_string());
            log(
                ctx,
                Level::Warning,
                &format!("Setup: a PostInstall program did not finish (exit {code})"),
            );
        }
    }
    if failed {
        return Err(SetupError::Program);
    }
    Ok(NO_FAILURES)
}

fn text_of(value: Option<&Json>) -> Option<String> {
    match value {
        Some(Json::Str(text)) => Some(text.clone()),
        _ => None,
    }
}

/// `setup`: handles installing dependencies for games that include PostInstall scripts. Answers how many Windows programs
/// failed and were not accepted. Off Windows it runs its own engine step; inside a launch use [`setup_in_launch`].
pub async fn setup(
    ctx: &NileCtx,
    ports: &SetupPorts,
    app_name: &str,
    installed_path: Option<&str>,
) -> Result<SetupOutcome, SetupError> {
    setup_on(ctx, ports, app_name, installed_path, None).await
}

/// [`setup`] for the launch hook: the PostInstall programs run on `launch_settings`, the settings of the engine the launch
/// already selected. There is no engine step, no Wine check and no engine end: the selection is the launch's to release. A
/// second engine step for the same key probes the bottle again and its release drops the launch's selection (G-92.2-2, debug
/// gog-crossover-first-launch-fails-silently).
pub async fn setup_in_launch(
    ctx: &NileCtx,
    ports: &SetupPorts,
    app_name: &str,
    installed_path: Option<&str>,
    launch_settings: &Value,
) -> Result<SetupOutcome, SetupError> {
    setup_on(ctx, ports, app_name, installed_path, Some(launch_settings)).await
}

/// Both setups. `launch_settings` is the launch's selection when the setup runs inside a launch.
async fn setup_on(
    ctx: &NileCtx,
    ports: &SetupPorts,
    app_name: &str,
    installed_path: Option<&str>,
    launch_settings: Option<&Value>,
) -> Result<SetupOutcome, SetupError> {
    let Some(game) = get_game_info(ctx, app_name, false) else {
        // `logError([...])` with no prefix.
        ctx.launch.log_sink.general(
            Prefix::General,
            Level::Error,
            &format!("Could not find game info for {app_name}. Skipping setup"),
        );
        return Ok(NO_FAILURES);
    };
    let title = text_of(game.get("title")).unwrap_or_else(|| app_name.to_string());
    let install = game.get("install");
    let base_path = match installed_path {
        Some(path) => Some(path.to_string()),
        None => text_of(install.and_then(|i| i.get("install_path"))),
    };
    let Some(base_path) = base_path.filter(|path| !path.is_empty()) else {
        ctx.launch.log_sink.general(
            Prefix::General,
            Level::Error,
            &format!("Could not find install path for {title}. Skipping setup"),
        );
        return Ok(NO_FAILURES);
    };

    let Some(fuel) = fetch_fuel_json_ordered(ctx, app_name, Some(&base_path)) else {
        log(
            ctx,
            Level::Error,
            &format!("Cannot install dependencies for {title} without a fuel.json"),
        );
        return Ok(NO_FAILURES);
    };
    let post_install: Vec<Json> = match fuel.get("PostInstall").and_then(Json::as_array) {
        Some(list) => list.to_vec(),
        None => Vec::new(),
    };
    if post_install.is_empty() {
        log(
            ctx,
            Level::Info,
            &format!("No PostInstall instructions for {title}"),
        );
        return Ok(NO_FAILURES);
    }

    log(
        ctx,
        Level::Warning,
        "Running setup instructions, if you notice issues with launching a game, please report it on our Discord server",
    );

    let stored = ports.steps.game_settings(app_name);
    if ctx.platform == Platform::Windows {
        return run_nile_setup(
            ctx,
            ports,
            app_name,
            &title,
            &base_path,
            &post_install,
            &stored,
        )
        .await;
    }

    if let Some(launch_settings) = launch_settings {
        return run_nile_setup(
            ctx,
            ports,
            app_name,
            &title,
            &base_path,
            &post_install,
            launch_settings,
        )
        .await;
    }

    // On macOS the setup runs on the engine the step selects, in the game's own bottle. An engine-controlled setup skips the
    // Wine check: its self-heal would persist a derived or fallback engine into `wineVersion`.
    let reply = ports
        .steps
        .engine_step(SelectArgs {
            runner: "nile".to_string(),
            app_name: app_name.to_string(),
            title: text_of(game.get("title")).unwrap_or_default(),
            install_path: text_of(install.and_then(|i| i.get("install_path"))),
            platform: text_of(install.and_then(|i| i.get("platform"))),
            is_native: false,
            settings: stored.clone(),
            offline: !ctx.launch.engine.is_online(),
            purpose: Purpose::Setup,
        })
        .await;
    let key = reply.key.clone().unwrap_or_default();
    if reply.kind != SelectKind::Skip {
        for line in &reply.log_lines {
            ctx.launch.log_sink.general(
                Prefix::Backend,
                Level::Info,
                &format!("Engine: {key} {line}"),
            );
        }
    }
    match reply.kind {
        SelectKind::Refused => {
            log(
                ctx,
                Level::Warning,
                &format!("Setup: no usable engine for {title} skipping setup"),
            );
            Ok(NO_FAILURES)
        }
        SelectKind::Use => {
            let settings = ports.steps.launch_settings(&key, &stored);
            let outcome = run_nile_setup(
                ctx,
                ports,
                app_name,
                &title,
                &base_path,
                &post_install,
                &settings,
            )
            .await;
            ports.steps.end_engine_launch(&key);
            outcome
        }
        SelectKind::Skip | SelectKind::Legacy => {
            if !ports.steps.check_wine(app_name, &stored).await {
                let wine_name = stored["wineVersion"]["name"]
                    .as_str()
                    .unwrap_or("undefined");
                log(
                    ctx,
                    Level::Error,
                    &format!("Was not possible to run setup using {wine_name}"),
                );
                return Ok(NO_FAILURES);
            }
            run_nile_setup(
                ctx,
                ports,
                app_name,
                &title,
                &base_path,
                &post_install,
                &stored,
            )
            .await
        }
    }
}

/// Answers this slice's ops. A name no arm routes answers the fixed `<op>:unrouted`.
pub fn route<'a>(op: &'a str, args: &'a [Value], ctx: &'a NileCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            // `setup`: the PostInstall programs of a game's `fuel.json`. Arguments `[appName, installedPath | null, RunnerHost]`.
            // Answers `{ blockingFailures }`; a failure is the fixed `nile_setup:failed`.
            "nile_setup" => {
                let (app_name, installed_path, host) =
                    decode::<(String, Option<String>, RunnerHost)>(op, args)?;
                if !crate::game::plain_app_name(&app_name) {
                    return Err(format!("{op}:bad-args"));
                }
                let ports = SetupPorts::production(ctx, &host);
                match setup(ctx, &ports, &app_name, installed_path.as_deref()).await {
                    Ok(outcome) => Ok(json!({ "blockingFailures": outcome.blocking_failures })),
                    Err(_) => Err(format!("{op}:failed")),
                }
            }
            _ => Err(format!("{op}:unrouted")),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::progress_sink::observed::recorder;

    #[test]
    fn a_wait_on_the_user_reaches_the_observer() {
        let recorder = recorder();
        let app = "observer-nile-awaiting";

        let guard = AwaitingUser::begin(app);
        assert_eq!(recorder.awaiting_of(app), [true]);
        drop(guard);
        assert_eq!(recorder.awaiting_of(app), [true, false]);
    }
}
