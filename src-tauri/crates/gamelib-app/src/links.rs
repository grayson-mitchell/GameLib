//! The `gamelib://` link decisions (98.4-03, D-04 to D-07): what `protocol.ts` `handleProtocol` did, as pure logic over ports.
//! Pinned to `tests/fixtures/golden/links/`, recorded from the real TypeScript, plus the named differences in
//! `links/deltas.json`.
//!
//! [`parse`] reads a link, [`is_cold`] says whether it arrived with a starting GameLib, and [`handle`] runs it: the runner loop,
//! the library lookup, the cold-start refresh, the confirm for link-supplied arguments and `altExe`, the install offer, the
//! launch and the `--no-gui` exit rule. Nothing here reads a clock, shows a dialog or touches a window itself: every effect is
//! a request to a [`LinkPorts`] method, and texts are [`Text`] keys with English defaults for the shell to render.
//!
//! Safety properties (T-98.4-04 to T-98.4-06): an `altExe` is launched only after [`crate::files::contained_path`] places it
//! inside the game's install folder; a link carrying arguments or an `altExe` asks first, every value escaped by
//! [`quote_for_display`], and the default, Escape and a dismissal all answer "Don't launch"; a Steam launch never carries link
//! arguments; a malformed percent escape is an ignored link, never a panic.

use std::fmt::Write as _;

use percent_encoding::percent_decode_str;
use url::Url;

use crate::files::{self, Flavour};
use crate::mac32::Level;
use crate::uninstall::Runner;

/// A link that reached GameLib within this many seconds of its start is a cold-start link.
const COLD_START_WINDOW_SECONDS: f64 = 15.0;

/// The runners a link may name, in the order the runner loop searches them.
pub const RUNNERS: [Runner; 5] = [
    Runner::Legendary,
    Runner::Gog,
    Runner::Nile,
    Runner::Sideload,
    Runner::Steam,
];

/// The key and English default of the D-05 message for a link to a game that is not in the library.
pub const NOT_FOUND: (&str, &str) = (
    "gamelib:box.protocol.launch.notFound",
    "Couldn't find that game in your library.",
);

/// The key and English default of the box for a link launch that failed; `{{title}}` is the game's library title.
pub const LAUNCH_FAILED: (&str, &str) = (
    "gamelib:box.protocol.launch.failed",
    "GameLib couldn't start {{title}}.",
);

/// The line logged just before the failed-launch box is shown. It names nothing the link authored.
pub const LAUNCH_FAILED_LOG: &str = "A link launch failed, showing the error box";

/// A text the caller translates: its i18n key, the English default and the values for `{{name}}` placeholders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub key: &'static str,
    pub default: &'static str,
    pub params: Vec<(&'static str, String)>,
}

impl Text {
    /// A text with no placeholders.
    pub fn plain(key: &'static str, default: &'static str) -> Text {
        Text {
            key,
            default,
            params: Vec::new(),
        }
    }
}

/// One piece of a dialog's wording: text typed as is (a game's title, an escaped argument) or a translated [`Text`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Raw(String),
    Text(Text),
}

/// A dialog's wording: its parts, joined with nothing between them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Message(pub Vec<Part>);

impl Message {
    pub fn raw(text: impl Into<String>) -> Message {
        Message(vec![Part::Raw(text.into())])
    }

    pub fn text(text: Text) -> Message {
        Message(vec![Part::Text(text)])
    }
}

/// A dialog the link handler asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub title: Message,
    pub message: Message,
    /// The lines under the message (the link-supplied executable and arguments).
    pub detail: Option<Message>,
    pub buttons: [Text; 2],
    /// A warning icon, for the link-parameters confirm.
    pub warning: bool,
    /// The button Enter presses, when the dialog names one.
    pub default_id: Option<u8>,
    /// The button a dismissal (Escape, closing the window) stands for.
    pub cancel_id: u8,
}

/// The answer to the link-parameters confirm. Only an explicit press of "Launch" is `Launch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmAnswer {
    DontLaunch,
    Launch,
}

/// The answer to the install offer. A dismissal is `Decline`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallAnswer {
    Install,
    Decline,
}

/// A game the library holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkGame {
    pub app_name: String,
    pub runner: Runner,
    pub title: String,
    pub installed: bool,
    pub install_path: Option<String>,
}

/// What a launch is asked to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchRequest {
    pub app_name: String,
    pub runner: Runner,
    pub skip_version_check: bool,
    pub args: Vec<String>,
    /// The alternative executable, already resolved inside the install folder.
    pub alt_exe: Option<String>,
}

/// What a launch link asks for, as parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkRequest {
    pub app_name: Option<String>,
    /// The runner the link names, when it names one of the five.
    pub runner: Option<Runner>,
    pub args: Vec<String>,
    /// The `altExe`, when it decoded and is a rooted path; not yet checked against the install folder.
    pub alt_exe: Option<String>,
    /// `gui=false`, `0` or `no`.
    pub no_gui: bool,
}

/// Why a launch link could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError {
    /// An `arg` or `altExe` is not valid percent-encoding once decoded.
    MalformedEscape,
}

