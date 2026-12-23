//! `SideloadLibraryManager` and `SideloadGame.getGameInfo` (`storeManagers/sideload/library.ts` and `games.ts`): the sideloaded
//! games the user added, in key `games` of `sideload_apps/library.json` through the one store owner.
//!
//! **Order of an add** (the TypeScript's, byte for byte): the entry is built from the caller's game; on macOS an `.app` bundle's
//! executable becomes the first file of `Contents/MacOS`; an entry the library already has is edited in place (its own keys
//! kept, the caller's keys replacing them, a key the caller leaves out of the update removed, as spreading `undefined` over it
//! and then writing JSON does), a new one is appended and its shortcuts are added; the list is written back and the renderer is
//! told to refresh. A bundle with no `Contents/MacOS` folder throws before anything is written.
//!
//! **Delta `sideload-shortcut-add-follows-the-stored-game`** (`golden/library/deltas.json`, 92.2 review WR-18): the TypeScript
//! started the shortcut add BEFORE the game was stored, so the shortcut writer read an entry that did not exist yet (the empty
//! sentinel: no app name, an empty title) and every new sideloaded game got a shortcut with no title. Rust stores the game and
//! tells the renderer first, then adds the shortcuts, bounded by [`SHORTCUT_ADD_BOUND`] (the TS fired it and went on; a
//! shortcut writer that hangs must not hold the op), and logs a failure or a timeout as the TS logged a failure.
//!
//! The ops that the library manager never implemented answer what the TypeScript answered and log the same warning.

use std::path::Path;

use gamelib_log::{Level, Prefix};
use gamelib_safety::census::{CensusGame, CensusSource};
use gamelib_store::json::{Json, Obj};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::ctx::{library_store, Platform, SideloadCtx};

/// How long an add waits for the shell's shortcut writer (icon generation, `shortcuts.vdf`) once the game is stored.
pub const SHORTCUT_ADD_BOUND: std::time::Duration = std::time::Duration::from_secs(30);

/// The fixed text of an op whose arguments are not the shape. `add_new_app` also answers it for an empty `app_name`.
pub const BAD_ARGS: &str = "sideload_add_new_app:bad-args";

/// `install` of the game the caller sends: the fields `addNewApp` destructures.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct InstallInput {
    #[serde(default)]
    pub executable: Option<String>,
    #[serde(default)]
    pub platform: Option<String>,
}

/// The `SideloadGameInfo` fields `addNewApp` reads; everything else the caller sends is dropped, as the TypeScript's destructure
/// dropped it.
#[derive(Debug, Clone, Deserialize)]
pub struct SideloadGameInput {
    pub app_name: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub install: InstallInput,
    #[serde(default)]
    pub art_cover: Option<String>,
    #[serde(default)]
    pub art_square: Option<String>,
    #[serde(default)]
    pub is_installed: Option<bool>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default, rename = "browserUrl")]
    pub browser_url: Option<String>,
    #[serde(default, rename = "customUserAgent")]
    pub custom_user_agent: Option<String>,
    #[serde(default, rename = "launchFullScreen")]
    pub launch_full_screen: Option<bool>,
}

fn warn(ctx: &SideloadCtx, text: &str) {
    ctx.log(Prefix::General, Level::Warning, text);
}

/// Node's `path.dirname` on this OS: the census's own, so the stored folder and the census folder of one executable agree
/// (92.2 review IN-15).
pub fn js_dirname(path: &str) -> String {
    gamelib_safety::census::dirname_for(path, cfg!(windows))
}

fn string(value: &str) -> Json {
    Json::Str(value.to_string())
}

