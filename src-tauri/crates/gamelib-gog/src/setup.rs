//! GOG's setup (92-16, D-13, D-15, D-17, D-20): the port of `gog/setup.ts`, the permission notices and the withdrawal
//! of a failed install (`gog/games.ts` 116-148). The `setup` op slice: the setup and redistributable ops. In 92 every
//! op here is CLI-only (D-20): a name goes in `cli_only_ops` until 92.1 gives it an app channel and moves it to `ops`.
//!
//! To add an op, put its name in `cli_only_ops` (and in `runner_host_ops` when its arguments end in the runner host),
//! each list sorted and `gog_`-prefixed, and add its `"gog_..." => {` arm to [`route`]. Nothing outside this module
//! changes: `lib.rs` already lists [`SLICE`], and `tests/scaffold.rs` checks the lists against the arms.
//!
//! **Where each function is in `setup.ts`** (the TS line numbers are the file at the time of the port):
//!
//! | here | TS |
//! |---|---|
//! | [`setup`] | `setup` 107-181 |
//! | [`ask_setup_elevation_retry`] | `askSetupElevationRetry` 188-216 |
//! | [`SETUP_PERMISSION_NOTICE_LEAD_MS`], [`wait_for_permission_notice`] | 225-238 |
//! | [`announce_setup_elevation`], [`announce_uninstall_elevation`], [`announce_dlc_removal_elevation`] | 247-337 |
//! | `run_gog_setup` | `runGogSetup` 348-395 |
//! | [`flush_elevated_setup_steps`] | `flushElevatedSetupSteps` 406-425 |
//! | `collect_gog_setup_steps` | `collectGogSetupSteps` 427-752 |
//! | [`withdraw_install_after_setup_failure`] | `games.ts` 116-148 |
//!
//! **Two hosts.** On Windows every step is queued and flushed once, as one elevated batch with one UAC prompt: the
//! permission notice goes out first, its banner gets [`SETUP_PERMISSION_NOTICE_LEAD_MS`] on screen (raced against the
//! shutdown token, D-17), and a declined prompt asks whether to try again (only the first button retries; a dismissal
//! or a shutdown is Cancel). Elsewhere the engine step decides: a refused step skips the setup, a used engine runs it
//! through Wine in the game's own bottle and releases the engine afterwards, and a skipped or legacy step checks Wine
//! first (`Purpose::Setup`). A setup inside a launch ([`setup_in_launch`]) does none of that: it runs on the engine the
//! launch already selected.
//!
//! **Bus events.** `installAwaitingUser-<app>` (the install stall watchdog's pause) is an install observer call here
//! (`gamelib_engine::install_observer::awaiting_user`), true before and false after the wait on every path, from a drop
//! guard (delta `gog-setup-bus-events-are-observer-calls`). `gameStatusUpdate` goes to the renderer only.
//!
//! **Quirks kept (D-13).** Each is the TS behaviour, named so a later reader does not mistake it for a typo:
//! `/ProductId=` is set to the language in the version 1 branch (setup.ts 538); `/nodesktopshorctut` is passed as well
//! as `/nodesktopshortcut` (the typo is Galaxy's); the language is lower-cased in the version 1 and temp-executable
//! branches and not in the script interpreter's; an open quote in a redist's arguments stops the setup with the fixed
//! [`SetupError::Redist`] where `shlex.split` threw.

use std::path::Path;
use std::time::Duration;

use gamelib_engine::config::{game_settings, SettingsFacts};
use gamelib_engine::launch::step::{
    end_engine_launch, select_engine_for_launch, CtxStepDeps, Purpose, SelectArgs, SelectKind,
    SelectReply,
};
use gamelib_knownfix::jsvalue::JsValue;
use gamelib_launch::builders::env::verify_wine_prefix;
use gamelib_launch::builders::wrappers;
use gamelib_launch::prepare::check_wine::{check_wine_before_launch, CheckWineArgs};
use gamelib_launch::prepare::deps::CtxPrepareDeps;
use gamelib_launch::prepare::dialogs;
use gamelib_launch::runner::call_runner::{join_path, RunnerHost};
use gamelib_launch::runner::wine_path::{wine_path, VariantArg, WinePathArgs};
use gamelib_log::{Level, Prefix};
use gamelib_store::json::Json;
use gamelib_wine::wine_cmd::command::{run_wine_command, WineCommandArgs, WineCommandResult};
use gamelib_wine::wine_cmd::env::{EnvSnapshot, GameSettingsView};
use gamelib_wine::wine_cmd::WineHost;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::ctx::{GogCtx, Platform};
use crate::elevation::{
    run_elevated_steps_with_retry, ElevatedSpawn, ElevatedStep, ElevationError, SpawnAsyncElevation,
};
use crate::parse::output::{json_parse, property};
use crate::redist::{
    is_queued, is_v1, queue_element, read_redist_manifest, v1_redists, v2_dependencies,
    RedistManifestRead, REDIST_MANIFEST_NAME,
};
use crate::runner::SeamFuture;
use crate::stores::{store, GogStore};
use crate::{decode, decode_one, OpSlice, RouteFuture};

pub const SLICE: OpSlice = OpSlice {
    module: "setup",
    ops: &["gog_redist_queue_element"],
    cli_only_ops: &["gog_setup"],
    runner_host_ops: &["gog_setup"],
    route,
};

/// How long the permission notice gets on screen before the first UAC prompt (quick 261205-arm, D-03): long enough for
/// the banner to slide in and its title to be read, and under Windows' default 5 s notification display. One bounded
/// wait during an install's setup, not boot work. The GOG uninstall and DLC removal wait the same lead after their
/// own notices.
pub const SETUP_PERMISSION_NOTICE_LEAD_MS: u64 = 3_000;

/// What `withdraw_install_after_setup_failure` answers as its error text (`games.ts` 140-143).
pub const SETUP_NOT_RUN_ERROR: &str = "GOG setup did not run (the elevated launch failed or its Windows permission prompt was declined)";

// ---------------------------------------------------------------------------------------------------------
// Errors and results
// ---------------------------------------------------------------------------------------------------------

/// Why a setup ended in an error where the TS threw. A fixed category: no path, no OS text, no manifest text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupError {
    /// The install language is absent or not a language code (`Intl.DisplayNames.of` threw a `RangeError`).
    Language,
    /// A queued command had no program (`Setup command is empty`).
    EmptyCommand,
    /// A manifest has a shape the TS would have thrown on.
    Manifest,
    /// A manifest file could not be read.
    Read,
    /// A redistributable's arguments do not split into words (an open quote or a trailing backslash).
    Redist,
    /// The elevated launch could not be started.
    Elevation(ElevationError),
    /// A Wine or engine step failed.
    Step,
}

