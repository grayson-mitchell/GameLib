//! The signed-in Amazon account: `NileUser.getUserData` and `NileUser.isLoggedIn` (`nile/user.ts` 280-330) in Rust
//! (92.2-16, T-92.2-36, T-92.2-37).
//!
//! The one source is nile's `current_user.json` (nile 1.2.0, a flat object). GameLib never opens nile's encrypted token
//! file: whether the token still works is the sign-in probe's question, not this reader's. The probe and the library sync
//! do ask whether that file is there at all ([`token_file_missing`]), which looks at its metadata only. The answer here is
//! the two fields the UI shows, [`NileUser`] (`{ name, user_id }`), and never the rest of the file.
//!
//! Where Rust differs from the TS (each a named delta in `golden/auth/deltas.json`):
//!
//! - `nile-user-data-answers-name-and-user-id-only`: the TS answered the whole parsed object; Rust answers
//!   `{ name, user_id }` and nothing else, and a file with no `user_id` (nile before 1.2.0 nested it under
//!   `extensions.customer_info`) is no account (the TS answered the nested object, which the UI could not read);
//! - `nile-user-data-corrupt-file-is-signed-out`: a `current_user.json` that is empty or not JSON made the TS throw
//!   `Unexpected end of JSON input` out of the sign-in; Rust logs a fixed line, answers no account and drops the stored
//!   copy, so the app reads Amazon signed out and offers Sign in (the file itself is removed when that sign-in asks for
//!   login data, see `login`). A file that cannot be read at all is not treated as damaged: it keeps the copy and the file;
//! - `nile-user-data-stores-name-and-user-id-only`: the TS stored the whole parsed object in `nileConfigStore`
//!   (`userData`) and logged `Saved user data to config file`; Rust stores `{ name, user_id }` and nothing else (the copy
//!   the app reads after a restart, once the TS writer is gone, 92.3-02), written by a sign-in ([`store_account`]) and
//!   never by a read, and logs nothing for a good file.
//!
//! **A read never writes the account.** [`user_data`] drops the stored copy when the file holds no account and stores
//! nothing, so a read that overlaps a sign-out cannot bring the name and id back. One small lock (`AuthState.account_copy`)
//! covers a read together with the change to the copy that follows from it.

use gamelib_log::{Level, Prefix};
use md5::{Digest, Md5};
use serde::Serialize;
use serde_json::Value;

use crate::ctx::NileCtx;
use crate::library::stores::{delete_config_key, write_user_data, USER_DATA_KEY};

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
    /// The bytes were read and are empty, are not UTF-8, are not JSON, or are JSON that is not an object. nile 1.2.0
    /// exits 1 with a traceback on such a file, so a new sign-in removes it.
    Damaged,
    /// The file could not be read: an I/O error other than "not found" (a permission, a sharing violation). What it holds
    /// is unknown, so nothing is dropped and nothing is removed.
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
    let bytes = match std::fs::read(&ctx.paths.user_json) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Account::Missing,
        Err(_) => return Account::Unreadable,
    };
    // Bytes that are not UTF-8 are damage, not an I/O error: nile writes this file with `json.dumps`, which escapes to
    // ASCII on every OS, so a good file is always valid UTF-8.
    let Ok(Value::Object(fields)) = serde_json::from_slice::<Value>(&bytes) else {
        return Account::Damaged;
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

/// Whether the signed-in account's token file is known to be missing. nile keeps the encrypted token in its config folder
/// as `<lowercase md5 hex of the user id>.enc`. Only "not found" counts: with no readable account, or a file that cannot
/// be looked at, the answer is `false`. The file is never opened, and nothing here is logged.
pub(crate) fn token_file_missing(ctx: &NileCtx) -> bool {
    let Account::Present(user) = read_account(ctx) else {
        return false;
    };
    let name: String = Md5::digest(user.user_id.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let token = ctx.paths.nile_config.join(format!("{name}.enc"));
    matches!(std::fs::metadata(token), Err(error) if error.kind() == std::io::ErrorKind::NotFound)
}

/// Reads the account, logs the reason line for an account that is not there, and drops the stored copy (`userData`) for
/// `Missing`, `Damaged`, `Empty` and `NoUserId`. `Unreadable` keeps the copy: its content is unknown, and dropping the copy on
/// a passing error would sign the user out for good. The caller holds the `account_copy` lock.
fn read_and_sync_copy(ctx: &NileCtx) -> Account {
    let account = read_account(ctx);
    let (level, line) = match &account {
        Account::Present(_) => return account,
        Account::Missing => (Level::Error, "current_user.json does not exist"),
        Account::Empty => (Level::Info, "current_user.json is empty"),
        Account::Damaged => (Level::Error, "current_user.json is not a JSON object"),
        Account::NoUserId => (Level::Error, "current_user.json holds no user_id"),
        Account::Unreadable => {
            log(ctx, Level::Error, "current_user.json could not be read");
            return account;
        }
    };
    log(ctx, level, line);
    delete_config_key(ctx, USER_DATA_KEY);
    account
}

fn lock_copy(ctx: &NileCtx) -> std::sync::MutexGuard<'_, ()> {
    ctx.auth()
        .account_copy
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// `NileUser.getUserData`: the signed-in account, or `None` with the TS's line for each reason. A read stores nothing: the
/// copy (`nileConfigStore.userData`) is written by a sign-in ([`store_account`]), and a read that finds no account drops it,
/// so the app reads Amazon as signed out at the next start. A read sends no frame and moves no epoch.
pub fn user_data(ctx: &NileCtx) -> Option<NileUser> {
    let _copy = lock_copy(ctx);
    match read_and_sync_copy(ctx) {
        Account::Present(user) => Some(user),
        _ => None,
    }
}

/// The sign-in's read of the account `register` wrote: [`user_data`] plus the one write of the copy, `{ name, user_id }`
/// and nothing else, kept for the next start. A copy that cannot be saved logs one fixed Warning (no name, id or path) and
/// the account is still answered: `current_user.json` is the account, the copy only survives a restart.
pub(crate) fn store_account(ctx: &NileCtx) -> Option<NileUser> {
    let _copy = lock_copy(ctx);
    let Account::Present(user) = read_and_sync_copy(ctx) else {
        return None;
    };
    if write_user_data(ctx, &user.name, &user.user_id).is_err() {
        log(
            ctx,
            Level::Warning,
            "Could not save the signed-in Amazon account",
        );
    }
    Some(user)
}

/// Runs `f` while holding the account-copy lock (for the deletion of the copy by a sign-out).
pub(crate) fn with_copy_locked<T>(ctx: &NileCtx, f: impl FnOnce() -> T) -> T {
    let _copy = lock_copy(ctx);
    f()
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
