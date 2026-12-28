//! Every `gamelib://` link, decided in Rust (98.4-07, D-04 to D-07): the one entry for the four places a link reaches this
//! process (the cold-start argument, a second instance over the unix socket, the Windows named pipe, an OS deep link).
//! [`dispatch_from_app`] hands the URL to [`dispatch`], which runs `gamelib_app::links::handle` over [`ShellLinkPorts`] on a thread
//! named `link`. Nothing here asks the sidecar anything: a link with the sidecar absent, dead or slow decides and launches the same.
//!
//! What a link may launch is decided in the crate (containment of `altExe`, the confirm for link-supplied arguments, a Steam launch
//! that never carries link arguments); this module only supplies the effects: the library lookups and the launch ([`LinkHost`]),
//! the native message boxes and the window and exit operations (`AppOp`s on the context's host), and the `installGame` push, held
//! until the renderer is ready ([`crate::frontend_ready_native`]).
//!
//! A link is cold when the renderer is not ready or the process is under 15 s old; `hideWindowOnProtocolLaunch` then applies, and
//! the library lookups first load the installed state from disk (gog and legendary: a real call each; Steam reads its persisted cache
//! and a sideload has no lookup, so the refresh is a no-op for the other three). Epic's and Amazon's libraries live in memory,
//! filled by a boot task a cold link can outrun, so a lookup that finds nothing there reads the library from disk and looks again
//! ([`load_library`]).
//!
//! D-05: a link to a game that is not in the library brings GameLib forward and shows "Couldn't find that game in your library."
//! in a native message box (one OK button). The box is native, not an in-app push, because a cold link can arrive before the
//! renderer exists. Under `--no-gui` GameLib is not brought forward (the window stays hidden), the box is shown and the crate's
//! `--no-gui` rule exits when it is dismissed.
//!
//! Shutdown contract: a link runs on its own thread named `link`, holding no shutdown registrant, so a confirm nobody has answered
//! never holds an OS logout's exit open; the launch it starts holds its own (`launch`, in `launch_native::run_launch`). At most
//! [`MAX_LINKS_IN_FLIGHT`] links run at once and one more is dropped with a fixed log line, so a page firing `gamelib://` in a loop
//! cannot start threads without bound. No process is spawned and no timer started here.
//!
//! Privacy: a log line carries the source and a fixed phrase, never the URL, the app name, the arguments or an `altExe` (T-98.4-19).
//! The crate's own lines reach [`ShellLinkPorts::log`], which lets a fixed set through and sends the rest to stderr only.

use super::*;

use crate::frontend_ready_native::FrontendReady;
use crate::game_native::{ProdReads, RunnerReads};
use crate::native_router::{AppOp, NativeCtx, NativeRouter};
use gamelib_app::files::Flavour;
use gamelib_core::shutdown::Shutdown;
use gamelib_app::links::{
    self, ConfirmAnswer, InstallAnswer, LaunchRequest, LinkContext, LinkGame, Message, Part,
    Prompt, Text,
};
use gamelib_app::mac32::Level;
use gamelib_app::uninstall::Runner;
use gamelib_i18n::Catalog;
use gamelib_legendary::ctx::LegendaryCtx;
use gamelib_nile::ctx::NileCtx;
use serde_json::{json, Map};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::JoinHandle;
use std::time::Instant;

/// The most links handled at once; one more is dropped and logged.
pub(crate) const MAX_LINKS_IN_FLIGHT: usize = 16;

/// What a link reads and launches outside the pure decision. Production is [`DispatchLinkHost`] (the in-process dispatch
/// functions); a test hands a fake. A call may block: it runs on the link's own thread.
pub(crate) trait LinkHost: Send + Sync + 'static {
    /// Loads the runner's installed state from disk (a real call for gog and legendary; a no-op for the rest).
    fn refresh_installed(&self, runner: Runner) -> Result<(), String>;
    /// The library's record of the game, or `None` when the runner holds none.
    fn find_game(&self, runner: Runner, app_name: &str) -> Option<LinkGame>;
    /// The game's per-game `ignoreGameUpdates`.
    fn ignores_game_updates(&self, runner: Runner, app_name: &str) -> bool;
    /// The global `hideWindowOnProtocolLaunch`.
    fn hide_window_on_protocol_launch(&self) -> bool;
    /// Launches with the link's args and `altExe` (the full request the renderer's Play takes); the launch's `status`.
    fn launch_link(
        &self,
        ctx: &Arc<NativeCtx>,
        request: &LaunchRequest,
    ) -> Result<Option<String>, String>;
    /// Hands a Steam game to the Steam client by app id, with no link arguments; whether it launched.
    fn launch_steam(&self, app_id: &str) -> Result<bool, String>;
    /// How many in-app dialogs have been left on screen so far.
    fn dialogs_left_on_screen(&self) -> u64;
}

/// The production host.
pub(crate) struct DispatchLinkHost;

/// The [`LinkGame`] a library entry stands for: its title (the app name when it has none), whether it is installed and where.
pub(crate) fn game_from_entry(runner: Runner, app_name: &str, entry: &Value) -> LinkGame {
    let title = entry
        .get("title")
        .and_then(Value::as_str)
        .filter(|title| !title.is_empty())
        .unwrap_or(app_name);
    let install_path = entry
        .get("install")
        .and_then(|install| install.get("install_path"))
        .and_then(Value::as_str)
        .filter(|path| !path.is_empty())
        .map(str::to_string);
    LinkGame {
        app_name: app_name.to_string(),
        runner,
        title: title.to_string(),
        installed: entry.get("is_installed").and_then(Value::as_bool) == Some(true),
        install_path,
    }
}

/// Reads a runner's library from disk, for a link whose lookup found nothing: Epic's account set (its installed set is the cold
/// refresh's) and Amazon's entries with their installed records. Both are held in memory and filled by a boot task that a cold
/// link can outrun. The other runners' lookups read their stores themselves. True when something was read, so the caller looks
/// again. Nothing here logs the link's app name.
fn load_library(runner: Runner, legendary: Option<&LegendaryCtx>, nile: Option<&NileCtx>) -> bool {
    match (runner, legendary, nile) {
        (Runner::Legendary, Some(ctx), _) => {
            gamelib_legendary::library::load_games_in_account(ctx);
            true
        }
        (Runner::Nile, _, Some(ctx)) => {
            gamelib_nile::library::reload(ctx);
            true
        }
        _ => false,
    }
}

impl LinkHost for DispatchLinkHost {
    fn refresh_installed(&self, runner: Runner) -> Result<(), String> {
        match runner {
            Runner::Gog => {
                crate::gog_dispatch::rpc_gog_op("gog_refresh_installed", &[]).map(|_| ())
            }
            Runner::Legendary => {
                crate::legendary_dispatch::rpc_legendary_op("legendary_refresh_installed", &[])
                    .map(|_| ())
            }
            // Nile's lookup loads on a miss (`find_game`), Steam falls back to its persisted cache and a sideload has no lookup.
            Runner::Nile | Runner::Sideload | Runner::Steam => Ok(()),
        }
    }

    fn dialogs_left_on_screen(&self) -> u64 {
        crate::in_app_dialog::left_on_screen_count()
    }