impl SetupError {
    /// The category word of a log line or an op's answer.
    pub fn category(self) -> &'static str {
        match self {
            SetupError::Language => "language",
            SetupError::EmptyCommand => "empty-command",
            SetupError::Manifest => "manifest",
            SetupError::Read => "read",
            SetupError::Redist => "redist-arguments",
            SetupError::Elevation(_) => "elevation",
            SetupError::Step => "step",
        }
    }

    /// Whether a later Play of the same install could get past this error. A launch fails only for an error it could
    /// (CR-02).
    pub fn retry_can_cure(self) -> bool {
        match self {
            // A Wine or engine step (an empty `winepath` answer) can work next time.
            SetupError::Step => true,
            // The manifest file could not be read this time.
            SetupError::Read => true,
            // The permission prompt was declined or did not start (Windows only, where no mark is written).
            SetupError::Elevation(_) => true,
            // The install record holds the same language next time.
            SetupError::Language => false,
            // The manifest on disk has the same shape next time.
            SetupError::Manifest => false,
            // The redistributable's arguments are the same next time.
            SetupError::Redist => false,
            // The manifest queues the same empty command next time.
            SetupError::EmptyCommand => false,
        }
    }
}

impl std::fmt::Display for SetupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "setup:{}", self.category())
    }
}

impl std::error::Error for SetupError {}

/// What a setup run answers (`GogSetupResult`): how many elevated launches failed (a declined UAC prompt counts).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetupOutcome {
    pub failed_elevated_steps: usize,
}

const NO_FAILED_STEPS: SetupOutcome = SetupOutcome {
    failed_elevated_steps: 0,
};

/// The slice of a GOG install record `setup` reads (`GogInstalledInfo`). Fields as the TS record names them.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SetupInstall {
    #[serde(default)]
    pub platform: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub install_path: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default, rename = "buildId")]
    pub build_id: Option<String>,
    #[serde(default, rename = "installedDLCs")]
    pub installed_dlcs: Option<Vec<String>>,
}

/// The slice of a GOG game record `setup` reads (`GogGameInfo`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SetupGameInfo {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub install: SetupInstall,
}

/// One setup call (`setup(deps, appName, installInfo?, installRedist = true)` with the game info the library gave).
#[derive(Debug, Clone)]
pub struct SetupRequest {
    pub app_name: String,
    /// `getGameInfo(appName)`; `None` is a game the library does not know.
    pub game_info: Option<SetupGameInfo>,
    /// `installInfo`: replaces the game's `install` record for this run.
    pub install_info: Option<SetupInstall>,
    pub install_redist: bool,
    /// Whether paths are joined as Windows paths (`path.win32.join`). The op sets it from the host platform; a replay of
    /// a recording made with POSIX paths on a Windows platform sets it false.
    pub windows_paths: bool,
}

// ---------------------------------------------------------------------------------------------------------
// The seams
// ---------------------------------------------------------------------------------------------------------

/// A step of the Wine or engine side could not be done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepFailed;

/// One `runWineCommand` call of the setup (`wait` false, verb `run`, the start folder, no prefix check).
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

/// What the setup asks of the Wine and engine side, one method per TS `deps` call. The production
/// [`GamelibSetupSteps`] calls the real functions; a test scripts them from the recorded calls.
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
    /// `commandRunner.getWinePath({ variant: 'win' })`.
    fn wine_path_win<'a>(
        &'a self,
        path: &'a str,
        settings: &'a Value,
    ) -> SeamFuture<'a, Result<String, StepFailed>>;
    /// `commandRunner.runWineCommand`.
    fn run_wine_command<'a>(
        &'a self,
        command: WineCommand,
    ) -> SeamFuture<'a, Result<(), StepFailed>>;
}

/// The Darwin kernel release a toolkit is checked against (`validWine` compares it to 23); `None` off macOS.
#[cfg(target_os = "macos")]
fn darwin_release() -> Option<String> {
    // SAFETY: `uname` fills the zeroed struct it is given; `release` is a NUL-terminated C string.
    let mut info: libc::utsname = unsafe { std::mem::zeroed() };
    if unsafe { libc::uname(&mut info) } != 0 {
        return None;
    }
    let release = unsafe { std::ffi::CStr::from_ptr(info.release.as_ptr()) };
    Some(release.to_string_lossy().into_owned())
}

#[cfg(not(target_os = "macos"))]
fn darwin_release() -> Option<String> {
    None
}

/// What one setup Wine command came to, as a setup step (IN-03 of 92-REVIEW, delta
/// `gog-setup-wine-step-not-run-is-a-failed-step`). A command that did not run, or that has no exit code (it could not
/// be spawned, it was timed out or cancelled, or a signal ended it), is a failed step.
///
/// A non-zero exit is one warning and the setup goes on, because redistributable installers exit non-zero on success
/// (3010 reboot required, 1641, 1638 a newer version present) and failing them would fail the first Play under the
/// launch hook's retry policy. No line holds the command's output, its parts or a path.
pub fn wine_step_answer(ctx: &GogCtx, result: &WineCommandResult) -> Result<(), StepFailed> {
    if !result.ran {
        log(ctx, Level::Warning, "Setup: a Wine step did not run");
        return Err(StepFailed);
    }
    match result.code {
        Some(code) if !result.cancelled && !result.timed_out => {
            if code != 0 {
                log(
                    ctx,
                    Level::Warning,
                    &format!("Setup: a Wine step exited with code {code}"),
                );
            }
            Ok(())
        }
        _ => {
            log(ctx, Level::Warning, "Setup: a Wine step did not finish");
            Err(StepFailed)
        }
    }
}

/// The production steps: the real engine, Wine and launch functions over the context.
pub struct GamelibSetupSteps {
    ctx: GogCtx,
    wine_host: WineHost,
}

impl GamelibSetupSteps {
    /// `host` is the runner host the op was handed (the process environment); the Wine host is built from it.
    pub fn new(ctx: GogCtx, host: &RunnerHost) -> GamelibSetupSteps {
        let wine_host = WineHost {
            env: EnvSnapshot::new(host.env.clone()),
            darwin_release: darwin_release(),
            ..WineHost::default()
        };
        GamelibSetupSteps { ctx, wine_host }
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
                "runner": "gog",
                "wineVersion": settings.get("wineVersion").cloned().unwrap_or(Value::Null),
                "verboseLogs": settings.get("verboseLogs").and_then(Value::as_bool).unwrap_or(false),
                "disableLogs": false,
            }));
            let Ok(args) = args else { return false };
            let deps = CtxPrepareDeps::new(&self.ctx.launch, &self.wine_host);
            // The reply also says which wine to persist into the game's settings. Writing settings is the shell's
            // (92.1 wires it); this answers only whether the setup may run.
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

    fn wine_path_win<'a>(
        &'a self,
        path: &'a str,
        settings: &'a Value,
    ) -> SeamFuture<'a, Result<String, StepFailed>> {
        Box::pin(async move {
            let view = Self::view(settings)?;
            Ok(wine_path(
                &self.ctx.launch,
                WinePathArgs {
                    path: path.to_string(),
                    game_settings: view,
                    variant: VariantArg::Win,
                },
                &self.wine_host,
            )
            .await)
        })
    }

    fn run_wine_command<'a>(
        &'a self,
        command: WineCommand,
    ) -> SeamFuture<'a, Result<(), StepFailed>> {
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
            // A refusal is a result, never a throw: `wine_step_answer` decides what counts as a failed step.
            let result = run_wine_command(&self.ctx.launch.wine, args, &self.wine_host).await;
            wine_step_answer(&self.ctx, &result)
        })
    }
}

