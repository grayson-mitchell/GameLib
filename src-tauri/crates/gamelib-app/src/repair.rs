//! Verify (the `repair` channel, 98.3-08): what `dispatch.repair` and each router's `repair` did, over ports.
//!
//! An offline app does nothing and answers so. Otherwise the tile is told `repairing` with a zero progress (so it does
//! not read the last operation's 100%), the store's own verify runs, and the tile is told `done` whatever happened. How
//! it ended is answered as a [`RepairReport`]. A failure found with the connection down is answered as offline
//! ([`RepairPorts::looks_offline`]).
//!
//! **One rule for every result.** The renderer shows each one in the app. While no GameLib window is in front
//! ([`RepairPorts::in_front`]) it is said in a notification too, in the same words. A run the user stopped is said
//! nowhere. Pinned to `tests/fixtures/golden/repair/`, recorded from the real TypeScript.
//!
//! **A store answer is not evidence.** `legendary`, `gogdl` and `nile` exit 0 after several refusals and failures. For
//! the first two "verified", "repaired" and "finished" come only from a line of the helper's own output that says the
//! check ran to its end. Each line is matched from its start, at the helper's own marker, so a game title on another
//! line decides nothing. `nile` prints its end after a run that lost files too, so an Amazon success comes only from
//! GameLib's own comparison of the files with the manifest (the answer's `check`, [`FileCheck`]), and nile's lines only
//! name the reason of a failure. Anything not understood is [`VerifyOutcome::Unconfirmed`], never success. Steam's
//! answer is GameLib's own and is read as it stands. The lines an install or update reads too are in
//! [`gamelib_core::helper_output`]; those only Verify reads are here.
//!
//! Where this departs from the TypeScript, `golden/repair/deltas.json` names it: a store answer that carries an error is
//! a failure, not a finished repair; a store answer with no evidence is not a finished repair either; a notification
//! that could not be shown does not strand the tile (a port's [`RepairPorts::notify`] cannot fail); the notification
//! uses the in-app words; and an offline or handed-to-Steam ending is announced as well.
//!
//! The Steam arm: the bridge's own verify for a title installed in its bridge bottle, else Mac Steam's validate for a
//! title with a native manifest, else a refusal. Both are asked only for a numeric app id. Mac Steam refuses a game it has
//! not loaded yet (GameLib installed it while Steam ran), so that is asked first ([`RepairPorts::steam_wait`]) and the
//! answer says what the user has to do before a Verify can work.

use gamelib_core::helper_output::{
    gogdl, legendary, nile, FileCheck, FILE_CHECK_FIELD, NEEDED_BYTES_FIELD,
};
use serde::Serialize;
use serde_json::{json, Value};

use crate::uninstall::{Runner, StatusUpdate};

const REPAIRING: &str = "repairing";
const DONE: &str = "done";

/// A translation key and the English text it stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Text {
    pub key: &'static str,
    pub default: &'static str,
}

/// The verify did not finish.
pub const FAILED: Text = Text {
    key: "gamelib:gamepage.installTab.failure.verify",
    default: "Verify failed. Details are in the log.",
};

/// Another task holds the game or its store.
pub const BUSY: Text = Text {
    key: "gamelib:gamepage.installTab.verifyResult.busy",
    default: "Another task for this game or store is still running. Try Verify again when it has finished.",
};

/// Steam verifies the files itself.
pub const HANDED_TO_STEAM: Text = Text {
    key: "gamelib:gamepage.installTab.verifyResult.steam",
    default: "Steam is checking the files. Its Downloads page shows the progress.",
};

/// The computer is offline, so the verify did not finish.
pub const OFFLINE: Text = Text {
    key: "gamelib:gamepage.installTab.verifyResult.offline",
    default: "You're offline. Verify needs an internet connection.",
};

/// The store stopped because the disk has too little free space; `{{size}}` is what it asks for.
pub const NO_SPACE_SIZE: Text = Text {
    key: "gamelib:gamepage.installTab.verifyResult.noSpaceSize",
    default: "There isn't enough free disk space to verify this game. The store needs {{size}} free, the size of the whole game.",
};

/// The same, where that size is not known.
pub const NO_SPACE: Text = Text {
    key: "gamelib:gamepage.installTab.verifyResult.noSpace",
    default: "There isn't enough free disk space to verify this game. The store needs room for the whole game.",
};

/// The verify put damaged files right.
pub const REPAIRED: Text = Text {
    key: "gamelib:steam.verify.repaired",
    default: "Repaired damaged files",
};

/// The verify put damaged files right, and the store counted them.
pub const REPAIRED_COUNT: Text = Text {
    key: "gamelib:gamepage.installTab.verifyResult.repairedCount",
    default: "Repaired {{count}} damaged files",
};

/// The verify found nothing to repair.
pub const CLEAN: Text = Text {
    key: "gamelib:steam.verify.clean",
    default: "All files verified",
};

/// A verify that does not say whether it repaired anything.
pub const FINISHED: Text = Text {
    key: "notify.finished.reparing",
    default: "Finished Repairing",
};

/// A store's verify that ended without saying how it went.
pub const UNCONFIRMED: Text = Text {
    key: "gamelib:gamepage.installTab.verifyResult.unconfirmed",
    default: "The store's check ended without saying how it went. Verify again to be sure, or see the log.",
};

/// A Steam bridge verify that skipped a depot, whatever it repaired.
pub const PARTLY_CHECKED: Text = Text {
    key: "gamelib:gamepage.installTab.verifyResult.partlyChecked",
    default:
        "Only part of this game could be checked. Everything that could be checked is fine now.",
};

/// GameLib installed the game while Steam ran, and Steam has not loaded it yet.
pub const NEEDS_STEAM_RESTART: Text = Text {
    key: "gamelib:gamepage.installTab.verifyResult.steamRestart",
    default: "Steam hasn't picked up this game yet. Choose Restart Steam now on the game's page, then verify again.",
};

/// The same, with Steam at its sign-in screen.
pub const NEEDS_STEAM_SIGN_IN: Text = Text {
    key: "gamelib:gamepage.installTab.verifyResult.steamSignIn",
    default: "Steam is signed out. Sign in to Steam, then verify again.",
};

/// The log line of a run that ran to its end.
const FINISHED_LINE: &str = "Finished repairing";

/// The log line of a run that partly checked the game.
const PARTLY_CHECKED_LINE: &str = "Verify could check only part of the game";

/// The log line of such a run.
const UNCONFIRMED_LINE: &str = "Repair ended without saying how it went";

/// The fixed word a store's port error ends in when another task holds the game.
const ALREADY_RUNNING: &str = ":already-running";

/// How one Verify ended: the words of the renderer's `VerifyResult`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum VerifyOutcome {
    Clean,
    Repaired,
    Finished,
    Unconfirmed,
    /// A part of the game could not be checked.
    PartlyChecked,
    Failed,
    /// The store asks for more free disk space than there is.
    NotEnoughSpace,
    Busy,
    HandedOffToSteam,
    /// Steam has not loaded the install yet: it has to be restarted first.
    NeedsSteamRestart,
    /// Steam has not loaded the install yet, and is signed out.
    NeedsSteamSignIn,
    Stopped,
    Offline,
}

/// What the running Steam needs before it can verify a game GameLib installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteamWait {
    Restart,
    SignIn,
}

/// What a Verify answers the renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairReport {
    pub outcome: VerifyOutcome,
    /// The damaged files put right, with [`VerifyOutcome::Repaired`] where the store counts them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<u64>,
    /// The free space the store asks for, with [`VerifyOutcome::NotEnoughSpace`] where it is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needed_bytes: Option<u64>,
}

impl RepairReport {
    /// What its text is filled with.
    fn fill(&self) -> Fill {
        match (self.files, self.needed_bytes) {
            (Some(files), _) => Fill::Count(files),
            (None, Some(bytes)) => Fill::Size(bytes),
            (None, None) => Fill::Nothing,
        }
    }
}

