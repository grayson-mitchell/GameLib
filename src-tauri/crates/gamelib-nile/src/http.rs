//! The one HTTP seam the Amazon services use: `gamelib-info`'s `Http`, re-exported so the crate has no HTTP client of
//! its own. Nile makes no HTTP call of its own (RESEARCH H6); the port is for the fuel and artwork reads. `Replay`, the
//! recorded-case `Http` of the golden tests, is exported under `testing`.

pub use gamelib_info::http::{Http, HttpError, HttpFuture, Method, Request, Response};

#[cfg(feature = "testing")]
pub use gamelib_info::http::Replay;
