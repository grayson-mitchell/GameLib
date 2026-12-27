//! The launch update check's decision (99-03, D-09): for an offered version, the order ask, announce, download, end the
//! app's work, install, restart, as one pure function over ports. The GAME update check is [`crate::updates`]; this is GameLib's own.
//!
//! The shell supplies every effect through [`AppUpdatePorts`]: it finds the offer, shows the boxes, fetches the package,
//! ends the running work and restarts. Nothing here reads a clock, opens a socket or shows anything. The wording is [`Text`]
//! keys the shell renders.
//!
//! Shutdown contract. This crate starts nothing: no thread, task, timer or child process, so it holds no registrant and
//! bounds nothing. The shell owns the registrants and the time limits of the work behind each port.

use crate::links::Text;

/// A version the update feed offers that is newer than the running one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub version: String,
}

/// What the person answered. A dismissal (Escape, closing the window) is `NotNow`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateAnswer {
    NotNow,
    Install,
}

/// How ending the app's work turned out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkEnded {
    /// The person kept a running game or download, so the app stays.
    Stayed,
    /// Nothing was running.
    NothingRunning,
    /// Running work was ended, after the person agreed.
    Ended,
}

/// The step an update failed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateStep {
    Download,
    EndWork,
    Install,
}

/// How one offer ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateOutcome {
    /// The person did not say yes.
    Declined,
    /// The person kept the running work.
    Stayed,
    Failed(UpdateStep),
    /// The update is installed and the app is starting again.
    Restarting,
}

/// The update box: a title, a message and two buttons, the safe answer first so a dismissal means "not now".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdatePrompt {
    pub title: Text,
    pub message: Text,
    /// `[not now, install]`.
    pub buttons: [Text; 2],
    pub cancel_id: u8,
}

/// The notice that the download has begun, so that the restart that follows it does not come unannounced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadNotice {
    pub title: Text,
    pub message: Text,
}

/// The box for an update that failed: what happened and what to do next. It never carries the raw error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailurePrompt {
    pub title: Text,
    pub message: Text,
}

/// What the shell knows at start-up, before any request is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GateFacts {
    pub dev_build: bool,
    pub no_gui: bool,
    /// A `gamelib://` link started GameLib.
    pub started_by_link: bool,
    /// The `checkForUpdatesOnStartup` setting; `None` when it cannot be read.
    pub check_on_startup: Option<bool>,
    /// This install can replace itself.
    pub updatable_in_place: bool,
}

/// Why the start-up check is not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    DevBuild,
    NoGui,
    StartedByLink,
    /// Off, or unreadable.
    SettingNotOn,
    NotUpdatableInPlace,
}

impl SkipReason {
    /// The fixed English word for the log.
    pub fn word(self) -> &'static str {
        match self {
            SkipReason::DevBuild => "development build",
            SkipReason::NoGui => "no-gui",
            SkipReason::StartedByLink => "started by a link",
            SkipReason::SettingNotOn => "setting off or unreadable",
            SkipReason::NotUpdatableInPlace => "cannot update in place",
        }
    }
}

/// The first reason to skip the check, in the order of [`SkipReason`]'s variants; `None` means check.
pub fn skip_reason(facts: &GateFacts) -> Option<SkipReason> {
    [
        (facts.dev_build, SkipReason::DevBuild),
        (facts.no_gui, SkipReason::NoGui),
        (facts.started_by_link, SkipReason::StartedByLink),
        (
            facts.check_on_startup != Some(true),
            SkipReason::SettingNotOn,
        ),
        (!facts.updatable_in_place, SkipReason::NotUpdatableInPlace),
    ]
    .into_iter()
    .find_map(|(applies, reason)| applies.then_some(reason))
}

/// The longest version the box will name.
const MAX_VERSION_LEN: usize = 64;