// ---------------------------------------------------------------------------------------------------------
// Language names
// ---------------------------------------------------------------------------------------------------------

/// What `new Intl.DisplayNames(['en'], { type: 'language' }).of(code)` prints for each ISO 639-1 code it names (Node
/// 22.23.4, ICU 78.3). Generated with:
///
/// ```js
/// const d = new Intl.DisplayNames(['en'], { type: 'language' })
/// for (const x of 'abcdefghijklmnopqrstuvwxyz') for (const y of 'abcdefghijklmnopqrstuvwxyz') {
///   const code = x + y
///   try { const name = d.of(code); if (name !== code) console.log(`("${code}", "${name}"),`) } catch {}
/// }
/// ```
///
/// A valid subtag outside the table answers itself, lower-cased, as `of` does (`of('xx')` is `"xx"`). Three-letter
/// codes that name a language (`eng`) print the language's name in the JS and their own text here: GOG installs carry
/// two-letter codes.
const LANGUAGE_NAMES: &[(&str, &str)] = &[
    ("aa", "Afar"),
    ("ab", "Abkhazian"),
    ("ae", "Avestan"),
    ("af", "Afrikaans"),
    ("ak", "Akan"),
    ("am", "Amharic"),
    ("an", "Aragonese"),
    ("ar", "Arabic"),
    ("as", "Assamese"),
    ("av", "Avaric"),
    ("ay", "Aymara"),
    ("az", "Azerbaijani"),
    ("ba", "Bashkir"),
    ("be", "Belarusian"),
    ("bg", "Bulgarian"),
    ("bh", "Bhojpuri"),
    ("bi", "Bislama"),
    ("bm", "Bambara"),
    ("bn", "Bangla"),
    ("bo", "Tibetan"),
    ("br", "Breton"),
    ("bs", "Bosnian"),
    ("ca", "Catalan"),
    ("ce", "Chechen"),
    ("ch", "Chamorro"),
    ("co", "Corsican"),
    ("cr", "Cree"),
    ("cs", "Czech"),
    ("cu", "Church Slavic"),
    ("cv", "Chuvash"),
    ("cy", "Welsh"),
    ("da", "Danish"),
    ("de", "German"),
    ("dv", "Divehi"),
    ("dz", "Dzongkha"),
    ("ee", "Ewe"),
    ("el", "Greek"),
    ("en", "English"),
    ("eo", "Esperanto"),
    ("es", "Spanish"),
    ("et", "Estonian"),
    ("eu", "Basque"),
    ("fa", "Persian"),
    ("ff", "Fula"),
    ("fi", "Finnish"),
    ("fj", "Fijian"),
    ("fo", "Faroese"),
    ("fr", "French"),
    ("fy", "Western Frisian"),
    ("ga", "Irish"),
    ("gd", "Scottish Gaelic"),
    ("gl", "Galician"),
    ("gn", "Guarani"),
    ("gu", "Gujarati"),
    ("gv", "Manx"),
    ("ha", "Hausa"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("ho", "Hiri Motu"),
    ("hr", "Croatian"),
    ("ht", "Haitian Creole"),
    ("hu", "Hungarian"),
    ("hy", "Armenian"),
    ("hz", "Herero"),
    ("ia", "Interlingua"),
    ("id", "Indonesian"),
    ("ie", "Interlingue"),
    ("ig", "Igbo"),
    ("ii", "Sichuan Yi"),
    ("ik", "Inupiaq"),
    ("in", "Indonesian"),
    ("io", "Ido"),
    ("is", "Icelandic"),
    ("it", "Italian"),
    ("iu", "Inuktitut"),
    ("iw", "Hebrew"),
    ("ja", "Japanese"),
    ("ji", "Yiddish"),
    ("jv", "Javanese"),
    ("jw", "Javanese"),
    ("ka", "Georgian"),
    ("kg", "Kongo"),
    ("ki", "Kikuyu"),
    ("kj", "Kuanyama"),
    ("kk", "Kazakh"),
    ("kl", "Kalaallisut"),
    ("km", "Khmer"),
    ("kn", "Kannada"),
    ("ko", "Korean"),
    ("kr", "Kanuri"),
    ("ks", "Kashmiri"),
    ("ku", "Kurdish"),
    ("kv", "Komi"),
    ("kw", "Cornish"),
    ("ky", "Kyrgyz"),
    ("la", "Latin"),
    ("lb", "Luxembourgish"),
    ("lg", "Ganda"),
    ("li", "Limburgish"),
    ("ln", "Lingala"),
    ("lo", "Lao"),
    ("lt", "Lithuanian"),
    ("lu", "Luba-Katanga"),
    ("lv", "Latvian"),
    ("mg", "Malagasy"),
    ("mh", "Marshallese"),
    ("mi", "Māori"),
    ("mk", "Macedonian"),
    ("ml", "Malayalam"),
    ("mn", "Mongolian"),
    ("mo", "Romanian"),
    ("mr", "Marathi"),
    ("ms", "Malay"),
    ("mt", "Maltese"),
    ("my", "Burmese"),
    ("na", "Nauru"),
    ("nb", "Norwegian Bokmål"),
    ("nd", "North Ndebele"),
    ("ne", "Nepali"),
    ("ng", "Ndonga"),
    ("nl", "Dutch"),
    ("nn", "Norwegian Nynorsk"),
    ("no", "Norwegian"),
    ("nr", "South Ndebele"),
    ("nv", "Navajo"),
    ("ny", "Nyanja"),
    ("oc", "Occitan"),
    ("oj", "Ojibwa"),
    ("om", "Oromo"),
    ("or", "Odia"),
    ("os", "Ossetic"),
    ("pa", "Punjabi"),
    ("pi", "Pali"),
    ("pl", "Polish"),
    ("ps", "Pashto"),
    ("pt", "Portuguese"),
    ("qu", "Quechua"),
    ("rm", "Romansh"),
    ("rn", "Rundi"),
    ("ro", "Romanian"),
    ("ru", "Russian"),
    ("rw", "Kinyarwanda"),
    ("sa", "Sanskrit"),
    ("sc", "Sardinian"),
    ("sd", "Sindhi"),
    ("se", "Northern Sami"),
    ("sg", "Sango"),
    ("sh", "Serbian (Latin)"),
    ("si", "Sinhala"),
    ("sk", "Slovak"),
    ("sl", "Slovenian"),
    ("sm", "Samoan"),
    ("sn", "Shona"),
    ("so", "Somali"),
    ("sq", "Albanian"),
    ("sr", "Serbian"),
    ("ss", "Swati"),
    ("st", "Southern Sotho"),
    ("su", "Sundanese"),
    ("sv", "Swedish"),
    ("sw", "Swahili"),
    ("ta", "Tamil"),
    ("te", "Telugu"),
    ("tg", "Tajik"),
    ("th", "Thai"),
    ("ti", "Tigrinya"),
    ("tk", "Turkmen"),
    ("tl", "Filipino"),
    ("tn", "Tswana"),
    ("to", "Tongan"),
    ("tr", "Turkish"),
    ("ts", "Tsonga"),
    ("tt", "Tatar"),
    ("tw", "Akan"),
    ("ty", "Tahitian"),
    ("ug", "Uyghur"),
    ("uk", "Ukrainian"),
    ("ur", "Urdu"),
    ("uz", "Uzbek"),
    ("ve", "Venda"),
    ("vi", "Vietnamese"),
    ("vo", "Volapük"),
    ("wa", "Walloon"),
    ("wo", "Wolof"),
    ("xh", "Xhosa"),
    ("yi", "Yiddish"),
    ("yo", "Yoruba"),
    ("za", "Zhuang"),
    ("zh", "Chinese"),
    ("zu", "Zulu"),
];

/// `languages.of(code)`: the English name of `code`. A code that is not a language subtag (two, three, or five to eight
/// letters) is the `RangeError` of the TS: [`SetupError::Language`].
fn language_name(code: Option<&str>) -> Result<String, SetupError> {
    let code = code.ok_or(SetupError::Language)?;
    let letters = code.chars().all(|c| c.is_ascii_alphabetic());
    let length = code.len();
    if !letters || !(matches!(length, 2 | 3) || (5..=8).contains(&length)) {
        return Err(SetupError::Language);
    }
    let lower = code.to_ascii_lowercase();
    Ok(LANGUAGE_NAMES
        .binary_search_by_key(&lower.as_str(), |(known, _)| known)
        .map(|at| LANGUAGE_NAMES[at].1.to_string())
        .unwrap_or(lower))
}

// ---------------------------------------------------------------------------------------------------------
// The notices and the question
// ---------------------------------------------------------------------------------------------------------

/// An i18n key with its English default.
struct Text {
    key: &'static str,
    default: &'static str,
}

const SETUP_NOTICE_TITLE: Text = Text {
    key: "gamelib:notify.gog.setupElevation.title",
    default: "Windows will ask for permission",
};
const SETUP_NOTICE_BODY: Text = Text {
    key: "gamelib:notify.gog.setupElevation.body",
    default: "GameLib needs it to finish setting up {{title}}. The prompt may name Windows PowerShell, which runs the setup.",
};
const UNINSTALL_NOTICE_TITLE: Text = Text {
    key: "gamelib:notify.gog.uninstallElevation.title",
    default: "Windows will ask for permission",
};
const UNINSTALL_NOTICE_BODY: Text = Text {
    key: "gamelib:notify.gog.uninstallElevation.body",
    default: "GameLib needs it to uninstall {{title}}. The prompt may name Windows PowerShell, which runs the uninstaller.",
};
const DLC_NOTICE_TITLE: Text = Text {
    key: "gamelib:notify.gog.dlcRemovalElevation.title",
    default: "Windows will ask for permission",
};
const DLC_NOTICE_BODY: Text = Text {
    key: "gamelib:notify.gog.dlcRemovalElevation.body",
    default: "GameLib needs it to remove DLC from {{title}}. The prompt may name Windows PowerShell, which runs the uninstaller.",
};
const DECLINED_TITLE: Text = Text {
    key: "gamelib:box.gog.setupElevationDeclined.title",
    default: "Setup didn't finish",
};
const DECLINED_MESSAGE: Text = Text {
    key: "gamelib:box.gog.setupElevationDeclined.message",
    default: "GameLib couldn't finish setting up {{title}} because the Windows permission prompt was declined, so its redistributables and uninstaller weren't installed. Choose Try again, then Yes when Windows PowerShell asks for permission.",
};
const DECLINED_RETRY: Text = Text {
    key: "gamelib:box.gog.setupElevationDeclined.retry",
    default: "Try again",
};
const CANCEL: Text = Text {
    key: "gamelib:box.cancel",
    default: "Cancel",
};

/// Every key the setup and its notices say, for the test that pins them to the recording and the shipped catalogue.
pub const TEXT_KEYS: [&str; 10] = [
    SETUP_NOTICE_TITLE.key,
    SETUP_NOTICE_BODY.key,
    UNINSTALL_NOTICE_TITLE.key,
    UNINSTALL_NOTICE_BODY.key,
    DLC_NOTICE_TITLE.key,
    DLC_NOTICE_BODY.key,
    DECLINED_TITLE.key,
    DECLINED_MESSAGE.key,
    DECLINED_RETRY.key,
    CANCEL.key,
];

/// `i18next.t(key, default, { title, interpolation: { escapeValue: false } })`: a plain-text surface (an OS
/// notification, a native dialog), so the title is not HTML-escaped.
fn translate(ctx: &GogCtx, text: &Text, title: Option<&str>) -> String {
    let mut params = Map::new();
    if let Some(title) = title {
        params.insert("title".to_string(), Value::String(title.to_string()));
    }
    ctx.launch
        .engine
        .i18n
        .t_unescaped(text.key, text.default, &params)
}

fn log(ctx: &GogCtx, level: Level, message: &str) {
    ctx.launch.log_sink.general(Prefix::Gog, level, message);
}

/// The try / notify / catch every GOG permission notice shares. Best effort: it never fails, because it sits in the
/// path that flushes the elevated steps. Answers whether the notice went out, because the caller waits only for a
/// notice that did (quick 261205-arm, D-04). With no notification surface (headless) it did not, and the TS warning
/// line is written with the fixed reason.
fn send_permission_notice(ctx: &GogCtx, what: &str, title: &Text, body: &Text, game: &str) -> bool {
    match ctx.ui() {
        Some(ui) => {
            ui.notify(
                &translate(ctx, title, None),
                &translate(ctx, body, Some(game)),
            );
            true
        }
        None => {
            log(
                ctx,
                Level::Warning,
                &format!("{what} permission notice was not shown: notification failed"),
            );
            false
        }
    }
}

/// `announceSetupElevation`: the OS notification just before setup's Windows permission prompt. The batched prompt
/// names Windows PowerShell, not the game, so this says what it is for.
pub fn announce_setup_elevation(ctx: &GogCtx, title: &str) -> bool {
    send_permission_notice(ctx, "Setup", &SETUP_NOTICE_TITLE, &SETUP_NOTICE_BODY, title)
}

/// `announceUninstallElevation` (92-23's uninstall).
pub fn announce_uninstall_elevation(ctx: &GogCtx, title: &str) -> bool {
    send_permission_notice(
        ctx,
        "Uninstall",
        &UNINSTALL_NOTICE_TITLE,
        &UNINSTALL_NOTICE_BODY,
        title,
    )
}

/// `announceDlcRemovalElevation` (92-23's DLC removal).
pub fn announce_dlc_removal_elevation(ctx: &GogCtx, title: &str) -> bool {
    send_permission_notice(
        ctx,
        "DLC removal",
        &DLC_NOTICE_TITLE,
        &DLC_NOTICE_BODY,
        title,
    )
}

/// `waitForPermissionNotice`: the notice's lead, raced against the shutdown token (D-17). `false` when the shutdown
/// ended it: no prompt is raised after GameLib has begun to go.
pub async fn wait_for_permission_notice(ctx: &GogCtx) -> bool {
    let token = ctx.shutdown().token();
    tokio::select! {
        biased;
        _ = token.cancelled() => false,
        _ = tokio::time::sleep(Duration::from_millis(SETUP_PERMISSION_NOTICE_LEAD_MS)) => true,
    }
}

/// `askSetupElevationRetry`: asks whether to run the failed elevated setup again. Cancel is the safe answer, so a
/// dismissed or failed dialog, and a shutdown, never raise another UAC prompt: only the first button retries.
pub async fn ask_setup_elevation_retry(ctx: &GogCtx, title: &str) -> bool {
    let buttons = [
        translate(ctx, &DECLINED_RETRY, None),
        translate(ctx, &CANCEL, None),
    ];
    let answer = dialogs::ask(
        &ctx.launch,
        &translate(ctx, &DECLINED_TITLE, None),
        &translate(ctx, &DECLINED_MESSAGE, Some(title)),
        &buttons,
    )
    .await;
    answer == Some(0)
}

/// The install stall watchdog's pause: the install observer is told `true` when it begins and `false` when it is
/// dropped, whatever ended the wait (`whileAwaitingUser`'s `finally`).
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

/// `sendGameStatusUpdate(..., { status: 'redist', context })`: the renderer's label of what is being set up.
fn send_redist_status(ctx: &GogCtx, app_name: &str, context: &str) {
    ctx.emitter().emit(
        "gameStatusUpdate",
        vec![json!({
            "appName": app_name,
            "runner": "gog",
            "status": "redist",
            "context": context,
        })],
    );
}

// ---------------------------------------------------------------------------------------------------------
// The setup
// ---------------------------------------------------------------------------------------------------------

/// Whether the install runs natively on this host (`GOGGame.isNative`).
fn is_native(platform: Platform, install: &SetupInstall) -> bool {
    match platform {
        Platform::Windows => true,
        Platform::Mac => install.platform.as_deref() == Some("osx"),
        Platform::Linux => install.platform.as_deref() == Some("linux"),
    }
}

/// `setup`: creates folders, moves files, runs executables and writes registry entries for a Galaxy game's installer
/// instructions (Windows builds only). Answers how many elevated launches failed.
pub async fn setup(
    ctx: &GogCtx,
    steps: &dyn SetupSteps,
    spawn: &dyn ElevatedSpawn,
    request: SetupRequest,
) -> Result<SetupOutcome, SetupError> {
    run_setup(ctx, steps, spawn, request, None).await
}

/// [`setup`] inside a launch: `launch_settings` is the engine overlay the launch already selected, so there is no engine
/// step, no Wine check (the launch ran `check_wine_before_launch`) and no release. A second engine step here probed the
/// bottle again, left a wineserver without WINEMSYNC that the RF1 stop could not end (the launch had already marked the
/// game running), and its release dropped the launch's selection (G-92.2-2).
pub async fn setup_in_launch(
    ctx: &GogCtx,
    steps: &dyn SetupSteps,
    spawn: &dyn ElevatedSpawn,
    request: SetupRequest,
    launch_settings: &Value,
) -> Result<SetupOutcome, SetupError> {
    run_setup(ctx, steps, spawn, request, Some(launch_settings)).await
}

/// The setup of [`setup`] (`launch_settings` `None`) and [`setup_in_launch`] (`Some`).
async fn run_setup(
    ctx: &GogCtx,
    steps: &dyn SetupSteps,
    spawn: &dyn ElevatedSpawn,
    request: SetupRequest,
    launch_settings: Option<&Value>,
) -> Result<SetupOutcome, SetupError> {
    let SetupRequest {
        app_name,
        game_info,
        install_info,
        install_redist,
        windows_paths,
    } = request;
    let Some(mut game_info) = game_info else {
        return Ok(NO_FAILED_STEPS);
    };
    if let Some(install) = install_info {
        game_info.install = install;
    }
    if game_info.install.platform.as_deref() != Some("windows") {
        return Ok(NO_FAILED_STEPS);
    }
    let run = Run {
        ctx,
        steps,
        spawn,
        app_name: &app_name,
        info: &game_info,
        install_redist,
        windows_paths,
    };

    let stored = steps.game_settings(&app_name);
    if ctx.platform == Platform::Windows {
        return run.run_gog_setup(&stored).await;
    }
    if let Some(settings) = launch_settings {
        return run.run_gog_setup(settings).await;
    }

    // On macOS and Linux the setup runs on the engine the step selects, in the game's own bottle. An engine-controlled
    // setup skips the Wine check: its self-heal would persist a derived or fallback engine into `wineVersion`.
    let reply = steps
        .engine_step(SelectArgs {
            runner: "gog".to_string(),
            app_name: app_name.clone(),
            title: game_info.title.clone(),
            install_path: game_info.install.install_path.clone(),
            platform: game_info.install.platform.clone(),
            is_native: is_native(ctx.platform, &game_info.install),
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
                &format!(
                    "Setup: no usable engine for {} skipping setup",
                    game_info.title
                ),
            );
            Ok(NO_FAILED_STEPS)
        }
        SelectKind::Use => {
            let settings = steps.launch_settings(&key, &stored);
            let outcome = run.run_gog_setup(&settings).await;
            steps.end_engine_launch(&key);
            outcome
        }
        SelectKind::Skip | SelectKind::Legacy => {
            if !steps.check_wine(&app_name, &stored).await {
                let wine_name = stored["wineVersion"]["name"]
                    .as_str()
                    .unwrap_or("undefined");
                log(
                    ctx,
                    Level::Error,
                    &format!("Was not possible to run setup using {wine_name}"),
                );
                return Ok(NO_FAILED_STEPS);
            }
            run.run_gog_setup(&stored).await
        }
    }
}

