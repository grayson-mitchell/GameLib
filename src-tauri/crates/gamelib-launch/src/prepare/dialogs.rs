//! The answered-dialog seam of the prepare steps (Phase 88.1, D-28).
//!
//! `checkWineBeforeLaunch` asks the user a two-button question ("We found another wine, continue with it?") and
//! acts on the answer. The question is a modal the shell shows, so the crate sees it as a trait: the shell
//! implements [`LaunchDialogs`] over the same native message box the `dialog_message` channel shows
//! (`dialogs::rpc_dialog_message`), and a test implements it with [`testing::ScriptedDialogs`]. The CLI has no
//! window, so it has none: [`ask`] answers every question as a dismissal.
//!
//! A dismissal is `None`, never index 0 (the CR-04 rule of `rpc_dialog_message`: an Esc or a closed window is
//! not the first button). The caller decides what a dismissal means; for `checkWineBeforeLaunch` it is the
//! last button, "No", which the TS `dialogs.showMessageBox` mapped it to (T-88.1-34).
//!
//! The question is a future, not a call that parks the asking thread (the Rust shutdown contract, 88.1-REVIEW
//! WR-04). The op that asks it (`guarded`, and for a Play the funnel's launch task) races the shutdown token in
//! a `select!`, and a thread parked on a modal never polls that `select!`: a quit with the question open waited
//! out the whole drain budget holding its registrant. So [`ask`] races the dialog against the token itself, and
//! a shutdown while a question is open is a dismissal (`None`), which every caller already treats as "No".

use gamelib_core::process::BoxFuture;

use crate::ctx::LaunchCtx;

/// A modal the prepare steps ask. `buttons` are the labels in order; the answer is the index of the one the
/// user clicked, or `None` when the dialog was dismissed (or could not be shown). The returned future owns what
/// it needs (the arguments are copied before it is built), as [`crate::hooks::ManagerHooks`]' futures do.
pub trait LaunchDialogs: Send + Sync {
    fn ask(&self, title: &str, message: &str, buttons: &[String]) -> BoxFuture<Option<usize>>;
}

/// Asks through the context's dialog seam. A context with none (the CLI, a headless run) answers every ask as
/// a dismissal; the main window is raised first, as the TS `showMessageBox` did, when there is a UI to raise.
///
/// Once shutdown has begun no question is shown and no window is raised (`None`). A shutdown that begins while
/// the question is open ends the wait the same way: the token is checked first (`biased`), so the answer is a
/// dismissal and the op that asked is free to end and release its registrant.
pub async fn ask(ctx: &LaunchCtx, title: &str, message: &str, buttons: &[String]) -> Option<usize> {
    let dialogs = ctx.dialogs.as_ref()?;
    let token = ctx.engine.shutdown.token();
    if token.is_cancelled() {
        return None;
    }
    if let Some(ui) = ctx.engine.ui.as_deref() {
        ui.raise_main_window();
    }
    let answer = dialogs.ask(title, message, buttons);
    tokio::select! {
        biased;
        _ = token.cancelled() => None,
        answer = answer => answer,
    }
}

#[cfg(feature = "testing")]
pub mod testing {
    use std::sync::Mutex;

    use super::LaunchDialogs;
    use gamelib_core::process::BoxFuture;

    /// One question a test saw.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Asked {
        pub title: String,
        pub message: String,
        pub buttons: Vec<String>,
    }

    /// A dialog source that answers from a script, in order, and records every question. A question past the
    /// end of the script is a dismissal (`None`), the same as a headless run.
    #[derive(Default)]
    pub struct ScriptedDialogs {
        answers: Mutex<Vec<Option<usize>>>,
        asked: Mutex<Vec<Asked>>,
    }

    impl ScriptedDialogs {
        pub fn new(answers: Vec<Option<usize>>) -> ScriptedDialogs {
            ScriptedDialogs {
                answers: Mutex::new(answers),
                asked: Mutex::new(Vec::new()),
            }
        }

        /// Every question asked so far, in order.
        pub fn asked(&self) -> Vec<Asked> {
            self.asked.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }
    }

    impl LaunchDialogs for ScriptedDialogs {
        fn ask(&self, title: &str, message: &str, buttons: &[String]) -> BoxFuture<Option<usize>> {
            self.asked
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(Asked {
                    title: title.to_string(),
                    message: message.to_string(),
                    buttons: buttons.to_vec(),
                });
            let mut answers = self.answers.lock().unwrap_or_else(|e| e.into_inner());
            let answer = if answers.is_empty() {
                None
            } else {
                answers.remove(0)
            };
            Box::pin(std::future::ready(answer))
        }
    }

    /// A dialog source whose question the user never answers: it records each question and the future it returns
    /// stays pending. It exists for shutdown tests, which must end a question that is still open.
    #[derive(Default)]
    pub struct UnansweredDialogs {
        asked: Mutex<Vec<Asked>>,
    }

    impl UnansweredDialogs {
        /// Every question asked so far, in order.
        pub fn asked(&self) -> Vec<Asked> {
            self.asked.lock().unwrap_or_else(|e| e.into_inner()).clone()
        }
    }

    impl LaunchDialogs for UnansweredDialogs {
        fn ask(&self, title: &str, message: &str, buttons: &[String]) -> BoxFuture<Option<usize>> {
            self.asked
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(Asked {
                    title: title.to_string(),
                    message: message.to_string(),
                    buttons: buttons.to_vec(),
                });
            Box::pin(std::future::pending())
        }
    }
}
