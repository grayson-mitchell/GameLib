//! `installed.json` plus the third-party list, as the TypeScript `refreshInstalled` of `legendary/library.ts`
//! reads them into `installedGames`.
//!
//! `installed.json` belongs to the legendary binary (the `legendary-installed-json` ownership row): this module
//! only reads it. The file is `{ "<app>": { ...entry } }`; its entries are kept as the ordered [`Json`] the
//! store crate parses, so a later reader sees the file's own key order and number text.
//!
//! Quirks copied as recorded (D-15, filed as todos; case ids of golden/library in brackets):
//! - `null` in the file is logged as corrupted (the TS `Object.entries(null)` throws), and a JSON array is keyed
//!   by index (`library--refreshinstalled--null-json-logs-and-is-empty`, `...array-json-is-keyed-by-index`);
//! - a third-party entry replaces an installed one of the same name in place, with only `app_name` and
//!   `platform` (`library--refreshinstalled--third-party-appended-last-wins`).

use gamelib_log::Level;
use gamelib_store::json::Json;
use indexmap::IndexMap;

use super::{read_json, third_party, Failure};
use crate::ctx::{LegendaryCtx, LegendaryPaths};

/// `Object.entries(JSON.parse(text))`: an object's own entries in JavaScript order, an array's entries keyed by
/// index, a string's characters keyed by index, nothing for a number or a boolean, an exception for `null`.
fn object_entries(value: Json) -> Result<Vec<(String, Json)>, Failure> {
    match value {
        Json::Null => Err(Failure::UnexpectedShape),
        Json::Bool(_) | Json::Num(_) => Ok(Vec::new()),
        Json::Str(text) => Ok(text
            .chars()
            .enumerate()
            .map(|(index, c)| (index.to_string(), Json::Str(c.to_string())))
            .collect()),
        Json::Arr(items) => Ok(items
            .into_iter()
            .enumerate()
            .map(|(index, item)| (index.to_string(), item))
            .collect()),
        Json::Obj(fields) => Ok(fields.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
    }
}

/// The entries of `installed.json`: none when the file is absent; none and the failure when it exists and
/// cannot be read as an object (the caller logs it, the TS `Corrupted installed.json file` line).
pub fn read_installed_file(paths: &LegendaryPaths) -> Result<Vec<(String, Json)>, Failure> {
    if !paths.installed_json.exists() {
        return Ok(Vec::new());
    }
    object_entries(read_json(&paths.installed_json)?)
}

/// `refreshInstalled`'s read: the `installed.json` entries in file order, then the third-party entries, as the
/// `Map` the TS builds from them (a name that comes twice keeps its first position and takes the last value).
/// A failure to read either file is logged and reads as an empty list.
pub fn read_installed(ctx: &LegendaryCtx) -> IndexMap<String, Json> {
    let entries = match read_installed_file(&ctx.paths) {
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
    Ok(with_third_party(ctx, read_installed_file(&ctx.paths)?))
}

fn with_third_party(
    ctx: &LegendaryCtx,
    mut entries: Vec<(String, Json)>,
) -> IndexMap<String, Json> {
    entries.extend(third_party::get_installed_games(ctx));
    entries.into_iter().collect()
}
