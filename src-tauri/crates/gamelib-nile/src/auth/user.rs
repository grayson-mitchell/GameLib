//! The signed-in Amazon account: `NileUser.getUserData` and `NileUser.isLoggedIn` (`nile/user.ts` 280-330) in Rust
//! (92.2-16, T-92.2-36, T-92.2-37).
//!
//! The one source is nile's `current_user.json` (nile 1.2.0, a flat object). GameLib never opens nile's encrypted token
//! file: whether the token still works is the sign-in probe's question, not this reader's. The answer is the two fields
//! the UI shows, [`NileUser`] (`{ name, user_id }`), and never the rest of the file.
//!
//! Where Rust differs from the TS (each a named delta in `golden/auth/deltas.json`):
//!
//! - `nile-user-data-answers-name-and-user-id-only`: the TS answered the whole parsed object; Rust answers
//!   `{ name, user_id }` and nothing else, and a file with no `user_id` (nile before 1.2.0 nested it under
//!   `extensions.customer_info`) is no account (the TS answered the nested object, which the UI could not read);
//! - `nile-user-data-corrupt-file-is-signed-out`: a `current_user.json` that is empty or not JSON made the TS throw
//!   `Unexpected end of JSON input` out of the sign-in; Rust logs a fixed line and answers no account, so the sign-in
//!   goes on and replaces the file;
//! - `nile-user-data-stores-name-and-user-id-only`: the TS stored the whole parsed object in `nileConfigStore`
//!   (`userData`) and logged `Saved user data to config file`; Rust stores `{ name, user_id }` and nothing else (the copy
//!   the app reads after a restart, once the TS writer is gone, 92.3-02) and logs nothing for a good file.

use gamelib_log::{Level, Prefix};
use serde::Serialize;
use serde_json::Value;

use crate::ctx::NileCtx;

/// What the UI shows of the signed-in account (`NileUserData`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NileUser {
    pub name: String,
    pub user_id: String,
}

/// What `current_user.json` holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Account {
    /// There is no file.
    Missing,
    /// The file is empty, is not JSON, or is JSON that is not an object (or cannot be read).
    Unreadable,
    /// The file is an empty object.
    Empty,
    /// The file is an object with no `user_id` text.
    NoUserId,
    /// A signed-in account.
    Present(NileUser),
}

fn log(ctx: &NileCtx, level: Level, message: &str) {
    ctx.launch.log_sink.general(Prefix::Nile, level, message);
}

/// Reads `current_user.json`. Nothing is logged here.
pub fn read_account(ctx: &NileCtx) -> Account {
    let text = match std::fs::read_to_string(&ctx.paths.user_json) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Account::Missing,
        Err(_) => return Account::Unreadable,
    };
    let Ok(Value::Object(fields)) = serde_json::from_str::<Value>(&text) else {
        return Account::Unreadable;
    };
    if fields.is_empty() {
        return Account::Empty;
    }
    let Some(user_id) = fields
        .get("user_id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
    else {
        return Account::NoUserId;
    };
    Account::Present(NileUser {
        name: fields
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        user_id: user_id.to_string(),
    })
}

/// `NileUser.getUserData`: the signed-in account, or `None` with the TS's line for each reason. An account that is read
/// is also written to `nileConfigStore.userData` as `{ name, user_id }` (the TS did the same inside `getUserData`). A
/// store that cannot be written is not worded: `current_user.json` is the account, the copy only survives a restart.
pub fn user_data(ctx: &NileCtx) -> Option<NileUser> {
    match read_account(ctx) {
        Account::Present(user) => {
            let _ = crate::library::stores::write_user_data(ctx, &user.name, &user.user_id);
            Some(user)
        }
        Account::Missing => {
            log(ctx, Level::Error, "current_user.json does not exist");
            None
        }
        Account::Empty => {
            log(ctx, Level::Info, "current_user.json is empty");
            None
        }
        Account::Unreadable => {
            log(ctx, Level::Error, "current_user.json is not a JSON object");
            None
        }
        Account::NoUserId => {
            log(ctx, Level::Error, "current_user.json holds no user_id");
            None
        }
    }
}

/// `NileUser.isLoggedIn`: whether `current_user.json` holds an account. A stored account whose token no longer works is
/// still signed in here: only the probe can tell (it answers `expired`).
pub fn is_logged_in(ctx: &NileCtx) -> bool {
    matches!(read_account(ctx), Account::Present(_))
}

/// Removes `current_user.json`. `Ok(true)` when a file was removed, `Ok(false)` when there was none. The error is the
/// fixed word `failed`: an OS error text can carry the path.
pub fn remove_user_file(ctx: &NileCtx) -> Result<bool, &'static str> {
    match std::fs::remove_file(&ctx.paths.user_json) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err("failed"),
    }
}
