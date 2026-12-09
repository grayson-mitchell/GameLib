//! The owed finish (95.2-06, D-03): what the install owes the user once its work is placed.
//!
//! The TypeScript finished an install from the sidecar: the finalized marker, the one `done` frame and the one
//! toast. In Rust the op *owes* that finish ([`owe`]) and the finish channel settles it ([`finish`]): one call
//! takes the record, sends the marker, exactly one `done` and exactly one toast, and answers whether anything was
//! owed. A call with nothing owed sends nothing, so a stray or forged `steambridge_install_finish` does nothing
//! (T-95.2-12), and a second call after the first sends nothing (SC2).
//!
//! An owed record holds a shutdown registrant for as long as it is owed (D-03, the Rust shutdown contract: work
//! that must finish before exit holds one), released when the finish is sent or the record is dropped.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use gamelib_core::shutdown::Registrant;

use super::flow::{send_status, set_finalized};
use super::{InstallCtx, INSTALL_FINISHED_DEFAULT, INSTALL_FINISHED_KEY};

/// The registrant name an owed finish holds.
const REGISTRANT: &str = "steambridge-install-finish";

/// One finish the install owes. Holding it holds the shutdown registrant.
struct Owed {
    _registrant: Registrant,
}

/// The finishes owed, by app id.
static OWED: Mutex<BTreeMap<String, Owed>> = Mutex::new(BTreeMap::new());

/// Poison-tolerant: a panic elsewhere must never stop a finish.
fn table() -> MutexGuard<'static, BTreeMap<String, Owed>> {
    OWED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Records that the install of `app_id` owes its finish, holding a shutdown registrant until it is sent. An app
/// already owed keeps its one record.
pub fn owe(ctx: &InstallCtx, app_id: &str) {
    let mut owed = table();
    if owed.contains_key(app_id) {
        return;
    }
    owed.insert(
        app_id.to_string(),
        Owed {
            _registrant: ctx.shutdown.register(REGISTRANT),
        },
    );
}

/// Settles the finish `app_id` owes: takes the record, sets the finalized marker, sends exactly one `done` and
/// exactly one toast (titled with the library entry's title, else the app id), then drops the record. Answers
/// whether anything was owed; with nothing owed it sends nothing.
pub fn finish(ctx: &InstallCtx, app_id: &str) -> bool {
    // Taken under the lock and released before any send: a send never runs with the table held.
    let taken = table().remove(app_id);
    let Some(owed) = taken else {
        return false;
    };
    set_finalized(ctx, app_id, true);
    send_status(ctx, app_id, "done", None);
    let title = ctx
        .library
        .title(app_id)
        .unwrap_or_else(|| app_id.to_string());
    ctx.notifier
        .notify(&title, INSTALL_FINISHED_KEY, INSTALL_FINISHED_DEFAULT);
    drop(owed);
    true
}

/// How many finishes are owed, for a test.
#[doc(hidden)]
pub fn owed_count() -> usize {
    table().len()
}

/// How many finishes are owed for `app_id` (zero or one), for a test.
#[doc(hidden)]
pub fn owed_count_for(app_id: &str) -> usize {
    usize::from(table().contains_key(app_id))
}

#[cfg(test)]
mod tests {
    use super::super::test_fakes::Fake;
    use super::super::{finish_op_with, FinishArgs};
    use super::*;
    use serde_json::json;
    use std::time::Duration;

    #[test]
    fn with_nothing_owed_a_finish_sends_nothing_and_answers_false() {
        let fake = Fake::new();
        assert!(!finish(&fake.ctx("darwin"), "710001"));
        assert!(fake.nothing_sent());
    }

    #[test]
    fn an_owed_finish_sends_one_marker_one_done_and_one_toast_and_answers_true() {
        let fake = Fake::new();
        *fake.title.lock().unwrap() = Some("A Game".to_string());
        let ctx = fake.ctx("darwin");
        owe(&ctx, "710002");
        assert_eq!(owed_count_for("710002"), 1);
        assert!(finish(&ctx, "710002"));
        assert_eq!(fake.finalized_marks(), vec![true]);
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
        assert_eq!(
            fake.toasts.lock().unwrap().clone(),
            vec![(
                "A Game".to_string(),
                "notify.install.finished",
                "Installation Finished"
            )]
        );
        assert_eq!(owed_count_for("710002"), 0);
    }

    #[test]
    fn the_toast_is_titled_with_the_app_id_when_the_library_has_no_title() {
        let fake = Fake::new();
        let ctx = fake.ctx("darwin");
        owe(&ctx, "710003");
        assert!(finish(&ctx, "710003"));
        assert_eq!(fake.toasts.lock().unwrap()[0].0, "710003");
    }

    #[test]
    fn a_second_finish_answers_false_and_sends_nothing_more() {
        let fake = Fake::new();
        let ctx = fake.ctx("darwin");
        owe(&ctx, "710004");
        assert!(finish(&ctx, "710004"));
        let (frames, toasts, marks) = (
            fake.emits.lock().unwrap().len(),
            fake.toasts.lock().unwrap().len(),
            fake.poll_calls.lock().unwrap().len(),
        );
        assert!(!finish(&ctx, "710004"));
        assert_eq!(fake.emits.lock().unwrap().len(), frames);
        assert_eq!(fake.toasts.lock().unwrap().len(), toasts);
        assert_eq!(fake.poll_calls.lock().unwrap().len(), marks);
    }

    #[test]
    fn owing_twice_keeps_one_record_and_one_finish() {
        let fake = Fake::new();
        let ctx = fake.ctx("darwin");
        owe(&ctx, "710005");
        owe(&ctx, "710005");
        assert_eq!(owed_count_for("710005"), 1);
        assert!(finish(&ctx, "710005"));
        assert!(!finish(&ctx, "710005"));
        assert_eq!(fake.statuses().len(), 1);
    }

    #[test]
    fn an_owed_record_holds_a_shutdown_registrant_until_the_finish_is_sent() {
        let fake = Fake::new();
        let shutdown = gamelib_core::shutdown::Shutdown::new();
        let ctx = fake.ctx_with("darwin", shutdown.clone());
        owe(&ctx, "710006");
        assert_eq!(
            shutdown.drain(Duration::from_millis(30)),
            ["steambridge-install-finish"]
        );
        // The drain began shutdown; the finish still settles what is owed and releases the name.
        assert!(finish(&ctx, "710006"));
        assert_eq!(
            shutdown.drain(Duration::from_millis(30)),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn the_finish_op_answers_sent_and_refuses_a_bad_app_id() {
        let fake = Fake::new();
        let ctx = fake.ctx("darwin");
        let call = |app: &str| FinishArgs {
            app_id: app.to_string(),
        };
        assert_eq!(
            finish_op_with(&ctx, &call("710007")),
            Ok(json!({ "sent": false }))
        );
        owe(&ctx, "710007");
        assert_eq!(
            finish_op_with(&ctx, &call("710007")),
            Ok(json!({ "sent": true }))
        );
        for bad in ["", "7x", "-1", &"9".repeat(65)] {
            assert_eq!(
                finish_op_with(&ctx, &call(bad)),
                Err("steambridge_install_finish:bad-args".to_string()),
                "{bad}"
            );
        }
    }
}
