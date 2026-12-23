//! The launch update check's decision (99-03, D-09): for an offered version, the order ask, download, end the app's work,
//! install, restart, as one pure function over ports. The GAME update check is [`crate::updates`]; this is GameLib's own.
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

/// The box for an update that failed: what happened and what to do next. It never carries the raw error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailurePrompt {
    pub title: Text,
    pub message: Text,
}

/// What an update asks of the outside. Each call may block: the shell runs an offer on a thread of its own.
pub trait AppUpdatePorts {
    /// Shows the update box. A dismissal answers `NotNow`; `Err` is a box that could not be shown or an unreadable answer.
    fn ask_install(&self, prompt: &UpdatePrompt) -> Result<UpdateAnswer, String>;

    /// Fetches the package and checks its signature. `Ok` means it is ready to install.
    fn download(&self) -> Result<(), String>;

    /// Ends what the app is doing, asking first when a game or a download is running.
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

/// Runs one offered update. The package is over 100 MB, so the person is asked first: nothing is fetched or held in memory
/// without a yes. Nothing is ended before the download succeeded, and nothing is installed unless
/// [`AppUpdatePorts::end_app_work`] answered that the app may go, so an update never cuts a running game or download short
/// unasked. Every answer but `Install`, an error included, is a no.
pub fn run_offer<P: AppUpdatePorts + ?Sized>(ports: &P, offer: &Offer) -> UpdateOutcome {
    if ports.ask_install(&update_prompt(&offer.version)) != Ok(UpdateAnswer::Install) {
        return UpdateOutcome::Declined;
    }
    if ports.download().is_err() {
        return UpdateOutcome::Failed(UpdateStep::Download);
    }
    match ports.end_app_work() {
        Ok(WorkEnded::NothingRunning | WorkEnded::Ended) => {}
        Ok(WorkEnded::Stayed) => return UpdateOutcome::Stayed,
        Err(_) => return UpdateOutcome::Failed(UpdateStep::EndWork),
    }
    if ports.install().is_err() {
        return UpdateOutcome::Failed(UpdateStep::Install);
    }
    ports.restart();
    UpdateOutcome::Restarting
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Scripted ports that record every call in order.
    struct Fake {
        log: RefCell<Vec<String>>,
        prompt: RefCell<Option<UpdatePrompt>>,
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

    const EVERY_STEP: [&str; 5] = [
        "ask_install(\"0.16.1\")",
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
}
