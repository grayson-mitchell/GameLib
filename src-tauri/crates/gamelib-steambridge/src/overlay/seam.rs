//! The head's overlay seam, production fill (Phase 97.2-05).
//!
//! RED stub: the seam answers every launch with no overlay, so the overlay-on goldens fail on the op input.

use std::sync::Arc;

use gamelib_core::process::BoxFuture;
use gamelib_core::shutdown::Shutdown;

use super::prepare::OverlayContext;
use super::steps::{OverlayStatePort, OverlaySteps};
use crate::clone::flights::RunnerFlights;
use crate::clone::ports::RunToolPort;
use crate::head::ports::{
    NoticePorts, OverlayMergeRequest, OverlayMerged, OverlaySeam, SettingsSource, TcpOverlay,
    TcpOverlayRequest,
};
use crate::head::settings::RunnerRegistry;

/// What the seam is built over.
pub struct ProdOverlaySeamParts {
    pub context: OverlayContext,
    pub steps: Arc<dyn OverlaySteps>,
    pub state: Arc<dyn OverlayStatePort>,
    pub notices: Arc<dyn NoticePorts>,
    pub settings: Arc<dyn SettingsSource>,
    pub runners: Arc<RunnerRegistry>,
    pub tools: Arc<dyn RunToolPort>,
    pub flights: Arc<RunnerFlights>,
    pub shutdown: Shutdown,
    pub clock_ms: Arc<dyn Fn() -> u64 + Send + Sync>,
    pub partial_suffix: Option<Arc<dyn Fn() -> String + Send + Sync>>,
}

/// The production [`OverlaySeam`].
pub struct ProdOverlaySeam {
    #[allow(dead_code)]
    parts: ProdOverlaySeamParts,
}

impl ProdOverlaySeam {
    pub fn new(parts: ProdOverlaySeamParts) -> ProdOverlaySeam {
        ProdOverlaySeam { parts }
    }
}

impl OverlaySeam for ProdOverlaySeam {
    fn prepare_tcp(&self, request: TcpOverlayRequest) -> BoxFuture<TcpOverlay> {
        Box::pin(async move {
            TcpOverlay {
                settings: request.settings,
                overlay: None,
            }
        })
    }

    fn merge_for_launch(&self, request: OverlayMergeRequest) -> BoxFuture<OverlayMerged> {
        Box::pin(async move {
            OverlayMerged {
                settings: request.settings,
                injected: false,
                wine_log: None,
                shim_lines: Vec::new(),
            }
        })
    }
}
