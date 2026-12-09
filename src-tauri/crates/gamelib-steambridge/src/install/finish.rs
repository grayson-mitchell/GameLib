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
//!
//! Nothing may keep the record owed past a quit or the sidecar's death (95.2-10, T-95.2-20, T-95.2-21). Each
//! record carries an [`OwedWatch`] on the app-wide shutdown token: when a quit begins the watch settles the
//! record at once, with the finalized marker and the one `done` and no toast (the user is leaving), and drops the
//! registrant, so the exit drain waits for nothing. A sidecar EOF does the same for every record
//! ([`settle_all_owed`]), because no caller remains to send the finish and the renderer would otherwise show
//! "Finishing install" forever. A new install of an app supersedes its stale record ([`supersede`]): dropped with
//! no frame, since the new install sends its own. Whoever takes a record first settles it; the others find
//! nothing and send nothing, so no path sends two `done` frames.
//!
//! The record carries a kind (95.3-06, OD-C): an [`OwedKind::Install`] finish is as above; an
//! [`OwedKind::Update`] finish, in the TypeScript order, forgets the update state (`update_invalidate`, a failure
//! logged and swallowed), sends the one `done` and one toast (`Update finished`, or `Optional content updated`
//! for an opt-in DLC run), and sets no finalized marker. A quit or a sidecar EOF settles an update record with
//! its one `done` alone: no toast, no invalidate, no marker. The kind lives in the record, so a caller of the
//! finish channel cannot choose what is sent.

use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

use gamelib_core::shutdown::{Registrant, Shutdown};
use tokio_util::sync::CancellationToken;

use super::flow::{send_status, set_finalized};
use super::{
    InstallCtx, INSTALL_FINISHED_DEFAULT, INSTALL_FINISHED_KEY, OPT_IN_DLC_FINISHED_DEFAULT,
    OPT_IN_DLC_FINISHED_KEY, UPDATE_FINISHED_DEFAULT, UPDATE_FINISHED_KEY,
};
use crate::maintenance::ports::MaintenanceLibrary;

/// The registrant name an owed finish holds.
const REGISTRANT: &str = "steambridge-install-finish";

/// A watch on the app-wide shutdown token: runs its closure on its own thread when a quit begins before the
/// watch is dropped. It never wakes its closure for a drop, only for a quit.
///
/// Dropping it stops and joins the thread, except on the watch's own thread: the closure that settles a record
/// drops that record, and with it this watch, from the very thread a join would wait on.
struct OwedWatch {
    /// Cancelled by the drop. A child of the shutdown token, so a quit wakes the thread as well.
    stop: CancellationToken,
    thread: Option<JoinHandle<()>>,
}

impl OwedWatch {
    /// Starts the watch over `shutdown`'s token. `on_shutdown` runs once, on the watch's thread, only if the
    /// token is cancelled (a token already cancelled runs it at once).
    fn start(shutdown: &Shutdown, on_shutdown: impl FnOnce() + Send + 'static) -> OwedWatch {
        let token = shutdown.token();
        let stop = token.child_token();
        let waiting = stop.clone();
        let thread = std::thread::Builder::new()
            .name("gamelib-install-finish-watch".to_string())
            .spawn(move || {
                let Ok(rt) = tokio::runtime::Builder::new_current_thread().build() else {
                    log::warn!(
                        "steambridge_install: no shutdown watch for an owed finish; a quit will not settle it"
                    );
                    return;
                };
                rt.block_on(waiting.cancelled());
                // Woken by a quit or by the drop: only the parent token tells them apart.
                if token.is_cancelled() {
                    on_shutdown();
                }
            });
        let thread = match thread {
            Ok(thread) => Some(thread),
            Err(_) => {
                log::warn!(
                    "steambridge_install: the finish watch did not start; a quit will not settle it"
                );
                None
            }
        };
        OwedWatch { stop, thread }
    }
}

