//! A Play that is still in the launch head answers `launching` on `steambridge_session_phase` (97.3 review CR-61). Verify and
//! update take their `running` from that answer, and most of a launch (the DRM staging, an engine download, the runner clone)
//! is before any session exists, so a phase alone would let them rewrite the game's files under the launch.
//!
//! The head and session contexts are process-wide slots: this binary holds the one test.
#![cfg(unix)]

mod common;
mod head_ports;
mod head_rig;

use std::sync::Arc;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::head;
use gamelib_steambridge::head::ports::{
    DrmOverlayRequest, OverlayMergeRequest, OverlayMerged, OverlaySeam, TcpOverlay,
    TcpOverlayRequest,
};
use gamelib_steambridge::head::run::{run, HeadOptions};
use gamelib_steambridge::session::ops::session_phase_op;
use gamelib_steambridge::session::{install_for_test, SessionCtx};
use serde_json::json;
use tokio::sync::Notify;

/// The head's own overlay seam, parked in its TCP preparation (before the fire step) until the test lets it go.
struct Parked {
    inner: Arc<dyn OverlaySeam>,
    reached: Arc<Notify>,
    release: Arc<Notify>,
}

impl OverlaySeam for Parked {
    fn prepare_tcp(&self, request: TcpOverlayRequest) -> BoxFuture<TcpOverlay> {
        let (reached, release) = (Arc::clone(&self.reached), Arc::clone(&self.release));
        let prepared = self.inner.prepare_tcp(request);
        Box::pin(async move {
            reached.notify_one();
            release.notified().await;
            prepared.await
        })
    }
    fn merge_for_launch(&self, request: OverlayMergeRequest) -> BoxFuture<OverlayMerged> {
        self.inner.merge_for_launch(request)
    }
    fn prepare_drm_tokens(&self, request: DrmOverlayRequest) -> BoxFuture<Vec<String>> {
        self.inner.prepare_drm_tokens(request)
    }
}

#[test]
fn a_play_parked_before_its_session_answers_launching() {
    let case = head_rig::case_named(head_rig::TRACER);
    let mut rig = head_rig::rig(&case, Shutdown::new());
    let (reached, release) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
    let ctx = Arc::get_mut(&mut rig.ctx).expect("the rig's context is not shared yet");
    ctx.overlay = Arc::new(Parked {
        inner: Arc::clone(&ctx.overlay),
        reached: Arc::clone(&reached),
        release: Arc::clone(&release),
    });
    assert!(head::install(Arc::clone(&rig.ctx)), "the head slot is free");
    install_for_test(Arc::new(SessionCtx::new(Shutdown::new())));
    let app_id = rig.app_id.clone();
    let ask = |app: &str| session_phase_op(&[json!({ "appId": app })]);
    assert_eq!(
        ask(&app_id),
        Ok(json!({ "phase": null, "launching": false })),
        "before the Play"
    );

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the test runtime");
    runtime.block_on(async {
        tokio::join!(run(&rig.ctx, &app_id, HeadOptions::default()), async {
            reached.notified().await;
            assert_eq!(
                ask(&app_id),
                Ok(json!({ "phase": null, "launching": true })),
                "the head is running and no session has begun"
            );
            assert_eq!(
                ask("1234567"),
                Ok(json!({ "phase": null, "launching": false })),
                "another app is not launching"
            );
            release.notify_one();
        })
    });

    assert_eq!(
        ask(&app_id),
        Ok(json!({ "phase": null, "launching": false })),
        "the run settled"
    );
}
