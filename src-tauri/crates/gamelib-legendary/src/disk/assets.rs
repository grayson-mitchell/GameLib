//! The update check's file half: `installed.json` against `assets.json`, as `listUpdateableGames` compares them
//! once `legendary list` has refreshed `assets.json` (library.ts 391-474).
//!
//! [`updateable_games`] is the pure comparison over the two parsed documents; [`check`] reads the two files,
//! logging a file it cannot read exactly where the TS did. Both log through a callback, so the comparison is
//! testable without a context.
//!
//! JavaScript semantics are kept where the shapes are not what legendary writes (D-15): a platform's `assets` that
//! is not an array, or an asset or installed entry that is `null`, is the TypeError the TS let escape
//! ([`Thrown`]); a version compares with `!==`, so two parsed objects are never equal.
//!
//! Prohibition 1: a line that the TS ended with a JavaScript error object (`Error: ENOENT ...`, `SyntaxError ...`)
//! names the failure by a fixed category instead, and names the file, never its path. The recorded difference is in
//! `golden/library_runner/deltas.json`.

use std::collections::HashSet;

use gamelib_log::Level;
use gamelib_store::json::{Json, Obj};
use serde::Serialize;

use crate::ctx::LegendaryCtx;
use crate::disk::metadata::base_game_of;
use crate::disk::{member, opt_member, read_json, Failure, Thrown};

/// One game of the update list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Updateable {
    pub app_name: String,
    /// The version on offer, for a game and its installed DLC; `None` where the assets name no version.
    pub target: Option<String>,
}

/// `String(value)` for a log argument: what the TS logger prints for a version, which is a string in every file
/// legendary writes. A value that is not text is printed as JavaScript would, and an object or an array by its
/// kind only (the log never carries what a file held).
fn js_text(value: Option<&Json>) -> String {
    match value {
        None => "undefined".to_string(),
        Some(Json::Null) => "null".to_string(),
        Some(Json::Bool(b)) => b.to_string(),
        Some(Json::Num(n)) => n.to_js_text(),
        Some(Json::Str(s)) => s.clone(),
        Some(Json::Arr(_)) => "[array]".to_string(),
        Some(Json::Obj(_)) => "[object]".to_string(),
    }
}

/// `a !== b` of two parsed values: strings, numbers, booleans and `null` by value, `undefined` (absent) equal to
/// itself, and any array or object different from every other (they are distinct objects).
fn strictly_differs(a: Option<&Json>, b: Option<&Json>) -> bool {
    match (a, b) {
        (None, None) => false,
        (Some(Json::Null), Some(Json::Null)) => false,
        (Some(Json::Bool(x)), Some(Json::Bool(y))) => x != y,
        (Some(Json::Str(x)), Some(Json::Str(y))) => x != y,
        (Some(x @ Json::Num(_)), Some(y @ Json::Num(_))) => x.as_f64() != y.as_f64(),
        _ => true,
    }
}

/// `Object.entries(value)` of a parsed document: an object's own entries in order; an array's elements by index
/// (`"0"`, `"1"`, ...); nothing for a string, number or boolean whose entries can never carry a platform (a
/// string's characters have no `platform`); `null` is the TypeError `Object.entries(null)` throws.
fn entries_of(value: &Json) -> Result<Vec<(String, &Json)>, Thrown> {
    match value {
        Json::Obj(fields) => Ok(fields.iter().map(|(k, v)| (k.clone(), v)).collect()),
        Json::Arr(items) => Ok(items
            .iter()
            .enumerate()
            .map(|(i, v)| (i.to_string(), v))
            .collect()),
        Json::Null => Err(Thrown),
        Json::Bool(_) | Json::Num(_) | Json::Str(_) => Ok(Vec::new()),
    }
}