/// What one setup run reads, so the walk over the manifest is not a list of nine arguments.
struct Run<'a> {
    ctx: &'a GogCtx,
    steps: &'a dyn SetupSteps,
    spawn: &'a dyn ElevatedSpawn,
    app_name: &'a str,
    info: &'a SetupGameInfo,
    install_redist: bool,
    windows_paths: bool,
}

/// `${value}` of an optional text: `undefined` when it is absent.
fn text_or_undefined(value: Option<&str>) -> &str {
    value.unwrap_or("undefined")
}

/// `${value}` of a manifest value.
fn js_display(value: Option<&JsValue>) -> String {
    match value {
        None => "undefined".to_string(),
        Some(JsValue::Null) => "null".to_string(),
        Some(JsValue::Bool(b)) => b.to_string(),
        Some(JsValue::Number(n)) => match n.as_f64() {
            Some(f) => crate::parse::js::number_text(f),
            None => n.to_string(),
        },
        Some(JsValue::String(text)) => text.clone(),
        Some(JsValue::Array(_)) => String::new(),
        Some(JsValue::Object(_)) => "[object Object]".to_string(),
    }
}

fn str_of<'a>(value: &'a JsValue, key: &str) -> Option<&'a str> {
    match property(value, key) {
        Some(JsValue::String(text)) => Some(text),
        _ => None,
    }
}

