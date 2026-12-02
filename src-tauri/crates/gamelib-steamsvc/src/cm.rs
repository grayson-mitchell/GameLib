//! `SteamCmPort`: the production [`CmPort`], over the steamcm async facade.

use gamelib_steamcm::asyncapi;
use serde_json::Value;

use crate::ports::{CmPort, PortFuture};

/// The CM client of the process. Stateless: the session, the anonymous actor and the sign-in flows live
/// in the steamcm crate's global core.
#[derive(Debug, Default, Clone, Copy)]
pub struct SteamCmPort;

impl CmPort for SteamCmPort {
    fn session_status(&self) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::session_status())
    }
}
