//! `NileLibraryManager.fetchFuelJSON` (library.ts 168-193), 92.2-17, D-13: a game's `fuel.json`, read leniently.
//!
//! The file is the publisher's own, and publishers write comments and trailing commas, so it is parsed as JSON5 (the TS used
//! `JSON5.parse`; the `json5` crate is the Rust twin, audited in 92.2-RESEARCH). A file that is missing is `None` without a
//! word; one that cannot be read or parsed is `None` with one logged line and never a panic (T-92.2-38).
//!
//! **Delta `nile-fuel-json-read-error-has-no-parser-text`.** The TS logged the JavaScript parser's text after the path
//! (`SyntaxError: JSON5: invalid end of input at 1:25`), which quotes position and sometimes content of a file the
//! publisher wrote. Rust logs the path and the fixed words `invalid JSON5` (`unreadable` for a file the OS refused). Differs
//! on `fuel-json-bad--*` in that one log line only.

use std::path::PathBuf;

use gamelib_log::Level;
use gamelib_store::json::Json;
use serde_json::Value;

use super::load::get_game_info;
use super::log;
use crate::ctx::NileCtx;

/// `fetchFuelJSON(appName, installedPath?)`: the parsed `fuel.json`, or `None`.
pub fn fetch_fuel_json(
    ctx: &NileCtx,
    app_name: &str,
    installed_path: Option<&str>,
) -> Option<Value> {
    fetch_fuel_json_ordered(ctx, app_name, installed_path).map(|fuel| fuel.to_value())
}

/// [`fetch_fuel_json`] with the file's key order kept (an object of `Json` is in document order, a `serde_json` one is
/// sorted): the setup logs `PostInstall:` as `JSON.stringify(entry, null, 2)` does, `Command` before `Args`.
pub fn fetch_fuel_json_ordered(
    ctx: &NileCtx,
    app_name: &str,
    installed_path: Option<&str>,
) -> Option<Json> {
    let game = get_game_info(ctx, app_name, false);
    // `installedPath ?? game?.install.install_path`: an explicit empty path is still a path, and is then no path at all.
    let base_path = match installed_path {
        Some(path) => Some(path.to_string()),
        None => game
            .as_ref()
            .and_then(|game| game.get("install"))
            .and_then(|install| install.get("install_path"))
            .and_then(|path| path.as_str())
            .map(str::to_string),
    };
    let Some(base_path) = base_path.filter(|path| !path.is_empty()) else {
        log(
            ctx,
            Level::Error,
            &format!("Could not find install path for {app_name}"),
        );
        return None;
    };

    let fuel_path = PathBuf::from(base_path).join("fuel.json");
    let shown = fuel_path.to_string_lossy().into_owned();
    log(ctx, Level::Debug, &format!("fuel.json path: {shown}"));
    if !fuel_path.exists() {
        return None;
    }
    let bytes = match std::fs::read(&fuel_path) {
        Ok(bytes) => bytes,
        Err(_) => {
            log(
                ctx,
                Level::Error,
                &format!("Could not read {shown}: unreadable"),
            );
            return None;
        }
    };
    let text = String::from_utf8_lossy(&bytes);
    // Plain JSON keeps its key order (the `json5` crate hands objects back sorted); a file with comments or trailing commas
    // is read by `json5`, whose key order is not the document's (delta `nile-fuel-json5-key-order-is-sorted`: it shows only
    // in the order of the keys of a `PostInstall:` debug line).
    let parsed = gamelib_store::json::parse(text.as_bytes())
        .map_err(|_| ())
        .or_else(|()| json5::from_str::<Json>(&text).map_err(|_| ()));
    match parsed {
        Ok(fuel) => Some(fuel),
        Err(_) => {
            log(
                ctx,
                Level::Error,
                &format!("Could not read {shown}: invalid JSON5"),
            );
            None
        }
    }
}