impl Run<'_> {
    fn join(&self, dir: &str, name: &str) -> String {
        join_path(self.windows_paths, dir, name)
    }

    /// `path` as wine names it. An empty answer is winepath having failed (`wine_path` answers `""` and logs `Couldn't
    /// get wine path`); a step run with it would write to the wrong place and then count as done, so it fails the setup
    /// (G-92.2-2; D-13 fix as you go, the TS carried on).
    async fn windows_path(&self, path: &str, settings: &Value) -> Result<String, SetupError> {
        match self.steps.wine_path_win(path, settings).await {
            Ok(answer) if !answer.is_empty() => Ok(answer),
            _ => Err(SetupError::Step),
        }
    }

    /// `runGogSetup`: collects the steps, then flushes the queued elevated ones once (the flush is in a `finally`, so
    /// steps queued before an early return or an error still run). A flush error wins over a collect error, as a
    /// `throw` in a `finally` does.
    async fn run_gog_setup(&self, settings: &Value) -> Result<SetupOutcome, SetupError> {
        let mut elevated: Vec<ElevatedStep> = Vec::new();
        let collected = self.collect_gog_setup_steps(settings, &mut elevated).await;
        let mut failed = 0;
        if !elevated.is_empty() {
            // The per-redist labels were sent while collecting; show one label for the single prompt.
            send_redist_status(self.ctx, self.app_name, "GOG");
            failed = flush_elevated_setup_steps(
                self.ctx,
                self.spawn,
                self.app_name,
                &self.info.title,
                &elevated,
            )
            .await?;
        }
        collected?;
        if failed > 0 {
            log(
                self.ctx,
                Level::Warning,
                &format!(
                    "GOG setup elevation failed for {} failedLaunches={failed}",
                    self.info.title
                ),
            );
        }
        Ok(SetupOutcome {
            failed_elevated_steps: failed,
        })
    }

    /// `runSetupCommand`: on Windows the step is queued; elsewhere it runs through Wine at once.
    async fn run_setup_command(
        &self,
        settings: &Value,
        command_parts: Vec<String>,
        start_folder: Option<String>,
        elevated: &mut Vec<ElevatedStep>,
    ) -> Result<(), SetupError> {
        if self.ctx.platform == Platform::Windows {
            let mut parts = command_parts.into_iter();
            let Some(exe) = parts.next() else {
                return Err(SetupError::EmptyCommand);
            };
            elevated.push(ElevatedStep {
                file_path: exe,
                args: parts.collect(),
                working_directory: start_folder,
            });
            return Ok(());
        }
        self.steps
            .run_wine_command(WineCommand {
                command_parts,
                game_settings: settings.clone(),
                wait: false,
                proton_verb: "run".to_string(),
                game_install_path: self.info.install.install_path.clone(),
                skip_prefix_check: true,
                start_folder,
            })
            .await
            .map_err(|_| SetupError::Step)
    }

    /// `collectGogSetupSteps`: walks the game's gogdl manifest and the redist manifest, queuing every command.
    async fn collect_gog_setup_steps(
        &self,
        settings: &Value,
        elevated: &mut Vec<ElevatedStep>,
    ) -> Result<(), SetupError> {
        let ctx = self.ctx;
        let app = self.app_name;
        let install = &self.info.install;
        let off_windows = ctx.platform != Platform::Windows;

        // Make sure the prefix is initialised correctly.
        if off_windows {
            self.steps
                .verify_wine_prefix(settings)
                .await
                .map_err(|_| SetupError::Step)?;
        }

        // Read the game manifest.
        let manifests = ctx.paths.manifests_dir.to_string_lossy().into_owned();
        let support = ctx.paths.gog_support_path.to_string_lossy().into_owned();
        let redist_dir = ctx.paths.gog_redist_path.to_string_lossy().into_owned();
        let manifest_path = self.join(&manifests, app);
        if !Path::new(&manifest_path).exists() {
            log(
                ctx,
                Level::Warning,
                &format!(
                    "SETUP: no manifest for {} unable to continue setup, this shouldn't cause much issues with modern games, but some older titles may need special registry keys",
                    self.info.title
                ),
            );
            return Ok(());
        }
        let raw = std::fs::read(&manifest_path).map_err(|_| SetupError::Read)?;
        let manifest = match json_parse(&String::from_utf8_lossy(&raw)) {
            Ok(manifest) => manifest,
            Err(failure) => {
                log(
                    ctx,
                    Level::Error,
                    &format!(
                        "SETUP: Failed to parse game manifest length: {}",
                        failure.utf16_len
                    ),
                );
                return Ok(());
            }
        };

        // This doesn't need to exist, scriptinterpreter.exe will handle it gracefully.
        let mut game_support_dir = self.join(&support, app);
        let install_language = install
            .language
            .as_deref()
            .map(|language| language.split('-').next().unwrap_or(language));
        let lang = language_name(install_language)?;
        let mut game_directory_path = install.install_path.clone();

        // Do a pass on dependencies.
        let mut dependencies: Vec<String> = Vec::new();
        let v1 = is_v1(&manifest);
        let found = if v1 {
            v1_redists(&manifest).ok_or(SetupError::Manifest)?
        } else {
            v2_dependencies(&manifest)
        };
        for dependency in found {
            if !dependencies.contains(&dependency) {
                dependencies.push(dependency);
            }
        }

        // When there is no scummvm in dependencies, proceed with windows paths.
        if off_windows && !dependencies.iter().any(|d| d.to_lowercase() == "scummvm") {
            game_support_dir = self.windows_path(&game_support_dir, settings).await?;
            if let Some(path) = &game_directory_path {
                game_directory_path = Some(self.windows_path(path, settings).await?);
            }
        }
        let directory = text_or_undefined(game_directory_path.as_deref()).to_string();
        let start_folder = install.install_path.clone();
        let install_language_code = install
            .language
            .as_deref()
            .filter(|l| !l.is_empty())
            .unwrap_or("en-US");

        send_redist_status(ctx, app, "GOG");
        if v1 {
            let gog_support_app = self.join(&support, app);
            if Path::new(&gog_support_app).exists() {
                let product = property(&manifest, "product");
                let commands = match product.and_then(|p| property(p, "support_commands")) {
                    Some(JsValue::Array(commands)) => commands.as_slice(),
                    _ => &[],
                };
                let wanted = install.language.as_deref().unwrap_or("English");
                for command in commands {
                    let Some(JsValue::Array(languages)) = property(command, "languages") else {
                        return Err(SetupError::Manifest);
                    };
                    let has = |word: &str| {
                        languages
                            .iter()
                            .any(|l| matches!(l, JsValue::String(s) if s == word))
                    };
                    if !(has(wanted) || has("Neutral")) {
                        continue;
                    }
                    let game_id = js_path_part(property(command, "gameID"))?;
                    let executable = str_of(command, "executable").ok_or(SetupError::Manifest)?;
                    let abs_path = self.join(&self.join(&gog_support_app, &game_id), executable);
                    let language = if lang.is_empty() {
                        install_language.unwrap_or("English")
                    } else {
                        lang.as_str()
                    }
                    .to_lowercase();
                    let timestamp = js_display(product.and_then(|p| property(p, "timestamp")));
                    let mut parts = vec![abs_path];
                    parts.extend([
                        "/VERYSILENT".to_string(),
                        format!("/DIR={directory}"),
                        format!("/Language={language}"),
                        format!("/LANG={language}"),
                        // The TS sets the product id to the language here (setup.ts 538); kept until a Windows check says which
                        // form a version 1 installer wants (todo 2026-12-12-gog-v1-setup-passes-the-language-as-productid).
                        format!("/ProductId={language}"),
                        "/galaxyclient".to_string(),
                        format!("/buildId={timestamp}"),
                        format!(
                            "/versionName={}",
                            text_or_undefined(install.version.as_deref())
                        ),
                        // YES THEY MADE A TYPO
                        "/nodesktopshorctut".to_string(),
                        "/nodesktopshortcut".to_string(),
                    ]);
                    self.run_setup_command(settings, parts, start_folder.clone(), elevated)
                        .await?;
                }
            }
        } else if property(&manifest, "scriptInterpreter").is_some_and(truthy) {
            // The manifest wants the script interpreter.
            let isi_path = self.join(&redist_dir, "__redist/ISI/scriptinterpreter.exe");
            if !Path::new(&isi_path).exists() {
                // The TS logged the path; a path is not logged here.
                log(
                    ctx,
                    Level::Error,
                    &format!(
                        "Script interpreter couldn't be found, to try again restart GameLib and {}",
                        if ctx.platform == Platform::Windows {
                            "reinstall the game"
                        } else {
                            "delete wine prefix of the game"
                        }
                    ),
                );
            } else {
                // Run scriptinterpreter for every installed product.
                for (product_id, _) in self.installed_products(&manifest)? {
                    let mut parts = vec![isi_path.clone()];
                    parts.extend([
                        "/VERYSILENT".to_string(),
                        format!("/DIR={directory}"),
                        format!("/Language={lang}"),
                        format!("/LANG={lang}"),
                        format!("/ProductId={product_id}"),
                        "/galaxyclient".to_string(),
                        format!(
                            "/buildId={}",
                            text_or_undefined(install.build_id.as_deref())
                        ),
                        format!(
                            "/versionName={}",
                            text_or_undefined(install.version.as_deref())
                        ),
                        format!("/lang-code={install_language_code}"),
                        format!("/supportDir={game_support_dir}"),
                        "/nodesktopshorctut".to_string(),
                        "/nodesktopshortcut".to_string(),
                    ]);
                    self.run_setup_command(settings, parts, start_folder.clone(), elevated)
                        .await?;
                }
            }
        } else {
            // Check for temp executables.
            let support_app = self.join(&support, app);
            for (product_id, product) in self.installed_products(&manifest)? {
                let temp = match str_of(product, "temp_executable") {
                    Some(temp) if !temp.is_empty() => temp,
                    _ => continue,
                };
                let abs_path = self.join(&self.join(&support_app, &product_id), temp);
                let language = lang.to_lowercase();
                let mut parts = vec![abs_path];
                parts.extend([
                    "/VERYSILENT".to_string(),
                    format!("/DIR={directory}"),
                    format!("/Language={language}"),
                    format!("/LANG={language}"),
                    format!("/lang-code={install_language_code}"),
                    format!("/ProductId={product_id}"),
                    "/galaxyclient".to_string(),
                    format!(
                        "/buildId={}",
                        text_or_undefined(install.build_id.as_deref())
                    ),
                    format!(
                        "/versionName={}",
                        text_or_undefined(install.version.as_deref())
                    ),
                    "/nodesktopshorctut".to_string(),
                    "/nodesktopshortcut".to_string(),
                ]);
                self.run_setup_command(settings, parts, start_folder.clone(), elevated)
                    .await?;
            }
        }

        // Install redistributables according to the redist manifest.
        let redist_manifest_path = self.join(&redist_dir, REDIST_MANIFEST_NAME);
        if Path::new(&redist_manifest_path).exists() && self.install_redist {
            let redist = match read_redist_manifest(Path::new(&redist_manifest_path)) {
                RedistManifestRead::Parsed(redist) => redist,
                RedistManifestRead::Unparseable { utf16_len } => {
                    log(
                        ctx,
                        Level::Error,
                        &format!("SETUP: Failed to parse redist manifest: length: {utf16_len}"),
                    );
                    return Ok(());
                }
                RedistManifestRead::Missing | RedistManifestRead::Unreadable => {
                    return Err(SetupError::Read)
                }
                RedistManifestRead::Malformed => return Err(SetupError::Manifest),
            };
            for dependency in &dependencies {
                let Some(found) = redist
                    .depots
                    .iter()
                    .find(|depot| depot.dependency_id.as_deref() == Some(dependency.as_str()))
                else {
                    log(
                        ctx,
                        Level::Warning,
                        &format!("SETUP: Was not able to find redist data for {dependency}"),
                    );
                    continue;
                };
                let Some(executable) = &found.executable else {
                    return Err(SetupError::Manifest);
                };
                if executable.path.is_empty() {
                    log(
                        ctx,
                        Level::Info,
                        &format!("SETUP: skipping redist {dependency}"),
                    );
                    continue;
                }
                let exe_path = self.join(&redist_dir, &executable.path);
                // Words by the npm lexer, never a shell string (T-92-78).
                let exe_arguments = if executable.arguments.is_empty() {
                    Vec::new()
                } else {
                    wrappers::split(&executable.arguments).map_err(|_| SetupError::Redist)?
                };
                let mut command_parts = vec![exe_path];
                command_parts.extend(exe_arguments);

                // HACKS zone: force hands-free setup for PHYSXLEGACY.
                if dependency == "PHYSXLEGACY" {
                    command_parts.insert(0, "/i".to_string());
                    command_parts.insert(0, "msiexec".to_string());
                    command_parts.push("/qb".to_string());
                }

                let readable = text_or_undefined(found.readable_name.as_deref());
                log(
                    ctx,
                    Level::Info,
                    &format!("SETUP: Installing redist {readable}"),
                );
                send_redist_status(ctx, app, readable);
                self.run_setup_command(settings, command_parts, Some(redist_dir.clone()), elevated)
                    .await?;
            }
        }

        log(ctx, Level::Info, "Setup: Finished");
        Ok(())
    }

    /// The `products` of a version 2 manifest that this install holds: the game itself and its installed DLC.
    /// `(productId, product)`. A manifest with no `products` array is the `TypeError` of the TS.
    fn installed_products<'m>(
        &self,
        manifest: &'m JsValue,
    ) -> Result<Vec<(String, &'m JsValue)>, SetupError> {
        let Some(JsValue::Array(products)) = property(manifest, "products") else {
            return Err(SetupError::Manifest);
        };
        let dlcs = self.info.install.installed_dlcs.as_deref().unwrap_or(&[]);
        Ok(products
            .iter()
            .filter_map(|product| {
                let id = str_of(product, "productId")?;
                (id == self.app_name || dlcs.iter().any(|dlc| dlc == id))
                    .then(|| (id.to_string(), product))
            })
            .collect())
    }
}

