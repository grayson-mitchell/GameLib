//! Loading nile's own files into the library (`NileLibraryManager.loadGamesInAccount`, `nileInstallFields`,
//! `refreshInstalled`, `getGameInfo`, `getInstallMetadata`, `removeFromInstalledConfig`; library.ts 38-155, 311-396), 92.2-17,
//! D-13.
//!
//! **The two files.** nile keeps the account's games in `library.json` and the installed ones in `installed.json`, both under
//! [`crate::ctx::NilePaths::nile_config`]. `installed.json` is a list of records `{ id, version, path, size }`; the library
//! entry of a game is built from `library.json`'s `product` and the installed record of the same id, exactly as the TypeScript
//! builds it, key for key and in the same order, so `nile_library` holds the bytes the TS wrote.
//!
//! **Memory.** `loadGamesInAccount` only ever sets entries (an entry nile dropped from `library.json` stays until the process
//! ends); `refreshInstalled` clears the installed map and reads the file again. Both are kept as they were. The entries and the
//! records are [`Json`] (ordered), so a record written back to `installed.json` keeps the order nile wrote it in.
//!
//! **Where Rust differs from the TS** (each a named delta in `golden/library/deltas.json`):
//!
//! - `nile-corrupt-installed-json-log-has-no-parser-text`: the TS logged `Corrupted installed.json file, cannot load
//!   installed games` followed by the V8 error (`SyntaxError: Unexpected end of JSON input`); Rust logs the first sentence
//!   only (a parser's text can quote the file);
//! - `nile-corrupt-library-json-is-logged-not-thrown`: a `library.json` that is not a JSON list made the TS throw out of
//!   `loadGamesInAccount` (and so out of `refresh`); Rust logs one fixed line and loads nothing. No recorded case;
//! - `nile-fuel-json-read-error-has-no-parser-text`: see [`super::fuel`].

use std::path::Path;

use gamelib_info::js::remove_special_characters;
use gamelib_info::sysinfo::format::filesize;
use gamelib_log::Level;
use gamelib_store::atomic::{write_atomic, Durability};
use gamelib_store::json::{parse, to_compact_bytes, Json, Num, Obj};

use super::{log, Change, LibraryInner};
use crate::ctx::NileCtx;
use crate::mirror::commit;

/// A [`Json`] string.
pub(crate) fn text(value: &str) -> Json {
    Json::Str(value.to_string())
}

/// A [`Json`] array of nothing (`[]`).
pub(crate) fn empty_list() -> Json {
    Json::Arr(Vec::new())
}

/// `isDeepStrictEqual` over parsed values: object key order does not matter, a number is its value.
pub(crate) fn deep_equal(a: &Json, b: &Json) -> bool {
    match (a, b) {
        (Json::Obj(a), Json::Obj(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, value)| b.get(key).is_some_and(|other| deep_equal(value, other)))
        }
        (Json::Arr(a), Json::Arr(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| deep_equal(x, y))
        }
        (Json::Num(_), Json::Num(_)) => a.as_f64() == b.as_f64(),
        _ => a == b,
    }
}

/// JS truthiness of a parsed value (`undefined` is `None`).
fn truthy(value: Option<&Json>) -> bool {
    match value {
        None | Some(Json::Null) => false,
        Some(Json::Bool(b)) => *b,
        Some(Json::Num(n)) => match n {
            Num::U(n) => *n != 0,
            Num::I(n) => *n != 0,
            Num::F(f) => *f != 0.0 && !f.is_nan(),
        },
        Some(Json::Str(s)) => !s.is_empty(),
        Some(Json::Arr(_) | Json::Obj(_)) => true,
    }
}

/// `a || b` over possibly absent values.
fn or<'a>(a: Option<&'a Json>, b: Option<&'a Json>) -> Option<&'a Json> {
    if truthy(a) {
        a
    } else {
        b
    }
}

/// Sets `key` unless the value is absent: `JSON.stringify` drops a key whose value is `undefined`.
fn put(entry: &mut Obj, key: &str, value: Option<&Json>) {
    if let Some(value) = value {
        entry.insert_js(key, value.clone());
    }
}

fn member<'a>(value: Option<&'a Json>, key: &str) -> Option<&'a Json> {
    value.and_then(Json::as_object).and_then(|o| o.get(key))
}

/// The `id` of an installed record, when it holds one.
pub(crate) fn record_id(record: &Json) -> Option<&str> {
    record.get("id").and_then(Json::as_str)
}

/// `nileInstallFields`: the `install` object and the `is_installed` flag of a library entry, from the game's installed
/// record (none when it is not installed).
pub fn nile_install_fields(info: Option<&Json>) -> (Json, bool) {
    let Some(info) = info else {
        return (Json::Obj(Obj::new()), false);
    };
    // For some time `size` was undefined in installed.json: `getFileSize(info.size ?? 0)`.
    let size = member(Some(info), "size")
        .and_then(Json::as_f64)
        .unwrap_or(0.0);
    let mut install = Obj::new();
    put(&mut install, "install_path", member(Some(info), "path"));
    install.insert_js("install_size", text(&filesize(size, true)));
    put(&mut install, "version", member(Some(info), "version"));
    // Amazon Games only supports Windows.
    install.insert_js("platform", text("Windows"));
    (Json::Obj(install), true)
}