/// What a notification's text is filled with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    Nothing,
    /// The `count` of a counted text.
    Count(u64),
    /// `{{size}}`, in bytes.
    Size(u64),
}

/// One Verify press.
#[derive(Debug, Clone)]
pub struct RepairRequest {
    pub app_name: String,
    pub runner: Runner,
}

/// The zero progress.
#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub percent: u8,
    pub bytes: &'static str,
    pub eta: &'static str,
}

/// A `progressUpdate` payload.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressUpdate {
    pub app_name: String,
    pub runner: &'static str,
    pub status: &'static str,
    pub progress: Progress,
}

/// How loud a log line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepairLevel {
    Info,
    Warning,
    Error,
}

/// Whose line it is: the app's, or the store's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineSource {
    App,
    Store,
}

/// One log line. Fixed words, the app name, and the text a failed verify answered.
#[derive(Debug, Clone)]
pub struct RepairLine {
    pub level: RepairLevel,
    pub source: LineSource,
    pub message: String,
}

/// What a repair reaches. Every method may block; the caller runs [`repair`] on a plain thread.
pub trait RepairPorts {
    fn is_online(&self) -> bool;
    /// One fresh, bounded look at the connection: whether the computer is offline right now. [`repair`] takes it at most
    /// once, and only after a failure. An implementation answers false when it cannot tell.
    fn looks_offline(&self) -> bool;
    fn send_status(&self, update: &StatusUpdate);
    fn send_progress(&self, update: &ProgressUpdate);
    /// Whether a GameLib window is in front of the user. An implementation answers false when it cannot tell, so that a
    /// result is said twice rather than missed.
    fn in_front(&self) -> bool;
    /// The game's title, for the notification.
    fn title(&self) -> String;
    /// Shows an OS notification. It cannot fail: an implementation that could not show one
    /// says so itself.
    fn notify(&self, title: &str, body: &Text, fill: Fill);
    fn log(&self, line: &RepairLine);
    /// The GOG, Epic or Amazon crate's own `repair`: its answer, or the text of a call that did not answer one.
    fn store_repair(&self) -> Result<Value, String>;
    /// Whether the title's bridge bottle holds its install.
    fn bridge_install(&self) -> bool;
    /// The bridge verify (`orchestrate::run_verify`).
    fn bridge_verify(&self) -> Result<Value, String>;
    /// Whether Mac Steam's library has a readable manifest for the title.
    fn acf_listed(&self) -> bool;
    /// What Steam needs before it can verify the title; `None` when it can be asked. Asked only right before
    /// [`steam_validate`](Self::steam_validate).
    fn steam_wait(&self) -> Option<SteamWait>;
    /// `steaminstall_validate`: Mac Steam verifies the title.
    fn steam_validate(&self) -> Result<Value, String>;
}

/// How a store's verify ended.
enum Ended {
    Clean,
    Repaired(Option<u64>),
    /// It ran to its end and does not say whether it repaired anything.
    Finished,
    Unconfirmed,
    PartlyChecked,
    HandedToSteam,
    /// Steam was not asked.
    Waiting(SteamWait),
    Stopped,
    /// Another task holds the game or the store. The text is logged.
    Busy(String),
    /// The store asks for more free disk space than there is: the text to log, and the bytes it needs.
    NoSpace(String, Option<u64>),
    /// `Some` text is logged; `None` when the store's own line already said it.
    Failed(Option<String>),
}

/// Why a verify has no answer.
enum Unanswered {
    Waiting(SteamWait),
    Error(String),
}

impl From<String> for Unanswered {
    fn from(error: String) -> Self {
        Self::Error(error)
    }
}

/// What a store helper's own output says about its check.
enum Said {
    Clean,
    Repaired(Option<u64>),
    Finished,
    Unconfirmed,
    /// The reason, in GameLib's words: nothing of the helper's output is quoted.
    Failed(&'static str),
    /// The same, where the reason is too little free disk space.
    NoSpace(&'static str),
    Busy(&'static str),
}

fn line<P: RepairPorts>(ports: &P, level: RepairLevel, source: LineSource, message: String) {
    ports.log(&RepairLine {
        level,
        source,
        message,
    });
}

/// The lines of one of a helper's streams. A carriage return ends a line too: the helpers redraw their progress with it.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split(['\n', '\r'])
}

/// Whether a line starts with `head`.
fn has_line(text: &str, head: &str) -> bool {
    lines(text).any(|line| line.starts_with(head))
}

/// Whether one line starts with `head` and ends with `tail`.
fn has_line_around(text: &str, head: &str, tail: &str) -> bool {
    lines(text).any(|line| line.starts_with(head) && line.trim_end().ends_with(tail))
}

/// Whether a line starts with `marker` and holds `words` after it.
fn marked_line_holds(text: &str, marker: &str, words: &str) -> bool {
    lines(text).any(|line| {
        line.strip_prefix(marker)
            .is_some_and(|rest| rest.contains(words))
    })
}

/// The number `text` starts with, and what follows it.
fn leading_number(text: &str) -> Option<(u64, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    Some((text[..end].parse().ok()?, &text[end..]))
}

/// The count of `, {n} file(s) corrupted, {m} file(s) are missing.`
fn epic_damaged(tail: &str) -> Option<u64> {
    let (corrupted, rest) = leading_number(tail.strip_prefix(", ")?)?;
    let (missing, rest) = leading_number(rest.strip_prefix(" file(s) corrupted, ")?)?;
    if !rest.starts_with(" file(s) are missing") {
        return None;
    }
    corrupted.checked_add(missing)
}

/// `legendary repair` (0.21.0). The first rule that holds decides.
fn read_epic(stderr: &str) -> Said {
    if has_line(stderr, legendary::LOCK_HELD) {
        return Said::Busy("another task holds the store's lock");
    }
    if has_line(stderr, legendary::THIRD_PARTY_STORE) {
        return Said::Failed("the game has to be installed through a third-party store");
    }
    if has_line_around(stderr, "[cli] ERROR: Game \"", "is not installed!") {
        return Said::Failed("the store does not hold it as installed");
    }
    if has_line(stderr, legendary::MANIFEST_MISSING) {
        return Said::Failed("its install manifest is missing");
    }
    if has_line(stderr, legendary::INSTALL_FAILED) {
        return Said::Failed("downloading the damaged files failed");
    }
    if has_line_around(
        stderr,
        legendary::WRITE_FAILED_HEAD,
        legendary::WRITE_FAILED_TAIL,
    ) {
        return Said::Failed("a file could not be written");
    }
    // Damage ranks above the clean line, wherever the two stand.
    let mut rest = lines(stderr);
    if let Some(tail) = rest.find_map(|line| line.strip_prefix("[cli] ERROR: Verification failed"))
    {
        // Repaired only once the download of the damaged files says it ended.
        return if rest.any(|line| line.starts_with(legendary::DOWNLOADED)) {
            Said::Repaired(epic_damaged(tail))
        } else {
            Said::Unconfirmed
        };
    }
    if has_line(stderr, "[cli] INFO: Verification finished successfully.") {
        return Said::Clean;
    }
    Said::Unconfirmed
}

/// `gogdl repair` (v1.4.1), or GameLib's own refusal to run it. The first rule that holds decides.
fn read_gog(stderr: &str, stdout: &str) -> Said {
    if has_line(stderr, "Unable to repair game, ") {
        return Said::Failed("it is not installed, or there are no sign-in credentials");
    }
    // gogdl then checks an empty list and reports that all files look good.
    if has_line(stderr, gogdl::NO_GAME_DATA) {
        return Said::Failed("the game data could not be fetched");
    }
    if has_line(stderr, gogdl::WRITER_FAILED) {
        return Said::Failed("a file could not be written");
    }
    if has_line(stdout, "Total files 0")
        || has_line(stderr, gogdl::V1_NOTHING_TO_DO)
        || has_line(stderr, gogdl::V2_NOTHING_TO_DO)
    {
        return Said::Unconfirmed;
    }
    let after = |markers: &'static [&'static str], words: &'static str| {
        lines(stderr).find_map(move |line| {
            markers
                .iter()
                .find_map(|marker| line.strip_prefix(marker))
                .and_then(|rest| rest.strip_prefix(words))
        })
    };
    if after(&["[V1] ", "[V2] ", "[LINUX] "], "INFO: All files look good").is_some() {
        return Said::Clean;
    }
    if let Some((files, rest)) = after(&["[V1] ", "[V2] "], "INFO: Found ").and_then(leading_number)
    {
        if rest.starts_with(" broken files") {
            return Said::Repaired(Some(files));
        }
    }
    // A Linux build repairs and gives no count.
    if has_line(stderr, "[LINUX] INFO: Verifying files") {
        return Said::Finished;
    }
    Said::Unconfirmed
}