/// The entry `addNewApp` builds, in the TypeScript's key order; a key the caller left out is not there (`undefined` is dropped
/// by `JSON.stringify`). Only the keys the update sets are returned as `Some`, so an edit can remove the ones it leaves out.
fn build_entry(input: &SideloadGameInput) -> Vec<(&'static str, Option<Json>)> {
    let mut install = Obj::new();
    if let Some(executable) = &input.install.executable {
        install.insert_js("executable", string(executable));
    }
    if let Some(platform) = &input.install.platform {
        install.insert_js("platform", string(platform));
    }
    install.insert_js("is_dlc", Json::Bool(false));
    vec![
        ("runner", Some(string("sideload"))),
        ("app_name", Some(string(&input.app_name))),
        ("title", input.title.as_deref().map(string)),
        ("install", Some(Json::Obj(install))),
        (
            "folder_name",
            input
                .install
                .executable
                .as_deref()
                .map(|e| string(&js_dirname(e))),
        ),
        ("art_cover", input.art_cover.as_deref().map(string)),
        (
            "is_installed",
            Some(Json::Bool(input.is_installed.unwrap_or(true))),
        ),
        ("art_square", input.art_square.as_deref().map(string)),
        (
            "canRunOffline",
            Some(Json::Bool(
                input.browser_url.as_deref().map_or(true, str::is_empty),
            )),
        ),
        ("browserUrl", input.browser_url.as_deref().map(string)),
        ("description", input.description.as_deref().map(string)),
        (
            "customUserAgent",
            input.custom_user_agent.as_deref().map(string),
        ),
        ("launchFullScreen", input.launch_full_screen.map(Json::Bool)),
    ]
}

/// `readdirSync(<bundle>/Contents/MacOS)[0]`: libuv sorts the names, so the first is the least. `Err` is the text Node threw.
fn first_in_bundle(bundle: &str) -> Result<Option<String>, String> {
    let dir = Path::new(bundle).join("Contents").join("MacOS");
    let entries = std::fs::read_dir(&dir).map_err(|e| {
        let (code, what) = match e.kind() {
            std::io::ErrorKind::NotFound => ("ENOENT", "no such file or directory"),
            std::io::ErrorKind::PermissionDenied => ("EACCES", "permission denied"),
            _ => ("EIO", "i/o error"),
        };
        format!("Error: {code}: {what}, scandir '{}'", dir.display())
    })?;
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    Ok(names.into_iter().next())
}

/// The games array of the library store (the TypeScript's `get('games', [])`).
fn read_games(ctx: &SideloadCtx) -> Result<Vec<Json>, String> {
    let store = library_store(ctx).map_err(|_| "sideload_library:store-unavailable".to_string())?;
    Ok(match store.get("games") {
        Some(Json::Arr(list)) => list,
        _ => Vec::new(),
    })
}

fn write_games(ctx: &SideloadCtx, games: Vec<Json>) -> Result<(), String> {
    let store = library_store(ctx).map_err(|_| "sideload_library:store-unavailable".to_string())?;
    store
        .set("games", Json::Arr(games))
        .map_err(|_| "sideload_library:store-write".to_string())
}

fn app_name_of(entry: &Json) -> Option<&str> {
    match entry {
        Json::Obj(o) => o.get("app_name").and_then(Json::as_str),
        _ => None,
    }
}