    fn find_game(&self, runner: Runner, app_name: &str) -> Option<LinkGame> {
        // Runs on the link's own thread, never a runtime worker.
        let read =
            || tauri::async_runtime::block_on(ProdReads.library_entry(runner.as_str(), app_name));
        let mut entry = read();
        if matches!(entry, Ok(None))
            && load_library(
                runner,
                crate::legendary_dispatch::legendary_ctx().map(Arc::as_ref),
                crate::nile_dispatch::nile_ctx().map(Arc::as_ref),
            )
        {
            entry = read();
        }
        match entry {
            Ok(Some(entry)) => Some(game_from_entry(runner, app_name, &entry)),
            Ok(None) => None,
            Err(error) => {
                shell_log_detail("WARN: link: the library lookup failed", &error);
                None
            }
        }
    }

    fn ignores_game_updates(&self, _runner: Runner, app_name: &str) -> bool {
        let Some(engine) = crate::engine_dispatch::engine_ctx() else {
            return false;
        };
        gamelib_engine::config::game_settings(
            engine,
            &crate::settings_native::boot_facts(),
            app_name,
        )
        .get("ignoreGameUpdates")
        .and_then(Value::as_bool)
            == Some(true)
    }

    fn hide_window_on_protocol_launch(&self) -> bool {
        let Some(engine) = crate::engine_dispatch::engine_ctx() else {
            return false;
        };
        gamelib_engine::config::global_settings_merged(
            engine,
            &crate::settings_native::boot_facts(),
        )
        .get("hideWindowOnProtocolLaunch")
        .and_then(Value::as_bool)
            == Some(true)
    }

    fn launch_link(
        &self,
        ctx: &Arc<NativeCtx>,
        request: &LaunchRequest,
    ) -> Result<Option<String>, String> {
        tauri::async_runtime::block_on(crate::launch_native::launch_link(Arc::clone(ctx), request))
    }

    fn launch_steam(&self, app_id: &str) -> Result<bool, String> {
        match crate::steamlaunch_dispatch::rpc_steamlaunch_play(&[json!({ "appId": app_id })])? {
            Value::Bool(launched) => Ok(launched),
            _ => Err("steamlaunch_play: the reply was not a boolean".to_string()),
        }
    }
}

/// A host that holds no game, for a [`NativeCtx`] a test builds.
#[cfg(test)]
pub(crate) struct NullLinkHost;

#[cfg(test)]
impl LinkHost for NullLinkHost {
    fn refresh_installed(&self, _runner: Runner) -> Result<(), String> {
        Ok(())
    }

    fn find_game(&self, _runner: Runner, _app_name: &str) -> Option<LinkGame> {
        None
    }

    fn ignores_game_updates(&self, _runner: Runner, _app_name: &str) -> bool {
        false
    }

    fn hide_window_on_protocol_launch(&self) -> bool {
        false
    }

    fn launch_link(
        &self,
        _ctx: &Arc<NativeCtx>,
        _request: &LaunchRequest,
    ) -> Result<Option<String>, String> {
        Err("no launch in a bare test context".to_string())
    }

    fn launch_steam(&self, _app_id: &str) -> Result<bool, String> {
        Err("no launch in a bare test context".to_string())
    }

    fn dialogs_left_on_screen(&self) -> u64 {
        0
    }
}

/// The catalogue the prompts' words are rendered from, asked at each link so a language change is followed.
pub(crate) type CatalogOfTheMoment = Arc<dyn Fn() -> Arc<Catalog> + Send + Sync>;

/// When this process started: set at the start of `main` ([`note_process_start`]), read by [`process_age_secs`].
static PROCESS_STARTED: OnceLock<Instant> = OnceLock::new();

/// Records the process's start. Called first in `main`; a second call changes nothing.
pub(crate) fn note_process_start() {
    let _ = PROCESS_STARTED.set(Instant::now());
}

/// Seconds since [`note_process_start`] (since the first read when `main` never noted it, as in a test).
pub(crate) fn process_age_secs() -> f64 {
    PROCESS_STARTED
        .get_or_init(Instant::now)
        .elapsed()
        .as_secs_f64()
}

/// The sources whose link can be the one that started this process: its own arguments and the OS's event. A link from a second
/// instance (the socket, the Windows pipe) goes to a GameLib that was already running.
const START_SOURCES: [&str; 2] = ["cold start", "OS deep link"];

/// Set once a link started this process ([`note_start_link`]).
static STARTED_BY_LINK: AtomicBool = AtomicBool::new(false);

/// The process's mark of a start by a link.
pub(crate) fn start_link() -> &'static AtomicBool {
    &STARTED_BY_LINK
}

/// Marks `started` when this link is the one that started GameLib: it came from a [`START_SOURCES`] source before the window
/// was ready. macOS does not put that link in the arguments, it arrives as an event once the app runs (99 review CR-02), so
/// the fact is taken where the link is received. A link to a GameLib whose window is up is not a start.
pub(crate) fn note_start_link(started: &AtomicBool, source: &str, renderer_ready: bool) {
    if !renderer_ready && START_SOURCES.contains(&source) {
        started.store(true, Ordering::SeqCst);
    }
}

/// The running platform's path rules.
fn host_flavour() -> Flavour {
    if cfg!(windows) {
        Flavour::Win32
    } else {
        Flavour::Posix
    }
}

/// The lines the crate writes that carry nothing a link authored (no URL, name, argument or path): these reach `gamelib.log`.
/// Every other crate line (the received URL, a ping's query, an argument list, a rejected path) goes to stderr only.
const SAFE_LINES: [&str; 10] = [
    "Hiding main window for protocol launch (gui=false)",
    "Hiding main window for protocol launch (cold start)",
    "User declined the link-supplied launch parameters, not launching",
    "Not installing game",
    "Window was hidden but user wants to install, showing GUI",
    "--no-gui launch ended with an in-app dialog on screen, staying open",
    "--no-gui launch ended without a game session, exiting app",
    "No appName in protocol URL",
    "Ignoring protocol link: malformed percent escape in an arg or altExe",
    // Names nothing the link authored: the box text (the library title) never reaches this line.
    "A link launch failed, showing the error box",
];

/// One [`Text`] in the profile's language, placeholders filled verbatim (a native box is plain text, not HTML).
pub(crate) fn render_text(catalog: &Catalog, text: &Text) -> String {
    let params: Map<String, Value> = text
        .params
        .iter()
        .map(|(name, value)| ((*name).to_string(), Value::String(value.clone())))
        .collect();
    catalog.t_unescaped(text.key, text.default, &params)
}

/// A [`Message`]: its parts, joined with nothing between them.
fn render_message(catalog: &Catalog, message: &Message) -> String {
    message
        .0
        .iter()
        .map(|part| match part {
            Part::Raw(raw) => raw.clone(),
            Part::Text(text) => render_text(catalog, text),
        })
        .collect()
}

/// The native box a [`Prompt`] is: title, the message with its detail lines under it, the two buttons, and a warning icon for
/// the link-parameters confirm. The answer is the index of the button pressed, or null when it was dismissed.
fn prompt_options(catalog: &Catalog, prompt: &Prompt) -> Value {
    let mut message = render_message(catalog, &prompt.message);
    if let Some(detail) = &prompt.detail {
        message.push_str("\n\n");
        message.push_str(&render_message(catalog, detail));
    }
    json!({
        "title": render_message(catalog, &prompt.title),
        "message": message,
        "kind": if prompt.warning { "warning" } else { "info" },
        "buttons": [
            render_text(catalog, &prompt.buttons[0]),
            render_text(catalog, &prompt.buttons[1]),
        ],
    })
}