/// The failure nile's own output names, `None` when it names none.
fn amazon_failure(stderr: &str, stdout: &str) -> Option<Said> {
    if marked_line_holds(stderr, nile::CLI_ERROR, nile::NOT_FOUND) {
        Some(Said::Failed("the store did not find the game"))
    } else if marked_line_holds(stderr, nile::DOWNLOAD_ERROR, nile::NO_MANIFEST) {
        Some(Said::Failed("its install manifest could not be loaded"))
    } else if marked_line_holds(stderr, nile::DOWNLOAD_ERROR, nile::NOT_ENOUGH_SPACE) {
        Some(Said::NoSpace("there is not enough free disk space"))
    } else if has_line(stdout, nile::CHECKSUM_ERROR) {
        Some(Said::Failed("a replaced file is still damaged"))
    } else {
        None
    }
}

/// `nile verify` (v1.2.0). It never says whether it repaired anything, so GameLib's own count of the damaged files
/// around the run decides. Without one, nothing nile prints proves a success: it says `Download complete` after a run
/// that lost files too.
fn read_amazon(stderr: &str, stdout: &str, check: Option<FileCheck>) -> Said {
    let failure = amazon_failure(stderr, stdout);
    match check {
        Some(FileCheck {
            left: 0,
            damaged: 0,
        }) => Said::Clean,
        Some(FileCheck { left: 0, damaged }) => Said::Repaired(Some(damaged)),
        Some(_) => failure.unwrap_or(Said::Failed("some files are still missing or damaged")),
        None => failure.unwrap_or(Said::Unconfirmed),
    }
}

/// A store's answer. A stop and a hand-off finished nothing; an answer with an error failed.
fn ended(request: &RepairRequest, answer: &Value) -> Ended {
    if answer["handedOffToSteam"] == true {
        return Ended::HandedToSteam;
    }
    if answer["abort"] == true {
        return Ended::Stopped;
    }
    if error_of(answer).is_some() {
        return Ended::Failed(None);
    }
    let stderr = answer["stderr"].as_str().unwrap_or_default();
    let stdout = answer["stdout"].as_str().unwrap_or_default();
    let (store, said) = match request.runner {
        Runner::Steam => {
            // A skipped depot wins: the run did not check the whole game.
            if answer["partial"] == true {
                return Ended::PartlyChecked;
            }
            return match answer["repaired"].as_bool() {
                Some(true) => Ended::Repaired(None),
                Some(false) => Ended::Clean,
                None => Ended::Finished,
            };
        }
        // Sideload checks nothing.
        Runner::Sideload => return Ended::Unconfirmed,
        Runner::Legendary => ("Epic Games", read_epic(stderr)),
        Runner::Gog => ("GOG", read_gog(stderr, stdout)),
        Runner::Nile => {
            let check = FileCheck::from_value(&answer[FILE_CHECK_FIELD]);
            ("Amazon Games", read_amazon(stderr, stdout, check))
        }
    };
    let app_name = &request.app_name;
    let refusal = |reason: &str| format!("{store} did not verify {app_name}: {reason}");
    match said {
        Said::Clean => Ended::Clean,
        Said::Repaired(files) => Ended::Repaired(files),
        Said::Finished => Ended::Finished,
        Said::Unconfirmed => Ended::Unconfirmed,
        Said::Failed(reason) => Ended::Failed(Some(refusal(reason))),
        Said::NoSpace(reason) => {
            Ended::NoSpace(refusal(reason), answer[NEEDED_BYTES_FIELD].as_u64())
        }
        Said::Busy(reason) => Ended::Busy(refusal(reason)),
    }
}

/// A call that answered nothing.
fn not_answered(runner: Runner, why: Unanswered) -> Ended {
    let error = match why {
        Unanswered::Waiting(wait) => return Ended::Waiting(wait),
        Unanswered::Error(error) => error,
    };
    if matches!(runner, Runner::Gog | Runner::Nile) && error.ends_with(ALREADY_RUNNING) {
        Ended::Busy(error)
    } else {
        Ended::Failed(Some(error))
    }
}

fn error_of(answer: &Value) -> Option<&str> {
    answer["error"].as_str().filter(|error| !error.is_empty())
}

/// The Steam arm's route.
fn steam<P: RepairPorts>(app_id: &str, ports: &P) -> Result<Value, Unanswered> {
    // T-98.3-19: no bottle or manifest path is built from anything but digits.
    let numeric = !app_id.is_empty() && app_id.bytes().all(|b| b.is_ascii_digit());
    if numeric && ports.bridge_install() {
        Ok(ports.bridge_verify()?)
    } else if numeric && ports.acf_listed() {
        match ports.steam_wait() {
            Some(wait) => Err(Unanswered::Waiting(wait)),
            None => Ok(ports.steam_validate()?),
        }
    } else {
        Err(Unanswered::Error(format!(
            "Steam verifies this game inside its bottle (appId {app_id})"
        )))
    }
}

/// The store's verify, with the store's own log lines.
fn verify<P: RepairPorts>(request: &RepairRequest, ports: &P) -> Result<Value, Unanswered> {
    let app_name = &request.app_name;
    match request.runner {
        Runner::Steam => steam(app_name, ports),
        Runner::Sideload => {
            line(
                ports,
                RepairLevel::Warning,
                LineSource::Store,
                format!(
                    "repair not implemented on Sideload Game Manager. called for ID = {app_name}"
                ),
            );
            Ok(json!({ "stderr": "", "stdout": "" }))
        }
        Runner::Gog | Runner::Legendary => {
            let answer = ports.store_repair()?;
            if let Some(error) = error_of(&answer) {
                line(
                    ports,
                    RepairLevel::Error,
                    LineSource::Store,
                    format!("Failed to repair {app_name}: {error}"),
                );
            }
            Ok(answer)
        }
        // The Amazon crate logs its own failed run.
        Runner::Nile => Ok(ports.store_repair()?),
    }
}

/// The text `report` is announced with; `None` for a stop.
fn text_of(report: &RepairReport) -> Option<Text> {
    Some(match report.outcome {
        VerifyOutcome::Clean => CLEAN,
        VerifyOutcome::Repaired if report.files.is_some() => REPAIRED_COUNT,
        VerifyOutcome::Repaired => REPAIRED,
        VerifyOutcome::Finished => FINISHED,
        VerifyOutcome::Unconfirmed => UNCONFIRMED,
        VerifyOutcome::PartlyChecked => PARTLY_CHECKED,
        VerifyOutcome::Failed => FAILED,
        VerifyOutcome::NotEnoughSpace if report.needed_bytes.is_some() => NO_SPACE_SIZE,
        VerifyOutcome::NotEnoughSpace => NO_SPACE,
        VerifyOutcome::Busy => BUSY,
        VerifyOutcome::HandedOffToSteam => HANDED_TO_STEAM,
        VerifyOutcome::NeedsSteamRestart => NEEDS_STEAM_RESTART,
        VerifyOutcome::NeedsSteamSignIn => NEEDS_STEAM_SIGN_IN,
        VerifyOutcome::Offline => OFFLINE,
        VerifyOutcome::Stopped => return None,
    })
}