/// JS truthiness of a manifest value.
fn truthy(value: &JsValue) -> bool {
    crate::parse::output::is_truthy(value)
}

/// A manifest value that `path.join` takes as a segment: a string. Anything else is the `TypeError` of the TS.
fn js_path_part(value: Option<&JsValue>) -> Result<String, SetupError> {
    match value {
        Some(JsValue::String(text)) => Ok(text.clone()),
        _ => Err(SetupError::Manifest),
    }
}

/// `flushElevatedSetupSteps`: runs the queued elevated steps. The whole span waits on the user: the permission notice
/// and its lead, every UAC prompt with the elevated launch it starts, and every `Setup didn't finish` question. The
/// stall watchdog is paused for it by the awaiting-user frames. The notice goes out once, not again on Try again. A
/// shutdown during the lead (or a question) ends it without another prompt; the step it skipped counts as one failed
/// launch, so the install is not left looking finished. Answers how many launches failed.
pub async fn flush_elevated_setup_steps(
    ctx: &GogCtx,
    spawn: &dyn ElevatedSpawn,
    app_name: &str,
    title: &str,
    elevated: &[ElevatedStep],
) -> Result<usize, SetupError> {
    let _awaiting = AwaitingUser::begin(app_name);
    if announce_setup_elevation(ctx, title) && !wait_for_permission_notice(ctx).await {
        return Ok(1);
    }
    let run = run_elevated_steps_with_retry(ctx, spawn, elevated, || {
        ask_setup_elevation_retry(ctx, title)
    })
    .await
    .map_err(SetupError::Elevation)?;
    Ok(run.failed)
}

