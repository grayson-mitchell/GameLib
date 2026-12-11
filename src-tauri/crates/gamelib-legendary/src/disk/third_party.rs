//! `<config>/third-party-installed.json`: the games a third-party launcher (EA app, Ubisoft Connect) owns,
//! which GameLib records as installed so the library shows them. The TypeScript `thirdParty.ts`, byte for byte:
//! the file is `JSON.stringify([[appName, platform], ...])`, no spaces and no trailing newline.
//!
//! This is the one file this crate writes under legendary's config directory: `installed.json` and every other
//! file there belong to the binary (the `legendary-installed-json` ownership row).
//!
//! Quirks the TS had and this port fixed (91.1-18, each a named delta in `golden/*/deltas.json` and a closed todo;
//! case ids of golden/library in brackets):
//! - removing an app that is not in the list removed the LAST entry, because `findIndex` answers -1 and
//!   `splice(-1, 1)` drops the final element; now the list is left alone
//!   (`library--thirdparty--remove-an-absent-app-drops-the-last-entry`, `third-party-remove-of-an-absent-app-drops-the-last-entry`);
//! - a removal from a file that cannot be read wrote `[]`; now the file is not rewritten
//!   (`...remove-from-a-corrupt-file-empties-it`, `...remove-from-an-absent-file-writes-an-empty-list`);
//! - adding an app twice recorded it twice; now an entry already listed is not added again
//!   (`library--thirdparty--add-twice-duplicates-the-entry`, `third-party-add-duplicates-and-overwrites-a-corrupt-list`);
//! - an add to a file that could not be read started a list of one entry and overwrote the rest; now the unreadable
//!   file is moved aside to `third-party-installed.json.corrupt` first (`...add-to-a-corrupt-file-overwrites-it`);
//! - the write truncated and then wrote, so a crash between the two left an empty file, which the next read logged as
//!   corrupt; now the bytes go to a temp file next to the list and are renamed over it
//!   (`third-party-write-is-not-atomic`).
//!
//! A log line where the TS ended it with the JavaScript error object keeps its prefix (with or without the
//! colon, as each TS call spells it) and ends with a fixed failure category (Prohibition 1,
//! `golden/library/deltas.json`).

use gamelib_log::Level;
use gamelib_store::atomic::{write_atomic, Durability};
use gamelib_store::json::{self, Json, Obj};

use super::{Failure, Thrown};
use crate::ctx::{LegendaryCtx, LegendaryPaths};

/// The values `array.push(...parsed)` spreads: an array's items, a string's characters, an exception for anything
/// else (`TypeError: ... is not iterable`).
fn spread(value: Json) -> Result<Vec<Json>, Failure> {
    match value {
        Json::Arr(items) => Ok(items),
        Json::Str(text) => Ok(text.chars().map(|c| Json::Str(c.to_string())).collect()),
        _ => Err(Failure::UnexpectedShape),
    }
}

/// The first two values of what `([app_name, platform]) =>` destructures: an array's first two items, a string's
/// first two characters, an exception for anything else.
fn destructure(item: &Json) -> Result<(Option<Json>, Option<Json>), Failure> {
    match item {
        Json::Arr(items) => Ok((items.first().cloned(), items.get(1).cloned())),
        Json::Str(text) => {
            let mut chars = text.chars();
            Ok((
                chars.next().map(|c| Json::Str(c.to_string())),
                chars.next().map(|c| Json::Str(c.to_string())),
            ))
        }
        _ => Err(Failure::UnexpectedShape),
    }
}

/// `getInstalledGames`: `[app_name, { app_name, platform }]` per recorded entry, in file order. An absent file is
/// an empty list; a file that cannot be read, or is not a list of pairs, logs the warning and is an empty list. An
/// entry whose name is not text is a JavaScript `Map` key no app name can ever find, so it is left out.
pub fn get_installed_games(ctx: &LegendaryCtx) -> Vec<(String, Json)> {
    let path = &ctx.paths.third_party_installed_json;
    if !path.exists() {
        return Vec::new();
    }
    let read = || -> Result<Vec<(String, Json)>, Failure> {
        let Json::Arr(items) = super::read_json(path)? else {
            return Err(Failure::UnexpectedShape);
        };
        let mut games = Vec::new();
        for item in &items {
            let (app_name, platform) = destructure(item)?;
            if let Some(Json::Str(name)) = app_name {
                let mut entry = Obj::new();
                entry.insert_js("app_name", Json::Str(name.clone()));
                if let Some(platform) = platform {
                    entry.insert_js("platform", platform);
                }
                games.push((name, Json::Obj(entry)));
            }
        }
        Ok(games)
    };
    match read() {
        Ok(games) => games,
        Err(failure) => {
            ctx.log(
                Level::Warning,
                &format!(
                    "Failed to read third-party-installed.json {}",
                    failure.as_str()
                ),
            );
            Vec::new()
        }
    }
}

