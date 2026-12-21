//! The one Rust way to show an in-app dialog (Phase 98, 98-06).
//!
//! The renderer's dialog handler takes one `showDialog` frame: `[title, message, type, buttons, ackId?]`
//! (`dialog.ts` `showDialogBoxModalAuto` built it in TypeScript). Every Rust emitter (the engine, the
//! download manager, the shortcuts, the Steam services) builds that frame here, and one raise rule decides
//! whether the main window is brought back first: only when GameLib itself hid it for a game launch
//! ([`crate::app_lifecycle::hidden_by_gamelib`]), counted, as the TS `raiseMainWindowForInAppDialog` did.
//! A window the user hid (tray, start in tray) is left alone, and a dialog never steals focus from a
//! running game that GameLib did not hide the window for (T-98-16).
//!
//! Nothing here logs a title, a message or an ack id: a title can carry a game name and a message a path.

use crate::app_lifecycle::{hidden_by_gamelib, HiddenByGameLib};
use gamelib_core::emitter::FrontendEmitter;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// The frontend channel the renderer's dialog handler listens on.
const SHOW_DIALOG_CHANNEL: &str = "showDialog";

/// One button of an in-app dialog: its label and, for a button that does something, the renderer action it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DialogButton {
    pub(crate) text: String,
    pub(crate) action: Option<String>,
}

/// What an in-app dialog says. `buttons` empty is the renderer's default single button (the frame carries `null`); `ack_id` is the
/// correlation id the renderer echoes back through `dialogDisplayed` once the dialog is on screen (`None` for a dialog nothing waits on).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DialogFrame {
    pub(crate) title: String,
    pub(crate) message: String,
    pub(crate) kind: String,
    pub(crate) buttons: Vec<DialogButton>,
    pub(crate) ack_id: Option<String>,
}

impl DialogFrame {
    /// A dialog with no buttons and no ack id.
    pub(crate) fn new(title: &str, message: &str, kind: &str) -> DialogFrame {
        DialogFrame {
            title: title.to_string(),
            message: message.to_string(),
            kind: kind.to_string(),
            buttons: Vec::new(),
            ack_id: None,
        }
    }

    /// The same dialog with these buttons.
    pub(crate) fn with_buttons(mut self, buttons: Vec<DialogButton>) -> DialogFrame {
        self.buttons = buttons;
        self
    }

    /// The same dialog with this ack id (an empty id is carried as the empty string, as the engine's frame always did).
    pub(crate) fn with_ack(mut self, ack_id: &str) -> DialogFrame {
        self.ack_id = Some(ack_id.to_string());
        self
    }

    /// The positional `showDialog` arguments: title, message, type, buttons (`null` for none), and the ack id when there is one. Buttons
    /// serialise as `{ text }` or `{ text, action }`.
    pub(crate) fn args(&self) -> Vec<Value> {
        let buttons = if self.buttons.is_empty() {
            Value::Null
        } else {
            Value::Array(
                self.buttons
                    .iter()
                    .map(|button| match &button.action {
                        Some(action) => json!({ "text": button.text, "action": action }),
                        None => json!({ "text": button.text }),
                    })
                    .collect(),
            )
        };
        let mut args = vec![
            Value::String(self.title.clone()),
            Value::String(self.message.clone()),
            Value::String(self.kind.clone()),
            buttons,
        ];
        if let Some(ack_id) = &self.ack_id {
            args.push(Value::String(ack_id.clone()));
        }
        args
    }
}

/// Whether showing a dialog brings the main window back first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RaisePolicy {
    /// Raise only when GameLib hid the window itself (and count it): the TS rule.
    IfHiddenByGameLib,
    /// Never raise: the user just acted in this window, or the dialog is not worth moving the window for.
    Never,
}

/// How many dialogs raised the window because GameLib had hidden it, since the process started.
static IN_APP_DIALOG_RAISES: AtomicU64 = AtomicU64::new(0);

/// How many in-app dialogs raised a window GameLib had hidden (the TS `inAppDialogRaiseCount`).
pub(crate) fn raise_count() -> u64 {
    IN_APP_DIALOG_RAISES.load(Ordering::SeqCst)
}

/// How many `ERROR` dialogs the engine has shown. The engine raises the window itself and asks with [`RaisePolicy::Never`], so
/// the raise count never sees them.
static ENGINE_ERROR_DIALOGS: AtomicU64 = AtomicU64::new(0);