/// The link's ports over a context: reads and launches through its [`LinkHost`], boxes and window operations through its host, the
/// install push through its emitter (held until the renderer is ready).
struct ShellLinkPorts {
    ctx: Arc<NativeCtx>,
    ready: Arc<FrontendReady>,
    catalog: CatalogOfTheMoment,
    /// GameLib was started with `--no-gui`.
    cli_no_gui: bool,
    source: &'static str,
    /// Where the exit is seen to begin: `global()` in the app.
    shutdown: Shutdown,
}

impl ShellLinkPorts {
    fn ask(&self, prompt: &Prompt) -> Result<Value, String> {
        let catalog = (self.catalog)();
        let options = prompt_options(&catalog, prompt);
        self.ctx.host.app_call(AppOp::DialogMessage, vec![options])
    }
}

impl links::LinkPorts for ShellLinkPorts {
    fn refresh_installed(&self, runner: Runner) -> Result<(), String> {
        self.ctx.link_host.refresh_installed(runner)
    }

    fn find_game(&self, runner: Runner, app_name: &str) -> Option<LinkGame> {
        self.ctx.link_host.find_game(runner, app_name)
    }

    fn ignores_game_updates(&self, runner: Runner, app_name: &str) -> bool {
        self.ctx.link_host.ignores_game_updates(runner, app_name)
    }

    fn hide_window_on_protocol_launch(&self) -> bool {
        self.ctx.link_host.hide_window_on_protocol_launch()
    }

    fn confirm_launch(&self, prompt: &Prompt) -> Result<ConfirmAnswer, String> {
        // Only an explicit press of "Launch" (the second button) launches; a dismissal and "Don't launch" do not (T-98.4-05).
        Ok(if self.ask(prompt)?.as_u64() == Some(1) {
            ConfirmAnswer::Launch
        } else {
            ConfirmAnswer::DontLaunch
        })
    }

    fn offer_install(&self, prompt: &Prompt) -> Result<InstallAnswer, String> {
        // The buttons are [Yes, No]; only the first installs, a dismissal declines.
        Ok(if self.ask(prompt)?.as_u64() == Some(0) {
            InstallAnswer::Install
        } else {
            InstallAnswer::Decline
        })
    }

    fn hide_main_window(&self) {
        if self
            .ctx
            .host
            .app_call(AppOp::HideMainWindow, Vec::new())
            .is_err()
        {
            shell_log("link: the main window could not be hidden");
        }
    }

    fn raise_main_window(&self) {
        if self
            .ctx
            .host
            .app_call(AppOp::RaiseMainWindow, Vec::new())
            .is_err()
        {
            shell_log("link: the main window could not be raised");
        }
    }

    fn push_install(&self, app_name: &str, runner: Runner) {
        let emitter = Arc::clone(&self.ctx.emitter);
        let app_name = app_name.to_string();
        // The renderer opens the install dialog when it hears this; before it is ready the push would be lost, so it waits.
        self.ready.when_ready(Box::new(move || {
            emitter.emit("installGame", vec![json!(app_name), json!(runner.as_str())]);
        }));
    }

    fn launch(&self, request: &LaunchRequest) -> Result<Option<String>, String> {
        self.ctx.link_host.launch_link(&self.ctx, request)
    }

    fn launch_steam(&self, app_id: &str) -> Result<bool, String> {
        self.ctx.link_host.launch_steam(app_id)
    }

    fn in_app_dialog_raise_count(&self) -> u64 {
        self.ctx.link_host.dialogs_left_on_screen()
    }

    fn show_not_found(&self, message: &Text) {
        // Brought forward first, so the person sees GameLib and the box; a `--no-gui` start keeps its window hidden.
        if !self.cli_no_gui {
            links::LinkPorts::raise_main_window(self);
        }
        let catalog = (self.catalog)();
        let options = json!({
            "title": "GameLib",
            "message": render_text(&catalog, message),
            "kind": "info",
        });
        // One OK button: the call returns once it is dismissed. A failed box is logged, nothing more.
        if let Err(error) = self.ctx.host.app_call(AppOp::DialogMessage, vec![options]) {
            shell_log_detail(
                "WARN: link: the not-found message could not be shown",
                &error,
            );
        }
    }

    fn show_launch_failed(&self, message: &Text) {
        // As the not-found box: GameLib comes forward first (a `--no-gui` start keeps its window hidden), and the call returns
        // once the box is dismissed, so the `--no-gui` exit that follows waits for it. The text is the library title only.
        if !self.cli_no_gui {
            links::LinkPorts::raise_main_window(self);
        }
        let catalog = (self.catalog)();
        let options = json!({
            "title": "GameLib",
            "message": render_text(&catalog, message),
            "kind": "error",
        });
        if let Err(error) = self.ctx.host.app_call(AppOp::DialogMessage, vec![options]) {
            shell_log_detail(
                "WARN: link: the launch-failed message could not be shown",
                &error,
            );
        }
    }

    fn exiting(&self) -> bool {
        self.shutdown.token().is_cancelled()
    }

    fn exit_app(&self) {
        if let Err(error) = self.ctx.host.app_call(AppOp::ExitApp, Vec::new()) {
            shell_log_detail("WARN: link: the exit request failed", &error);
        }
    }

    fn log(&self, level: Level, message: &str) {
        let source = self.source;
        if SAFE_LINES.contains(&message) {
            let line = message;
            shell_log(&format!("link ({source}): {line}"));
            return;
        }
        // Whatever else the crate says may carry what the link authored: the whole text stays on stderr.
        let category = match level {
            Level::Info => "link: a step ran",
            Level::Warning => "WARN: link: a step warned",
            Level::Error => "WARN: link: a step reported a problem",
        };
        shell_log_detail(&format!("{category} ({source})"), &message);
    }
}

/// Counts the links being handled and frees its place when the link ends, however it ends.
struct InFlight(Arc<AtomicUsize>);

impl Drop for InFlight {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The process's count of links being handled.
fn in_flight() -> &'static Arc<AtomicUsize> {
    static IN_FLIGHT: OnceLock<Arc<AtomicUsize>> = OnceLock::new();
    IN_FLIGHT.get_or_init(|| Arc::new(AtomicUsize::new(0)))
}

/// Claims a place for one more link, or `None` when [`MAX_LINKS_IN_FLIGHT`] are running.
fn claim(count: &Arc<AtomicUsize>) -> Option<InFlight> {
    let mut seen = count.load(Ordering::SeqCst);
    loop {
        if seen >= MAX_LINKS_IN_FLIGHT {
            return None;
        }
        match count.compare_exchange(seen, seen + 1, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return Some(InFlight(Arc::clone(count))),
            Err(now) => seen = now,
        }
    }
}

/// The facts and effects one link is handled over, apart from the context.
pub(crate) struct LinkEnv {
    pub(crate) ready: Arc<FrontendReady>,
    pub(crate) catalog: CatalogOfTheMoment,
    pub(crate) cli_no_gui: bool,
    pub(crate) count: Arc<AtomicUsize>,
    pub(crate) shutdown: Shutdown,
}