/// Says `report` in a notification while no GameLib window is in front. In front or not, the renderer shows every result
/// itself, and a stop is said nowhere.
fn announce<P: RepairPorts>(ports: &P, title: &str, report: &RepairReport) {
    let Some(text) = text_of(report) else {
        return;
    };
    if !ports.in_front() {
        ports.notify(title, &text, report.fill());
    }
}

/// One Verify press, start to end.
pub fn repair<P: RepairPorts>(request: &RepairRequest, ports: &P) -> RepairReport {
    let app_name = &request.app_name;
    let runner = request.runner.as_str();
    if !ports.is_online() {
        let report = RepairReport {
            outcome: VerifyOutcome::Offline,
            files: None,
            needed_bytes: None,
        };
        announce(ports, &ports.title(), &report);
        line(
            ports,
            RepairLevel::Warning,
            LineSource::App,
            format!("App offline, skipping repair for game '{app_name}'."),
        );
        return report;
    }

    ports.send_status(&StatusUpdate {
        app_name: app_name.clone(),
        runner,
        status: REPAIRING,
    });
    ports.send_progress(&ProgressUpdate {
        app_name: app_name.clone(),
        runner,
        status: REPAIRING,
        progress: Progress {
            percent: 0,
            bytes: "0.00MB",
            eta: "",
        },
    });

    let title = ports.title();
    let how = match verify(request, ports) {
        Ok(answer) => ended(request, &answer),
        Err(why) => not_answered(request.runner, why),
    };
    let mut files = None;
    let mut needed_bytes = None;
    // The ending's log lines, written once the result has been announced.
    let mut said = Vec::new();
    let mut app = |level, message: &str| said.push((level, message.to_string()));
    let outcome = match how {
        Ended::HandedToSteam => {
            app(RepairLevel::Info, "Verify handed to Steam");
            VerifyOutcome::HandedOffToSteam
        }
        Ended::Waiting(wait) => {
            let (why, outcome) = match wait {
                SteamWait::Restart => (
                    "Verify not started: Steam has not loaded this install yet and has to be restarted",
                    VerifyOutcome::NeedsSteamRestart,
                ),
                SteamWait::SignIn => (
                    "Verify not started: Steam has not loaded this install yet and is signed out",
                    VerifyOutcome::NeedsSteamSignIn,
                ),
            };
            app(RepairLevel::Warning, why);
            outcome
        }
        Ended::Stopped => {
            app(RepairLevel::Info, "Verify stopped");
            VerifyOutcome::Stopped
        }
        Ended::Clean => {
            app(RepairLevel::Info, FINISHED_LINE);
            VerifyOutcome::Clean
        }
        Ended::Repaired(count) => {
            app(RepairLevel::Info, FINISHED_LINE);
            files = count;
            VerifyOutcome::Repaired
        }
        Ended::Finished => {
            app(RepairLevel::Info, FINISHED_LINE);
            VerifyOutcome::Finished
        }
        Ended::Unconfirmed => {
            app(RepairLevel::Warning, UNCONFIRMED_LINE);
            VerifyOutcome::Unconfirmed
        }
        Ended::PartlyChecked => {
            app(RepairLevel::Warning, PARTLY_CHECKED_LINE);
            VerifyOutcome::PartlyChecked
        }
        Ended::Busy(error) => {
            app(RepairLevel::Error, &error);
            VerifyOutcome::Busy
        }
        Ended::NoSpace(error, needed) => {
            app(RepairLevel::Error, &error);
            needed_bytes = needed;
            VerifyOutcome::NotEnoughSpace
        }
        Ended::Failed(error) => {
            // A connection that dropped just before is no fault of the verify's.
            let down = ports.looks_offline();
            if let Some(error) = error {
                app(RepairLevel::Error, &error);
            }
            if down {
                app(
                    RepairLevel::Warning,
                    &format!(
                        "The connection is down, so Verify could not finish for game '{app_name}'"
                    ),
                );
                VerifyOutcome::Offline
            } else {
                VerifyOutcome::Failed
            }
        }
    };
    let report = RepairReport {
        outcome,
        files,
        needed_bytes,
    };
    announce(ports, &title, &report);
    for (level, message) in said {
        line(ports, level, LineSource::App, message);
    }

    ports.send_status(&StatusUpdate {
        app_name: app_name.clone(),
        runner,
        status: DONE,
    });
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const APP: &str = "4207";

    const EPIC_CLEAN: &str = include_str!(
        "../../gamelib-legendary/tests/fixtures/transcripts/repair-capture-title/chunks.json"
    );
    const GOG_BROKEN: &str = include_str!(
        "../../gamelib-gog/tests/fixtures/transcripts/repair-capture-title/chunks.json"
    );

    const ALL_DONE: &str = "[DLManager] INFO: All done! Download manager quitting...";
    const DAMAGED: &str =
        "[cli] ERROR: Verification failed, 2 file(s) corrupted, 1 file(s) are missing.";
    const EPIC_OK: &str = "[cli] INFO: Verification finished successfully.";

    /// Online, with the store's answer scripted. A Steam game is installed in its bridge bottle, or in the Steam
    /// library when `native`.
    struct Fake {
        online: bool,
        /// What the look at the connection after a failure finds.
        down: bool,
        looks: RefCell<u32>,
        /// Whether a GameLib window is in front.
        front: bool,
        fills: RefCell<Vec<Fill>>,
        native: bool,
        wait: Option<SteamWait>,
        validated: RefCell<u32>,
        answer: Result<Value, String>,
        notices: RefCell<Vec<Text>>,
        lines: RefCell<Vec<RepairLine>>,
        statuses: RefCell<Vec<&'static str>>,
    }

    impl Fake {
        fn answering(answer: Result<Value, String>) -> Self {
            Self {
                online: true,
                down: false,
                looks: RefCell::default(),
                front: false,
                fills: RefCell::default(),
                native: false,
                wait: None,
                validated: RefCell::default(),
                answer,
                notices: RefCell::default(),
                lines: RefCell::default(),
                statuses: RefCell::default(),
            }
        }
    }

    impl RepairPorts for Fake {
        fn is_online(&self) -> bool {
            self.online
        }
        fn looks_offline(&self) -> bool {
            *self.looks.borrow_mut() += 1;
            self.down
        }
        fn send_status(&self, update: &StatusUpdate) {
            self.statuses.borrow_mut().push(update.status);
        }
        fn send_progress(&self, _update: &ProgressUpdate) {}
        fn in_front(&self) -> bool {
            self.front
        }
        fn title(&self) -> String {
            "Fixture".to_string()
        }
        fn notify(&self, _title: &str, body: &Text, fill: Fill) {
            self.notices.borrow_mut().push(*body);
            self.fills.borrow_mut().push(fill);
        }
        fn log(&self, line: &RepairLine) {
            self.lines.borrow_mut().push(line.clone());
        }
        fn store_repair(&self) -> Result<Value, String> {
            self.answer.clone()
        }
        fn bridge_install(&self) -> bool {
            !self.native
        }
        fn bridge_verify(&self) -> Result<Value, String> {
            self.answer.clone()
        }
        fn acf_listed(&self) -> bool {
            self.native
        }
        fn steam_wait(&self) -> Option<SteamWait> {
            self.wait
        }
        fn steam_validate(&self) -> Result<Value, String> {
            *self.validated.borrow_mut() += 1;
            self.answer.clone()
        }
    }

    fn run(runner: Runner, fake: &Fake) -> RepairReport {
        repair(
            &RepairRequest {
                app_name: APP.to_string(),
                runner,
            },
            fake,
        )
    }

    /// One run whose store helper printed `stderr` and `stdout` and exited 0.
    fn printed(runner: Runner, stderr: &str, stdout: &str) -> (RepairReport, Fake) {
        let fake = Fake::answering(Ok(json!({ "stderr": stderr, "stdout": stdout })));
        let report = run(runner, &fake);
        (report, fake)
    }

    fn of(outcome: VerifyOutcome) -> RepairReport {
        RepairReport {
            outcome,
            files: None,
            needed_bytes: None,
        }
    }

    fn repaired(files: u64) -> RepairReport {
        RepairReport {
            outcome: VerifyOutcome::Repaired,
            files: Some(files),
            needed_bytes: None,
        }
    }

    fn no_space(needed_bytes: Option<u64>) -> RepairReport {
        RepairReport {
            outcome: VerifyOutcome::NotEnoughSpace,
            files: None,
            needed_bytes,
        }
    }

    /// The text of one pipe of a recorded run.
    fn pipe(transcript: &str, name: &str) -> String {
        let chunks: Value = serde_json::from_str(transcript).unwrap();
        chunks
            .as_array()
            .unwrap()
            .iter()
            .filter(|chunk| chunk["pipe"] == name)
            .map(|chunk| chunk["text"].as_str().unwrap())
            .collect()
    }

    fn lines_of(lines: &[&str]) -> String {
        lines.join("\n")
    }

    fn errors(fake: &Fake) -> Vec<String> {
        fake.lines
            .borrow()
            .iter()
            .filter(|line| line.level == RepairLevel::Error)
            .map(|line| line.message.clone())
            .collect()
    }

    #[test]
    fn repair_epic_recorded_clean_run_is_clean() {
        let (report, fake) = printed(
            Runner::Legendary,
            &pipe(EPIC_CLEAN, "stderr"),
            &pipe(EPIC_CLEAN, "stdout"),
        );
        assert_eq!(report, of(VerifyOutcome::Clean));
        assert_eq!(*fake.notices.borrow(), [CLEAN]);
        assert_eq!(*fake.statuses.borrow(), [REPAIRING, DONE]);
    }

    #[test]
    fn repair_epic_damaged_files_are_counted_only_once_the_download_ended() {
        let stderr = lines_of(&[DAMAGED, "[cli] INFO: Preparing download", ALL_DONE]);
        let (report, fake) = printed(Runner::Legendary, &stderr, "");
        assert_eq!(report, repaired(3));
        assert_eq!(*fake.notices.borrow(), [REPAIRED_COUNT]);
        assert_eq!(*fake.fills.borrow(), [Fill::Count(3)]);

        let crlf = stderr.replace('\n', "\r\n");
        assert_eq!(printed(Runner::Legendary, &crlf, "").0, repaired(3));

        let cut = lines_of(&[DAMAGED, "[cli] INFO: Preparing download"]);
        assert_eq!(
            printed(Runner::Legendary, &cut, "").0,
            of(VerifyOutcome::Unconfirmed)
        );
    }

    #[test]
    fn repair_epic_damage_ranks_above_a_clean_line() {
        let both = lines_of(&[DAMAGED, ALL_DONE, EPIC_OK]);
        assert_eq!(printed(Runner::Legendary, &both, "").0, repaired(3));
        let no_end = lines_of(&[DAMAGED, EPIC_OK]);
        assert_eq!(
            printed(Runner::Legendary, &no_end, "").0,
            of(VerifyOutcome::Unconfirmed)
        );
    }

    #[test]
    fn repair_epic_a_left_over_repair_file_confirms_nothing() {
        for end in [
            ALL_DONE,
            "[cli] INFO: Download size is 0, the game is either already up to date or has not changed. Exiting...",
        ] {
            let stderr = lines_of(&["[cli] INFO: Using existing repair file", end]);
            assert_eq!(
                printed(Runner::Legendary, &stderr, "").0,
                of(VerifyOutcome::Unconfirmed),
                "{end}"
            );
        }
    }

    #[test]
    fn repair_gog_reads_broken_clean_and_linux_runs() {
        let (report, fake) = printed(
            Runner::Gog,
            &pipe(GOG_BROKEN, "stderr"),
            &pipe(GOG_BROKEN, "stdout"),
        );
        assert_eq!(report, repaired(1));
        assert_eq!(*fake.notices.borrow(), [REPAIRED_COUNT]);
        assert_eq!(*fake.fills.borrow(), [Fill::Count(1)]);

        for clean in ["[V1] ", "[V2] ", "[LINUX] "] {
            let stderr = format!("{clean}INFO: All files look good");
            assert_eq!(
                printed(Runner::Gog, &stderr, "").0,
                of(VerifyOutcome::Clean),
                "{clean}"
            );
        }

        let linux = lines_of(&["[LINUX] INFO: Verifying files", "[LINUX] INFO: Downloading"]);
        let (report, fake) = printed(Runner::Gog, &linux, "");
        assert_eq!(report, of(VerifyOutcome::Finished));
        assert_eq!(*fake.notices.borrow(), [FINISHED]);
    }

    /// One Amazon run that answered `check` beside what nile printed.
    fn checked(check: Value, stderr: &str, stdout: &str) -> (RepairReport, Fake) {
        let answer = json!({ "stderr": stderr, "stdout": stdout, "check": check });
        let fake = Fake::answering(Ok(answer));
        let report = run(Runner::Nile, &fake);
        (report, fake)
    }

    #[test]
    fn repair_amazon_is_read_from_gamelib_s_own_file_check() {
        let complete = "INFO [CLI]:\t Download complete";
        let checksum = "Checksum error for SECRET/file.bin";

        // Nothing damaged: nile was not even started.
        let (report, fake) = checked(json!({ "damaged": 0, "left": 0 }), "", "");
        assert_eq!(report, of(VerifyOutcome::Clean));
        assert_eq!(*fake.notices.borrow(), [CLEAN]);

        // nile fetches a damaged file again and may complain on the way.
        for stdout in ["", checksum] {
            let (report, fake) = checked(json!({ "damaged": 3, "left": 0 }), complete, stdout);
            assert_eq!(report, repaired(3), "{stdout}");
            assert_eq!(*fake.notices.borrow(), [REPAIRED_COUNT], "{stdout}");
            assert_eq!(*fake.fills.borrow(), [Fill::Count(3)], "{stdout}");
        }

        let (report, fake) = checked(json!({ "damaged": 3, "left": 1 }), complete, "");
        assert_eq!(report, of(VerifyOutcome::Failed));
        assert_eq!(*fake.notices.borrow(), [FAILED]);
        assert_eq!(
            errors(&fake),
            [format!(
                "Amazon Games did not verify {APP}: some files are still missing or damaged"
            )]
        );
    }

    /// The answer of an Amazon Verify that nile refused for too little space.
    fn refused_for_space(needed: Value) -> Value {
        json!({
            "stderr": "ERROR [DOWNLOAD]:\t Not enough space available\nINFO [CLI]:\t Download complete",
            "stdout": "",
            "check": { "damaged": 3, "left": 3 },
            "neededBytes": needed,
        })
    }

    #[test]
    fn repair_amazon_without_the_space_says_so_and_how_much_it_needs() {
        for (needed, report, text, fill) in [
            (
                json!(3_500_000_000u64),
                no_space(Some(3_500_000_000)),
                NO_SPACE_SIZE,
                Fill::Size(3_500_000_000),
            ),
            (Value::Null, no_space(None), NO_SPACE, Fill::Nothing),
            (json!("3"), no_space(None), NO_SPACE, Fill::Nothing),
        ] {
            let mut fake = Fake::answering(Ok(refused_for_space(needed)));
            // The cause is known, so the connection is not asked about.
            fake.down = true;
            assert_eq!(run(Runner::Nile, &fake), report);
            assert_eq!(*fake.looks.borrow(), 0);
            assert_eq!(*fake.notices.borrow(), [text]);
            assert_eq!(*fake.fills.borrow(), [fill]);
            assert_eq!(*fake.statuses.borrow(), [REPAIRING, DONE]);
            assert_eq!(
                errors(&fake),
                [format!(
                    "Amazon Games did not verify {APP}: there is not enough free disk space"
                )]
            );
        }
        assert_eq!(
            json!(no_space(Some(7))),
            json!({ "outcome": "notEnoughSpace", "neededBytes": 7 })
        );

        // All files are right after the run: what nile said on the way does not count.
        let mut answer = refused_for_space(json!(7));
        answer["check"] = json!({ "damaged": 3, "left": 0 });
        assert_eq!(run(Runner::Nile, &Fake::answering(Ok(answer))), repaired(3));
    }

    #[test]
    fn repair_amazon_without_a_readable_check_is_never_a_success() {
        let complete = "INFO [CLI]:\t Download complete";
        let space = lines_of(&["ERROR [DOWNLOAD]:\t Not enough space available", complete]);
        for check in [
            Value::Null,
            json!({ "damaged": 0 }),
            json!({ "damaged": "0", "left": "0" }),
            json!({ "damaged": -1, "left": 0 }),
            json!({ "damaged": 0, "left": 0.5 }),
        ] {
            let (report, fake) = checked(check.clone(), complete, "");
            assert_eq!(report, of(VerifyOutcome::Unconfirmed), "{check}");
            assert_eq!(*fake.notices.borrow(), [UNCONFIRMED], "{check}");
            assert_eq!(
                checked(check.clone(), &space, "").0,
                no_space(None),
                "{check}"
            );
        }
        // nile prints it after a run that lost files too.
        let (report, fake) = printed(Runner::Nile, complete, "");
        assert_eq!(report, of(VerifyOutcome::Unconfirmed));
        assert_eq!(*fake.notices.borrow(), [UNCONFIRMED]);
    }

    #[test]
    fn repair_amazon_an_error_or_a_stop_outranks_the_check() {
        let check = json!({ "damaged": 0, "left": 0 });
        for (answer, outcome) in [
            (
                json!({ "error": "no", "check": check }),
                VerifyOutcome::Failed,
            ),
            (
                json!({ "abort": true, "check": check }),
                VerifyOutcome::Stopped,
            ),
        ] {
            let shown = answer.to_string();
            assert_eq!(
                run(Runner::Nile, &Fake::answering(Ok(answer))),
                of(outcome),
                "{shown}"
            );
        }
    }

    #[test]
    fn repair_every_refusal_and_failure_row_says_so_and_quotes_nothing() {
        use Runner::{Gog, Legendary, Nile};
        use VerifyOutcome::{Busy, Failed, NotEnoughSpace};
        let amazon_ok = "INFO [CLI]:\t Download complete";
        let rows: [(Runner, &str, &str, VerifyOutcome); 14] = [
            (Legendary, "[cli] CRITICAL: Failed to acquire installed data lock, only one instance of Legendary may install/import/move applications at a time.", "", Busy),
            (Legendary, "[cli] ERROR: The selected title has to be installed via a third-party store (Origin), please visit SECRET", "", Failed),
            (Legendary, "[cli] ERROR: Game \"SECRET\" is not installed!", "", Failed),
            (Legendary, "[cli] ERROR: To repair a game with a missing manifest you must run the command with \"--repair-and-update\". SECRET", "", Failed),
            (Legendary, "[cli] INFO: Installation failed after 12.00 seconds.", "", Failed),
            (Legendary, "[DLManager] CRITICAL: Writing for /SECRET/file.bin failed!", "", Failed),
            (Gog, "Unable to repair game, no credentials", "", Failed),
            (Gog, "Unable to repair game, it is not installed", "", Failed),
            (Gog, "[LINUX] ERROR: Could not fetch game data SECRET\n[LINUX] INFO: All files look good", "", Failed),
            (Gog, "[TASK_EXEC] CRITICAL: Task writer failed SECRET", "", Failed),
            (Nile, "ERROR [CLI]:\t Couldn't find what you are looking for SECRET", "", Failed),
            (Nile, "ERROR [DOWNLOAD]:\t Unable to load manifest SECRET", "", Failed),
            (Nile, "ERROR [DOWNLOAD]:\t Not enough space available", "", NotEnoughSpace),
            (Nile, "", "Checksum error for SECRET/file.bin", Failed),
        ];
        for (runner, stderr, stdout, outcome) in rows {
            // Every helper goes on to print its ordinary end after some of these.
            let tail = match runner {
                Legendary => format!("{EPIC_OK}\n{ALL_DONE}"),
                Gog => "[V2] INFO: All files look good".to_string(),
                _ => amazon_ok.to_string(),
            };
            let (report, fake) = printed(runner, &format!("{stderr}\n{tail}"), stdout);
            let row = format!("{stderr}{stdout}");
            assert_eq!(report, of(outcome), "{row}");
            let said = match outcome {
                Busy => BUSY,
                NotEnoughSpace => NO_SPACE,
                _ => FAILED,
            };
            assert_eq!(*fake.notices.borrow(), [said], "{row}");
            let errors = errors(&fake);
            assert_eq!(errors.len(), 1, "{row}: {errors:?}");
            assert!(!errors[0].contains("SECRET"), "{row}: {errors:?}");
            assert!(
                !fake
                    .lines
                    .borrow()
                    .iter()
                    .any(|line| line.message == "Finished repairing"),
                "{row}"
            );
        }
    }

    #[test]
    fn repair_nothing_to_check_is_unconfirmed() {
        for (stderr, stdout) in [
            ("[V2] INFO: All files look good", "Total files 0"),
            (
                "[V1] INFO: Nothing to do\n[V1] INFO: All files look good",
                "",
            ),
            ("[V2] INFO: Nothing to do", ""),
        ] {
            assert_eq!(
                printed(Runner::Gog, stderr, stdout).0,
                of(VerifyOutcome::Unconfirmed),
                "{stderr}{stdout}"
            );
        }
    }

    #[test]
    fn repair_output_that_says_nothing_is_never_finished() {
        for runner in [Runner::Legendary, Runner::Gog, Runner::Nile] {
            for stderr in [
                "",
                "something else entirely",
                "[cli] INFO: Verifying \"A game\" version \"1\"\n[cli] INFO: Verification fini",
            ] {
                let (report, fake) = printed(runner, stderr, "");
                assert_eq!(
                    report,
                    of(VerifyOutcome::Unconfirmed),
                    "{runner:?} {stderr}"
                );
                assert_eq!(*fake.notices.borrow(), [UNCONFIRMED], "{runner:?} {stderr}");
                let lines = fake.lines.borrow();
                assert!(
                    lines.iter().any(|line| line.level == RepairLevel::Warning),
                    "{runner:?}"
                );
                assert!(
                    !lines
                        .iter()
                        .any(|line| line.message == "Finished repairing"),
                    "{runner:?}"
                );
            }
        }
    }

    #[test]
    fn repair_a_store_already_at_work_on_the_game_is_busy() {
        for (runner, word) in [
            (Runner::Gog, "gog_repair:already-running"),
            (Runner::Nile, "nile_repair:already-running"),
        ] {
            let fake = Fake::answering(Err(word.to_string()));
            assert_eq!(run(runner, &fake), of(VerifyOutcome::Busy), "{word}");
            assert_eq!(*fake.notices.borrow(), [BUSY], "{word}");
            assert_eq!(errors(&fake), [word], "{word}");
        }
    }

    #[test]
    fn repair_steam_keeps_its_own_answer() {
        for (answer, report) in [
            (Ok(json!({ "repaired": true })), of(VerifyOutcome::Repaired)),
            (Ok(json!({ "repaired": false })), of(VerifyOutcome::Clean)),
            (Ok(json!({ "stdout": "" })), of(VerifyOutcome::Finished)),
            (
                Ok(json!({ "handedOffToSteam": true })),
                of(VerifyOutcome::HandedOffToSteam),
            ),
            (Ok(json!({ "abort": true })), of(VerifyOutcome::Stopped)),
            (Ok(json!({ "error": "no" })), of(VerifyOutcome::Failed)),
            (
                Err("Another task is running for this game".to_string()),
                of(VerifyOutcome::Failed),
            ),
        ] {
            let shown = format!("{answer:?}");
            assert_eq!(
                run(Runner::Steam, &Fake::answering(answer)),
                report,
                "{shown}"
            );
        }
    }

    #[test]
    fn repair_steam_that_skipped_a_depot_is_partly_checked() {
        for answer in [
            json!({ "partial": true }),
            json!({ "partial": true, "repaired": true }),
            json!({ "partial": true, "repaired": false }),
        ] {
            let shown = answer.to_string();
            let fake = Fake::answering(Ok(answer));
            assert_eq!(
                run(Runner::Steam, &fake),
                of(VerifyOutcome::PartlyChecked),
                "{shown}"
            );
            assert_eq!(*fake.notices.borrow(), [PARTLY_CHECKED], "{shown}");
            assert_eq!(*fake.statuses.borrow(), [REPAIRING, DONE], "{shown}");
            let warnings: Vec<String> = fake
                .lines
                .borrow()
                .iter()
                .filter(|line| line.level == RepairLevel::Warning)
                .map(|line| line.message.clone())
                .collect();
            assert_eq!(
                warnings,
                ["Verify could check only part of the game"],
                "{shown}"
            );
            assert!(
                !fake
                    .lines
                    .borrow()
                    .iter()
                    .any(|line| line.message == "Finished repairing"),
                "{shown}"
            );
        }
        assert_eq!(
            json!(of(VerifyOutcome::PartlyChecked)),
            json!({ "outcome": "partlyChecked" })
        );
    }

    #[test]
    fn repair_steam_that_has_not_loaded_the_install_is_not_asked() {
        for (wait, outcome, word, text) in [
            (
                SteamWait::Restart,
                VerifyOutcome::NeedsSteamRestart,
                "needsSteamRestart",
                NEEDS_STEAM_RESTART,
            ),
            (
                SteamWait::SignIn,
                VerifyOutcome::NeedsSteamSignIn,
                "needsSteamSignIn",
                NEEDS_STEAM_SIGN_IN,
            ),
        ] {
            let mut fake = Fake::answering(Err("Steam refused to verify Fixture".to_string()));
            fake.native = true;
            fake.wait = Some(wait);
            assert_eq!(run(Runner::Steam, &fake), of(outcome));
            assert_eq!(*fake.validated.borrow(), 0, "{word}");
            assert_eq!(*fake.notices.borrow(), [text], "{word}");
            assert_eq!(*fake.statuses.borrow(), [REPAIRING, DONE], "{word}");
            assert!(errors(&fake).is_empty(), "{word}");
            assert_eq!(json!(of(outcome)), json!({ "outcome": word }));

            // A bridge install is GameLib's own to verify, whatever Steam waits for.
            fake.native = false;
            fake.answer = Ok(json!({ "repaired": false }));
            assert_eq!(run(Runner::Steam, &fake), of(VerifyOutcome::Clean));
        }

        let mut loaded = Fake::answering(Ok(json!({})));
        loaded.native = true;
        assert_eq!(run(Runner::Steam, &loaded), of(VerifyOutcome::Finished));
        assert_eq!(*loaded.validated.borrow(), 1);
    }

    #[test]
    fn repair_offline_says_offline_and_reaches_nothing() {
        let mut fake = Fake::answering(Err("unused".to_string()));
        fake.online = false;
        assert_eq!(run(Runner::Gog, &fake), of(VerifyOutcome::Offline));
        assert_eq!(*fake.notices.borrow(), [OFFLINE]);
        assert!(fake.statuses.borrow().is_empty());
        let lines = fake.lines.borrow();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].level, RepairLevel::Warning);
    }

    #[test]
    fn repair_a_title_that_holds_a_row_s_words_changes_nothing() {
        for (runner, stderr) in [
            (
                Runner::Legendary,
                "[cli] INFO: Verifying \"[cli] INFO: Verification finished successfully.\" version \"1\"",
            ),
            (
                Runner::Legendary,
                "[cli] INFO: Loading \"[cli] CRITICAL: Failed to acquire installed data lock\"",
            ),
            (
                Runner::Gog,
                "[V2] INFO: Verifying /games/INFO: All files look good/Unable to repair game, ",
            ),
            (
                Runner::Nile,
                "INFO [CLI]:\t Verifying \"Download complete\"",
            ),
        ] {
            assert_eq!(
                printed(runner, stderr, "").0,
                of(VerifyOutcome::Unconfirmed),
                "{stderr}"
            );
        }
    }

    /// The three ways a verify fails: a call that answered nothing, an answered error and a helper's refusal line.
    fn failures() -> [(Runner, Result<Value, String>); 3] {
        [
            (Runner::Gog, Err("gog_repair:failed".to_string())),
            (Runner::Legendary, Ok(json!({ "error": "no" }))),
            (
                Runner::Gog,
                Ok(json!({ "stderr": "Unable to repair game, no credentials", "stdout": "" })),
            ),
        ]
    }

    #[test]
    fn repair_a_failure_with_the_connection_down_ends_as_offline() {
        for (runner, answer) in failures() {
            let shown = format!("{answer:?}");
            let up = Fake::answering(answer.clone());
            assert_eq!(run(runner, &up), of(VerifyOutcome::Failed), "{shown}");
            assert_eq!(*up.notices.borrow(), [FAILED], "{shown}");

            let mut down = Fake::answering(answer);
            down.down = true;
            assert_eq!(run(runner, &down), of(VerifyOutcome::Offline), "{shown}");
            assert_eq!(*down.notices.borrow(), [OFFLINE], "{shown}");
            assert_eq!(*down.statuses.borrow(), [REPAIRING, DONE], "{shown}");
            // The failure's own text is still an error line.
            assert_eq!(errors(&down), errors(&up), "{shown}");
            assert!(!errors(&down).is_empty(), "{shown}");
            let warnings: Vec<String> = down
                .lines
                .borrow()
                .iter()
                .filter(|line| line.level == RepairLevel::Warning)
                .map(|line| line.message.clone())
                .collect();
            assert_eq!(
                warnings,
                [format!(
                    "The connection is down, so Verify could not finish for game '{APP}'"
                )],
                "{shown}"
            );
        }
    }

    #[test]
    fn repair_looks_at_the_connection_once_and_only_after_a_failure() {
        for (runner, answer) in failures() {
            for down in [false, true] {
                let mut fake = Fake::answering(answer.clone());
                fake.down = down;
                run(runner, &fake);
                assert_eq!(*fake.looks.borrow(), 1, "{answer:?}");
            }
        }

        let stderr = |text: &str| Ok(json!({ "stderr": text, "stdout": "" }));
        let damaged = lines_of(&[DAMAGED, ALL_DONE]);
        for (runner, answer, outcome) in [
            (Runner::Legendary, stderr(EPIC_OK), VerifyOutcome::Clean),
            (Runner::Legendary, stderr(&damaged), VerifyOutcome::Repaired),
            (
                Runner::Gog,
                stderr("[LINUX] INFO: Verifying files"),
                VerifyOutcome::Finished,
            ),
            (Runner::Gog, stderr(""), VerifyOutcome::Unconfirmed),
            (
                Runner::Steam,
                Ok(json!({ "partial": true })),
                VerifyOutcome::PartlyChecked,
            ),
            (
                Runner::Gog,
                Err("gog_repair:already-running".to_string()),
                VerifyOutcome::Busy,
            ),
            (
                Runner::Steam,
                Ok(json!({ "handedOffToSteam": true })),
                VerifyOutcome::HandedOffToSteam,
            ),
            (
                Runner::Steam,
                Ok(json!({ "abort": true })),
                VerifyOutcome::Stopped,
            ),
        ] {
            let shown = format!("{answer:?}");
            let mut fake = Fake::answering(answer);
            fake.down = true;
            assert_eq!(run(runner, &fake).outcome, outcome, "{shown}");
            assert_eq!(*fake.looks.borrow(), 0, "{shown}");
        }

        let mut waiting = Fake::answering(Ok(json!({})));
        waiting.down = true;
        waiting.native = true;
        waiting.wait = Some(SteamWait::Restart);
        assert_eq!(
            run(Runner::Steam, &waiting),
            of(VerifyOutcome::NeedsSteamRestart)
        );
        assert_eq!(*waiting.looks.borrow(), 0);

        let mut offline = Fake::answering(Err("unused".to_string()));
        offline.down = true;
        offline.online = false;
        assert_eq!(run(Runner::Gog, &offline), of(VerifyOutcome::Offline));
        assert_eq!(*offline.looks.borrow(), 0);
    }

    /// Every way a Verify ends, each over a fresh fake: the runner, the fake, the report and the text it is said with.
    fn endings() -> Vec<(Runner, Fake, RepairReport, Option<Text>)> {
        use Runner::{Gog, Legendary, Nile, Steam};
        use VerifyOutcome as Outcome;
        let fake = |answer: Value| Fake::answering(Ok(answer));
        let printed = |stderr: &str| fake(json!({ "stderr": stderr, "stdout": "" }));
        let refused = |word: &str| Fake::answering(Err(word.to_string()));
        let waiting = |wait| {
            let mut waiting = fake(json!({}));
            waiting.native = true;
            waiting.wait = Some(wait);
            waiting
        };
        let mut offline = refused("unused");
        offline.online = false;
        let mut dropped = refused("gog_repair:failed");
        dropped.down = true;
        vec![
            (Legendary, printed(EPIC_OK), of(Outcome::Clean), Some(CLEAN)),
            (
                Legendary,
                printed(&lines_of(&[DAMAGED, ALL_DONE])),
                repaired(3),
                Some(REPAIRED_COUNT),
            ),
            (
                Steam,
                fake(json!({ "repaired": true })),
                of(Outcome::Repaired),
                Some(REPAIRED),
            ),
            (
                Gog,
                printed("[LINUX] INFO: Verifying files"),
                of(Outcome::Finished),
                Some(FINISHED),
            ),
            (
                Gog,
                printed(""),
                of(Outcome::Unconfirmed),
                Some(UNCONFIRMED),
            ),
            (
                Steam,
                fake(json!({ "partial": true })),
                of(Outcome::PartlyChecked),
                Some(PARTLY_CHECKED),
            ),
            (
                Gog,
                refused("gog_repair:failed"),
                of(Outcome::Failed),
                Some(FAILED),
            ),
            (
                Nile,
                fake(refused_for_space(json!(7))),
                no_space(Some(7)),
                Some(NO_SPACE_SIZE),
            ),
            (
                Gog,
                refused("gog_repair:already-running"),
                of(Outcome::Busy),
                Some(BUSY),
            ),
            (
                Steam,
                fake(json!({ "handedOffToSteam": true })),
                of(Outcome::HandedOffToSteam),
                Some(HANDED_TO_STEAM),
            ),
            (
                Steam,
                waiting(SteamWait::Restart),
                of(Outcome::NeedsSteamRestart),
                Some(NEEDS_STEAM_RESTART),
            ),
            (
                Steam,
                waiting(SteamWait::SignIn),
                of(Outcome::NeedsSteamSignIn),
                Some(NEEDS_STEAM_SIGN_IN),
            ),
            (
                Steam,
                fake(json!({ "abort": true })),
                of(Outcome::Stopped),
                None,
            ),
            (Gog, offline, of(Outcome::Offline), Some(OFFLINE)),
            (Gog, dropped, of(Outcome::Offline), Some(OFFLINE)),
        ]
    }

    #[test]
    fn repair_behind_every_ending_but_a_stop_is_notified_once_with_its_text() {
        for (runner, fake, report, said) in endings() {
            assert_eq!(run(runner, &fake), report, "{said:?}");
            let notices: Vec<Text> = said.into_iter().collect();
            assert_eq!(*fake.notices.borrow(), notices, "{report:?}");
            let fills: Vec<Fill> = said.map(|_| report.fill()).into_iter().collect();
            assert_eq!(*fake.fills.borrow(), fills, "{report:?}");
        }
    }

    #[test]
    fn repair_in_front_nothing_is_notified_and_the_report_is_the_same() {
        for (runner, mut fake, report, _) in endings() {
            fake.front = true;
            assert_eq!(run(runner, &fake), report);
            assert!(fake.notices.borrow().is_empty(), "{report:?}");
        }
    }

    #[test]
    fn repair_each_text_says_what_the_app_says() {
        const GAMELIB: &str = include_str!("../../../../public/locales/en/gamelib.json");
        const TRANSLATION: &str = include_str!("../../../../public/locales/en/translation.json");
        const COMPONENT: &str =
            include_str!("../../../../src/frontend/components/UI/ActionOutcomeNotice/index.tsx");
        use VerifyOutcome as Outcome;
        let outcomes = [
            Outcome::Clean,
            Outcome::Repaired,
            Outcome::Finished,
            Outcome::Unconfirmed,
            Outcome::PartlyChecked,
            Outcome::Failed,
            Outcome::NotEnoughSpace,
            Outcome::Busy,
            Outcome::HandedOffToSteam,
            Outcome::NeedsSteamRestart,
            Outcome::NeedsSteamSignIn,
            Outcome::Stopped,
            Outcome::Offline,
        ];
        let mut texts: Vec<Text> = Vec::new();
        for outcome in outcomes {
            for number in [None, Some(3)] {
                match text_of(&RepairReport {
                    outcome,
                    files: number,
                    needed_bytes: number,
                }) {
                    Some(text) if !texts.contains(&text) => texts.push(text),
                    Some(_) => {}
                    None => assert_eq!(outcome, Outcome::Stopped),
                }
            }
        }
        // Every outcome but the stop, the counted repair and the known size.
        assert_eq!(texts.len(), 14, "{texts:?}");

        for text in texts {
            let (catalog, path) = match text.key.split_once(':') {
                Some(("gamelib", path)) => (GAMELIB, path),
                None => (TRANSLATION, text.key),
                Some(_) => panic!("{}: an unknown namespace", text.key),
            };
            let form = if text == REPAIRED_COUNT { "_other" } else { "" };
            let catalog: Value = serde_json::from_str(catalog).unwrap();
            let pointer = format!("/{}{form}", path.replace('.', "/"));
            assert_eq!(
                catalog.pointer(&pointer).and_then(Value::as_str),
                Some(text.default),
                "{}",
                text.key
            );
            assert!(COMPONENT.contains(text.key), "{}: not in the app", text.key);
        }
    }

    #[test]
    fn repair_report_crosses_as_the_renderer_s_verify_result() {
        assert_eq!(
            json!(repaired(3)),
            json!({ "outcome": "repaired", "files": 3 })
        );
        assert_eq!(
            json!(of(VerifyOutcome::HandedOffToSteam)),
            json!({ "outcome": "handedOffToSteam" })
        );
    }
}