/// [`note_engine_dialog`] over an explicit counter.
fn note_engine_dialog_over(kind: &str, errors: &AtomicU64) {
    if kind == "ERROR" {
        errors.fetch_add(1, Ordering::SeqCst);
    }
}

/// Records an engine dialog of `kind`: an `ERROR` one stays on screen for the person to read.
pub(crate) fn note_engine_dialog(kind: &str) {
    note_engine_dialog_over(kind, &ENGINE_ERROR_DIALOGS);
}

/// How many dialogs have been left on screen for the person to read: the raises and the engine's error dialogs. A `--no-gui`
/// link reads it before and after its launch to tell whether to stay open (98.4-07, 98.4 WR-03).
pub(crate) fn left_on_screen_count() -> u64 {
    raise_count() + ENGINE_ERROR_DIALOGS.load(Ordering::SeqCst)
}

/// [`apply_raise_policy`] over an explicit flag and counter, so a test needs neither the process flag nor a window.
fn apply_raise_policy_over(
    policy: RaisePolicy,
    hidden: &HiddenByGameLib,
    raises: &AtomicU64,
    raise: &dyn Fn(),
) {
    match policy {
        RaisePolicy::Never => {}
        RaisePolicy::IfHiddenByGameLib => {
            if hidden.is_set() {
                raises.fetch_add(1, Ordering::SeqCst);
                raise();
            }
        }
    }
}

/// Applies `policy` over the process's hidden-by-GameLib flag: `raise` runs (and is counted) only for [`RaisePolicy::IfHiddenByGameLib`]
/// with the flag set. `raise` is the real window raise, which clears the flag, so the next dialog does not raise again.
pub(crate) fn apply_raise_policy(policy: RaisePolicy, raise: &dyn Fn()) {
    apply_raise_policy_over(policy, hidden_by_gamelib(), &IN_APP_DIALOG_RAISES, raise);
}

/// [`apply_raise_policy`] as a stored effect, for a caller that holds its raise as a closure (the Steam bridge head's
/// `raise_for_in_app_dialog`, built once at install and called by the crate for each dialog it shows).
pub(crate) fn raise_effect(
    policy: RaisePolicy,
    raise: Arc<dyn Fn() + Send + Sync>,
) -> Box<dyn Fn() + Send + Sync> {
    Box::new(move || apply_raise_policy(policy, &*raise))
}