// ---------------------------------------------------------------------------------------------------------
// The withdrawal of a failed install
// ---------------------------------------------------------------------------------------------------------

/// `withdrawInstallAfterSetupFailure`: an install whose elevated setup launch failed is not an installed game: the
/// redistributables and the uninstaller never ran. Takes the installed record back out, marks `game_info` not
/// installed, pushes it to the library and answers the install as failed. The downloaded files stay on disk, as a
/// failed gogdl download leaves them, so Install again re-runs the setup. The in-memory installed map is the library
/// state's to refresh (92-18).
pub fn withdraw_install_after_setup_failure(
    ctx: &GogCtx,
    app_name: &str,
    game_info: &mut Value,
    failed_steps: usize,
) -> Value {
    if let Ok(installed) = store(ctx, GogStore::Installed) {
        let kept: Vec<Value> = match installed.get("installed").map(|stored| stored.to_value()) {
            Some(Value::Array(entries)) => entries
                .into_iter()
                .filter(|entry| entry.get("appName").and_then(Value::as_str) != Some(app_name))
                .collect(),
            _ => Vec::new(),
        };
        // A store that refuses the write is the caller's to see in the log: nothing else can be done here.
        if installed
            .set("installed", Json::from(Value::Array(kept)))
            .is_err()
        {
            log(ctx, Level::Error, "Could not save the installed games");
        }
    }
    game_info["is_installed"] = json!(false);
    game_info["install"] = json!({ "is_dlc": false });
    ctx.emitter()
        .emit("pushGameToLibrary", vec![game_info.clone()]);
    let title = game_info["title"].as_str().unwrap_or("undefined");
    log(
        ctx,
        Level::Warning,
        &format!(
            "GOG setup did not run for {title} failedLaunches={failed_steps} so it is not marked installed; its downloaded files were left in place"
        ),
    );
    json!({ "status": "error", "error": SETUP_NOT_RUN_ERROR })
}