/// What a `gamelib://` URL is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// Not a URL at all: nothing is logged.
    Unparsable,
    /// `gamelib://ping`: logged only. `query` is the query as `URLSearchParams` prints it.
    Ping { href: String, query: String },
    /// `gamelib://launch`: the request, or why it could not be read.
    Launch {
        href: String,
        request: Result<LinkRequest, LinkError>,
    },
    /// Any other host: logged as received and ignored.
    Ignored { href: String },
}

/// The facts a link is handled under.
#[derive(Debug, Clone, Copy)]
pub struct LinkContext {
    /// [`is_cold`] of this link.
    pub cold: bool,
    /// GameLib was started with `--no-gui` (a Steam shortcut).
    pub cli_no_gui: bool,
    /// The running platform's path rules, for the `altExe` containment.
    pub flavour: Flavour,
}

/// What the link handler asks of the outside. A call may block: the shell runs a link on a thread of its own.
pub trait LinkPorts {
    /// Loads the runner's installed state from disk (gog and legendary only).
    fn refresh_installed(&self, runner: Runner) -> Result<(), String>;

    /// The library's record of the game, or `None` when this runner holds none.
    fn find_game(&self, runner: Runner, app_name: &str) -> Option<LinkGame>;

    /// The game's per-game `ignoreGameUpdates`.
    fn ignores_game_updates(&self, runner: Runner, app_name: &str) -> bool;

    /// The `hideWindowOnProtocolLaunch` setting. Read only on a cold start that did not already ask to hide.
    fn hide_window_on_protocol_launch(&self) -> bool;

    /// Shows the link-parameters confirm. A dismissal answers `DontLaunch`.
    fn confirm_launch(&self, prompt: &Prompt) -> Result<ConfirmAnswer, String>;

    /// Shows the install offer. A dismissal answers `Decline`.
    fn offer_install(&self, prompt: &Prompt) -> Result<InstallAnswer, String>;

    fn hide_main_window(&self);

    fn raise_main_window(&self);

    /// Tells the renderer to open the install dialog for the game.
    fn push_install(&self, app_name: &str, runner: Runner);

    /// Launches through the launcher; answers its `status` (`None` when it answered nothing).
    fn launch(&self, request: &LaunchRequest) -> Result<Option<String>, String>;

    /// Hands a Steam game to the Steam client, carrying no link arguments; whether it launched.
    fn launch_steam(&self, app_id: &str) -> Result<bool, String>;

    /// How many in-app dialogs have been left on screen so far: each one that re-showed a hidden window and each error dialog.
    fn in_app_dialog_raise_count(&self) -> u64;

    /// D-05: brings GameLib forward and shows the message; returns once it is dismissed.
    fn show_not_found(&self, message: &Text);

    /// A link launch failed: brings GameLib forward (unless `--no-gui`) and shows the message; returns once it is dismissed.
    fn show_launch_failed(&self, message: &Text);

    /// Whether the app has begun to exit.
    fn exiting(&self) -> bool;

    /// Exits the app.
    fn exit_app(&self);

    fn log(&self, level: Level, message: &str);
}

/// A link is a cold-start link when the renderer has not reported ready or GameLib started under 15 s ago. Both signals are
/// needed: the uptime window guards the race where the renderer's ready report wins against the link.
pub fn is_cold(frontend_ready: bool, uptime_secs: f64) -> bool {
    !frontend_ready || uptime_secs < COLD_START_WINDOW_SECONDS
}

/// The first argument that is a `gamelib://` link, as `handleProtocol` took it.
pub fn first_link_arg<S: AsRef<str>>(args: &[S]) -> Option<&str> {
    args.iter()
        .map(AsRef::as_ref)
        .find(|arg| arg.starts_with("gamelib://"))
}

/// Reads a `gamelib://` URL: a ping, a launch request, or a link to ignore.
pub fn parse(url: &str) -> Link {
    let Ok(parsed) = Url::parse(url) else {
        return Link::Unparsable;
    };
    let href = parsed.as_str().to_string();
    match parsed.host_str().unwrap_or("") {
        "ping" => {
            let query = url::form_urlencoded::Serializer::new(String::new())
                .extend_pairs(parsed.query_pairs())
                .finish();
            Link::Ping {
                href,
                query: format!("?{query}"),
            }
        }
        "launch" => Link::Launch {
            href,
            request: parse_launch(&parsed),
        },
        _ => Link::Ignored { href },
    }
}

/// `decodeURIComponent`: every `%` must be followed by two hex digits and the bytes must be UTF-8.
fn decode_uri_component(value: &str) -> Result<String, LinkError> {
    let bytes = value.as_bytes();
    for (at, byte) in bytes.iter().enumerate() {
        if *byte == b'%'
            && !(bytes.get(at + 1).is_some_and(u8::is_ascii_hexdigit)
                && bytes.get(at + 2).is_some_and(u8::is_ascii_hexdigit))
        {
            return Err(LinkError::MalformedEscape);
        }
    }
    percent_decode_str(value)
        .decode_utf8()
        .map(|decoded| decoded.into_owned())
        .map_err(|_| LinkError::MalformedEscape)
}