/// The app names that have an update: every platform of `assets` in file order, and within it every installed
/// game of that platform in `installed` order whose `build_version` there differs from the installed `version`.
/// An installed game the platform's assets do not list is warned about and skipped. A game's name is listed once
/// per platform that has a newer build, as in the TS (so an installed game is only ever on its own platform).
pub fn updateable_games(
    installed: &Json,
    assets: &Json,
    log: &mut dyn FnMut(Level, String),
) -> Result<Vec<String>, Thrown> {
    // First go through all our installed games and store their versions (a `Map`: a repeated name keeps its first
    // position and takes the last value, which an object's entries never repeat).
    let mut games: Vec<(String, Option<&Json>, Option<&Json>)> = Vec::new();
    for (app_name, data) in entries_of(installed)? {
        let version = member(Some(data), "version")?;
        let platform = member(Some(data), "platform")?;
        games.push((app_name, version, platform));
    }

    // ...and now go through all games in `assets.json` to get the newest version.
    let mut updateable = Vec::new();
    for (platform, platform_assets) in entries_of(assets)? {
        for (app_name, current_version, installed_platform) in &games {
            if !matches!(installed_platform, Some(Json::Str(p)) if *p == platform) {
                continue;
            }
            // `assets.find(...)`: not a function for anything but an array.
            let Json::Arr(list) = platform_assets else {
                return Err(Thrown);
            };
            let mut current_asset = None;
            for asset in list {
                if matches!(member(Some(asset), "app_name")?, Some(Json::Str(n)) if n == app_name) {
                    current_asset = Some(asset);
                    break;
                }
            }
            let Some(current_asset) = current_asset else {
                log(
                    Level::Warning,
                    format!(
                        "Game with AppName {app_name} is installed but was not found on account"
                    ),
                );
                continue;
            };
            let latest_version = member(Some(current_asset), "build_version")?;
            if strictly_differs(*current_version, latest_version) {
                log(
                    Level::Debug,
                    format!(
                        "Update is available for {app_name}: {} != {}",
                        js_text(*current_version),
                        js_text(latest_version)
                    ),
                );
                updateable.push(app_name.clone());
            }
        }
    }
    Ok(updateable)
}

/// The apps `assets.json` lists for the account, on any platform. Without a readable list nothing is known.
pub struct OwnedApps(Option<HashSet<String>>);

impl OwnedApps {
    pub fn read(ctx: &LegendaryCtx) -> OwnedApps {
        let Ok(Json::Obj(platforms)) = read_json(&ctx.paths.assets_json) else {
            return OwnedApps(None);
        };
        let apps = platforms
            .iter()
            .filter_map(|(_, assets)| assets.as_array())
            .flatten()
            .filter_map(|asset| opt_member(Some(asset), "app_name")?.as_str())
            .map(str::to_string);
        OwnedApps(Some(apps.collect()))
    }

    /// Whether the account has `app`, as far as is known.
    pub fn may_hold(&self, app: &str) -> bool {
        self.0.as_ref().is_none_or(|apps| apps.contains(app))
    }
}

/// `updateable` with each DLC as its installed base game, named once: a DLC has no card to be updated from, and the update
/// of its game updates it.
fn dlc_as_their_games(
    ctx: &LegendaryCtx,
    installed: &Json,
    updateable: Vec<String>,
) -> Vec<String> {
    let mut games: Vec<String> = Vec::new();
    for app in updateable {
        let is_dlc = opt_member(installed.get(&app), "is_dlc") == Some(&Json::Bool(true));
        let base = is_dlc
            .then(|| base_game_of(&ctx.paths, &app))
            .flatten()
            .filter(|base| installed.get(base).is_some());
        let game = base.unwrap_or(app);
        if !games.contains(&game) {
            games.push(game);
        }
    }
    games
}

/// The build version `assets` lists for the installed `app` on its installed platform, when it is a text or a number.
fn offered_build(installed: &Json, assets: &Json, app: &str) -> Option<String> {
    let platform = opt_member(installed.get(app), "platform")?.as_str()?;
    let listed = assets.get(platform)?.as_array()?;
    let asset = listed
        .iter()
        .find(|asset| opt_member(Some(asset), "app_name").and_then(Json::as_str) == Some(app))?;
    let version = opt_member(Some(asset), "build_version")?;
    matches!(version, Json::Str(_) | Json::Num(_)).then(|| js_text(Some(version)))
}

/// `games` with the version on offer of each: the game's build, then ` + <dlc>=<build>` for each installed DLC of it in
/// the order of `installed.json`. Every installed DLC counts, outdated or not, so that the text stays the same when the
/// game was updated and its DLC failed. The text is only compared and logged.
fn with_versions(
    ctx: &LegendaryCtx,
    installed: &Json,
    assets: &Json,
    games: Vec<String>,
) -> Vec<Updateable> {
    // Each installed DLC with the game its metadata names; nothing is read when no game is listed.
    let dlcs: Vec<(&str, String)> = match installed {
        Json::Obj(records) if !games.is_empty() => records
            .iter()
            .filter(|(_, record)| opt_member(Some(record), "is_dlc") == Some(&Json::Bool(true)))
            .filter_map(|(app, _)| Some((app.as_str(), base_game_of(&ctx.paths, app)?)))
            .collect(),
        _ => Vec::new(),
    };
    games
        .into_iter()
        .map(|app_name| {
            let own = offered_build(installed, assets, &app_name);
            let of_dlcs = dlcs
                .iter()
                .filter(|(_, base)| *base == app_name)
                .filter_map(|(dlc, _)| {
                    let build = offered_build(installed, assets, dlc)?;
                    Some(format!("{dlc}={build}"))
                });
            let parts: Vec<String> = own.into_iter().chain(of_dlcs).collect();
            let target = (!parts.is_empty()).then(|| parts.join(" + "));
            Updateable { app_name, target }
        })
        .collect()
}