/// Starts one link for `source` (for the log) on a thread named `link`, unless [`MAX_LINKS_IN_FLIGHT`] are already running, in
/// which case the link is dropped and logged. `cold` is [`links::is_cold`] of this link. Answers the thread, or `None` for a
/// dropped or unstartable link.
pub(crate) fn dispatch_over(
    ctx: &Arc<NativeCtx>,
    url: String,
    source: &'static str,
    cold: bool,
    env: LinkEnv,
) -> Option<JoinHandle<()>> {
    let Some(place) = claim(&env.count) else {
        shell_log(&format!(
            "link ({source}): dropped, too many links are open"
        ));
        return None;
    };
    let ctx = Arc::clone(ctx);
    let spawned = thread::Builder::new()
        .name("link".to_string())
        .spawn(move || {
            let _place = place;
            run_link(&ctx, &url, source, cold, env);
        });
    match spawned {
        Ok(handle) => Some(handle),
        Err(error) => {
            shell_log_detail(
                &format!("WARN: link ({source}): could not start the link thread"),
                &error,
            );
            None
        }
    }
}

/// One link, start to finish, on the calling thread.
fn run_link(ctx: &Arc<NativeCtx>, url: &str, source: &'static str, cold: bool, env: LinkEnv) {
    // A link sent just after a settings change reads the new setting, as a launch does.
    if let Err(error) =
        tauri::async_runtime::block_on(crate::settings_native::settings_barrier(ctx))
    {
        shell_log_detail("WARN: link: the settings wait failed", &error);
    }
    let ports = ShellLinkPorts {
        ctx: Arc::clone(ctx),
        ready: env.ready,
        catalog: env.catalog,
        cli_no_gui: env.cli_no_gui,
        source,
        shutdown: env.shutdown,
    };
    shell_log(&format!("link ({source}): started, cold={cold}"));
    let context = LinkContext {
        cold,
        cli_no_gui: env.cli_no_gui,
        flavour: host_flavour(),
    };
    // The crate's own result (a launch's status) is not logged: only a failure is, and as a category.
    if let Err(error) = links::handle(url, context, &ports) {
        shell_log_detail(
            &format!("WARN: link ({source}): the handler failed"),
            &error,
        );
    }
}

/// The link every source runs: `url` has already passed `protocol_url_arg` (the one validation choke point). Returns at once; the
/// link is the `link` thread's.
pub(crate) fn dispatch(ctx: &Arc<NativeCtx>, url: String, source: &'static str) {
    let ready = Arc::clone(crate::frontend_ready_native::global());
    note_start_link(start_link(), source, ready.is_ready());
    let cold = links::is_cold(ready.is_ready(), process_age_secs());
    let env = LinkEnv {
        ready,
        catalog: Arc::new(crate::quit_native::production_catalog),
        cli_no_gui: crate::single_instance::cli_no_gui(
            &std::env::args().skip(1).collect::<Vec<_>>(),
        ),
        count: Arc::clone(in_flight()),
        shutdown: gamelib_core::shutdown::global().clone(),
    };
    // The thread ends by itself; nothing waits on it.
    let _ = dispatch_over(ctx, url, source, cold, env);
}