/// `SideloadLibraryManager.addNewApp`. `Err` is what the TypeScript threw (the text of the Node error) or a store failure's fixed
/// word; nothing is written then.
///
/// An empty `app_name` is refused with [`BAD_ARGS`] before anything else (92.2 review IN-16). The TypeScript stored such an entry;
/// Rust refuses it, because the safety census (`CensusGame::from_entry`) cannot read a library that holds one, and then every
/// guarded removal in every store answers `known-installs-unreadable`.
pub async fn add_new_app(ctx: &SideloadCtx, input: SideloadGameInput) -> Result<(), String> {
    if input.app_name.is_empty() {
        return Err(BAD_ARGS.to_string());
    }
    let mut entry = build_entry(&input);

    let is_bundle = ctx.platform == Platform::Mac
        && input
            .install
            .executable
            .as_deref()
            .is_some_and(|e| e.ends_with(".app"));
    if is_bundle {
        let bundle = input.install.executable.as_deref().unwrap_or_default();
        if let Some(first) = first_in_bundle(bundle)? {
            let executable = Path::new(bundle)
                .join("Contents")
                .join("MacOS")
                .join(first)
                .to_string_lossy()
                .into_owned();
            if let Some((_, Some(Json::Obj(install)))) =
                entry.iter_mut().find(|(k, _)| *k == "install")
            {
                install.insert_js("executable", Json::Str(executable));
            }
        }
    }

    // 92.3 WR-04: the read, the change and the write are one step under the library lock, so an uninstall that drops another game
    // meanwhile cannot write over this add (or this add over its drop). The lock is released before any `.await`.
    let added = {
        let _guard = ctx.library_guard();
        let mut games = read_games(ctx)?;
        let existing = games
            .iter()
            .position(|g| app_name_of(g) == Some(input.app_name.as_str()));
        let added = apply_entry(&mut games, existing, entry);
        // A new game is stored first, so the shortcut writer reads its entry (delta `sideload-shortcut-add-follows-the-stored-game`).
        write_games(ctx, games)?;
        added
    };
    ctx.send("refreshLibrary", vec![json!("sideload")]);
    if added {
        let added = tokio::time::timeout(
            SHORTCUT_ADD_BOUND,
            ctx.ports().add_shortcuts(&input.app_name),
        )
        .await;
        let failure = match added {
            Ok(Ok(())) => None,
            Ok(Err(error)) => Some(error),
            Err(_) => Some("timed out".to_string()),
        };
        if let Some(error) = failure {
            warn(
                ctx,
                &format!(
                    "Could not add shortcuts for {} Error: {error}",
                    input.app_name
                ),
            );
        }
    }
    Ok(())
}

/// The entry applied to `games`: an app the library has (`existing`) is edited in place (`{ ...current, ...game }`), a new one is
/// appended. Answers whether it was new.
fn apply_entry(
    games: &mut Vec<Json>,
    existing: Option<usize>,
    entry: Vec<(&'static str, Option<Json>)>,
) -> bool {
    match existing {
        // Edit the app in place: `{ ...current, ...game }`.
        Some(at) => {
            if let Json::Obj(current) = &mut games[at] {
                for (key, value) in entry {
                    match value {
                        Some(value) => {
                            current.insert_js(key, value);
                        }
                        None => {
                            current.remove(key);
                        }
                    }
                }
            }
            false
        }
        None => {
            let mut object = Obj::new();
            for (key, value) in entry {
                if let Some(value) = value {
                    object.insert_js(key, value);
                }
            }
            games.push(Json::Obj(object));
            true
        }
    }
}

/// `SideloadLibraryManager.getListOfGames`.
pub fn list_of_games(ctx: &SideloadCtx) -> Result<Vec<Value>, String> {
    Ok(read_games(ctx)?.iter().map(Json::to_value).collect())
}

/// `SideloadGame.getGameInfo`: the library's entry for the app, or `{}` for an app it lacks.
pub fn game_info(ctx: &SideloadCtx, app_name: &str) -> Value {
    match read_games(ctx) {
        Ok(games) => games
            .iter()
            .find(|g| app_name_of(g) == Some(app_name))
            .map_or_else(|| json!({}), Json::to_value),
        Err(_) => json!({}),
    }
}

/// `SideloadLibraryManager.getGameInfo`: the manager never implemented it; it answers an empty, uninstalled stub.
pub fn manager_game_info(ctx: &SideloadCtx) -> Value {
    warn(
        ctx,
        "getGameInfo not implemented on Sideload Library Manager",
    );
    json!({
        "app_name": "",
        "runner": "sideload",
        "art_cover": "",
        "art_square": "",
        "install": {},
        "is_installed": false,
        "title": "",
        "canRunOffline": false,
    })
}

/// The inert operations of the library manager: each logs the TypeScript's warning and answers its fixed value.
pub fn not_implemented(ctx: &SideloadCtx, what: &str) {
    warn(
        ctx,
        &format!("{what} not implemented on Sideload Library Manager"),
    );
}

/// `refresh`, `installState`, `changeGameInstallPath`, `getInstallInfo`, `changeVersionPinnedStatus`.
pub fn refresh(ctx: &SideloadCtx) -> Value {
    not_implemented(ctx, "refresh");
    Value::Null
}

pub fn install_state(ctx: &SideloadCtx) {
    not_implemented(ctx, "installState");
}

pub fn change_game_install_path(ctx: &SideloadCtx) {
    not_implemented(ctx, "changeGameInstallPath");
}

pub fn get_install_info(ctx: &SideloadCtx) -> Value {
    not_implemented(ctx, "getInstallInfo");
    Value::Null
}

pub fn change_version_pinned_status(ctx: &SideloadCtx) {
    not_implemented(ctx, "changeVersionPinnedStatus");
}

/// `listUpdateableGames`.
pub fn list_updateable_games(ctx: &SideloadCtx) -> Vec<String> {
    not_implemented(ctx, "listUpdateableGames");
    Vec::new()
}

/// `runRunnerCommand`: an empty result.
pub fn run_runner_command(ctx: &SideloadCtx) -> Value {
    not_implemented(ctx, "runRunnerCommand");
    json!({ "stdout": "", "stderr": "" })
}

/// `getLaunchOptions`: none, and no warning.
pub fn get_launch_options() -> Vec<Value> {
    Vec::new()
}

/// The runner key every sideload census key starts with.
pub const CENSUS_RUNNER: &str = "sideload";

/// The census view of a list of library entries, or the first malformed entry's `Err`. A sideloaded entry carries no install
/// path, only `install.executable`, so its folder is `dirname(executable)` (the folder `SideloadGame.uninstall` removes).
pub fn census_games(entries: &[Json]) -> Result<Vec<CensusGame>, String> {
    let values: Vec<Value> = entries.iter().map(Json::to_value).collect();
    CensusGame::from_entries(CENSUS_RUNNER, &values)
}

/// The sideloaded games (key `games` of `sideload_apps/library.json`) as a census source. A store that cannot be opened answers
/// `Err`, so the census answers `None` (fail closed, as the TypeScript's throwing `getListOfGames` did).
pub struct SideloadCensus<'a>(pub &'a SideloadCtx);