// ---------------------------------------------------------------------------------------------------------
// The ops
// ---------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SetupArgs {
    app_name: String,
    #[serde(default)]
    game_info: Option<SetupGameInfo>,
    #[serde(default)]
    install_info: Option<SetupInstall>,
    #[serde(default)]
    install_redist: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct QueueElementArgs {
    game_info: Value,
    #[serde(default)]
    queued_app_names: Vec<String>,
}

/// Answers this slice's ops. A name no arm routes answers the fixed `<op>:unrouted`.
pub fn route<'a>(op: &'a str, args: &'a [Value], ctx: &'a GogCtx) -> RouteFuture<'a> {
    Box::pin(async move {
        match op {
            // `createRedistDMQueueElement` behind `pushRedistUpdateToQueue`'s test. Arguments `[{gameInfo,
            // queuedAppNames?}]`: the library's `gog-redist` entry and the app names already in the download queue.
            // Answers the queue element, or `null` when the redist update is already queued.
            "gog_redist_queue_element" => {
                let args = decode_one::<QueueElementArgs>(op, args)?;
                if is_queued(&args.queued_app_names) {
                    return Ok(Value::Null);
                }
                Ok(queue_element(ctx, &args.game_info))
            }
            // `setup`. Arguments `[{appName, gameInfo, installInfo?, installRedist?}, host]`. Answers
            // `{failedElevatedSteps}`; an error is the fixed `gog_setup:failed` (the category goes to the log).
            "gog_setup" => {
                let (args, host) = decode::<(SetupArgs, RunnerHost)>(op, args)?;
                // WR-05: the app name becomes a path segment (the manifest under `gog_store/installed`, the support folder, the
                // redist folder), so a name that is not plain (`..\..\x`, `a/b`, an absolute path, empty, `-x`) is refused
                // before any of them is built or read, as every other op that turns an app name into a path does. The op is
                // CLI-only today; 92.1 may give it a channel, and the check must already hold when it does.
                if !crate::library::reads::is_plain_app_name(&args.app_name) {
                    return Err(format!("{op}:bad-args"));
                }
                let steps = GamelibSetupSteps::new(ctx.clone(), &host);
                let spawn = SpawnAsyncElevation::new(ctx.launch.clone());
                let request = SetupRequest {
                    app_name: args.app_name,
                    game_info: args.game_info,
                    install_info: args.install_info,
                    install_redist: args.install_redist.unwrap_or(true),
                    windows_paths: ctx.platform == Platform::Windows,
                };
                match setup(ctx, &steps, &spawn, request).await {
                    Ok(outcome) => {
                        Ok(json!({ "failedElevatedSteps": outcome.failed_elevated_steps }))
                    }
                    Err(error) => {
                        log(
                            ctx,
                            Level::Warning,
                            &format!("GOG setup failed: {}", error.category()),
                        );
                        Err(format!("{op}:failed"))
                    }
                }
            }
            _ => Err(format!("{op}:unrouted")),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progress_sink::observed::recorder;

    #[test]
    fn a_wait_on_the_user_reaches_the_observer() {
        let recorder = recorder();
        let app = "observer-gog-awaiting";

        let guard = AwaitingUser::begin(app);
        assert_eq!(recorder.awaiting_of(app), [true]);
        drop(guard);
        assert_eq!(recorder.awaiting_of(app), [true, false]);
    }
}