/// The recorded list as `readFile` + `JSON.parse` + `push(...)` reads it.
fn read_list(paths: &LegendaryPaths) -> Result<Vec<Json>, Failure> {
    spread(super::read_json(&paths.third_party_installed_json)?)
}

/// `JSON.stringify(list)` into the file: the store's atomic writer puts the bytes in a temp file beside the list and
/// renames it over the list, so a crash leaves the old list or the new one, never an empty file. The config
/// directory must already exist (legendary made it; the TS `writeFile` failed in a missing one too). The failure is
/// logged, never returned: the TS logs the error and resolves.
fn write_list(ctx: &LegendaryCtx, list: Vec<Json>, colon: &str) {
    let bytes = json::to_compact_bytes(&Json::Arr(list));
    let path = &ctx.paths.third_party_installed_json;
    let written = match path.parent() {
        Some(dir) if dir.is_dir() => write_atomic(path, &bytes, Durability::Synced).is_ok(),
        _ => false,
    };
    if !written {
        ctx.log(
            Level::Error,
            &format!("Failed to write third-party-installed.json{colon} unwritable"),
        );
    }
}

/// The file a list that cannot be read is moved to, beside the list, before an add starts a new one.
const ASIDE_NAME: &str = "third-party-installed.json.corrupt";

/// Whether `entry` is exactly `[appName, platform]`.
fn is_pair(entry: &Json, app_name: &str, platform: &str) -> bool {
    matches!(
        entry,
        Json::Arr(items)
            if matches!(items.first(), Some(Json::Str(name)) if name == app_name)
                && matches!(items.get(1), Some(Json::Str(p)) if p == platform)
    )
}

/// `addInstalledGame(paths, appName, platform)`: appends `[appName, platform]` to the recorded list and writes it,
/// unless that exact entry is already listed (nothing is written then). A list that cannot be read is not
/// overwritten: the file is moved aside to `third-party-installed.json.corrupt` (an earlier one is replaced), the
/// warning is logged as recorded and a new list of one entry is started; when the file cannot be moved, nothing is
/// written.
pub fn add_installed_game(ctx: &LegendaryCtx, app_name: &str, platform: &str) {
    let mut list = Vec::new();
    let path = &ctx.paths.third_party_installed_json;
    if path.exists() {
        match read_list(&ctx.paths) {
            Ok(items) => list = items,
            Err(failure) => {
                ctx.log(
                    Level::Warning,
                    &format!(
                        "Failed to read third-party-installed.json {}",
                        failure.as_str()
                    ),
                );
                if std::fs::rename(path, path.with_file_name(ASIDE_NAME)).is_err() {
                    ctx.log(
                        Level::Error,
                        "Failed to move the unreadable third-party-installed.json aside, so it was not changed",
                    );
                    return;
                }
            }
        }
    }
    if list.iter().any(|entry| is_pair(entry, app_name, platform)) {
        return;
    }
    list.push(Json::Arr(vec![
        Json::Str(app_name.to_string()),
        Json::Str(platform.to_string()),
    ]));
    write_list(ctx, list, "");
}

/// `a[0] === appName` for one recorded entry: an exception for `null`, `undefined` (no match) for a value with no
/// such member.
fn entry_is(entry: &Json, app_name: &str) -> Result<bool, Thrown> {
    Ok(match entry {
        Json::Null => return Err(Thrown),
        Json::Arr(items) => matches!(items.first(), Some(Json::Str(name)) if name == app_name),
        // `"text"[0]` is the first character.
        Json::Str(text) => text
            .chars()
            .next()
            .is_some_and(|c| c.to_string() == app_name),
        Json::Obj(fields) => matches!(fields.get("0"), Some(Json::Str(name)) if name == app_name),
        Json::Bool(_) | Json::Num(_) => false,
    })
}

/// `removeInstalledGame(paths, appName)`: removes the entry for `appName` and writes the list. An app that is
/// not in the list changes nothing: the file is not rewritten (the TS dropped the LAST entry, `splice(-1, 1)`,
/// `legendary-third-party-remove-of-an-absent-app-drops-the-last-entry`), and a file that cannot be read is
/// logged and left as it is (the TS wrote `[]` over it). A `null` entry in the file is an exception in the TS
/// (the promise rejects) and writes nothing.
pub fn remove_installed_game(ctx: &LegendaryCtx, app_name: &str) -> Result<(), Thrown> {
    let mut list = match read_list(&ctx.paths) {
        Ok(items) => items,
        Err(failure) => {
            ctx.log(
                Level::Warning,
                &format!(
                    "Failed to read third-party-installed.json: {}",
                    failure.as_str()
                ),
            );
            return Ok(());
        }
    };
    let mut index = None;
    for (i, entry) in list.iter().enumerate() {
        if entry_is(entry, app_name)? {
            index = Some(i);
            break;
        }
    }
    let Some(index) = index else {
        return Ok(());
    };
    list.remove(index);
    write_list(ctx, list, ":");
    Ok(())
}