impl Drop for OwedWatch {
    fn drop(&mut self) {
        self.stop.cancel();
        if let Some(thread) = self.thread.take() {
            // Settling from the watch drops the record on the watch's own thread: a join would wait on itself.
            if thread.thread().id() != std::thread::current().id() {
                let _ = thread.join();
            }
        }
    }
}

/// What an owed finish is for.
///
/// No `Debug` derive (T-28-04): an `Update` holds a port.
pub enum OwedKind {
    /// An install: the finalized marker, one `done` and the install toast.
    Install,
    /// An update: `update_invalidate` through `library`, one `done` and the update toast (the opt-in DLC one when
    /// `opt_in_dlc`), no finalized marker.
    Update {
        opt_in_dlc: bool,
        library: Arc<dyn MaintenanceLibrary>,
    },
}

/// One finish an op owes. Holding it holds the shutdown registrant; the watch is dropped (and joined)
/// first, so the registrant is the last thing released.
struct Owed {
    kind: OwedKind,
    _watch: OwedWatch,
    _registrant: Registrant,
}

/// The finishes owed, by app id.
static OWED: Mutex<BTreeMap<String, Owed>> = Mutex::new(BTreeMap::new());

/// Poison-tolerant: a panic elsewhere must never stop a finish.
fn table() -> MutexGuard<'static, BTreeMap<String, Owed>> {
    OWED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Records that the op for `app_id` owes its finish of `kind`, holding a shutdown registrant until it is sent
/// and watching the shutdown token so a quit settles it. An app already owed keeps its one record (and its
/// kind).
pub fn owe(ctx: &InstallCtx, app_id: &str, kind: OwedKind) {
    let mut owed = table();
    if owed.contains_key(app_id) {
        return;
    }
    let registrant = ctx.shutdown.register(REGISTRANT);
    let (settle_ctx, app) = (ctx.clone(), app_id.to_string());
    // The table stays locked until the record is in it: a watch that fires at once (the token was already
    // cancelled) waits for its record instead of finding nothing.
    let watch = OwedWatch::start(&ctx.shutdown, move || settle_at_quit(&settle_ctx, &app));
    owed.insert(
        app_id.to_string(),
        Owed {
            kind,
            _watch: watch,
            _registrant: registrant,
        },
    );
}

/// The watch's closure: settles `app_id`'s record the way a quit does. Whoever took the record first settles
/// it, so a racing [`finish`] that won leaves nothing here. Never panics.
fn settle_at_quit(ctx: &InstallCtx, app_id: &str) {
    let settled = catch_unwind(AssertUnwindSafe(|| {
        let taken = table().remove(app_id);
        if let Some(owed) = taken {
            log::info!(
                "steambridge_install: a quit began; settling the owed install finish for {app_id}"
            );
            settle_quietly(ctx, app_id, owed);
        }
    }));
    if settled.is_err() {
        log::error!("steambridge_install: settling an owed install finish at quit failed");
    }
}

/// Settles a taken record with no toast: for an install the finalized marker and the one `done`, for an update
/// the one `done` alone (no invalidate, no marker: the user is leaving or the sidecar is gone). Then the record
/// (and with it the registrant) is dropped, after the sends. The table is not held.
fn settle_quietly(ctx: &InstallCtx, app_id: &str, owed: Owed) {
    if matches!(owed.kind, OwedKind::Install) {
        set_finalized(ctx, app_id, true);
    }
    send_status(ctx, app_id, "done", None);
    drop(owed);
}

/// Settles every finish owed the way a quit does (the finalized marker and one `done` each, no toast), for a
/// sidecar that is gone: no caller remains to send them. Answers how many were settled. A record a racing
/// [`finish`] or watch already took is not counted and sends nothing.
pub fn settle_all_owed(ctx: &InstallCtx) -> usize {
    // Taken whole under the lock and released before any send: a send never runs with the table held.
    let taken = std::mem::take(&mut *table());
    let count = taken.len();
    for (app_id, owed) in taken {
        let settled = catch_unwind(AssertUnwindSafe(|| settle_quietly(ctx, &app_id, owed)));
        if settled.is_err() {
            log::error!("steambridge_install: settling an owed install finish failed");
        }
    }
    count
}

