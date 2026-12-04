//! The beta branch read (90.1-09): the Rust port of `steam/depot/betaBranch.ts` (quick 261110-up7).
//!
//! Two sources, ACF first (re-installs and updates), then Steam's own `localconfig.vdf` (a first
//! install of an app the user already picked a beta for in Steam):
//!   1. `<steamapps>/appmanifest_<id>.acf`, `AppState.UserConfig.BetaKey`
//!   2. `<steam>/userdata/<accountId>/config/localconfig.vdf`, the app's `UserAppConfig` blob
//!
//! Both files are writable by anything that can write the Steam directory, so every candidate passes
//! [`is_valid_beta_key`] before it reaches an ACF or a CM request (T-up7-01). Any read failure falls
//! back to `public`; resolution never fails an install. Both files are read through
//! `gamelib-steamfiles`. Log lines name the app id, the source and a valid key only, never a path or
//! an invalid candidate.

use std::path::Path;

use gamelib_steamfiles::{acf, readers};
use serde_json::Value;

use crate::select::js;

/// SteamID64 of account id 0 (the individual-universe base).
const STEAMID64_BASE: u128 = 76_561_197_960_265_728;

/// `isValidBetaKey`: ASCII alphanumerics, `.`, `_` and `-`, 1 to 64 of them. The key lands in a quoted
/// VDF value and a CM request.
pub fn is_valid_beta_key(key: &str) -> bool {
    acf::is_valid_beta_key(key)
}

/// `readAcfBetaKey`: `UserConfig.BetaKey` of the app's ACF, `None` when absent, empty or unreadable.
pub fn read_acf_beta_key(steamapps_dir: &Path, app_id: &str) -> Option<String> {
    acf::read_acf(&steamapps_dir.join(format!("appmanifest_{app_id}.acf")))
        .record?
        .beta_key
        .filter(|key| !key.is_empty())
}

/// `readLocalConfigBetaKey`: the app's `BetaKey` from `localconfig.vdf`'s `UserAppConfig` blob, `None`
/// for a non-numeric app id or any read failure.
pub fn read_local_config_beta_key(localconfig: &Path, app_id: &str) -> Option<String> {
    if !js::is_digits(app_id) {
        return None;
    }
    readers::read_localconfig_beta_key(localconfig, app_id).beta_key
}

/// `steamId64ToAccountId`: the account id of a SteamID64 above the individual base, as a string.
pub fn steam_id64_to_account_id(id64: &str) -> Option<String> {
    if !js::is_digits(id64) {
        return None;
    }
    let id = id64.parse::<u128>().ok()?;
    id.checked_sub(STEAMID64_BASE)
        .filter(|account| *account > 0)
        .map(|account| account.to_string())
}

/// `resolveUserBetaKey`: the beta branch the user picked for `app_id`, ACF first, then
/// `localconfig.vdf` (only with both `steam_root` and `steam_id64`), else `public`. An invalid
/// candidate is `public` too.
pub fn resolve_user_beta_key(
    app_id: &str,
    steamapps_dir: &Path,
    steam_root: Option<&str>,
    steam_id64: Option<&str>,
) -> String {
    let mut source = "default";
    let mut candidate = read_acf_beta_key(steamapps_dir, app_id);
    if candidate.is_some() {
        source = "acf";
    } else if let (Some(root), Some(id64)) = (
        steam_root.filter(|r| !r.is_empty()),
        steam_id64.filter(|i| !i.is_empty()),
    ) {
        if let Some(account) = steam_id64_to_account_id(id64) {
            let localconfig = Path::new(root)
                .join("userdata")
                .join(account)
                .join("config")
                .join("localconfig.vdf");
            candidate = read_local_config_beta_key(&localconfig, app_id);
            if candidate.is_some() {
                source = "localconfig";
            }
        }
    }
    match candidate {
        None => {
            log::info!("Steam beta branch: appId {app_id} source=default key=public");
            "public".to_string()
        }
        Some(key) if !is_valid_beta_key(&key) => {
            log::warn!(
                "Steam beta branch: appId {app_id} {source} BetaKey is not a valid branch name, using public"
            );
            "public".to_string()
        }
        Some(key) => {
            log::info!("Steam beta branch: appId {app_id} source={source} key={key}");
            key
        }
    }
}

/// `chooseInstallBranch`: `requested` when the appinfo lists it under `depots.branches` and it is not
/// password-protected (`pwdrequired` `true`, `1` or `"1"`: CheckAppBetaPassword is out of scope);
/// otherwise `public`.
pub fn choose_install_branch(appinfo: &Value, requested: &str, app_id: &str) -> String {
    if requested == "public" {
        return "public".to_string();
    }
    let branches = js::prop(js::prop(Some(appinfo), "depots"), "branches");
    let entry = js::prop(branches, requested);
    if !js::truthy(entry) {
        log::info!("Steam beta branch: appId {app_id} branch {requested} not in appinfo branches, using public");
        return "public".to_string();
    }
    let protected = matches!(js::prop(entry, "pwdrequired"), Some(Value::Bool(true)))
        || matches!(js::prop(entry, "pwdrequired"), Some(Value::Number(n)) if n.as_f64() == Some(1.0))
        || matches!(js::prop(entry, "pwdrequired"), Some(Value::String(s)) if s == "1");
    if protected {
        log::info!("Steam beta branch: appId {app_id} branch {requested} is password-protected, CheckAppBetaPassword is out of scope, using public");
        return "public".to_string();
    }
    requested.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_id_is_the_offset_from_the_individual_base() {
        assert_eq!(
            steam_id64_to_account_id("76561197995867096").as_deref(),
            Some("35601368")
        );
        assert_eq!(steam_id64_to_account_id("76561197960265728"), None);
        assert_eq!(steam_id64_to_account_id("12"), None);
        assert_eq!(steam_id64_to_account_id("x"), None);
    }
}