/// What reading `installed.json` found.
pub(crate) enum InstalledFile {
    /// There is no file.
    Missing,
    /// The file is not a JSON list.
    Corrupt,
    /// The records, in file order.
    Records(Vec<Json>),
}

/// Reads `installed.json`. Nothing is logged here.
pub(crate) fn read_installed_file(path: &Path) -> InstalledFile {
    let Ok(bytes) = std::fs::read(path) else {
        return if path.exists() {
            InstalledFile::Corrupt
        } else {
            InstalledFile::Missing
        };
    };
    match parse(&bytes) {
        Ok(Json::Arr(records)) => InstalledFile::Records(records),
        _ => InstalledFile::Corrupt,
    }
}

/// The line logged for an `installed.json` that cannot be read (delta
/// `nile-corrupt-installed-json-log-has-no-parser-text`).
pub(crate) const CORRUPT_INSTALLED: &str =
    "Corrupted installed.json file, cannot load installed games";

/// The line logged when `installed.json` could not be written: a write problem, never reported as a corrupt file.
pub(crate) const UNWRITABLE_INSTALLED: &str = "Could not write installed.json";

/// Writes `installed.json` atomically (a sibling temp file renamed over it, through the store crate's one atomic writer), so
/// a crash, a full disk or a concurrent nile never leaves a truncated file the readers would then call corrupt (92.2 review
/// WR-07). `false`, after logging [`UNWRITABLE_INSTALLED`], when it could not be written; the file is then as it was.
pub(crate) fn write_installed_file(ctx: &NileCtx, records: Vec<Json>) -> bool {
    let bytes = to_compact_bytes(&Json::Arr(records));
    match write_atomic(&ctx.paths.installed_json, &bytes, Durability::Synced) {
        Ok(()) => true,
        Err(_) => {
            log(ctx, Level::Error, UNWRITABLE_INSTALLED);
            false
        }
    }
}

/// `getInstallMetadata`: the record of `app_name` in `installed.json`, read from the file.
pub fn get_install_metadata(ctx: &NileCtx, app_name: &str) -> Option<Json> {
    match read_installed_file(&ctx.paths.installed_json) {
        InstalledFile::Missing => None,
        InstalledFile::Corrupt => {
            log(ctx, Level::Error, CORRUPT_INSTALLED);
            None
        }
        InstalledFile::Records(records) => records
            .into_iter()
            .find(|record| record_id(record) == Some(app_name)),
    }
}

/// `refreshInstalled`: the installed map is cleared and read from `installed.json` again. One mirror frame names what
/// moved.
pub fn refresh_installed(ctx: &NileCtx) {
    commit(ctx, refresh_installed_change(ctx));
}

/// [`refresh_installed`] without the frame: the caller commits (a write that does more than this commits once).
pub(crate) fn refresh_installed_change(ctx: &NileCtx) -> Change {
    let read = read_installed_file(&ctx.paths.installed_json);
    if matches!(read, InstalledFile::Corrupt) {
        log(ctx, Level::Error, CORRUPT_INSTALLED);
    }
    let mut state = ctx.library().lock();
    let before = std::mem::take(&mut state.installed);
    if let InstalledFile::Records(records) = read {
        for record in records {
            if let Some(id) = record_id(&record).map(str::to_string) {
                state.installed.insert(id, record);
            }
        }
    }
    installed_change(&before, &state.installed)
}

/// What moved between two installed maps.
pub(crate) fn installed_change(
    before: &indexmap::IndexMap<String, Json>,
    after: &indexmap::IndexMap<String, Json>,
) -> Change {
    let mut change = Change::default();
    for (id, record) in after {
        if before.get(id) != Some(record) {
            change.installed(id);
        }
    }
    for id in before.keys() {
        if !after.contains_key(id) {
            change.removed_installed(id);
        }
    }
    // Only a new order is more than an incremental frame can say: what is kept keeps its relative order and what is new
    // comes after it, or applying the frame to the mirror's copy would not leave this map.
    let mut expected: Vec<&String> = before.keys().filter(|k| after.contains_key(*k)).collect();
    expected.extend(after.keys().filter(|k| !before.contains_key(*k)));
    if expected != after.keys().collect::<Vec<_>>() {
        change.full = true;
    }
    change
}

