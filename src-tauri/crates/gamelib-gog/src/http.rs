//! The one HTTP seam GOG's requests go through (Phase 92): `gamelib-info`'s `Http`, re-exported so the crate has no
//! HTTP client of its own. A request carries its own URL and an error never does (`HttpError` holds no URL).
//! `Replay`, the recorded-case `Http` of the golden tests, is exported under `testing`. 92-14 adds the GOG request
//! builders here.

pub use gamelib_info::http::{Http, HttpError, HttpFuture, Method, Request, Response};

#[cfg(feature = "testing")]
pub use gamelib_info::http::Replay;
