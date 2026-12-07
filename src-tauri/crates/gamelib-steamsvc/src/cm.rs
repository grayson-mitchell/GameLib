//! `SteamCmPort`: the production [`CmPort`], over the steamcm async facade.
//!
//! Every method awaits `gamelib_steamcm::asyncapi`, which runs on the steamcm runtime: a native handler on a
//! tokio thread never blocks a worker and never meets the sync facade's `steamcm:nested-runtime` refusal
//! (P-06). T-28-04: no argument is logged.

use std::time::Duration;

use gamelib_steamcm::asyncapi;
use gamelib_steamcm::refresh::{RefreshArgs, RefreshSource};
use gamelib_steamcm::session::RestoreTrigger;
use serde_json::{json, Value};

use crate::ports::{CmPort, PortFuture};

const REFRESH_BAD_ARGS: &str = "steamcm_refresh:bad-args";

/// The CM client of the process. Stateless: the session, the anonymous actor and the sign-in flows live
/// in the steamcm crate's global core.
#[derive(Debug, Default, Clone, Copy)]
pub struct SteamCmPort;

/// `steamcm_refresh` parses its wire object and, for the CM source, checks the SteamID is a decimal u64
/// (the Mac source validates its own and answers a typed fallback), as `steamcm`'s `dispatch` does.
fn parse_refresh(args: Value) -> Result<RefreshArgs, String> {
    let parsed: RefreshArgs =
        serde_json::from_value(args).map_err(|_| REFRESH_BAD_ARGS.to_string())?;
    if let RefreshSource::Cm { steam_id, .. } = &parsed.source {
        steam_id
            .parse::<u64>()
            .map_err(|_| REFRESH_BAD_ARGS.to_string())?;
    }
    Ok(parsed)
}

impl CmPort for SteamCmPort {
    fn configure(&self, app_folder: String) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::configure(app_folder))
    }
    fn session_acquire(
        &self,
        refresh_token: String,
        reason: String,
        logon_id: u32,
    ) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::session_acquire(refresh_token, reason, logon_id))
    }
    fn session_acquire_open(&self, reason: String) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::session_acquire_open(reason))
    }
    fn session_release(&self, lease_id: u32) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::session_release(lease_id))
    }
    fn session_ensure_connected(&self) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::session_ensure_connected())
    }
    fn session_logout(&self) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::session_logout())
    }
    fn session_status(&self) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::session_status())
    }
    fn licenses(&self, lease_id: u32) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::licenses(lease_id))
    }
    fn personas(
        &self,
        lease_id: u32,
        steam_ids: Vec<u64>,
    ) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::personas(lease_id, steam_ids))
    }
    fn redeem_key(&self, lease_id: u32, key: String) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::redeem_key(lease_id, key))
    }
    fn anon_close(&self, reason: String) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::anon_close(reason))
    }
    fn signin_qr_start(&self) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::signin_qr_start())
    }
    fn signin_credentials_start(
        &self,
        account_name: String,
        password: String,
    ) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::signin_credentials_start(account_name, password))
    }
    fn signin_guard_submit(
        &self,
        flow_id: String,
        code: String,
    ) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::signin_guard_submit(flow_id, code))
    }
    fn signin_status(&self, flow_id: String) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::signin_status(flow_id))
    }
    fn signin_cancel(&self, flow_id: String) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::signin_cancel(flow_id))
    }
    fn wrap_restore_if_owed(
        &self,
        trigger: RestoreTrigger,
    ) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(asyncapi::wrap_restore_if_owed(trigger))
    }
    fn refresh(&self, args: Value) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(async move { asyncapi::refresh_library(parse_refresh(args)?).await })
    }
    fn shutdown_all(&self, bound: Duration) -> PortFuture<'_, Result<Value, String>> {
        Box::pin(async move {
            let restore = asyncapi::shutdown_all(bound).await?;
            Ok(json!({ "restore": restore }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refresh_object_that_is_not_refresh_args_is_bad_args() {
        assert_eq!(
            parse_refresh(json!({"nope": 1})).err(),
            Some(REFRESH_BAD_ARGS.to_string())
        );
    }

    #[test]
    fn a_cm_refresh_with_a_non_numeric_steam_id_is_bad_args() {
        let args = json!({
            "source": {"kind": "cm", "leaseId": 1, "steamId": "not-a-number"},
            "metadata": {},
            "previousGames": [],
            "installState": {},
            "bridgeAllowlist": [],
            "knownFixMac32": [],
            "isMac": false,
        });
        assert_eq!(
            parse_refresh(args).err(),
            Some(REFRESH_BAD_ARGS.to_string())
        );
    }

    #[test]
    fn a_cm_refresh_with_a_numeric_steam_id_parses() {
        let args = json!({
            "source": {"kind": "cm", "leaseId": 1, "steamId": "76561198000000000"},
            "metadata": {},
            "previousGames": [],
            "installState": {},
            "bridgeAllowlist": [],
            "knownFixMac32": [],
            "isMac": false,
        });
        assert!(parse_refresh(args).is_ok());
    }
}