/// `digits.digits.digits`, with an optional `-` pre-release suffix of dot-separated letters, digits and hyphens.
fn is_version(version: &str) -> bool {
    let (core, pre_release) = match version.split_once('-') {
        Some((core, pre_release)) => (core, Some(pre_release)),
        None => (version, None),
    };
    let number = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let identifier = |part: &str| {
        !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    version.len() <= MAX_VERSION_LEN
        && core.split('.').count() == 3
        && core.split('.').all(number)
        && pre_release.map_or(true, |suffix| suffix.split('.').all(identifier))
}

/// The offer for what the feed answered: the version of a newer release, or `None` when it offers nothing newer. The feed
/// is a public file and its text reaches the box and the log, so only a well-formed version is offered (T-99-08).
pub fn offer_from(version: Option<&str>) -> Option<Offer> {
    version
        .filter(|version| is_version(version))
        .map(|version| Offer {
            version: version.to_string(),
        })
}

/// What an update asks of the outside. Each call may block: the shell runs an offer on a thread of its own.
pub trait AppUpdatePorts {
    /// Shows the update box. A dismissal answers `NotNow`; `Err` is a box that could not be shown or an unreadable answer.
    fn ask_install(&self, prompt: &UpdatePrompt) -> Result<UpdateAnswer, String>;

    /// Says that the download has begun. It asks nothing and never fails: a notice that cannot be shown changes nothing.
    fn announce_download(&self, notice: &DownloadNotice);

    /// Fetches the package and checks its signature. `Ok` means it is ready to install.
    fn download(&self) -> Result<(), String>;

    /// Ends what the app is doing, asking first when a game, a download or another long task is running.
    fn end_app_work(&self) -> Result<WorkEnded, String>;

    /// Installs the downloaded package. On Windows a successful install does not return: the installer takes over and the
    /// process exits inside this call. On macOS and Linux it returns, and [`AppUpdatePorts::restart`] follows.
    fn install(&self) -> Result<(), String>;

    /// Starts the app again.
    fn restart(&self);

    /// Shows the failure box.
    fn show_failure(&self, prompt: &FailurePrompt);

    /// One error line, with the raw error of the step that failed.
    fn log_error(&self, message: &str);
}

/// The update box for one offered version.
fn update_prompt(version: &str) -> UpdatePrompt {
    UpdatePrompt {
        title: Text::plain("gamelib:box.update.title", "Update available"),
        message: Text {
            key: "gamelib:box.update.message",
            default: "GameLib {{version}} is available. If you install it, GameLib downloads the update, closes and starts again.",
            params: vec![("version", version.to_string())],
        },
        buttons: [
            Text::plain("gamelib:box.update.notNow", "Not now"),
            Text::plain("gamelib:box.update.install", "Install"),
        ],
        cancel_id: 0,
    }
}

/// The notice for the download of one offered version.
fn download_notice(version: &str) -> DownloadNotice {
    DownloadNotice {
        title: Text::plain("gamelib:box.update.downloading.title", "Downloading update"),
        message: Text {
            key: "gamelib:box.update.downloading.message",
            default: "GameLib {{version}} is downloading. GameLib closes and starts again when the download is done.",
            params: vec![("version", version.to_string())],
        },
    }
}

/// The box for a step that failed.
fn failure_prompt(step: UpdateStep) -> FailurePrompt {
    let message = match step {
        UpdateStep::Download => Text::plain(
            "gamelib:box.update.failed.download",
            "GameLib couldn't download the update. Check your internet connection. GameLib will offer the update again the next time it starts.",
        ),
        UpdateStep::EndWork => Text::plain(
            "gamelib:box.update.failed.work",
            "GameLib couldn't check what is still running, so it didn't install the update. GameLib will offer it again the next time it starts.",
        ),
        UpdateStep::Install => Text::plain(
            "gamelib:box.update.failed.install",
            "GameLib couldn't install the update, so you still have the previous version. If this keeps happening, download the new version from the GameLib releases page.",
        ),
    };
    FailurePrompt {
        title: Text::plain("gamelib:box.update.failed.title", "Update failed"),
        message,
    }
}

/// Logs the failed step's raw error and shows the box that names the step.
fn fail<P: AppUpdatePorts + ?Sized>(
    ports: &P,
    step: UpdateStep,
    what: &str,
    error: &str,
) -> UpdateOutcome {
    ports.log_error(&format!("updater: {what} failed: {error}"));
    ports.show_failure(&failure_prompt(step));
    UpdateOutcome::Failed(step)
}

/// Runs one offered update. The package is over 100 MB, so the person is asked first: nothing is fetched or held in memory
/// without a yes. Nothing is ended before the download succeeded, and nothing is installed unless
/// [`AppUpdatePorts::end_app_work`] answered that the app may go, so an update never cuts a running game, download or other
/// long task short unasked. Every answer but `Install`, an error included, is a no.
///
/// A failed step is logged and shown. When the install fails after running work was ended, the app restarts the version it
/// already has: the download queue is marked as quitting and the games are stopped, so it cannot carry on as it is.
pub fn run_offer<P: AppUpdatePorts + ?Sized>(ports: &P, offer: &Offer) -> UpdateOutcome {
    if ports.ask_install(&update_prompt(&offer.version)) != Ok(UpdateAnswer::Install) {
        return UpdateOutcome::Declined;
    }
    ports.announce_download(&download_notice(&offer.version));
    if let Err(error) = ports.download() {
        return fail(ports, UpdateStep::Download, "the download", &error);
    }
    let work = match ports.end_app_work() {
        Ok(WorkEnded::Stayed) => return UpdateOutcome::Stayed,
        Ok(work) => work,
        Err(error) => {
            return fail(
                ports,
                UpdateStep::EndWork,
                "ending the running work",
                &error,
            )
        }
    };
    if let Err(error) = ports.install() {
        let outcome = fail(ports, UpdateStep::Install, "the install", &error);
        if work == WorkEnded::Ended {
            ports.restart();
        }
        return outcome;
    }
    ports.restart();
    UpdateOutcome::Restarting
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    /// Scripted ports that record every call in order.
    struct Fake {
        log: RefCell<Vec<String>>,
        prompt: RefCell<Option<UpdatePrompt>>,
        failure: RefCell<Option<FailurePrompt>>,
        answer: Result<UpdateAnswer, String>,
        download: Result<(), String>,
        work: Result<WorkEnded, String>,
        install: Result<(), String>,
    }

    impl Fake {
        /// The person says yes, every step works and nothing is running.
        fn accepting() -> Fake {
            Fake {
                log: Default::default(),
                prompt: Default::default(),
                failure: Default::default(),
                answer: Ok(UpdateAnswer::Install),
                download: Ok(()),
                work: Ok(WorkEnded::NothingRunning),
                install: Ok(()),
            }
        }

        fn record(&self, call: impl Into<String>) {
            self.log.borrow_mut().push(call.into());
        }

        fn calls(&self) -> Vec<String> {
            self.log.borrow().clone()
        }
    }

    impl AppUpdatePorts for Fake {
        fn ask_install(&self, prompt: &UpdatePrompt) -> Result<UpdateAnswer, String> {
            let version: String = prompt
                .message
                .params
                .iter()
                .map(|(_, value)| value.as_str())
                .collect();
            self.record(format!("ask_install({version:?})"));
            *self.prompt.borrow_mut() = Some(prompt.clone());
            self.answer.clone()
        }
        fn announce_download(&self, notice: &DownloadNotice) {
            let version: String = notice
                .message
                .params
                .iter()
                .map(|(_, value)| value.as_str())
                .collect();
            self.record(format!("announce_download({version:?})"));
        }
        fn download(&self) -> Result<(), String> {
            self.record("download");
            self.download.clone()
        }
        fn end_app_work(&self) -> Result<WorkEnded, String> {
            self.record("end_app_work");
            self.work.clone()
        }
        fn install(&self) -> Result<(), String> {
            self.record("install");
            self.install.clone()
        }
        fn restart(&self) {
            self.record("restart");
        }
        fn show_failure(&self, prompt: &FailurePrompt) {
            self.record(format!("show_failure({})", prompt.message.key));
            *self.failure.borrow_mut() = Some(prompt.clone());
        }
        fn log_error(&self, message: &str) {
            self.record(format!("log_error({message})"));
        }
    }

    fn offer() -> Offer {
        Offer {
            version: "0.16.1".to_string(),
        }
    }

    const ANNOUNCE: &str = "announce_download(\"0.16.1\")";

    const EVERY_STEP: [&str; 6] = [
        "ask_install(\"0.16.1\")",
        ANNOUNCE,
        "download",
        "end_app_work",
        "install",
        "restart",
    ];

    #[test]
    fn an_accepted_update_runs_every_step_in_order() {
        let ports = Fake::accepting();
        let outcome = run_offer(&ports, &offer());
        assert_eq!(ports.calls(), EVERY_STEP);
        assert_eq!(outcome, UpdateOutcome::Restarting);
    }

    #[test]
    fn an_accepted_update_with_games_ended_runs_the_same_steps() {
        let ports = Fake {
            work: Ok(WorkEnded::Ended),
            ..Fake::accepting()
        };
        let outcome = run_offer(&ports, &offer());
        assert_eq!(ports.calls(), EVERY_STEP);
        assert_eq!(outcome, UpdateOutcome::Restarting);
    }

    #[test]
    fn the_question_names_the_version_and_puts_not_now_first() {
        let ports = Fake::accepting();
        run_offer(&ports, &offer());
        let prompt = ports.prompt.borrow().clone().expect("a question was asked");
        assert_eq!(
            prompt.message.params,
            vec![("version", "0.16.1".to_string())]
        );
        assert_eq!(prompt.buttons[0].default, "Not now");
        assert_eq!(prompt.buttons[1].default, "Install");
        assert_eq!(prompt.cancel_id, 0);
    }

    const ASK: &str = "ask_install(\"0.16.1\")";

    #[test]
    fn not_now_or_a_dismissal_records_only_the_question() {
        let ports = Fake {
            answer: Ok(UpdateAnswer::NotNow),
            ..Fake::accepting()
        };
        let outcome = run_offer(&ports, &offer());
        assert_eq!(ports.calls(), [ASK]);
        assert_eq!(outcome, UpdateOutcome::Declined);
    }

    #[test]
    fn a_box_that_cannot_be_shown_is_a_no() {
        let ports = Fake {
            answer: Err("no window".to_string()),
            ..Fake::accepting()
        };
        let outcome = run_offer(&ports, &offer());
        assert_eq!(ports.calls(), [ASK]);
        assert_eq!(outcome, UpdateOutcome::Declined);
    }

    #[test]
    fn a_failed_download_shows_the_failure_and_ends_nothing() {
        let ports = Fake {
            download: Err("offline".to_string()),
            ..Fake::accepting()
        };
        let outcome = run_offer(&ports, &offer());
        assert_eq!(
            ports.calls(),
            [
                ASK,
                ANNOUNCE,
                "download",
                "log_error(updater: the download failed: offline)",
                "show_failure(gamelib:box.update.failed.download)",
            ]
        );
        assert_eq!(outcome, UpdateOutcome::Failed(UpdateStep::Download));
    }

    #[test]
    fn keeping_the_running_work_stops_the_update_without_an_error() {
        let ports = Fake {
            work: Ok(WorkEnded::Stayed),
            ..Fake::accepting()
        };
        let outcome = run_offer(&ports, &offer());
        assert_eq!(ports.calls(), [ASK, ANNOUNCE, "download", "end_app_work"]);
        assert_eq!(outcome, UpdateOutcome::Stayed);
    }

    #[test]
    fn work_that_cannot_be_ended_stops_the_update_with_an_error() {
        let ports = Fake {
            work: Err("a quit is open".to_string()),
            ..Fake::accepting()
        };
        let outcome = run_offer(&ports, &offer());
        assert_eq!(
            ports.calls(),
            [
                ASK,
                ANNOUNCE,
                "download",
                "end_app_work",
                "log_error(updater: ending the running work failed: a quit is open)",
                "show_failure(gamelib:box.update.failed.work)",
            ]
        );
        assert_eq!(outcome, UpdateOutcome::Failed(UpdateStep::EndWork));
    }

    const FAILED_INSTALL: [&str; 7] = [
        ASK,
        ANNOUNCE,
        "download",
        "end_app_work",
        "install",
        "log_error(updater: the install failed: no space)",
        "show_failure(gamelib:box.update.failed.install)",
    ];

    #[test]
    fn a_failed_install_with_nothing_ended_leaves_the_app_running() {
        let ports = Fake {
            install: Err("no space".to_string()),
            ..Fake::accepting()
        };
        let outcome = run_offer(&ports, &offer());
        assert_eq!(ports.calls(), FAILED_INSTALL);
        assert_eq!(outcome, UpdateOutcome::Failed(UpdateStep::Install));
    }

    #[test]
    fn a_failed_install_after_work_was_ended_restarts_the_old_version() {
        let ports = Fake {
            work: Ok(WorkEnded::Ended),
            install: Err("no space".to_string()),
            ..Fake::accepting()
        };
        let outcome = run_offer(&ports, &offer());
        let mut expected = FAILED_INSTALL.to_vec();
        expected.push("restart");
        assert_eq!(ports.calls(), expected);
        assert_eq!(outcome, UpdateOutcome::Failed(UpdateStep::Install));
    }

    #[test]
    fn the_failure_box_never_carries_the_raw_error() {
        let ports = Fake {
            download: Err("https://example.invalid/secret".to_string()),
            ..Fake::accepting()
        };
        run_offer(&ports, &offer());
        let failure = ports.failure.borrow().clone().expect("a failure was shown");
        assert_eq!(failure.title.params, vec![]);
        assert_eq!(failure.message.params, vec![]);
    }

    fn clear_facts() -> GateFacts {
        GateFacts {
            dev_build: false,
            no_gui: false,
            started_by_link: false,
            check_on_startup: Some(true),
            updatable_in_place: true,
        }
    }

    #[test]
    fn all_clear_means_check() {
        assert_eq!(skip_reason(&clear_facts()), None);
    }

    #[test]
    fn the_first_reason_to_skip_wins() {
        let mut facts = GateFacts {
            dev_build: true,
            no_gui: true,
            started_by_link: true,
            check_on_startup: Some(false),
            updatable_in_place: false,
        };
        assert_eq!(skip_reason(&facts), Some(SkipReason::DevBuild));
        facts.dev_build = false;
        assert_eq!(skip_reason(&facts), Some(SkipReason::NoGui));
        facts.no_gui = false;
        assert_eq!(skip_reason(&facts), Some(SkipReason::StartedByLink));
        facts.started_by_link = false;
        assert_eq!(skip_reason(&facts), Some(SkipReason::SettingNotOn));
        facts.check_on_startup = Some(true);
        assert_eq!(skip_reason(&facts), Some(SkipReason::NotUpdatableInPlace));
        facts.updatable_in_place = true;
        assert_eq!(skip_reason(&facts), None);
    }

    #[test]
    fn an_unreadable_setting_skips_the_check() {
        let facts = GateFacts {
            check_on_startup: None,
            ..clear_facts()
        };
        assert_eq!(skip_reason(&facts), Some(SkipReason::SettingNotOn));
    }

    #[test]
    fn each_skip_reason_has_its_log_word() {
        for (reason, word) in [
            (SkipReason::DevBuild, "development build"),
            (SkipReason::NoGui, "no-gui"),
            (SkipReason::StartedByLink, "started by a link"),
            (SkipReason::SettingNotOn, "setting off or unreadable"),
            (SkipReason::NotUpdatableInPlace, "cannot update in place"),
        ] {
            assert_eq!(reason.word(), word);
        }
    }

    #[test]
    fn nothing_newer_is_no_offer() {
        assert_eq!(offer_from(None), None);
    }

    #[test]
    fn a_well_formed_version_is_offered() {
        for version in ["0.16.1", "10.0.0", "0.17.0-beta.2", "1.0.0-rc-1"] {
            assert_eq!(
                offer_from(Some(version)),
                Some(Offer {
                    version: version.to_string()
                }),
                "{version}"
            );
        }
    }

    #[test]
    fn a_malformed_version_is_not_offered() {
        let long = format!("0.16.1-{}", "a".repeat(64));
        for version in [
            "",
            "0.16",
            "0.16.1.2",
            "v0.16.1",
            "0.16.x",
            "0..1",
            "0.16.1-",
            "0.16.1-a..b",
            "0.16.1+build",
            " 0.16.1",
            "0.16.1\n",
            "0.16.1-<b>",
            "0.16.1-install now",
            long.as_str(),
        ] {
            assert_eq!(offer_from(Some(version)), None, "{version:?}");
        }
    }

    fn leaves(node: &Value) -> usize {
        match node {
            Value::Object(map) => map.values().map(leaves).sum(),
            _ => 1,
        }
    }

    #[test]
    fn every_default_equals_the_english_catalogue() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../public/locales/en/gamelib.json"
        );
        let catalogue: Value = serde_json::from_str(
            &std::fs::read_to_string(path).expect("the English catalogue is readable"),
        )
        .expect("the English catalogue is JSON");

        let prompt = update_prompt("0.16.1");
        let [not_now, install] = prompt.buttons;
        let mut texts = vec![prompt.title, prompt.message, not_now, install];
        let notice = download_notice("0.16.1");
        texts.extend([notice.title, notice.message]);
        for step in [
            UpdateStep::Download,
            UpdateStep::EndWork,
            UpdateStep::Install,
        ] {
            let failure = failure_prompt(step);
            texts.extend([failure.title, failure.message]);
        }
        let defaults: BTreeMap<&str, &str> =
            texts.iter().map(|text| (text.key, text.default)).collect();

        for (key, default) in &defaults {
            let path = key.strip_prefix("gamelib:").expect("a gamelib key");
            let node = path.split('.').fold(&catalogue, |node, part| &node[part]);
            assert_eq!(node.as_str(), Some(*default), "{key}");
        }
        // No row of the catalogue's block is left without a caller.
        assert_eq!(leaves(&catalogue["box"]["update"]), defaults.len());
    }
}
