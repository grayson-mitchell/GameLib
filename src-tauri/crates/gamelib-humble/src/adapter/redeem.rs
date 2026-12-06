//! The redeem action (`redeemEntitlementAction`). RED stub: the posting run is written in the next commit.

use super::AdapterError;
use crate::ctx::HumbleCtx;

/// What a reveal answered. Holds a key value: nothing here derives `Debug`.
pub enum RedeemResult {
    Ok { key: String },
    RejectedByServer,
    SessionExpired,
    AccessDenied,
    SchemaError(Option<String>),
}

pub async fn redeem_entitlement(
    _ctx: &HumbleCtx,
    _cookie: &str,
    _gamekey: &str,
    _key_id: &str,
    _key_integration_id: &str,
) -> Result<RedeemResult, AdapterError> {
    Ok(RedeemResult::SchemaError(Some(
        "not implemented".to_string(),
    )))
}
