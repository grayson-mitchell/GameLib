//! `installed.json` plus the third-party list, as the TypeScript `refreshInstalled` of `legendary/library.ts`
//! reads them into `installedGames`.
//!
//! `installed.json` belongs to the legendary binary (the `legendary-installed-json` ownership row): this module
//! only reads it. The file is `{ "<app>": { ...entry } }`; its entries are kept as the ordered [`Json`] the
//! store crate parses, so a later reader sees the file's own key order and number text.
//!
//! Quirks the TS had and this port fixed (91.2-21, D-48 C; `golden/library/deltas.json`
//! `legendary-library-installed-json-is-an-object`; case ids of golden/library in brackets):
//! - `null` in the file was logged as corrupted (the TS `Object.entries(null)` threw) and a JSON array was keyed by
//!   index; now anything that is not an object reads as no installs with one warning
//!   (`library--refreshinstalled--null-json-logs-and-is-empty`, `...array-json-is-keyed-by-index`);
//! - a third-party entry replaced an installed one of the same name in place, with only `app_name` and `platform`, losing
//!   its install path and version; now the installed record wins and a third-party entry is added only for an app
//!   `installed.json` does not hold (`library--refreshinstalled--third-party-appended-last-wins`).

use gamelib_log::Level;
use gamelib_store::json::Json;
use indexmap::IndexMap;

use super::{read_json, third_party, Failure};
use crate::ctx::LegendaryCtx;

/// The own entries of an object, in file order; `None` for any other JSON value (`null`, an array, a number, text, a
/// boolean), which is not an `installed.json` and so holds no installs.
fn object_entries(value: Json) -> Option<Vec<(String, Json)>> {
    match value {
        Json::Obj(fields) => Some(fields.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
        _ => None,
    }
}

/// The entries of `installed.json`: none when the file is absent; the failure when it exists and cannot be read as
/// JSON (the caller logs it, the `Corrupted installed.json file` line). JSON that is not an object is no installs,
/// with the one warning `legendary installed.json is not an object; reading no installs`.
pub fn read_installed_file(ctx: &LegendaryCtx) -> Result<Vec<(String, Json)>, Failure> {
    if !ctx.paths.installed_json.exists() {
        return Ok(Vec::new());
    }
    match object_entries(read_json(&ctx.paths.installed_json)?) {
        Some(entries) => Ok(entries),
        None => {
            ctx.log(
                Level::Warning,
                "legendary installed.json is not an object; reading no installs",
            );
            Ok(Vec::new())
        }
    }
}

/// `refreshInstalled`'s read: the `installed.json` entries in file order, then the third-party entries of apps
/// `installed.json` does not hold (the installed record wins; a name the third-party list holds twice keeps its first
/// position and takes the last value). A failure to read either file is logged and reads as an empty list.
pub fn read_installed(ctx: &LegendaryCtx) -> IndexMap<String, Json> {
    let entries = match read_installed_file(ctx) {
        Ok(entries) => entries,
        Err(failure) => {
            // The TS comment: "disabling log here because its giving false positives on import command".
            ctx.log(
                Level::Error,
                &format!(
                    "Corrupted installed.json file, cannot load installed games {}",
                    failure.as_str()
                ),
            );
            Vec::new()
        }
    };
    with_third_party(ctx, entries)
}

/// [`read_installed`] that does not swallow the failure (91.1-17): `installed.json` that exists and cannot be read as an object is
/// the `Err`, and nothing is logged here (the caller decides what a failed read means). The third-party list is still only appended
/// to a good read.
pub fn try_read_installed(ctx: &LegendaryCtx) -> Result<IndexMap<String, Json>, Failure> {
    Ok(with_third_party(ctx, read_installed_file(ctx)?))
}

fn with_third_party(ctx: &LegendaryCtx, entries: Vec<(String, Json)>) -> IndexMap<String, Json> {
    let mut installed: IndexMap<String, Json> = entries.into_iter().collect();
    let held = installed.len();
    for (name, entry) in third_party::get_installed_games(ctx) {
        // The installed record is the whole entry; a third-party one names only the app and its platform.
        if !matches!(installed.get_index_of(&name), Some(at) if at < held) {
            installed.insert(name, entry);
        }
    }
    installed
}