/// [`dispatch`] for a source that holds the app handle: the context is the managed router's. The sources start after the router
/// is managed, so it is always there; a link that finds it absent is dropped and logged.
pub(crate) fn dispatch_from_app(app: &AppHandle, url: String, source: &'static str) {
    match app.try_state::<NativeRouter>() {
        Some(router) => dispatch(&router.ctx(), url, source),
        None => shell_log(&format!(
            "link ({source}): dropped, the native router is not up"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_router::NativeHost;
    use gamelib_core::emitter::FrontendEmitter;
    use std::sync::Mutex;

    type Log = Arc<Mutex<Vec<String>>>;

    fn note(log: &Log, line: impl Into<String>) {
        log.lock().unwrap().push(line.into());
    }

    fn lines(log: &Log) -> Vec<String> {
        log.lock().unwrap().clone()
    }

    /// A host that answers each message box from a queue and records every operation and box.
    struct FakeHost {
        log: Log,
        boxes: Mutex<Vec<Value>>,
        answers: Mutex<Vec<Value>>,
        /// How many exits were already in the log when each box opened (the box is open until its call returns).
        exits_at_box: Mutex<Vec<usize>>,
    }

    impl FakeHost {
        fn new(log: &Log, answers: Vec<Value>) -> Arc<FakeHost> {
            Arc::new(FakeHost {
                log: Arc::clone(log),
                boxes: Mutex::new(Vec::new()),
                answers: Mutex::new(answers),
                exits_at_box: Mutex::new(Vec::new()),
            })
        }
    }

    impl NativeHost for FakeHost {
        fn open_url(&self, _url: String) {}
        fn reveal_path(&self, _path: String) {}
        fn app_call(&self, op: AppOp, args: Vec<Value>) -> Result<Value, String> {
            match op {
                AppOp::DialogMessage => {
                    let exits = lines(&self.log)
                        .iter()
                        .filter(|line| *line == "exit")
                        .count();
                    self.exits_at_box.lock().unwrap().push(exits);
                    note(&self.log, "box");
                    self.boxes.lock().unwrap().push(args[0].clone());
                    let mut answers = self.answers.lock().unwrap();
                    Ok(if answers.is_empty() {
                        Value::Null
                    } else {
                        answers.remove(0)
                    })
                }
                AppOp::HideMainWindow => {
                    note(&self.log, "hide");
                    Ok(Value::Null)
                }
                AppOp::RaiseMainWindow => {
                    note(&self.log, "raise");
                    Ok(Value::Null)
                }
                AppOp::ExitApp => {
                    note(&self.log, "exit");
                    Ok(Value::Null)
                }
                _ => Err("not faked".to_string()),
            }
        }
    }

    /// A link host holding the games it is given; records every call.
    struct FakeLinkHost {
        log: Log,
        games: Vec<LinkGame>,
        hide_on_protocol: bool,
        launches: Mutex<Vec<LaunchRequest>>,
        steam: Mutex<Vec<String>>,
        refreshed: Mutex<Vec<Runner>>,
        /// A launch that fails: it shows this engine dialog kind, then answers `error`.
        fails_with_dialog: Option<&'static str>,
        /// Handing a Steam game to Steam answers `false`.
        steam_refuses: bool,
        /// The app's exit begins while the launch runs, and the launch it cuts off answers `error`.
        exit_begins: Option<Shutdown>,
        dialogs: AtomicUsize,
    }

    impl FakeLinkHost {
        fn new(log: &Log, games: Vec<LinkGame>) -> Arc<FakeLinkHost> {
            Arc::new(FakeLinkHost {
                log: Arc::clone(log),
                games,
                hide_on_protocol: false,
                launches: Mutex::new(Vec::new()),
                steam: Mutex::new(Vec::new()),
                refreshed: Mutex::new(Vec::new()),
                fails_with_dialog: None,
                steam_refuses: false,
                exit_begins: None,
                dialogs: AtomicUsize::new(0),
            })
        }
    }

    impl LinkHost for FakeLinkHost {
        fn refresh_installed(&self, runner: Runner) -> Result<(), String> {
            self.refreshed.lock().unwrap().push(runner);
            Ok(())
        }
        fn find_game(&self, runner: Runner, app_name: &str) -> Option<LinkGame> {
            self.games
                .iter()
                .find(|game| game.runner == runner && game.app_name == app_name)
                .cloned()
        }
        fn ignores_game_updates(&self, _runner: Runner, _app_name: &str) -> bool {
            false
        }
        fn hide_window_on_protocol_launch(&self) -> bool {
            self.hide_on_protocol
        }
        fn launch_link(
            &self,
            _ctx: &Arc<NativeCtx>,
            request: &LaunchRequest,
        ) -> Result<Option<String>, String> {
            note(&self.log, "launch");
            self.launches.lock().unwrap().push(request.clone());
            if let Some(shutdown) = &self.exit_begins {
                shutdown.token().cancel();
                return Ok(Some("error".to_string()));
            }
            let Some(kind) = self.fails_with_dialog else {
                return Ok(Some("done".to_string()));
            };
            // As `ShellEngineUi::show_dialog` counts: an error dialog stays on screen.
            if kind == "ERROR" {
                self.dialogs.fetch_add(1, Ordering::SeqCst);
            }
            Ok(Some("error".to_string()))
        }
        fn dialogs_left_on_screen(&self) -> u64 {
            self.dialogs.load(Ordering::SeqCst) as u64
        }
        fn launch_steam(&self, app_id: &str) -> Result<bool, String> {
            note(&self.log, "steam");
            self.steam.lock().unwrap().push(app_id.to_string());
            Ok(!self.steam_refuses)
        }
    }

    /// An emitter that records each push.
    struct RecordingEmitter(Mutex<Vec<(String, Vec<Value>)>>);

    impl FrontendEmitter for RecordingEmitter {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.0.lock().unwrap().push((channel.to_string(), args));
        }
    }

    fn game(app_name: &str, runner: Runner, installed: bool, path: Option<&str>) -> LinkGame {
        LinkGame {
            app_name: app_name.to_string(),
            runner,
            title: format!("{app_name} Title"),
            installed,
            install_path: path.map(str::to_string),
        }
    }

    struct Rig {
        ctx: Arc<NativeCtx>,
        host: Arc<FakeHost>,
        link_host: Arc<FakeLinkHost>,
        emitter: Arc<RecordingEmitter>,
        ready: Arc<FrontendReady>,
        log: Log,
    }

    fn rig(answers: Vec<Value>, games: Vec<LinkGame>) -> Rig {
        rig_with(answers, games, |_| {})
    }

    fn rig_with(
        answers: Vec<Value>,
        games: Vec<LinkGame>,
        tune: impl FnOnce(&mut FakeLinkHost),
    ) -> Rig {
        let log = Log::default();
        let host = FakeHost::new(&log, answers);
        let mut link_host = FakeLinkHost::new(&log, games);
        tune(Arc::get_mut(&mut link_host).unwrap());
        let emitter = Arc::new(RecordingEmitter(Mutex::new(Vec::new())));
        let base = NativeCtx::for_tests(host.clone(), None);
        let ctx = Arc::new(NativeCtx {
            emitter: emitter.clone(),
            link_host: link_host.clone(),
            ..base
        });
        Rig {
            ctx,
            host,
            link_host,
            emitter,
            ready: Arc::new(FrontendReady::new()),
            log,
        }
    }

    fn env(rig: &Rig, cli_no_gui: bool) -> LinkEnv {
        LinkEnv {
            ready: Arc::clone(&rig.ready),
            catalog: Arc::new(|| Arc::new(Catalog::default())),
            cli_no_gui,
            count: Arc::new(AtomicUsize::new(0)),
            // A token of the test's own, never the process's.
            shutdown: rig
                .link_host
                .exit_begins
                .clone()
                .unwrap_or_else(Shutdown::new),
        }
    }

    /// Runs one link to the end, over the rig, with no sidecar anywhere.
    fn run(rig: &Rig, url: &str, cold: bool, cli_no_gui: bool) {
        dispatch_over(
            &rig.ctx,
            url.to_string(),
            "test",
            cold,
            env(rig, cli_no_gui),
        )
        .expect("the link thread starts")
        .join()
        .expect("the link thread ends");
    }

    #[cfg(unix)]
    #[test]
    fn sidecar_absent_links_installed_game_launches_with_args_after_confirm() {
        let rig = rig(
            vec![json!(1)],
            vec![game("Alpha", Runner::Legendary, true, Some("/games/Alpha"))],
        );
        run(
            &rig,
            "gamelib://launch?appName=Alpha&runner=legendary&arg=foo&arg=bar&altExe=/games/Alpha/other.exe",
            false,
            false,
        );
        let launches = rig.link_host.launches.lock().unwrap().clone();
        assert_eq!(launches.len(), 1, "{:?}", lines(&rig.log));
        assert_eq!(launches[0].args, vec!["foo".to_string(), "bar".to_string()]);
        assert_eq!(
            launches[0].alt_exe.as_deref(),
            Some("/games/Alpha/other.exe")
        );
        assert_eq!(launches[0].runner, Runner::Legendary);
        // The confirm came first, a warning box with the safe button first.
        assert_eq!(lines(&rig.log), vec!["box", "launch"]);
        let boxes = rig.host.boxes.lock().unwrap().clone();
        assert_eq!(boxes[0]["kind"], "warning");
        assert_eq!(boxes[0]["buttons"], json!(["Don't launch", "Launch"]));
        let message = boxes[0]["message"].as_str().unwrap();
        assert!(message.contains("/games/Alpha/other.exe"), "{message}");
    }

    #[test]
    fn sidecar_absent_links_declined_confirm_launches_nothing() {
        for answer in [json!(0), Value::Null, json!(7)] {
            let rig = rig(
                vec![answer.clone()],
                vec![game("Alpha", Runner::Legendary, true, Some("/games/Alpha"))],
            );
            run(
                &rig,
                "gamelib://launch?appName=Alpha&runner=legendary&arg=foo",
                false,
                false,
            );
            assert!(
                rig.link_host.launches.lock().unwrap().is_empty(),
                "answer {answer} must not launch"
            );
            assert_eq!(lines(&rig.log), vec!["box"]);
        }
    }

    #[test]
    fn sidecar_absent_links_steam_game_launches_through_steamlaunch_without_args() {
        let rig = rig(vec![], vec![game("220", Runner::Steam, true, None)]);
        run(
            &rig,
            "gamelib://launch?appName=220&runner=steam&arg=--evil&altExe=/bin/sh",
            false,
            false,
        );
        assert_eq!(
            *rig.link_host.steam.lock().unwrap(),
            vec!["220".to_string()]
        );
        assert!(rig.link_host.launches.lock().unwrap().is_empty());
        assert_eq!(lines(&rig.log), vec!["steam"], "no box, no funnel launch");
    }

    #[test]
    fn sidecar_absent_links_not_installed_offer_holds_the_push_until_ready() {
        let rig = rig(vec![json!(0)], vec![game("Beta", Runner::Gog, false, None)]);
        run(&rig, "gamelib://launch/gog/Beta", true, false);
        assert!(
            rig.emitter.0.lock().unwrap().is_empty(),
            "no push before the renderer is ready"
        );
        // The link asked to install, so the renderer is not told yet, and a cold link is refreshed from disk first.
        assert_eq!(*rig.link_host.refreshed.lock().unwrap(), vec![Runner::Gog]);
        rig.ready.mark_ready();
        let pushes = rig.emitter.0.lock().unwrap().clone();
        assert_eq!(pushes.len(), 1);
        assert_eq!(pushes[0].0, "installGame");
        assert_eq!(pushes[0].1, vec![json!("Beta"), json!("gog")]);
        rig.ready.mark_ready();
        assert_eq!(rig.emitter.0.lock().unwrap().len(), 1, "released once");
    }

    #[test]
    fn sidecar_absent_links_not_installed_push_is_immediate_once_ready() {
        let rig = rig(vec![json!(0)], vec![game("Beta", Runner::Gog, false, None)]);
        rig.ready.mark_ready();
        run(&rig, "gamelib://launch/gog/Beta", false, false);
        assert_eq!(rig.emitter.0.lock().unwrap().len(), 1);
    }

    #[test]
    fn sidecar_absent_links_declined_install_pushes_nothing() {
        let rig = rig(vec![json!(1)], vec![game("Beta", Runner::Gog, false, None)]);
        rig.ready.mark_ready();
        run(&rig, "gamelib://launch/gog/Beta", false, false);
        assert!(rig.emitter.0.lock().unwrap().is_empty());
    }

    #[test]
    fn sidecar_absent_links_unknown_game_raises_then_shows_the_d05_message() {
        let rig = rig(vec![], vec![]);
        run(&rig, "gamelib://launch/legendary/Nope", false, false);
        assert_eq!(lines(&rig.log), vec!["raise", "box"]);
        let boxes = rig.host.boxes.lock().unwrap().clone();
        assert_eq!(
            boxes[0]["message"],
            "Couldn't find that game in your library."
        );
        assert!(
            boxes[0].get("buttons").is_none(),
            "an OK-only box: no buttons"
        );
        assert!(rig.link_host.launches.lock().unwrap().is_empty());
    }

    #[test]
    fn sidecar_absent_links_unknown_game_under_no_gui_stays_hidden_and_exits() {
        let rig = rig(vec![], vec![]);
        run(&rig, "gamelib://launch/legendary/Nope", true, true);
        assert_eq!(
            lines(&rig.log),
            vec!["box", "exit"],
            "no raise under --no-gui"
        );
    }

    #[test]
    fn sidecar_absent_links_cold_link_hides_for_the_setting_and_warm_does_not() {
        let games = vec![game("Alpha", Runner::Legendary, true, Some("/games/Alpha"))];
        let hiding = |hide: bool| {
            rig_with(vec![], games.clone(), move |host| {
                host.hide_on_protocol = hide
            })
        };
        let cold = hiding(true);
        run(&cold, "gamelib://launch/legendary/Alpha", true, false);
        assert_eq!(lines(&cold.log), vec!["hide", "launch"]);
        let warm = hiding(true);
        run(&warm, "gamelib://launch/legendary/Alpha", false, false);
        assert_eq!(lines(&warm.log), vec!["launch"]);
        // `gui=false` hides even a warm link, whatever the setting.
        let gui_false = hiding(false);
        run(
            &gui_false,
            "gamelib://launch?appName=Alpha&runner=legendary&gui=false",
            false,
            false,
        );
        assert_eq!(lines(&gui_false.log), vec!["hide", "launch"]);
    }

    #[test]
    fn sidecar_absent_links_no_gui_start_exits_unless_it_launched() {
        let games = vec![game("Alpha", Runner::Legendary, true, Some("/games/Alpha"))];
        // The fake launch answers `done`: the launcher ran its own exit, so the link does not.
        let launched = rig(vec![], games);
        run(&launched, "gamelib://launch/legendary/Alpha", true, true);
        assert!(!lines(&launched.log).contains(&"exit".to_string()));
        // A declined offer is no session: the app exits.
        let declined = rig(vec![json!(1)], vec![game("Beta", Runner::Gog, false, None)]);
        run(&declined, "gamelib://launch/gog/Beta", true, true);
        assert_eq!(
            lines(&declined.log).last().map(String::as_str),
            Some("exit")
        );
    }

    #[test]
    fn sidecar_absent_links_no_gui_failed_launch_stays_open_under_its_error_dialog() {
        let games = vec![game("Alpha", Runner::Legendary, true, Some("/games/Alpha"))];
        let failing = |kind: &'static str| {
            rig_with(vec![], games.clone(), move |host| {
                host.fails_with_dialog = Some(kind)
            })
        };
        let shown = failing("ERROR");
        run(&shown, "gamelib://launch/legendary/Alpha", true, true);
        assert_eq!(lines(&shown.log), vec!["launch"], "no exit under a dialog");
        let silent = failing("MESSAGE");
        run(&silent, "gamelib://launch/legendary/Alpha", true, true);
        // A failure with no dialog on screen shows the generic box first (no raise under `--no-gui`), then the exit follows it.
        assert_eq!(lines(&silent.log), vec!["launch", "box", "exit"]);
    }

    #[test]
    fn sidecar_absent_links_a_failed_launch_shows_one_error_box_with_the_title() {
        let games = vec![game("Alpha", Runner::Legendary, true, Some("/games/Alpha"))];
        let failing = |kind: &'static str| {
            rig_with(vec![], games.clone(), move |host| {
                host.fails_with_dialog = Some(kind)
            })
        };
        // Warm and visible: the window is brought forward, then the box.
        let warm = failing("MESSAGE");
        run(&warm, "gamelib://launch/legendary/Alpha", false, false);
        assert_eq!(lines(&warm.log), vec!["launch", "raise", "box"]);
        let boxes = warm.host.boxes.lock().unwrap().clone();
        assert_eq!(boxes.len(), 1);
        assert_eq!(boxes[0]["title"], "GameLib");
        assert_eq!(boxes[0]["kind"], "error");
        assert_eq!(boxes[0]["message"], "GameLib couldn't start Alpha Title.");
        assert!(boxes[0].get("buttons").is_none(), "an OK-only box");
        // Under --no-gui the window stays hidden: no raise.
        let hidden = failing("MESSAGE");
        run(&hidden, "gamelib://launch/legendary/Alpha", true, true);
        assert_eq!(lines(&hidden.log), vec!["launch", "box", "exit"]);
        // An engine error dialog already on screen: the generic box is not doubled.
        let doubled = failing("ERROR");
        run(&doubled, "gamelib://launch/legendary/Alpha", false, false);
        assert_eq!(lines(&doubled.log), vec!["launch"]);
    }

    #[test]
    fn sidecar_absent_links_a_launch_the_exit_cut_short_shows_no_box_and_raises_nothing() {
        let shutdown = Shutdown::new();
        let rig = rig_with(
            vec![],
            vec![game("Alpha", Runner::Legendary, true, Some("/games/Alpha"))],
            move |host| host.exit_begins = Some(shutdown),
        );
        run(&rig, "gamelib://launch/legendary/Alpha", false, false);
        assert_eq!(lines(&rig.log), vec!["launch"]);
        assert!(rig.host.boxes.lock().unwrap().is_empty());
    }

    #[test]
    fn sidecar_absent_links_a_refused_steam_launch_shows_the_error_box() {
        let rig = rig_with(
            vec![],
            vec![game("220", Runner::Steam, true, None)],
            |host| host.steam_refuses = true,
        );
        run(
            &rig,
            "gamelib://launch?appName=220&runner=steam",
            false,
            false,
        );
        assert_eq!(lines(&rig.log), vec!["steam", "raise", "box"]);
        let boxes = rig.host.boxes.lock().unwrap().clone();
        assert_eq!(boxes[0]["message"], "GameLib couldn't start 220 Title.");
    }

    #[test]
    fn sidecar_absent_links_ping_and_foreign_links_do_nothing() {
        let rig = rig(vec![], vec![]);
        run(&rig, "gamelib://ping?x=1", false, false);
        run(&rig, "gamelib://other", false, false);
        assert!(lines(&rig.log).is_empty());
    }

    #[test]
    fn links_past_the_cap_are_dropped_and_the_place_is_freed_afterwards() {
        let count = Arc::new(AtomicUsize::new(0));
        let held: Vec<InFlight> = (0..MAX_LINKS_IN_FLIGHT)
            .map(|_| claim(&count).expect("a place"))
            .collect();
        assert!(claim(&count).is_none(), "one over the cap is refused");
        drop(held);
        assert!(claim(&count).is_some(), "the places came back");
    }

    #[test]
    fn game_from_entry_reads_title_install_state_and_path() {
        let entry = json!({
            "title": "Alpha",
            "is_installed": true,
            "install": { "install_path": "/games/Alpha" },
        });
        let read = game_from_entry(Runner::Gog, "a", &entry);
        assert_eq!(read.title, "Alpha");
        assert!(read.installed);
        assert_eq!(read.install_path.as_deref(), Some("/games/Alpha"));
        let bare = game_from_entry(Runner::Gog, "a", &json!({}));
        assert_eq!(bare.title, "a");
        assert!(!bare.installed);
        assert_eq!(bare.install_path, None);
    }

    /// 98.4 WR-01: a cold link can look a game up before the boot tasks have loaded anything. Epic and Amazon answer from
    /// memory, so the miss reads the library from disk.
    #[test]
    fn a_lookup_before_the_boot_load_reads_the_library_from_disk() {
        let home = gamelib_testutil::FakeHome::new("links-cold-library-");
        let nile = crate::nile_dispatch::tests::bare_ctx(&home);
        std::fs::create_dir_all(&nile.paths.nile_config).unwrap();
        std::fs::write(
            &nile.paths.library_json,
            json!([{ "product": { "id": "amzn-cold", "title": "Cold Amazon" } }]).to_string(),
        )
        .unwrap();
        std::fs::write(
            &nile.paths.installed_json,
            json!([{ "id": "amzn-cold", "version": "1.0", "path": "/games/x", "size": 1 }])
                .to_string(),
        )
        .unwrap();
        let amazon = || {
            nile.library()
                .lock()
                .library
                .get("amzn-cold")
                .map(|entry| entry.to_value())
        };
        assert!(amazon().is_none(), "nothing is loaded yet");
        assert!(load_library(Runner::Nile, None, Some(&nile)));
        let entry = amazon().expect("the Amazon game is loaded");
        assert!(game_from_entry(Runner::Nile, "amzn-cold", &entry).installed);

        let legendary = crate::legendary_dispatch::tests::bare_ctx(&home);
        let metadata = &legendary.paths.metadata_dir;
        std::fs::create_dir_all(metadata).unwrap();
        std::fs::write(metadata.join("ColdEpic.json"), "{}").unwrap();
        assert!(!legendary.library().all_games.contains("ColdEpic"));
        assert!(load_library(Runner::Legendary, Some(&legendary), None));
        assert!(legendary.library().all_games.contains("ColdEpic"));

        // The other runners read their stores on lookup, and a missing context reads nothing.
        for runner in [Runner::Gog, Runner::Sideload, Runner::Steam] {
            assert!(!load_library(runner, Some(&legendary), Some(&nile)));
        }
        assert!(!load_library(Runner::Nile, Some(&legendary), None));
    }

    #[test]
    fn the_crate_lines_that_carry_the_link_never_reach_the_log_file_path() {
        // Everything the crate may write about a link's own text is outside the fixed set.
        for line in [
            "Received gamelib://launch?appName=Alpha&arg=secret",
            "Received ping! Args: ?token=secret",
            "Ignoring option-like protocol args for gog: --secret",
        ] {
            assert!(!SAFE_LINES.contains(&line), "{line}");
        }
        // The failed-launch line names nothing the link authored, so it is in the set and reaches the log file.
        assert!(SAFE_LINES.contains(&links::LAUNCH_FAILED_LOG));
    }

    // ---- the link rule over the real launch funnel (98.5-28, G-98.5-23) ----------------------------------------------

    #[cfg(unix)]
    /// The funnel's shell over the test log: only the exit is noted, as the link rule's own exit is, so the two are counted
    /// together.
    struct NotingFunnelShell(Log);

    #[cfg(unix)]
    impl gamelib_launch::funnel::shell::FunnelShell for NotingFunnelShell {
        fn hide_main_window(&self) {}
        fn wake_lock_start(&self, _kind: &str) -> Option<u32> {
            None
        }
        fn wake_lock_stop(&self, _id: u32) {}
        fn exit_app(&self) {
            note(&self.0, "exit");
        }
    }

    #[cfg(unix)]
    /// A link host whose launch is the real funnel (`launch_run_over`) over a launch context whose hooks answer a game that
    /// does or does not start, and whose funnel shell notes its exit into the same log as the box and the app's exit.
    struct FunnelLinkHost {
        log: Log,
        launch_ctx: Arc<gamelib_launch::ctx::LaunchCtx>,
        game: LinkGame,
        /// A failed launch leaves an engine error dialog on screen (counted as `ShellEngineUi::show_dialog` counts it).
        leaves_dialog: bool,
        dialogs: AtomicUsize,
    }

    #[cfg(unix)]
    impl LinkHost for FunnelLinkHost {
        fn refresh_installed(&self, _runner: Runner) -> Result<(), String> {
            Ok(())
        }
        fn find_game(&self, _runner: Runner, _app_name: &str) -> Option<LinkGame> {
            Some(self.game.clone())
        }
        fn ignores_game_updates(&self, _runner: Runner, _app_name: &str) -> bool {
            false
        }
        fn hide_window_on_protocol_launch(&self) -> bool {
            false
        }
        fn launch_link(
            &self,
            _ctx: &Arc<NativeCtx>,
            request: &LaunchRequest,
        ) -> Result<Option<String>, String> {
            note(&self.log, "launch");
            let params = json!({ "appName": request.app_name, "runner": request.runner.as_str() });
            let answer =
                crate::launch_dispatch::launch_run_over(Some(&self.launch_ctx), &[params], || {
                    json!({})
                })?;
            let status = answer
                .get("status")
                .and_then(Value::as_str)
                .map(str::to_string);
            if self.leaves_dialog && status.as_deref() == Some("error") {
                self.dialogs.fetch_add(1, Ordering::SeqCst);
            }
            Ok(status)
        }
        fn dialogs_left_on_screen(&self) -> u64 {
            self.dialogs.load(Ordering::SeqCst) as u64
        }
        fn launch_steam(&self, _app_id: &str) -> Result<bool, String> {
            Err("no Steam launch in this rig".to_string())
        }
    }

    #[cfg(unix)]
    /// What one `--no-gui` link did over the real funnel: the log in order, and how many exits were logged when its box opened.
    struct Joined {
        log: Vec<String>,
        exits_at_box: Vec<usize>,
    }

    #[cfg(unix)]
    /// Runs `url` as a `--no-gui` link over the real funnel, whose launch context answers through `hooks`, for the library game
    /// `game`. `home` is the fake home the hooks' own context was built over.
    fn joined_link(
        home: &gamelib_testutil::FakeHome,
        hooks: Arc<dyn gamelib_launch::hooks::ManagerHooks>,
        url: &str,
        game: LinkGame,
        leaves_dialog: bool,
    ) -> Joined {
        let log = Log::default();
        let launch_ctx = Arc::new(
            crate::launch_dispatch::tests::ctx_built(home, None)
                .with_hooks(hooks)
                .with_shell(Arc::new(NotingFunnelShell(Arc::clone(&log)))),
        );
        let link_host = Arc::new(FunnelLinkHost {
            log: Arc::clone(&log),
            launch_ctx,
            game,
            leaves_dialog,
            dialogs: AtomicUsize::new(0),
        });
        let host = FakeHost::new(&log, vec![]);
        let base = NativeCtx::for_tests(host.clone(), None);
        let ctx = Arc::new(NativeCtx {
            emitter: Arc::new(RecordingEmitter(Mutex::new(Vec::new()))),
            link_host,
            ..base
        });
        let env = LinkEnv {
            ready: Arc::new(FrontendReady::new()),
            catalog: Arc::new(|| Arc::new(Catalog::default())),
            cli_no_gui: true,
            count: Arc::new(AtomicUsize::new(0)),
            shutdown: Shutdown::new(),
        };
        dispatch_over(&ctx, url.to_string(), "test", true, env)
            .expect("the link thread starts")
            .join()
            .expect("the link thread ends");
        let exits_at_box = host.exits_at_box.lock().unwrap().clone();
        Joined {
            log: lines(&log),
            exits_at_box,
        }
    }

    #[cfg(unix)]
    /// Runs `gamelib://launch/legendary/Alpha` as a `--no-gui` link over the real funnel for an installed game whose process
    /// `starts` or does not.
    fn joined_no_gui_link(starts: bool, leaves_dialog: bool) -> Joined {
        use gamelib_launch::hooks::testing::RecordingHooks;
        use gamelib_launch::hooks::{LaunchFacts, LaunchHookReply};

        let home = gamelib_testutil::FakeHome::new("link-funnel-");
        let install = home.root().join("games").join("alpha");
        std::fs::create_dir_all(&install).unwrap();
        let install_path = install.to_string_lossy().into_owned();
        let facts: LaunchFacts = serde_json::from_value(json!({
            "gameInfo": {
                "title": "Alpha Title",
                "install": { "install_path": install_path, "platform": "linux" }
            },
            "settings": {},
            "isNative": true,
            "cliNoGui": true,
        }))
        .unwrap();
        let hooks = Arc::new(
            RecordingHooks::new()
                .with_launch_facts(Ok(facts))
                .with_launch(Ok(LaunchHookReply {
                    launched: starts,
                    rotated: false,
                })),
        );
        joined_link(
            &home,
            hooks,
            "gamelib://launch/legendary/Alpha",
            game("Alpha", Runner::Legendary, true, Some(&install_path)),
            leaves_dialog,
        )
    }

    #[cfg(unix)]
    #[test]
    fn no_gui_failed_launch_exits_only_after_the_box() {
        // The game never starts: the funnel answers `error`, the link rule shows its box and exits once the box is gone.
        let joined = joined_no_gui_link(false, false);
        assert_eq!(
            joined.log,
            vec!["launch", "box", "exit"],
            "{:?}",
            joined.log
        );
        // No exit was recorded while the box was open.
        assert_eq!(joined.exits_at_box, vec![0], "{:?}", joined.log);
    }

    #[cfg(unix)]
    #[test]
    fn no_gui_game_that_ran_exits_once_from_the_funnel_and_the_link_rule_adds_none() {
        let joined = joined_no_gui_link(true, false);
        assert_eq!(joined.log, vec!["launch", "exit"], "{:?}", joined.log);
        assert!(joined.exits_at_box.is_empty(), "no box for a game that ran");
    }

    #[cfg(unix)]
    #[test]
    fn no_gui_failed_launch_under_an_in_app_error_dialog_exits_nowhere() {
        // The failure left the engine's own error dialog on screen: no generic box, and no exit from either place.
        let joined = joined_no_gui_link(false, true);
        assert_eq!(joined.log, vec!["launch"], "{:?}", joined.log);
    }

    #[cfg(unix)]
    /// A sideload source over a test context (the shell's own reads the one installed global, which a unit test cannot set),
    /// answering `--no-gui` as the link does. Its launch steps are the crate's own: [`LaunchSource::steps`] is not overridden.
    struct RealSideloadSource {
        ctx: Arc<gamelib_sideload::ctx::SideloadCtx>,
    }

    #[cfg(unix)]
    impl gamelib_sideload::launch::LaunchSource for RealSideloadSource {
        fn ctx(&self) -> Option<Arc<gamelib_sideload::ctx::SideloadCtx>> {
            Some(Arc::clone(&self.ctx))
        }

        fn hosts(&self) -> gamelib_sideload::launch::LaunchHosts {
            gamelib_sideload::launch::LaunchHosts::default()
        }

        fn cli_no_gui(&self) -> bool {
            true
        }
    }

    /// 98.5-36: the hold, over the code a user's launch runs. A sideloaded Mac game whose program file is gone always fails, on
    /// every set-up (no Wine or CrossOver is asked): the crate finds the file not executable, cannot change its permissions
    /// and ends the launch in its exception path. The link rule shows its box, and exits once, after the box.
    ///
    /// Unix only, as the other joined tests are: on Windows the permission change is a no-op and the launch would go on to run.
    #[cfg(unix)]
    #[test]
    fn no_gui_real_sideload_with_a_missing_program_file_exits_only_after_the_box() {
        use gamelib_launch::hooks::testing::RecordingHooks;
        use gamelib_launch::hooks::ManagerHooks;

        const APP: &str = "sideload-gone-1";
        let home = gamelib_testutil::FakeHome::new("link-sideload-");
        let folder = home.root().join("Games").join("Gone");
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("game");
        assert!(!program.exists(), "the program file is not there");
        let folder_text = folder.to_string_lossy().into_owned();
        let library = home.root().join("userData").join("sideload_apps");
        std::fs::create_dir_all(&library).unwrap();
        std::fs::write(
            library.join("library.json"),
            json!({ "games": [{
                "runner": "sideload", "app_name": APP, "title": "Gone Game",
                "install": {
                    "executable": program.to_string_lossy(), "install_path": folder_text,
                    "platform": "Mac", "is_dlc": false
                },
                "art_cover": "https://example.invalid/cover.png",
                "art_square": "https://example.invalid/square.png",
                "is_installed": true, "canRunOffline": true
            }] })
            .to_string(),
        )
        .unwrap();
        let sideload_ctx = Arc::new(crate::sideload_dispatch::build_ctx(
            crate::legendary_dispatch::tests::launch_over(home.root()),
            gamelib_sideload::ctx::Platform::Mac,
        ));
        let sideload_hooks: Arc<dyn ManagerHooks> =
            Arc::new(gamelib_sideload::launch::SideloadHooks::new(Arc::new(
                RealSideloadSource { ctx: sideload_ctx },
            )));
        let hooks = Arc::new(crate::legendary_hooks::RoutedHooks::new(
            Arc::new(RecordingHooks::new()),
            Arc::new(RecordingHooks::new()),
            Arc::new(RecordingHooks::new()),
            sideload_hooks,
        ));

        let joined = joined_link(
            &home,
            hooks,
            &format!("gamelib://launch?appName={APP}&runner=sideload"),
            game(APP, Runner::Sideload, true, Some(&folder_text)),
            false,
        );
        assert_eq!(
            joined.log,
            vec!["launch", "box", "exit"],
            "{:?}",
            joined.log
        );
        // No exit was recorded while the box was open.
        assert_eq!(joined.exits_at_box, vec![0], "{:?}", joined.log);
    }

    #[test]
    fn links_native_never_names_the_sidecar_state() {
        // Spelled in two pieces so this test does not name it itself.
        let name = concat!("Sidecar", "State");
        let source = include_str!("links_native.rs");
        let named = source
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .filter(|line| line.contains(name))
            .count();
        assert_eq!(named, 0);
    }
}