fn first_param(url: &Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

fn parse_launch(url: &Url) -> Result<LinkRequest, LinkError> {
    let no_gui = matches!(
        first_param(url, "gui").as_deref(),
        Some("false" | "0" | "no")
    );
    let path = url.path();
    let (app_name, runner_word, args, alt_exe);
    // Windows adds a trailing `/` to shortcuts, so the bare `/` is "no path".
    if !path.is_empty() && path != "/" {
        // Old-style `gamelib://launch/Quail` and `gamelib://launch/legendary/Quail`: the query is not read.
        let mut segments: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
        app_name = segments.pop().map(str::to_string);
        runner_word = segments.pop().map(str::to_string);
        args = Vec::new();
        alt_exe = None;
    } else {
        // New-style `gamelib://launch?appName=Quail&runner=legendary&arg=foo&arg=bar`. An argument is decoded twice, once by
        // the query parser and once here, as it always was.
        app_name = first_param(url, "appName");
        runner_word = first_param(url, "runner");
        args = url
            .query_pairs()
            .filter(|(key, _)| key == "arg")
            .map(|(_, value)| decode_uri_component(&value))
            .collect::<Result<Vec<_>, _>>()?;
        alt_exe = match first_param(url, "altExe").filter(|value| !value.is_empty()) {
            Some(value) => {
                let decoded = decode_uri_component(&value)?;
                // The zod `Path` schema: a path with a root. Anything else is ignored, not an error.
                files::has_root(&decoded, host_flavour()).then_some(decoded)
            }
            None => None,
        };
    }
    Ok(LinkRequest {
        app_name,
        runner: runner_word.as_deref().and_then(Runner::parse),
        args,
        alt_exe,
        no_gui,
    })
}

/// The rules the running platform reads a rooted path by.
fn host_flavour() -> Flavour {
    if cfg!(windows) {
        Flavour::Win32
    } else {
        Flavour::Posix
    }
}

/// Shows a value exactly, with anything that could forge or hide a line in a dialog (control, line-separator, bidi-control and
/// zero-width characters) escaped as `\u{...}`.
pub fn quote_for_display(value: &str) -> String {
    let unsafe_char = |code: u32| {
        code < 0x20
            || (0x7f..=0x9f).contains(&code)
            || code == 0x2028
            || code == 0x2029
            || code == 0x061c
            || (0x200b..=0x200f).contains(&code)
            || code == 0x2060
            || code == 0xfeff
            || (0x202a..=0x202e).contains(&code)
            || (0x2066..=0x2069).contains(&code)
    };
    let mut out = String::from("\"");
    for ch in value.chars() {
        let code = ch as u32;
        if unsafe_char(code) {
            let _ = write!(out, "\\u{{{code:x}}}");
        } else {
            out.push(ch);
        }
    }
    out.push('"');
    out
}

/// What the handler gives back: the launch's `status` (`done`, `installing`, `error`, ...), or `None` for a bare return.
pub type Settled = Option<String>;

/// Handles one `gamelib://` URL. `Err` is what the TypeScript let throw (a failed dialog, a failed launch): nothing more
/// happens after it, and under `--no-gui` it is caught, logged and ends the app like any launch without a game session.
pub fn handle<P: LinkPorts + ?Sized>(
    url: &str,
    ctx: LinkContext,
    ports: &P,
) -> Result<Settled, String> {
    let link = parse(url);
    match link {
        Link::Unparsable => Ok(None),
        Link::Ignored { href } => {
            received(ports, &href);
            Ok(None)
        }
        Link::Ping { href, query } => {
            received(ports, &href);
            ports.log(Level::Info, &format!("Received ping! Args: {query}"));
            Ok(None)
        }
        Link::Launch { href, request } => {
            received(ports, &href);
            launch_ending_no_gui(request, ctx, ports)
        }
    }
}

fn received<P: LinkPorts + ?Sized>(ports: &P, href: &str) {
    ports.log(Level::Info, &format!("Received {href}"));
}

/// A `--no-gui` link launch is a Steam shortcut: Steam shows "Stop" for as long as this process lives. The normal path exits
/// after the game closes, but every early return skips that, so a launch that ends with no game session would leave GameLib
/// running hidden and Steam stuck on Stop. Exit after such a launch unless it left an in-app dialog on screen for the user to
/// read (an error dialog, or one that re-showed the hidden window).
fn launch_ending_no_gui<P: LinkPorts + ?Sized>(
    request: Result<LinkRequest, LinkError>,
    ctx: LinkContext,
    ports: &P,
) -> Result<Settled, String> {
    if !ctx.cli_no_gui {
        return launch(request, ctx, ports);
    }
    let dialogs_before = ports.in_app_dialog_raise_count();
    let result = match launch(request, ctx, ports) {
        Ok(result) => result,
        Err(error) => {
            ports.log(
                Level::Error,
                &format!("Protocol launch failed: Error: {error}"),
            );
            Some("error".to_string())
        }
    };
    // `done` ran the launcher's own exit; `installing` is a user who chose to install and is staying on purpose.
    if matches!(result.as_deref(), Some("done" | "installing")) {
        return Ok(result);
    }
    if ports.in_app_dialog_raise_count() > dialogs_before {
        ports.log(
            Level::Info,
            "--no-gui launch ended with an in-app dialog on screen, staying open",
        );
        return Ok(result);
    }
    ports.log(
        Level::Info,
        "--no-gui launch ended without a game session, exiting app",
    );
    ports.exit_app();
    Ok(result)
}

fn launch<P: LinkPorts + ?Sized>(
    request: Result<LinkRequest, LinkError>,
    ctx: LinkContext,
    ports: &P,
) -> Result<Settled, String> {
    let request = match request {
        Ok(request) => request,
        Err(LinkError::MalformedEscape) => {
            ports.log(
                Level::Error,
                "Ignoring protocol link: malformed percent escape in an arg or altExe",
            );
            return Ok(None);
        }
    };
    let Some(app_name) = request.app_name.clone().filter(|name| !name.is_empty()) else {
        ports.log(Level::Error, "No appName in protocol URL");
        return Ok(None);
    };

    // A cold-start link is handled before any library refresh has populated the installed maps, so an installed game would
    // read as not installed. Load it from disk first.
    if ctx.cold {
        load_installed_state(ports, request.runner);
    }
    let Some(game) = find_game(ports, &app_name, request.runner) else {
        ports.log(
            Level::Error,
            &format!("Could not receive game data for {app_name}!"),
        );
        // D-05: an unknown game is visible. The message returns once it is dismissed.
        ports.show_not_found(&Text::plain(NOT_FOUND.0, NOT_FOUND.1));
        return Ok(None);
    };

    let skip_version_check = ports.ignores_game_updates(game.runner, &app_name);
    let hide_for_this_launch =
        request.no_gui || (ctx.cold && ports.hide_window_on_protocol_launch());

    if game.installed {
        launch_installed(
            &request,
            &app_name,
            &game,
            skip_version_check,
            hide_for_this_launch,
            ctx,
            ports,
        )
    } else {
        offer_install(&app_name, &game, hide_for_this_launch, ctx, ports)
    }
}

fn launch_installed<P: LinkPorts + ?Sized>(
    request: &LinkRequest,
    app_name: &str,
    game: &LinkGame,
    skip_version_check: bool,
    hide_for_this_launch: bool,
    ctx: LinkContext,
    ports: &P,
) -> Result<Settled, String> {
    let steam = game.runner == Runner::Steam;
    let mut args = request.args.clone();
    let mut alt_exe = request.alt_exe.clone();

    // The link's `arg` and `altExe` are attacker-authored (any web page can emit this link). Steam's launch takes only the
    // app id, so they never reach it; every other runner gets them vetted and confirmed first.
    if !steam {
        // gogdl cannot take a `--` end-of-options marker, so a `-`-prefixed link argument could be parsed as one of its own
        // options. Drop them for gog only; legendary and nile receive passthrough args behind `--`.
        if game.runner == Runner::Gog {
            let dropped: Vec<&String> = args.iter().filter(|arg| arg.starts_with('-')).collect();
            if !dropped.is_empty() {
                let list = dropped
                    .iter()
                    .map(|arg| arg.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                ports.log(
                    Level::Info,
                    &format!("Ignoring option-like protocol args for gog: {list}"),
                );
                args.retain(|arg| !arg.starts_with('-'));
            }
        }

        if let Some(candidate) = alt_exe.take() {
            let checked = match game.install_path.as_deref() {
                None => Err("game has no install path".to_string()),
                Some(root) => files::contained_path(root, &candidate, ctx.flavour).map_err(|_| {
                    format!("protocol altExe: rejected path \"{candidate}\" (escapes {root})")
                }),
            };
            match checked {
                Ok(resolved) => alt_exe = Some(resolved),
                Err(error) => {
                    ports.log(
                        Level::Error,
                        &format!(
                            "Refusing protocol launch: altExe is not inside the game folder. Error: {error}"
                        ),
                    );
                    return Ok(None);
                }
            }
        }

        if (!args.is_empty() || alt_exe.is_some())
            && !confirm(ports, &game.title, alt_exe.as_deref(), &args)?
        {
            // Decline means don't launch at all, not "launch without the link's args": the user asked for neither.
            ports.log(
                Level::Info,
                "User declined the link-supplied launch parameters, not launching",
            );
            return Ok(None);
        }
    }

    if hide_for_this_launch {
        let why = if request.no_gui {
            "gui=false"
        } else {
            "cold start"
        };
        ports.log(
            Level::Info,
            &format!("Hiding main window for protocol launch ({why})"),
        );
        ports.hide_main_window();
    }

    // A failed launch is visible: one native box that stays until it is dismissed. The in-app dialog count is read first so a
    // failure that already left a dialog on screen (the engine's own error dialogs) is not shown twice.
    let dialogs_before = ports.in_app_dialog_raise_count();

    let outcome = if steam {
        ports
            .launch_steam(app_name)
            .map(|launched| Some(if launched { "done" } else { "error" }.to_string()))
    } else {
        ports.launch(&LaunchRequest {
            app_name: app_name.to_string(),
            runner: game.runner,
            skip_version_check,
            args,
            alt_exe,
        })
    };

    let failed = match &outcome {
        Err(_) => true,
        Ok(status) => status.as_deref() == Some("error"),
    };
    // A launch that ended once the exit had begun is not a failed launch: the quit cut it off. The launch answers the plain
    // word `error` for both, so the answer alone cannot tell them apart.
    if failed && !ports.exiting() && ports.in_app_dialog_raise_count() <= dialogs_before {
        ports.log(Level::Error, LAUNCH_FAILED_LOG);
        ports.show_launch_failed(&Text {
            key: LAUNCH_FAILED.0,
            default: LAUNCH_FAILED.1,
            params: vec![("title", game.title.clone())],
        });
    }
    outcome
}

fn offer_install<P: LinkPorts + ?Sized>(
    app_name: &str,
    game: &LinkGame,
    hide_for_this_launch: bool,
    ctx: LinkContext,
    ports: &P,
) -> Result<Settled, String> {
    ports.log(Level::Info, &format!("\"{}\" not installed.", game.title));
    let prompt = Prompt {
        title: Message::raw(game.title.clone()),
        message: Message(vec![
            Part::Raw(format!("{} ", game.title)),
            Part::Text(Text::plain(
                "box.protocol.install.not_installed",
                "Is Not Installed, do you wish to Install it?",
            )),
        ]),
        detail: None,
        buttons: [Text::plain("box.yes", "Yes"), Text::plain("box.no", "No")],
        warning: false,
        default_id: None,
        cancel_id: 1,
    };
    match ports.offer_install(&prompt)? {
        InstallAnswer::Install => {
            if ctx.cli_no_gui || hide_for_this_launch {
                ports.log(
                    Level::Info,
                    "Window was hidden but user wants to install, showing GUI",
                );
                ports.raise_main_window();
            }
            ports.push_install(app_name, game.runner);
            Ok(Some("installing".to_string()))
        }
        InstallAnswer::Decline => {
            ports.log(Level::Info, "Not installing game");
            Ok(None)
        }
    }
}

/// Asks before a link-supplied executable or arguments reach a launch. Button 0 is the safe "Don't launch" and is both the
/// default and the dismissal, so Enter, Escape and closing the window all decline. True only for an explicit "Launch".
fn confirm<P: LinkPorts + ?Sized>(
    ports: &P,
    title: &str,
    alt_exe: Option<&str>,
    args: &[String],
) -> Result<bool, String> {
    let executable = match alt_exe {
        Some(path) => Part::Raw(quote_for_display(path)),
        None => Part::Text(Text::plain(
            "gamelib:box.protocol.launch.defaultExecutable",
            "(the game's usual executable)",
        )),
    };
    let mut detail = vec![
        Part::Text(Text::plain(
            "gamelib:box.protocol.launch.executable",
            "Executable",
        )),
        Part::Raw(": ".to_string()),
        executable,
        Part::Raw("\n".to_string()),
        Part::Text(Text::plain(
            "gamelib:box.protocol.launch.arguments",
            "Arguments",
        )),
    ];
    if args.is_empty() {
        detail.push(Part::Raw(":\n  ".to_string()));
        detail.push(Part::Text(Text::plain(
            "gamelib:box.protocol.launch.noArguments",
            "(none)",
        )));
    } else {
        let lines = args
            .iter()
            .map(|arg| format!("  {}", quote_for_display(arg)))
            .collect::<Vec<_>>()
            .join("\n");
        detail.push(Part::Raw(format!(":\n{lines}")));
    }
    let prompt = Prompt {
        title: Message::raw(title),
        message: Message(vec![
            Part::Raw(format!("{title}: ")),
            Part::Text(Text::plain(
                "gamelib:box.protocol.launch.confirmMessage",
                "A link wants to launch this game with the executable and arguments below. Only continue if you trust where the link came from.",
            )),
        ]),
        detail: Some(Message(detail)),
        buttons: [
            Text::plain("gamelib:box.protocol.launch.decline", "Don't launch"),
            Text::plain("gamelib:box.protocol.launch.accept", "Launch"),
        ],
        warning: true,
        default_id: Some(0),
        cancel_id: 0,
    };
    Ok(ports.confirm_launch(&prompt)? == ConfirmAnswer::Launch)
}

/// Populates the per-runner installed state from the persisted stores, the same local reads a refresh does first, minus the
/// network work. Only gog and legendary need this: nile's installed records are read with its library (the shell's
/// [`LinkPorts::find_game`] loads Epic's and Amazon's libraries from disk when a lookup finds nothing), Steam falls back to its
/// persisted cache and a sideload has no lookup.
fn load_installed_state<P: LinkPorts + ?Sized>(ports: &P, runner: Option<Runner>) {
    let targets: Vec<Runner> = runner.map_or_else(|| RUNNERS.to_vec(), |runner| vec![runner]);
    for target in targets {
        if !matches!(target, Runner::Gog | Runner::Legendary) {
            continue;
        }
        if let Err(error) = ports.refresh_installed(target) {
            ports.log(
                Level::Error,
                &format!(
                    "Could not load installed state for {}: Error: {error}",
                    target.as_str()
                ),
            );
        }
    }
}

/// With a runner named, only that runner is searched; without one the five are searched in order and the first to hold the
/// game wins.
fn find_game<P: LinkPorts + ?Sized>(
    ports: &P,
    app_name: &str,
    runner: Option<Runner>,
) -> Option<LinkGame> {
    match runner {
        Some(runner) => ports.find_game(runner, app_name),
        None => RUNNERS
            .iter()
            .find_map(|runner| ports.find_game(*runner, app_name)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cold_window_ends_at_fifteen_seconds() {
        assert!(is_cold(true, 14.9));
        assert!(!is_cold(true, 15.0));
        assert!(is_cold(false, 600.0));
    }

    #[test]
    fn every_escaped_range_is_escaped_and_plain_text_is_not() {
        for (ch, escaped) in [
            ('\u{1}', "\\u{1}"),
            ('\n', "\\u{a}"),
            ('\u{7f}', "\\u{7f}"),
            ('\u{9f}', "\\u{9f}"),
            ('\u{2028}', "\\u{2028}"),
            ('\u{2029}', "\\u{2029}"),
            ('\u{200e}', "\\u{200e}"),
            ('\u{200f}', "\\u{200f}"),
            ('\u{61c}', "\\u{61c}"),
            ('\u{200b}', "\\u{200b}"),
            ('\u{200c}', "\\u{200c}"),
            ('\u{200d}', "\\u{200d}"),
            ('\u{2060}', "\\u{2060}"),
            ('\u{feff}', "\\u{feff}"),
            ('\u{202a}', "\\u{202a}"),
            ('\u{202e}', "\\u{202e}"),
            ('\u{2066}', "\\u{2066}"),
            ('\u{2069}', "\\u{2069}"),
        ] {
            assert_eq!(quote_for_display(&ch.to_string()), format!("\"{escaped}\""));
        }
        assert_eq!(quote_for_display("a b\u{1F600}"), "\"a b\u{1F600}\"");
        assert_eq!(
            quote_for_display("\u{a0}\u{2065}\u{206a}"),
            "\"\u{a0}\u{2065}\u{206a}\""
        );
    }

    /// A port set whose launch answers are scripted and whose every call that matters is recorded in order.
    struct Mock {
        game: LinkGame,
        launch_answer: Result<Option<String>, String>,
        steam_answer: Result<bool, String>,
        /// The in-app dialog count read after the launch (it reads 0 before).
        count_after_launch: u64,
        install_answer: InstallAnswer,
        /// The app has begun to exit.
        exiting: bool,
        calls: std::cell::RefCell<Vec<String>>,
        reads: std::cell::Cell<u64>,
        launched: std::cell::Cell<bool>,
    }

    impl Mock {
        fn new(runner: Runner, installed: bool) -> Mock {
            Mock {
                game: LinkGame {
                    app_name: "Quail".to_string(),
                    runner,
                    title: "Quail Title".to_string(),
                    installed,
                    install_path: Some("/games/Quail".to_string()),
                },
                launch_answer: Ok(Some("done".to_string())),
                steam_answer: Ok(true),
                count_after_launch: 0,
                install_answer: InstallAnswer::Decline,
                exiting: false,
                calls: Default::default(),
                reads: Default::default(),
                launched: Default::default(),
            }
        }

        fn note(&self, call: &str) {
            self.calls.borrow_mut().push(call.to_string());
        }

        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl LinkPorts for Mock {
        fn refresh_installed(&self, _: Runner) -> Result<(), String> {
            Ok(())
        }
        fn find_game(&self, _: Runner, _: &str) -> Option<LinkGame> {
            Some(self.game.clone())
        }
        fn ignores_game_updates(&self, _: Runner, _: &str) -> bool {
            false
        }
        fn hide_window_on_protocol_launch(&self) -> bool {
            false
        }
        fn confirm_launch(&self, _: &Prompt) -> Result<ConfirmAnswer, String> {
            self.note("confirm");
            Ok(ConfirmAnswer::DontLaunch)
        }
        fn offer_install(&self, _: &Prompt) -> Result<InstallAnswer, String> {
            self.note("offer");
            Ok(self.install_answer)
        }
        fn hide_main_window(&self) {}
        fn raise_main_window(&self) {}
        fn push_install(&self, _: &str, _: Runner) {}
        fn launch(&self, _: &LaunchRequest) -> Result<Option<String>, String> {
            self.launched.set(true);
            self.note("launch");
            self.launch_answer.clone()
        }
        fn launch_steam(&self, _: &str) -> Result<bool, String> {
            self.launched.set(true);
            self.note("steam");
            self.steam_answer.clone()
        }
        fn in_app_dialog_raise_count(&self) -> u64 {
            self.reads.set(self.reads.get() + 1);
            if self.launched.get() {
                self.count_after_launch
            } else {
                0
            }
        }
        fn show_not_found(&self, _: &Text) {
            self.note("not-found");
        }
        fn show_launch_failed(&self, message: &Text) {
            let title = &message.params[0].1;
            self.note(&format!("box:{}:{}:{title}", message.key, message.default));
        }
        fn exiting(&self) -> bool {
            self.exiting
        }
        fn exit_app(&self) {
            self.note("exit");
        }
        fn log(&self, _: Level, message: &str) {
            // Only the lines these tests are about: the rest of the handler's narration is not under test here.
            if message == LAUNCH_FAILED_LOG || message.starts_with("--no-gui launch ended") {
                self.note(&format!("log:{message}"));
            }
        }
    }

    fn ctx(cli_no_gui: bool) -> LinkContext {
        LinkContext {
            cold: false,
            cli_no_gui,
            flavour: Flavour::Posix,
        }
    }

    const FAILED_LOG: &str = "log:A link launch failed, showing the error box";
    const FAILED_BOX: &str =
        "box:gamelib:box.protocol.launch.failed:GameLib couldn't start {{title}}.:Quail Title";

    #[test]
    fn a_launch_answering_error_shows_the_box_once_with_the_library_title() {
        let mock = Mock {
            launch_answer: Ok(Some("error".to_string())),
            ..Mock::new(Runner::Gog, true)
        };
        let settled = handle(
            "gamelib://launch?appName=Quail&runner=gog",
            ctx(false),
            &mock,
        );
        assert_eq!(settled, Ok(Some("error".to_string())));
        assert_eq!(mock.calls(), vec!["launch", FAILED_LOG, FAILED_BOX]);
    }

    #[test]
    fn a_launch_that_errors_shows_the_box_and_still_returns_the_error() {
        let mock = Mock {
            launch_answer: Err("boom".to_string()),
            ..Mock::new(Runner::Legendary, true)
        };
        let settled = handle(
            "gamelib://launch?appName=Quail&runner=legendary",
            ctx(false),
            &mock,
        );
        assert_eq!(settled, Err("boom".to_string()));
        assert_eq!(mock.calls(), vec!["launch", FAILED_LOG, FAILED_BOX]);
        // The box text never carries the error: it holds the title only.
        assert!(!mock
            .calls()
            .iter()
            .any(|call| call.contains("boom") && call.starts_with("box")));
    }

    #[test]
    fn a_steam_refusal_and_a_steam_error_each_show_the_box() {
        let refused = Mock {
            steam_answer: Ok(false),
            ..Mock::new(Runner::Steam, true)
        };
        let settled = handle(
            "gamelib://launch?appName=Quail&runner=steam",
            ctx(false),
            &refused,
        );
        assert_eq!(settled, Ok(Some("error".to_string())));
        assert_eq!(refused.calls(), vec!["steam", FAILED_LOG, FAILED_BOX]);
        let errored = Mock {
            steam_answer: Err("no steam".to_string()),
            ..Mock::new(Runner::Steam, true)
        };
        let settled = handle(
            "gamelib://launch?appName=Quail&runner=steam",
            ctx(false),
            &errored,
        );
        assert_eq!(settled, Err("no steam".to_string()));
        assert_eq!(errored.calls(), vec!["steam", FAILED_LOG, FAILED_BOX]);
    }

    #[test]
    fn a_failure_that_left_its_own_dialog_shows_no_second_box() {
        let mock = Mock {
            launch_answer: Ok(Some("error".to_string())),
            count_after_launch: 1,
            ..Mock::new(Runner::Gog, true)
        };
        let settled = handle(
            "gamelib://launch?appName=Quail&runner=gog",
            ctx(false),
            &mock,
        );
        assert_eq!(settled, Ok(Some("error".to_string())));
        assert_eq!(mock.calls(), vec!["launch"]);
    }

    #[test]
    fn done_installing_declines_and_not_found_raise_no_failure_box() {
        for status in [Some("done"), Some("installing"), Some("abort"), None] {
            let mock = Mock {
                launch_answer: Ok(status.map(str::to_string)),
                ..Mock::new(Runner::Gog, true)
            };
            handle(
                "gamelib://launch?appName=Quail&runner=gog",
                ctx(false),
                &mock,
            )
            .unwrap();
            assert_eq!(mock.calls(), vec!["launch"], "{status:?}");
        }
        // A declined confirm launches nothing and boxes nothing.
        let declined = Mock::new(Runner::Gog, true);
        handle(
            "gamelib://launch?appName=Quail&runner=gog&arg=x",
            ctx(false),
            &declined,
        )
        .unwrap();
        assert!(!declined.calls().iter().any(|call| call.starts_with("box")));
        // An install offer that is declined shows no failure box.
        let offer = Mock::new(Runner::Gog, false);
        handle(
            "gamelib://launch?appName=Quail&runner=gog",
            ctx(false),
            &offer,
        )
        .unwrap();
        assert!(!offer.calls().iter().any(|call| call.starts_with("box")));
    }

    /// The exit cuts a launch off, and the launch answers as a failed one does: nothing failed that the person must hear.
    #[test]
    fn a_launch_that_ends_once_the_exit_has_begun_shows_no_box() {
        let exiting = |runner: Runner| Mock {
            exiting: true,
            ..Mock::new(runner, true)
        };
        let answered = Mock {
            launch_answer: Ok(Some("error".to_string())),
            ..exiting(Runner::Gog)
        };
        let errored = Mock {
            launch_answer: Err("boom".to_string()),
            ..exiting(Runner::Legendary)
        };
        let refused = Mock {
            steam_answer: Ok(false),
            ..exiting(Runner::Steam)
        };
        let steam_errored = Mock {
            steam_answer: Err("no steam".to_string()),
            ..exiting(Runner::Steam)
        };
        for (mock, url, call, answer) in [
            (
                answered,
                "gamelib://launch?appName=Quail&runner=gog",
                "launch",
                Ok(Some("error".to_string())),
            ),
            (
                errored,
                "gamelib://launch?appName=Quail&runner=legendary",
                "launch",
                Err("boom".to_string()),
            ),
            (
                refused,
                "gamelib://launch?appName=Quail&runner=steam",
                "steam",
                Ok(Some("error".to_string())),
            ),
            (
                steam_errored,
                "gamelib://launch?appName=Quail&runner=steam",
                "steam",
                Err("no steam".to_string()),
            ),
        ] {
            assert_eq!(handle(url, ctx(false), &mock), answer, "{url}");
            assert_eq!(mock.calls(), vec![call], "{url}");
        }
    }

    #[test]
    fn under_no_gui_the_box_comes_first_and_the_exit_follows_it() {
        let mock = Mock {
            launch_answer: Ok(Some("error".to_string())),
            ..Mock::new(Runner::Gog, true)
        };
        let settled = handle(
            "gamelib://launch?appName=Quail&runner=gog&gui=false",
            ctx(true),
            &mock,
        );
        assert_eq!(settled, Ok(Some("error".to_string())));
        assert_eq!(
            mock.calls(),
            vec![
                "launch",
                FAILED_LOG,
                FAILED_BOX,
                "log:--no-gui launch ended without a game session, exiting app",
                "exit"
            ]
        );
    }

    fn launch_of(url: &str) -> LinkRequest {
        match parse(url) {
            Link::Launch { request, .. } => request.unwrap(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_path_form_reads_runner_then_app_and_ignores_the_query() {
        let request = launch_of("gamelib://launch/legendary/Quail/?arg=x&gui=false");
        assert_eq!(request.app_name.as_deref(), Some("Quail"));
        assert_eq!(request.runner, Some(Runner::Legendary));
        assert!(request.args.is_empty());
        assert!(request.no_gui);
        let bare = launch_of("gamelib://launch/Quail");
        assert_eq!(bare.runner, None);
        let bad = launch_of("gamelib://launch/epic/Quail");
        assert_eq!(bad.runner, None);
    }

    #[test]
    fn the_query_form_reads_repeated_args_and_alt_exe() {
        let request = launch_of(
            "gamelib://launch?appName=Q&runner=gog&arg=a%2520b&arg=c&altExe=%2Fg%2Fx.exe",
        );
        assert_eq!(request.app_name.as_deref(), Some("Q"));
        assert_eq!(request.runner, Some(Runner::Gog));
        // Decoded twice, once by the query parser and once more.
        assert_eq!(request.args, vec!["a b", "c"]);
        if cfg!(not(windows)) {
            assert_eq!(request.alt_exe.as_deref(), Some("/g/x.exe"));
        }
        assert!(!launch_of("gamelib://launch?appName=Q&gui=true").no_gui);
        for word in ["false", "0", "no"] {
            assert!(launch_of(&format!("gamelib://launch?appName=Q&gui={word}")).no_gui);
        }
    }

    #[test]
    fn a_malformed_escape_is_an_error_not_a_panic() {
        for url in [
            "gamelib://launch?appName=Q&arg=100%25",
            "gamelib://launch?appName=Q&arg=%25zz",
            "gamelib://launch?appName=Q&altExe=%25",
            "gamelib://launch?appName=Q&arg=%25ff",
        ] {
            match parse(url) {
                Link::Launch { request, .. } => {
                    assert_eq!(request, Err(LinkError::MalformedEscape))
                }
                other => panic!("{url}: {other:?}"),
            }
        }
    }

    #[test]
    fn hosts_and_garbage_are_told_apart() {
        assert_eq!(parse("gamelib://["), Link::Unparsable);
        assert!(matches!(
            parse("gamelib://nothing/Quail"),
            Link::Ignored { .. }
        ));
        assert_eq!(
            parse("gamelib://ping?x=1&y=a%20b"),
            Link::Ping {
                href: "gamelib://ping?x=1&y=a%20b".to_string(),
                query: "?x=1&y=a+b".to_string()
            }
        );
        assert_eq!(
            first_link_arg(&["--x", "gamelib://a", "gamelib://b"]),
            Some("gamelib://a")
        );
        assert_eq!(first_link_arg::<&str>(&[]), None);
    }
}