impl CensusSource for SideloadCensus<'_> {
    fn runner(&self) -> &str {
        CENSUS_RUNNER
    }

    fn games(&self) -> Result<Vec<CensusGame>, String> {
        census_games(&read_games(self.0)?)
    }
}

#[cfg(test)]
mod census_tests {
    use super::*;
    use gamelib_safety::census::source_known_installs;

    struct Listed(Vec<CensusGame>);
    impl CensusSource for Listed {
        fn runner(&self) -> &str {
            CENSUS_RUNNER
        }
        fn games(&self) -> Result<Vec<CensusGame>, String> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn a_sideload_folder_is_the_dirname_of_its_executable() {
        let entries: Vec<Json> = [
            json!({"app_name": "sideA", "is_installed": true,
                   "install": {"executable": "/sideload/Game/game.exe"}}),
            json!({"app_name": "off", "is_installed": false,
                   "install": {"executable": "/sideload/Off/off.exe"}}),
            json!({"app_name": "bare", "is_installed": true, "install": {}}),
        ]
        .into_iter()
        .map(Json::from)
        .collect();
        let source = Listed(census_games(&entries).unwrap());
        let known = source_known_installs(&source, None).unwrap();
        let pairs: Vec<_> = known
            .iter()
            .map(|k| (k.key.as_str(), k.path.as_str()))
            .collect();
        assert_eq!(pairs, vec![("sideload:sideA", "/sideload/Game")]);
    }

    #[test]
    fn an_entry_with_no_app_name_makes_the_list_unreadable() {
        let entries = vec![Json::from(json!({"is_installed": true}))];
        assert!(census_games(&entries).is_err());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_folder_is_cut_as_node_cuts_it() {
        for (path, folder) in [
            ("/a//b", "/a/"),
            ("/a/./b", "/a/."),
            ("b", "."),
            ("", "."),
            ("/", "/"),
        ] {
            assert_eq!(super::js_dirname(path), folder, "{path:?}");
        }
    }
}
