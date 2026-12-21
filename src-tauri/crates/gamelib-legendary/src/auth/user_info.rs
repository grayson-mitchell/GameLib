//! `LegendaryUser.getUserInfo` (`user.ts` 727-756) in Rust (91.1-10, D-11): the account legendary signed in, read from
//! its own `user.json` and kept in the `userInfo` key of the app's `store/config`.
//!
//! No `user.json` is a signed-out account: the stored `userInfo` is deleted and there is no answer. A `user.json` that
//! does not parse is logged (`User info file corrupted, check <path>. Error: ...`) and answers none, leaving the stored
//! `userInfo` as it was. Only `account_id` and `displayName` are read from the file. The OS user name is the caller's
//! (the shell knows it; this crate reads no process state).

use gamelib_log::Level;
use gamelib_store::json::{self, Json, Obj};
use gamelib_store::table::row_for_key;
use serde::{Serialize, Serializer};

use super::logout::delete_stored;
use crate::ctx::LegendaryCtx;
use crate::disk::user::is_logged_in;

/// The store row and directory `userInfo` lives in (`store/config`).
const CONFIG_ROW: &str = "store/config";
const CONFIG_DIR: &str = "store";
const USER_INFO_KEY: &str = "userInfo";

/// What the app keeps of the signed-in Epic account: `{ account_id, displayName, user }`. A field legendary's file does
/// not hold is absent (the TS `undefined` leaves a JSON key out).
#[derive(Debug, Clone, PartialEq)]
pub struct UserInfo {
    pub account_id: Option<Json>,
    pub display_name: Option<Json>,
    /// The OS user name (`user().username`).
    pub user: String,
}

impl UserInfo {
    /// The object as the TS stored it, keys in the order of the TS object literal.
    pub fn to_json(&self) -> Json {
        let mut object = Obj::new();
        if let Some(account_id) = &self.account_id {
            object.insert_js("account_id", account_id.clone());
        }
        if let Some(display_name) = &self.display_name {
            object.insert_js("displayName", display_name.clone());
        }
        object.insert_js("user", Json::Str(self.user.clone()));
        Json::Obj(object)
    }

    /// The loose value an op answers with.
    pub fn to_value(&self) -> serde_json::Value {
        self.to_json().to_value()
    }
}

impl Serialize for UserInfo {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_value().serialize(serializer)
    }
}

/// Writes `value` under `key` of the user-state store `row_key` (`<dir>/config`), as the engine's host does for every
/// Rust write, so the sidecar's mirror is told. Answers whether the write held.
pub(super) fn set_stored(
    ctx: &LegendaryCtx,
    row_key: &str,
    dir: &str,
    key: &str,
    value: Json,
) -> bool {
    let Some(row) = row_for_key(row_key) else {
        return false;
    };
    let engine = &ctx.launch.engine;
    let path = engine.paths.user_data.join(dir).join("config.json");
    match engine.host.open_row(row, path) {
        Ok(store) => store.set(key, value).is_ok(),
        Err(_) => false,
    }
}

/// Forgets the stored `userInfo` (the `store/config` key) and nothing else, as `Origin::Rust` so the sidecar's mirror is told. The boot
/// reconcile calls it when legendary is signed out; the caller decides that, this removes the key. Answers whether the removal held
/// (a store that cannot be opened is `false`, and one without the key is `true`).
pub fn forget_stored_user_info(ctx: &LegendaryCtx) -> bool {
    delete_stored(ctx, CONFIG_ROW, CONFIG_DIR, USER_INFO_KEY)
}

/// The account in `user.json`, or the text the TS logged for a file it could not read.
fn read_user_info(ctx: &LegendaryCtx, os_user: &str) -> Result<UserInfo, String> {
    let bytes = std::fs::read(&ctx.paths.user_json).map_err(|error| error.to_string())?;
    // `readFileSync(...).toString()` decodes lossily; a byte-order mark then fails the parse, as `JSON.parse` does.
    let text = String::from_utf8_lossy(&bytes);
    let parsed = json::parse(text.as_bytes()).map_err(|error| format!("SyntaxError: {error}"))?;
    if matches!(parsed, Json::Null) {
        // `null.account_id` throws in the TS and lands in the same catch.
        return Err("TypeError: Cannot read properties of null (reading 'account_id')".to_string());
    }
    Ok(UserInfo {
        account_id: parsed.get("account_id").cloned(),
        display_name: parsed.get("displayName").cloned(),
        user: os_user.to_string(),
    })
}

/// `LegendaryUser.getUserInfo`: stores and answers the signed-in account, `None` for a signed-out one (the stored
/// `userInfo` deleted) or an unreadable `user.json` (logged; the stored `userInfo` kept).
pub fn get_user_info(ctx: &LegendaryCtx, os_user: &str) -> Option<UserInfo> {
    if !is_logged_in(&ctx.paths) {
        if !delete_stored(ctx, CONFIG_ROW, CONFIG_DIR, USER_INFO_KEY) {
            ctx.log(
                Level::Warning,
                "Could not clear the stored Epic account after the sign-out",
            );
        }
        return None;
    }
    match read_user_info(ctx, os_user) {
        Ok(info) => {
            if !set_stored(ctx, CONFIG_ROW, CONFIG_DIR, USER_INFO_KEY, info.to_json()) {
                ctx.log(Level::Warning, "Could not store the signed-in Epic account");
            }
            Some(info)
        }
        Err(error) => {
            ctx.log(
                Level::Error,
                &format!(
                    "User info file corrupted, check {}. Error: {error}",
                    ctx.paths.user_json.display()
                ),
            );
            None
        }
    }
}
