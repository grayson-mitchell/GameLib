//! The in-app "Waiting for Steam" notice of a bridged Play (`bridgeWaitNotice.ts` twin, D-02).
//!
//! A launch that holds (up to a minute) for Mac Steam to start or finish signing in announces it on the
//! bottom-right notice stack as a `steamRequestNotice` frame, `[{ appId, title, kind, seq }]`. Unlike the other
//! Steam request notices this one has an end: [`WaitNotice::end`] pushes `bridge-wait-end`, which the renderer
//! answers by retracting the wait notice for the same appId. The renderer draws all its text from the closed
//! `kind` (T-pvk-01), so nothing here is free text.
//!
//! The end takes its sequence number after the begin was pushed, so it is always the newer one (the renderer
//! drops an older or equal seq). A notice never changes a launch's result: an emit is fire-and-forget, and
//! nothing here can fail. Creates no timer and no handle.

use serde_json::{json, Value};

use super::lines::InitFlatCause;
use super::ports::HelperCtx;

const KIND_STEAM_NOT_RUNNING: &str = "bridge-wait-steam-not-running";
const KIND_STEAM_NOT_SIGNED_IN: &str = "bridge-wait-steam-not-signed-in";
const KIND_END: &str = "bridge-wait-end";

/// One launch's wait notice.
pub struct WaitNotice {
    app_id: String,
    /// The seq of the begin push, `Some` from the first [`WaitNotice::begin`] until [`WaitNotice::end`].
    begun: Option<f64>,
}

/// A seq as the TS sent it: a whole number goes out as an integer, so a replay compares equal to a recording.
fn seq_value(seq: f64) -> Value {
    if seq.is_finite() && seq.fract() == 0.0 && seq.abs() < 9_007_199_254_740_992.0 {
        json!(seq as i64)
    } else {
        json!(seq)
    }
}

impl WaitNotice {
    /// A notice for `app_id` that has not begun.
    pub fn new(app_id: &str) -> WaitNotice {
        WaitNotice {
            app_id: app_id.to_string(),
            begun: None,
        }
    }

    /// `true` between the begin and the end.
    pub fn is_begun(&self) -> bool {
        self.begun.is_some()
    }

    fn push(&self, ctx: &HelperCtx, kind: &str) -> f64 {
        let title = ctx.library.title(&self.app_id).unwrap_or_default();
        let seq = ctx.notice_seq.next();
        ctx.frontend.emit(
            "steamRequestNotice",
            Value::Array(vec![json!({
                "appId": self.app_id,
                "title": title,
                "kind": kind,
                "seq": seq_value(seq),
            })]),
        );
        log::info!(
            "bridged launch wait notice {kind} pushed for appId {} (surface=in-app)",
            self.app_id
        );
        seq
    }

    /// The hold began. Only the first call has an effect.
    pub fn begin(&mut self, ctx: &HelperCtx, cause: InitFlatCause) {
        if self.begun.is_some() {
            return;
        }
        let kind = if cause == InitFlatCause::SteamNotRunning {
            KIND_STEAM_NOT_RUNNING
        } else {
            KIND_STEAM_NOT_SIGNED_IN
        };
        self.begun = Some(self.push(ctx, kind));
    }

    /// The hold ended (launched, or the Steam dialog took over). A no-op when [`WaitNotice::begin`] never ran.
    pub fn end(&mut self, ctx: &HelperCtx) {
        if self.begun.take().is_some() {
            self.push(ctx, KIND_END);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::helper::test_ports::{
        helper_ctx_with, CountingSeq, RecordingFrontend, RecordingOpener, ScriptedLibrary,
        ScriptedSpawner, VirtualClock,
    };

    fn ctx_with(frontend: &std::sync::Arc<RecordingFrontend>) -> (HelperCtx, tempfile::TempDir) {
        let root = tempfile::tempdir().expect("temp state root");
        let mut ctx = helper_ctx_with(
            ScriptedSpawner::new(),
            VirtualClock::new(0),
            frontend.clone(),
            RecordingOpener::new(),
            root.path(),
        );
        ctx.notice_seq = CountingSeq::new();
        ctx.library = ScriptedLibrary::new("206060", "Some Game");
        (ctx, root)
    }

    fn notices(frontend: &RecordingFrontend) -> Vec<Value> {
        frontend
            .emits()
            .into_iter()
            .filter(|(channel, _)| channel == "steamRequestNotice")
            .map(|(_, payload)| payload)
            .collect()
    }

    #[test]
    fn begin_pushes_once_and_end_pushes_a_newer_seq() {
        let frontend = RecordingFrontend::new();
        let (ctx, _root) = ctx_with(&frontend);
        let mut notice = WaitNotice::new("206060");
        notice.begin(&ctx, InitFlatCause::SteamNotRunning);
        notice.begin(&ctx, InitFlatCause::SteamNotSignedIn);
        assert!(notice.is_begun());
        notice.end(&ctx);
        notice.end(&ctx);
        assert!(!notice.is_begun());
        assert_eq!(
            notices(&frontend),
            [
                json!([{
                    "appId": "206060",
                    "title": "Some Game",
                    "kind": "bridge-wait-steam-not-running",
                    "seq": 1
                }]),
                json!([{
                    "appId": "206060",
                    "title": "Some Game",
                    "kind": "bridge-wait-end",
                    "seq": 2
                }]),
            ]
        );
    }

    #[test]
    fn a_not_signed_in_cause_has_its_own_kind_and_an_unknown_title_is_empty() {
        let frontend = RecordingFrontend::new();
        let (ctx, _root) = ctx_with(&frontend);
        let mut notice = WaitNotice::new("77");
        notice.begin(&ctx, InitFlatCause::SteamNotSignedIn);
        assert_eq!(
            notices(&frontend),
            [json!([{
                "appId": "77",
                "title": "",
                "kind": "bridge-wait-steam-not-signed-in",
                "seq": 1
            }])]
        );
    }

    #[test]
    fn an_end_without_a_begin_pushes_nothing_and_a_notice_can_begin_again_after_its_end() {
        let frontend = RecordingFrontend::new();
        let (ctx, _root) = ctx_with(&frontend);
        let mut notice = WaitNotice::new("206060");
        notice.end(&ctx);
        assert!(notices(&frontend).is_empty());
        notice.begin(&ctx, InitFlatCause::SteamNotRunning);
        notice.end(&ctx);
        notice.begin(&ctx, InitFlatCause::SteamNotRunning);
        assert_eq!(notices(&frontend).len(), 3);
    }

    #[test]
    fn a_fractional_seq_stays_a_fraction_and_a_whole_one_is_an_integer() {
        assert_eq!(seq_value(7.0), json!(7));
        assert_eq!(seq_value(7.5), json!(7.5));
        assert!(seq_value(7.0).is_i64());
        assert!(
            seq_value(f64::NAN).is_null(),
            "a non-finite seq has no JSON form"
        );
    }
}
