//! Both launch arms hold the game page's CrossOver probe out of the bottle (97.3 gate G1, second half): the hold is
//! already taken when the arm reaches the seam that ends the bottle's wineserver (the TCP arm's overlay preparation, the
//! DRM arm's setup), and it is gone when the run has answered.
//!
//! Every recorded head case is run over its scripted ports, with the two seams wrapped to read how many holds are alive
//! as they are called. What a hold does is `gamelib-engine`'s `tests/page_probe_hold.rs`.
#![cfg(unix)]

mod common;
mod head_ports;
mod head_rig;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;
use gamelib_steambridge::head::ports::{
    DrmOverlayRequest, DrmPrepared, DrmSeam, DrmSetupArgs, OverlayMergeRequest, OverlayMerged,
    OverlaySeam, TcpOverlay, TcpOverlayRequest,
};
use gamelib_steambridge::head::run::{run, HeadOptions};
use head_ports::ReplayDrmSeam;

/// Which seam was reached, and how many holds were alive as it was.
type Seen = Arc<Mutex<Vec<(&'static str, usize)>>>;

struct WatchedOverlay {
    inner: Arc<dyn OverlaySeam>,
    holds: Arc<AtomicUsize>,
    seen: Seen,
}

impl OverlaySeam for WatchedOverlay {
    fn prepare_tcp(&self, request: TcpOverlayRequest) -> BoxFuture<TcpOverlay> {
        self.seen
            .lock()
            .unwrap()
            .push(("tcp", self.holds.load(Ordering::SeqCst)));
        self.inner.prepare_tcp(request)
    }

    fn merge_for_launch(&self, request: OverlayMergeRequest) -> BoxFuture<OverlayMerged> {
        self.inner.merge_for_launch(request)
    }

    fn prepare_drm_tokens(&self, request: DrmOverlayRequest) -> BoxFuture<Vec<String>> {
        self.inner.prepare_drm_tokens(request)
    }
}

struct WatchedDrm {
    inner: ReplayDrmSeam,
    holds: Arc<AtomicUsize>,
    seen: Seen,
}

impl DrmSeam for WatchedDrm {
    fn prepare(&self, args: DrmSetupArgs) -> BoxFuture<DrmPrepared> {
        self.seen
            .lock()
            .unwrap()
            .push(("drm", self.holds.load(Ordering::SeqCst)));
        self.inner.prepare(args)
    }
}

#[test]
fn both_arms_hold_the_page_probe_from_before_their_session_end_until_the_run_answers() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build the test runtime");
    let (mut tcp, mut drm) = (0, 0);
    for case in head_rig::head_cases() {
        let seen: Seen = Arc::default();
        let mut holds: Arc<AtomicUsize> = Arc::default();
        let mut rig = head_rig::rig_with(&case, Shutdown::new(), |inputs| {
            holds = Arc::clone(&inputs.engine.page_probe_holds);
            Arc::new(WatchedDrm {
                inner: ReplayDrmSeam::new(
                    inputs.scripted.clone(),
                    inputs.step.emits(),
                    inputs.step.notifies(),
                ),
                holds: Arc::clone(&holds),
                seen: Arc::clone(&seen),
            })
        });
        let ctx = Arc::get_mut(&mut rig.ctx).expect("the rig's context is not shared yet");
        ctx.overlay = Arc::new(WatchedOverlay {
            inner: Arc::clone(&ctx.overlay),
            holds: Arc::clone(&holds),
            seen: Arc::clone(&seen),
        });
        let opts = HeadOptions {
            without_steam: head_rig::without_steam_args(&rig.step),
            ..HeadOptions::default()
        };
        runtime.block_on(run(&rig.ctx, &rig.app_id, opts));

        for (arm, alive) in seen.lock().unwrap().iter() {
            assert_eq!(
                *alive, 1,
                "{}: the {arm} arm reached its session end with the page probe free to run",
                case.id
            );
            match *arm {
                "tcp" => tcp += 1,
                _ => drm += 1,
            }
        }
        assert_eq!(
            holds.load(Ordering::SeqCst),
            0,
            "{}: the run answered and the page probe is still held off",
            case.id
        );
    }
    assert!(tcp > 0, "no recorded case reached the TCP arm's seam");
    assert!(drm > 0, "no recorded case reached the DRM arm's seam");
}