/// One file of the check: its document, or the warning `Failed to parse games from <file> with: <category>` and an
/// empty object (the TS initial value).
fn read_or_warn(ctx: &LegendaryCtx, path: &std::path::Path, file: &str) -> Json {
    match read_json(path) {
        Ok(document) => document,
        Err(failure) => {
            ctx.log(
                Level::Warning,
                &format!(
                    "Failed to parse games from {file} with: {}",
                    Failure::as_str(failure)
                ),
            );
            Json::Obj(Obj::new())
        }
    }
}

/// The comparison over the two files of the config directory, the whole of `listUpdateableGames` after the run:
/// `installed.json`, then `assets.json`, then the games (an outdated DLC is an update of its game), then the `Found N game(s) to update` line.
/// Each game is answered with the version on offer.
pub fn check(ctx: &LegendaryCtx) -> Result<Vec<Updateable>, Thrown> {
    let installed = read_or_warn(ctx, &ctx.paths.installed_json, "installed.json");
    let assets = read_or_warn(ctx, &ctx.paths.assets_json, "assets.json");
    let updateable = updateable_games(&installed, &assets, &mut |level, text| {
        ctx.log(level, &text)
    })?;
    let updateable = dlc_as_their_games(ctx, &installed, updateable);
    ctx.log(
        Level::Info,
        &format!(
            "Found {} game{} to update",
            updateable.len(),
            if updateable.len() != 1 { "s" } else { "" }
        ),
    );
    Ok(with_versions(ctx, &installed, &assets, updateable))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(text: &str) -> Json {
        gamelib_store::json::parse(text.as_bytes()).unwrap()
    }

    type Outcome = (Result<Vec<String>, Thrown>, Vec<(Level, String)>);

    fn run(installed: &str, assets: &str) -> Outcome {
        let mut lines = Vec::new();
        let got = updateable_games(&doc(installed), &doc(assets), &mut |level, text| {
            lines.push((level, text))
        });
        (got, lines)
    }

    #[test]
    fn a_newer_build_on_the_installed_platform_is_an_update() {
        let (got, lines) = run(
            r#"{"A":{"version":"1","platform":"Windows"},"B":{"version":"2","platform":"Mac"}}"#,
            r#"{"Windows":[{"app_name":"A","build_version":"2"}],"Mac":[{"app_name":"B","build_version":"2"}]}"#,
        );
        assert_eq!(got, Ok(vec!["A".to_string()]));
        assert_eq!(
            lines,
            vec![(
                Level::Debug,
                "Update is available for A: 1 != 2".to_string()
            )]
        );
    }

    #[test]
    fn a_game_the_account_does_not_list_is_warned_about() {
        let (got, lines) = run(
            r#"{"E":{"version":"1","platform":"Windows"}}"#,
            r#"{"Windows":[{"app_name":"A","build_version":"1"}]}"#,
        );
        assert_eq!(got, Ok(Vec::new()));
        assert_eq!(
            lines,
            vec![(
                Level::Warning,
                "Game with AppName E is installed but was not found on account".to_string()
            )]
        );
    }

    #[test]
    fn javascript_shapes_that_threw_still_throw_and_the_rest_never_match() {
        // assets of a matching platform that is not an array: `assets.find` is not a function.
        let (got, _) = run(
            r#"{"A":{"version":"1","platform":"Windows"}}"#,
            r#"{"Windows":"x"}"#,
        );
        assert_eq!(got, Err(Thrown));
        // ...but the same shape on a platform no game is on is never touched.
        let (got, _) = run(
            r#"{"A":{"version":"1","platform":"Mac"}}"#,
            r#"{"Windows":"x"}"#,
        );
        assert_eq!(got, Ok(Vec::new()));
        // an installed entry that is null: `data.version` throws.
        let (got, _) = run(r#"{"A":null}"#, r#"{}"#);
        assert_eq!(got, Err(Thrown));
        // two versions that are objects are never equal.
        let (got, _) = run(
            r#"{"A":{"version":{},"platform":"Windows"}}"#,
            r#"{"Windows":[{"app_name":"A","build_version":{}}]}"#,
        );
        assert_eq!(got, Ok(vec!["A".to_string()]));
        // a missing version on both sides is equal (`undefined !== undefined` is false).
        let (got, _) = run(
            r#"{"A":{"platform":"Windows"}}"#,
            r#"{"Windows":[{"app_name":"A"}]}"#,
        );
        assert_eq!(got, Ok(Vec::new()));
    }
}