/// Shows `frame`: applies `policy` (raise first, as the TS did), then pushes the `showDialog` frame through `emitter`.
pub(crate) fn show(
    emitter: &dyn FrontendEmitter,
    frame: &DialogFrame,
    policy: RaisePolicy,
    raise: &dyn Fn(),
) {
    apply_raise_policy(policy, raise);
    emitter.emit(SHOW_DIALOG_CHANNEL, frame.args());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Pushes(Mutex<Vec<(String, Vec<Value>)>>);

    impl FrontendEmitter for Pushes {
        fn emit(&self, channel: &str, args: Vec<Value>) {
            self.0.lock().unwrap().push((channel.to_string(), args));
        }
    }

    #[test]
    fn only_an_error_dialog_from_the_engine_is_counted_as_left_on_screen() {
        let errors = AtomicU64::new(0);
        note_engine_dialog_over("MESSAGE", &errors);
        note_engine_dialog_over("WARNING", &errors);
        assert_eq!(errors.load(Ordering::SeqCst), 0);
        note_engine_dialog_over("ERROR", &errors);
        assert_eq!(errors.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_dialog_with_no_buttons_and_no_ack_is_four_elements_ending_in_null() {
        let frame = DialogFrame::new("Title", "Body", "ERROR");
        assert_eq!(
            frame.args(),
            vec![json!("Title"), json!("Body"), json!("ERROR"), Value::Null]
        );
    }

    #[test]
    fn a_dialog_with_an_ack_id_is_five_elements_and_an_empty_ack_id_is_still_carried() {
        let frame = DialogFrame::new("T", "B", "WARNING").with_ack("engine:1");
        assert_eq!(
            frame.args(),
            vec![
                json!("T"),
                json!("B"),
                json!("WARNING"),
                Value::Null,
                json!("engine:1")
            ]
        );
        assert_eq!(
            DialogFrame::new("T", "B", "ERROR").with_ack("").args()[4],
            json!("")
        );
    }

    #[test]
    fn buttons_serialise_as_text_with_an_optional_action() {
        let frame = DialogFrame::new("T", "B", "ERROR").with_buttons(vec![
            DialogButton {
                text: "Sign in to Steam".to_string(),
                action: Some("steamSignIn".to_string()),
            },
            DialogButton {
                text: "Close".to_string(),
                action: None,
            },
        ]);
        assert_eq!(
            frame.args()[3],
            json!([{ "text": "Sign in to Steam", "action": "steamSignIn" }, { "text": "Close" }])
        );
        assert_eq!(frame.args().len(), 4);
    }

    #[test]
    fn if_hidden_by_gamelib_raises_and_counts_only_when_the_flag_is_set() {
        let hidden = HiddenByGameLib::new();
        let raises = AtomicU64::new(0);
        let raised = AtomicU64::new(0);
        let raise = || {
            raised.fetch_add(1, Ordering::SeqCst);
        };
        apply_raise_policy_over(RaisePolicy::IfHiddenByGameLib, &hidden, &raises, &raise);
        assert_eq!(
            (raises.load(Ordering::SeqCst), raised.load(Ordering::SeqCst)),
            (0, 0)
        );
        hidden.mark_hidden();
        apply_raise_policy_over(RaisePolicy::IfHiddenByGameLib, &hidden, &raises, &raise);
        assert_eq!(
            (raises.load(Ordering::SeqCst), raised.load(Ordering::SeqCst)),
            (1, 1)
        );
    }

    #[test]
    fn never_does_not_raise_even_when_gamelib_hid_the_window() {
        let hidden = HiddenByGameLib::new();
        hidden.mark_hidden();
        let raises = AtomicU64::new(0);
        let raised = AtomicU64::new(0);
        apply_raise_policy_over(RaisePolicy::Never, &hidden, &raises, &|| {
            raised.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(
            (raises.load(Ordering::SeqCst), raised.load(Ordering::SeqCst)),
            (0, 0)
        );
    }

    /// The one test that moves the process flag and counter; the others use their own. The counter is process-wide and any other
    /// test that shows a dialog while this one has the flag set counts too, so the counter is asserted as a lower bound here; the
    /// exact "once" count is held by the `apply_raise_policy_over` tests over their own counter.
    #[test]
    fn show_raises_before_it_pushes_the_frame_and_the_raise_is_counted_once() {
        let pushes = Pushes::default();
        let before = raise_count();
        hidden_by_gamelib().mark_hidden();
        let raised = Mutex::new(Vec::new());
        show(
            &pushes,
            &DialogFrame::new("T", "B", "ERROR"),
            RaisePolicy::IfHiddenByGameLib,
            &|| {
                raised.lock().unwrap().push(pushes.0.lock().unwrap().len());
                hidden_by_gamelib().clear();
            },
        );
        assert_eq!(raised.into_inner().unwrap(), vec![0]);
        assert!(raise_count() > before);
        let pushed = pushes.0.lock().unwrap().clone();
        assert_eq!(pushed.len(), 1);
        assert_eq!(pushed[0].0, "showDialog");
        assert_eq!(pushed[0].1.len(), 4);
        // The raise cleared the flag, so a second dialog does not raise again.
        show(
            &pushes,
            &DialogFrame::new("T", "B", "ERROR"),
            RaisePolicy::IfHiddenByGameLib,
            &|| panic!("the window is no longer hidden by GameLib"),
        );
        assert!(raise_count() > before);
        // The stored effect form applies the same rule: it raises (and counts) while GameLib has the window hidden, and never under `Never`.
        let raised = Arc::new(AtomicU64::new(0));
        let raise: Arc<dyn Fn() + Send + Sync> = {
            let raised = Arc::clone(&raised);
            Arc::new(move || {
                raised.fetch_add(1, Ordering::SeqCst);
                hidden_by_gamelib().clear();
            })
        };
        hidden_by_gamelib().mark_hidden();
        raise_effect(RaisePolicy::Never, Arc::clone(&raise))();
        assert_eq!(raised.load(Ordering::SeqCst), 0);
        raise_effect(RaisePolicy::IfHiddenByGameLib, Arc::clone(&raise))();
        assert_eq!(raised.load(Ordering::SeqCst), 1);
        assert!(raise_count() >= before + 2);
        raise_effect(RaisePolicy::IfHiddenByGameLib, raise)();
        assert_eq!(
            raised.load(Ordering::SeqCst),
            1,
            "the window is no longer hidden"
        );
    }
}