/// Drops the finish owed for `app_id`, if any, with no frame: a new install of the app sends its own. Answers
/// whether a stale record was dropped.
pub fn supersede(app_id: &str) -> bool {
    let stale = table().remove(app_id);
    let dropped = stale.is_some();
    if dropped {
        log::info!("steambridge_install: install finish superseded for {app_id}");
    }
    // Dropped here, with the lock released: dropping the record joins its watch's thread.
    drop(stale);
    dropped
}

/// Settles the finish `app_id` owes: takes the record and sends what its kind owes, exactly one `done` and
/// exactly one toast (titled with the library entry's title, else the app id), then drops the record. An install
/// sets the finalized marker first; an update forgets its update state first (a failure is logged and swallowed)
/// and sets no marker. Answers whether anything was owed; with nothing owed it sends nothing.
pub fn finish(ctx: &InstallCtx, app_id: &str) -> bool {
    // Taken under the lock and released before any send: a send never runs with the table held.
    let taken = table().remove(app_id);
    let Some(owed) = taken else {
        return false;
    };
    let (key, default) = match &owed.kind {
        OwedKind::Install => {
            set_finalized(ctx, app_id, true);
            (INSTALL_FINISHED_KEY, INSTALL_FINISHED_DEFAULT)
        }
        OwedKind::Update {
            opt_in_dlc,
            library,
        } => {
            if library.update_invalidate(app_id).is_err() {
                log::warn!("steambridge_update: the update state was not cleared for {app_id}");
            }
            if *opt_in_dlc {
                (OPT_IN_DLC_FINISHED_KEY, OPT_IN_DLC_FINISHED_DEFAULT)
            } else {
                (UPDATE_FINISHED_KEY, UPDATE_FINISHED_DEFAULT)
            }
        }
    };
    send_status(ctx, app_id, "done", None);
    let title = ctx
        .library
        .title(app_id)
        .unwrap_or_else(|| app_id.to_string());
    ctx.notifier.notify(&title, key, default);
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
        owe(&ctx, "710002", OwedKind::Install);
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
        owe(&ctx, "710003", OwedKind::Install);
        assert!(finish(&ctx, "710003"));
        assert_eq!(fake.toasts.lock().unwrap()[0].0, "710003");
    }

    #[test]
    fn a_second_finish_answers_false_and_sends_nothing_more() {
        let fake = Fake::new();
        let ctx = fake.ctx("darwin");
        owe(&ctx, "710004", OwedKind::Install);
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
        owe(&ctx, "710005", OwedKind::Install);
        owe(&ctx, "710005", OwedKind::Install);
        assert_eq!(owed_count_for("710005"), 1);
        assert!(finish(&ctx, "710005"));
        assert!(!finish(&ctx, "710005"));
        assert_eq!(fake.statuses().len(), 1);
    }

    #[test]
    fn an_owed_record_holds_its_registrant_until_the_quit_settles_it() {
        let fake = Fake::new();
        let shutdown = gamelib_core::shutdown::Shutdown::new();
        let ctx = fake.ctx_with("darwin", shutdown.clone());
        owe(&ctx, "710006", OwedKind::Install);
        // The drain begins the quit, which the record's watch settles at once (95.2-10): the registrant is
        // held only until that settle sends its frame, and nothing is held at the deadline.
        assert_eq!(shutdown.drain(Duration::from_secs(5)), Vec::<&str>::new());
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
        // The finish channel finds nothing owed afterwards.
        assert!(!finish(&ctx, "710006"));
    }

    #[test]
    fn a_finish_releases_the_registrant_the_record_held() {
        let fake = Fake::new();
        let shutdown = gamelib_core::shutdown::Shutdown::new();
        let ctx = fake.ctx_with("darwin", shutdown.clone());
        owe(&ctx, "710017", OwedKind::Install);
        assert!(finish(&ctx, "710017"));
        // Nothing owed and nothing registered: the quit that follows finds nothing to wait for or settle.
        assert_eq!(shutdown.drain(Duration::ZERO), Vec::<&str>::new());
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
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
        owe(&ctx, "710007", OwedKind::Install);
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

    /// A shutdown that has begun and has nothing held: what a quit leaves behind.
    fn begun() -> Shutdown {
        let shutdown = Shutdown::new();
        shutdown.token().cancel();
        shutdown
    }

    /// Waits until `app` is no longer owed (the watch settled it), at most 5 s.
    fn wait_settled(app: &str) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while owed_count_for(app) != 0 {
            assert!(
                std::time::Instant::now() < deadline,
                "the watch never settled {app}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_finish_sends_one_done_and_one_toast_and_then_nothing() {
        let fake = Fake::new();
        let ctx = fake.ctx("darwin");
        owe(&ctx, "710010", OwedKind::Install);
        assert!(finish(&ctx, "710010"));
        assert!(!finish(&ctx, "710010"));
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
        assert_eq!(fake.toasts.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_finish_for_an_app_never_owed_sends_nothing() {
        let fake = Fake::new();
        let ctx = fake.ctx("darwin");
        owe(&ctx, "710011", OwedKind::Install);
        assert!(!finish(&ctx, "710012"));
        assert!(fake.nothing_sent());
        assert_eq!(owed_count_for("710011"), 1);
        assert!(finish(&ctx, "710011"));
    }

    #[test]
    fn a_quit_settles_an_owed_finish_with_one_done_and_no_toast_and_a_later_finish_sends_nothing() {
        let fake = Fake::new();
        let shutdown = Shutdown::new();
        let ctx = fake.ctx_with("darwin", shutdown.clone());
        owe(&ctx, "710013", OwedKind::Install);
        // The exit drain: cancels the token and waits for the registrants. The watch settles the record and
        // drops the registrant, so nothing is held at the deadline.
        assert_eq!(shutdown.drain(Duration::from_secs(5)), Vec::<&str>::new());
        assert_eq!(owed_count_for("710013"), 0);
        assert_eq!(fake.finalized_marks(), vec![true]);
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
        assert!(fake.toasts.lock().unwrap().is_empty());
        assert!(!finish(&ctx, "710013"));
        assert_eq!(fake.statuses().len(), 1);
        assert!(fake.toasts.lock().unwrap().is_empty());
    }

    #[test]
    fn a_finish_owed_after_a_quit_began_is_settled_at_once() {
        let fake = Fake::new();
        let ctx = fake.ctx_with("darwin", begun());
        owe(&ctx, "710014", OwedKind::Install);
        wait_settled("710014");
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
        assert!(fake.toasts.lock().unwrap().is_empty());
        assert!(!finish(&ctx, "710014"));
    }

    #[test]
    fn a_dropped_record_never_wakes_its_watch() {
        // A finish takes the record and drops the watch: the watch thread must end without settling anything.
        let fake = Fake::new();
        let shutdown = Shutdown::new();
        let ctx = fake.ctx_with("darwin", shutdown.clone());
        owe(&ctx, "710015", OwedKind::Install);
        assert!(finish(&ctx, "710015"));
        // The quit comes afterwards: nothing is owed, so nothing more is sent.
        assert_eq!(shutdown.drain(Duration::from_secs(5)), Vec::<&str>::new());
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
        assert_eq!(fake.toasts.lock().unwrap().len(), 1);
    }

    #[test]
    fn the_watch_racing_a_finish_sends_one_done_whoever_wins() {
        for round in 0..20 {
            let fake = Fake::new();
            let shutdown = Shutdown::new();
            let ctx = fake.ctx_with("darwin", shutdown.clone());
            let app = format!("7101{round:02}");
            owe(&ctx, &app, OwedKind::Install);
            let finisher = {
                let (ctx, app) = (ctx.clone(), app.clone());
                std::thread::spawn(move || finish(&ctx, &app))
            };
            assert_eq!(
                shutdown.drain(Duration::from_secs(5)),
                Vec::<&str>::new(),
                "round {round}"
            );
            let finished = finisher.join().expect("the finisher");
            assert_eq!(fake.statuses(), vec!["done".to_string()], "round {round}");
            assert_eq!(fake.finalized_marks(), vec![true], "round {round}");
            // The toast is the finish's alone: sent exactly when the finish won the record.
            assert_eq!(
                fake.toasts.lock().unwrap().len(),
                usize::from(finished),
                "round {round}"
            );
            assert_eq!(owed_count_for(&app), 0);
        }
    }

    #[test]
    fn a_superseded_record_sends_nothing_and_releases_its_registrant() {
        let fake = Fake::new();
        let shutdown = Shutdown::new();
        let ctx = fake.ctx_with("darwin", shutdown.clone());
        owe(&ctx, "710016", OwedKind::Install);
        assert!(supersede("710016"));
        assert!(!supersede("710016"));
        assert!(fake.nothing_sent());
        assert_eq!(owed_count_for("710016"), 0);
        assert!(!finish(&ctx, "710016"));
        assert_eq!(
            shutdown.drain(Duration::from_millis(100)),
            Vec::<&str>::new()
        );
        assert!(fake.nothing_sent());
    }

    /// A maintenance library that counts the invalidations and snapshots how many frames the fake had sent when
    /// each ran (the TS order: invalidate first, then the `done`).
    struct CountingLibrary {
        fake: Arc<Fake>,
        invalidated: Mutex<Vec<(String, usize)>>,
        fails: bool,
    }

    impl CountingLibrary {
        fn new(fake: &Arc<Fake>, fails: bool) -> Arc<CountingLibrary> {
            Arc::new(CountingLibrary {
                fake: fake.clone(),
                invalidated: Mutex::new(Vec::new()),
                fails,
            })
        }
    }

    impl MaintenanceLibrary for CountingLibrary {
        fn update_state(&self, _: &str) -> Option<serde_json::Value> {
            None
        }
        fn update_invalidate(&self, app_id: &str) -> Result<(), String> {
            let sent = self.fake.emits.lock().unwrap().len();
            self.invalidated
                .lock()
                .unwrap()
                .push((app_id.to_string(), sent));
            if self.fails {
                Err("failed".to_string())
            } else {
                Ok(())
            }
        }
        fn uninstall_observe(
            &self,
            _: &str,
            _: &str,
            _: &serde_json::Value,
            _: bool,
        ) -> Result<(), String> {
            Ok(())
        }
    }

    fn update_kind(library: &Arc<CountingLibrary>, opt_in_dlc: bool) -> OwedKind {
        OwedKind::Update {
            opt_in_dlc,
            library: library.clone(),
        }
    }

    #[test]
    fn an_owed_update_finish_invalidates_then_sends_one_done_and_one_update_toast_and_no_marker() {
        let fake = Fake::new();
        *fake.title.lock().unwrap() = Some("A Game".to_string());
        let library = CountingLibrary::new(&fake, false);
        let ctx = fake.ctx("darwin");
        owe(&ctx, "710020", update_kind(&library, false));
        assert!(finish(&ctx, "710020"));
        assert_eq!(
            library.invalidated.lock().unwrap().clone(),
            vec![("710020".to_string(), 0)],
            "one invalidate, before any frame"
        );
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
        assert!(fake.finalized_marks().is_empty(), "no finalized marker");
        assert_eq!(
            fake.toasts.lock().unwrap().clone(),
            vec![(
                "A Game".to_string(),
                "gamelib:steam.update.finished",
                "Update finished"
            )]
        );
        assert_eq!(owed_count_for("710020"), 0);
    }

    #[test]
    fn an_opt_in_dlc_update_finish_toasts_optional_content_updated() {
        let fake = Fake::new();
        let library = CountingLibrary::new(&fake, false);
        let ctx = fake.ctx("darwin");
        owe(&ctx, "710021", update_kind(&library, true));
        assert!(finish(&ctx, "710021"));
        assert_eq!(
            fake.toasts.lock().unwrap().clone(),
            vec![(
                "710021".to_string(),
                "gamelib:steam.optInDlc.finished",
                "Optional content updated"
            )]
        );
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
    }

    #[test]
    fn an_invalidate_error_is_swallowed_and_the_done_and_toast_are_still_sent() {
        let fake = Fake::new();
        let library = CountingLibrary::new(&fake, true);
        let ctx = fake.ctx("darwin");
        owe(&ctx, "710022", update_kind(&library, false));
        assert!(finish(&ctx, "710022"));
        assert_eq!(library.invalidated.lock().unwrap().len(), 1);
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
        assert_eq!(fake.toasts.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_quit_settles_an_owed_update_with_one_done_no_toast_no_invalidate_no_marker_and_frees_the_registrant(
    ) {
        let fake = Fake::new();
        let library = CountingLibrary::new(&fake, false);
        let shutdown = Shutdown::new();
        let ctx = fake.ctx_with("darwin", shutdown.clone());
        owe(&ctx, "710023", update_kind(&library, false));
        assert_eq!(shutdown.drain(Duration::from_secs(5)), Vec::<&str>::new());
        assert_eq!(owed_count_for("710023"), 0);
        assert_eq!(fake.statuses(), vec!["done".to_string()]);
        assert!(fake.toasts.lock().unwrap().is_empty());
        assert!(library.invalidated.lock().unwrap().is_empty());
        assert!(fake.finalized_marks().is_empty());
        assert!(!finish(&ctx, "710023"));
        assert_eq!(fake.statuses().len(), 1);
    }

    #[test]
    fn the_eof_settle_of_a_taken_record_sends_one_done_for_an_update_and_the_marker_too_for_an_install(
    ) {
        // `settle_all_owed` empties the whole process table, which would take the parallel tests' records; it
        // settles each taken record through `settle_quietly`, so that is what this exercises, record by record.
        let fake = Fake::new();
        let library = CountingLibrary::new(&fake, false);
        let ctx = fake.ctx("darwin");
        owe(&ctx, "710024", update_kind(&library, false));
        owe(&ctx, "710025", OwedKind::Install);
        for app in ["710024", "710025"] {
            let owed = table().remove(app).expect("owed");
            settle_quietly(&ctx, app, owed);
        }
        assert_eq!(fake.statuses(), vec!["done".to_string(); 2]);
        assert_eq!(
            fake.finalized_marks(),
            vec![true],
            "the marker is the install's alone"
        );
        assert!(fake.toasts.lock().unwrap().is_empty());
        assert!(library.invalidated.lock().unwrap().is_empty());
    }

    #[test]
    fn a_second_finish_after_an_update_finish_answers_false_and_sends_nothing() {
        let fake = Fake::new();
        let library = CountingLibrary::new(&fake, false);
        let ctx = fake.ctx("darwin");
        owe(&ctx, "710026", update_kind(&library, false));
        assert!(finish(&ctx, "710026"));
        let (frames, toasts, invalidations) = (
            fake.emits.lock().unwrap().len(),
            fake.toasts.lock().unwrap().len(),
            library.invalidated.lock().unwrap().len(),
        );
        assert!(!finish(&ctx, "710026"));
        assert_eq!(fake.emits.lock().unwrap().len(), frames);
        assert_eq!(fake.toasts.lock().unwrap().len(), toasts);
        assert_eq!(library.invalidated.lock().unwrap().len(), invalidations);
    }

    #[test]
    fn the_table_never_holds_two_records_for_one_app_and_a_supersede_drops_an_update_record_silently(
    ) {
        let fake = Fake::new();
        let library = CountingLibrary::new(&fake, false);
        let ctx = fake.ctx("darwin");
        owe(&ctx, "710027", update_kind(&library, false));
        owe(&ctx, "710027", OwedKind::Install);
        assert_eq!(owed_count_for("710027"), 1);
        assert!(supersede("710027"));
        assert!(fake.nothing_sent());
        assert!(library.invalidated.lock().unwrap().is_empty());
        assert_eq!(owed_count_for("710027"), 0);
    }
}