/// One `library.json` entry as the library holds it: `loadGamesInAccount`'s object, key for key.
fn library_entry(
    game: &Json,
    installed: &indexmap::IndexMap<String, Json>,
) -> Option<(String, Json)> {
    let product = member(Some(game), "product")?;
    let id = member(Some(product), "id")?.as_str()?.to_string();
    let title = member(Some(product), "title");
    let detail = member(Some(product), "productDetail");
    let details = member(detail, "details");
    let icon = member(detail, "iconUrl");
    let (install, is_installed) = nile_install_fields(installed.get(&id));
    // The save folder name nile makes: `removeSpecialcharacters(title ?? '')`.
    let folder = match title {
        None | Some(Json::Null) => String::new(),
        Some(Json::Str(title)) => remove_special_characters(title),
        Some(other) => remove_special_characters(&text_of(other)),
    };
    let bg1 = member(details, "backgroundUrl1");
    let bg2 = member(details, "backgroundUrl2");

    let mut entry = Obj::new();
    entry.insert_js("app_name", text(&id));
    put(&mut entry, "art_cover", or(bg2, icon));
    put(&mut entry, "art_logo", member(details, "logoUrl"));
    put(&mut entry, "art_background", or(bg1, bg2));
    put(&mut entry, "art_square", icon);
    // Amazon Games only has offline games.
    entry.insert_js("canRunOffline", Json::Bool(true));
    entry.insert_js("install", install);
    entry.insert_js("folder_name", text(&folder));
    entry.insert_js("is_installed", Json::Bool(is_installed));
    entry.insert_js("runner", text("nile"));
    match title {
        None | Some(Json::Null) => entry.insert_js("title", text("???")),
        Some(title) => entry.insert_js("title", title.clone()),
    };
    put(
        &mut entry,
        "description",
        member(details, "shortDescription"),
    );
    put(&mut entry, "developer", member(details, "developer"));
    let mut extra = Obj::new();
    extra.insert_js("reqs", empty_list());
    put(&mut extra, "genres", member(details, "genres"));
    put(&mut extra, "releaseDate", member(details, "releaseDate"));
    entry.insert_js("extra", Json::Obj(extra));
    entry.insert_js("is_linux_native", Json::Bool(false));
    entry.insert_js("is_mac_native", Json::Bool(false));
    Some((id, Json::Obj(entry)))
}

/// The JS text of a non-string title (`String(value)`), for the folder name only.
fn text_of(value: &Json) -> String {
    match value {
        Json::Num(n) => n.to_js_text(),
        Json::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

/// `loadGamesInAccount`: every game of `library.json` is set in the library map (a game already there keeps its place and
/// takes the new entry). No file is nothing to load. One mirror frame names what moved.
pub fn load_games_in_account(ctx: &NileCtx) {
    commit(ctx, load_games_change(ctx));
}

/// [`load_games_in_account`] without the frame.
pub(crate) fn load_games_change(ctx: &NileCtx) -> Change {
    let path = &ctx.paths.library_json;
    let Ok(bytes) = std::fs::read(path) else {
        if path.exists() {
            log(ctx, Level::Error, UNREADABLE_LIBRARY);
        }
        return Change::default();
    };
    let Ok(Json::Arr(games)) = parse(&bytes) else {
        log(ctx, Level::Error, UNREADABLE_LIBRARY);
        return Change::default();
    };
    let mut state = ctx.library().lock();
    set_games(&mut state, &games)
}

/// The line logged for a `library.json` that is not a JSON list (delta `nile-corrupt-library-json-is-logged-not-thrown`).
pub(crate) const UNREADABLE_LIBRARY: &str = "Could not read library.json: it is not a JSON list";

/// Sets the entries of `games` into the library map; the answer names the ones that are new or differ.
pub(crate) fn set_games(state: &mut LibraryInner, games: &[Json]) -> Change {
    let mut change = Change::default();
    for game in games {
        let Some((id, entry)) = library_entry(game, &state.installed) else {
            continue;
        };
        if state.library.get(&id) != Some(&entry) {
            change.game(&id);
        }
        state.library.insert(id, entry);
    }
    change
}

/// `getGameInfo`: the entry in memory, or (with `force_reload`, or when it is not there) the installed map and the library
/// are read from nile's files again first.
pub fn get_game_info(ctx: &NileCtx, app_name: &str, force_reload: bool) -> Option<Json> {
    if !force_reload {
        if let Some(entry) = ctx.library().lock().library.get(app_name) {
            return Some(entry.clone());
        }
    }
    log(
        ctx,
        Level::Info,
        &format!("Loading {app_name} from metadata files"),
    );
    super::reload(ctx);
    let found = ctx.library().lock().library.get(app_name).cloned();
    if found.is_none() {
        log(
            ctx,
            Level::Error,
            &format!("Could not find game with id {app_name} in user's library"),
        );
    }
    found
}

/// `removeFromInstalledConfig`: the installed map is cleared and the game's record is dropped from `installed.json`.
pub fn remove_from_installed_config(ctx: &NileCtx, app_name: &str) {
    commit(ctx, remove_from_installed_config_change(ctx, app_name));
}

fn remove_from_installed_config_change(ctx: &NileCtx, app_name: &str) -> Change {
    let before = std::mem::take(&mut ctx.library().lock().installed);
    let mut change = Change::default();
    for id in before.keys() {
        change.removed_installed(id);
    }
    let path = &ctx.paths.installed_json;
    match read_installed_file(path) {
        InstalledFile::Missing => {}
        InstalledFile::Corrupt => log(ctx, Level::Error, CORRUPT_INSTALLED),
        InstalledFile::Records(records) => {
            let kept: Vec<Json> = records
                .into_iter()
                .filter(|record| record_id(record) != Some(app_name))
                .collect();
            write_installed_file(ctx, kept);
        }
    }
    change
}
