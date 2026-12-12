//! `readInfoFile` (library.ts 1499): the `goggame-<appName>.info` file of an installed game, as JSON.

use std::path::Path;

use gamelib_log::{Level, Prefix};
use gamelib_store::json::{self, Json, Num};

use super::log;
use super::overlay::game_info;
use crate::ctx::GogCtx;

/// JavaScript truthiness of a parsed value.
pub(crate) fn is_truthy(value: &Json) -> bool {
    match value {
        Json::Null => false,
        Json::Bool(b) => *b,
        Json::Num(Num::U(n)) => *n != 0,
        Json::Num(Num::I(n)) => *n != 0,
        Json::Num(Num::F(f)) => *f != 0.0 && !f.is_nan(),
        Json::Str(text) => !text.is_empty(),
        Json::Arr(_) | Json::Obj(_) => true,
    }
}

/// Reads `goggame-<app_name>.info` from `install_path` (or, when none is given, from the game's own install folder), under
/// `Contents/Resources` for a macOS install. Answers `None` for an unknown game, no folder, no file, or a file that is not JSON
/// (the last with one fixed error line: the path and the parse text can name the user's folders and the file's content). A file
/// with no `buildId` takes it from `goggame-<app_name>.id` beside it when that is JSON.
pub fn read_info_file(ctx: &GogCtx, app_name: &str, install_path: Option<&str>) -> Option<Json> {
    let game = game_info(ctx, app_name)?;
    let install = game.get("install");
    let install_path = match install_path {
        Some(path) => path.to_string(),
        None => install
            .and_then(|i| i.get("install_path"))
            .and_then(Json::as_str)?
            .to_string(),
    };
    if install_path.is_empty() {
        return None;
    }
    let file_name = format!("goggame-{app_name}.info");
    let mut path = Path::new(&install_path).to_path_buf();
    // Mac games can only be installed on a Mac, so the folder layout is the one of the install, not of this host.
    if install
        .and_then(|i| i.get("platform"))
        .and_then(Json::as_str)
        == Some("osx")
    {
        path = path.join("Contents").join("Resources");
    }
    let info_path = path.join(&file_name);
    if !info_path.exists() {
        return None;
    }
    let parsed = std::fs::read(&info_path)
        .ok()
        .and_then(|bytes| json::parse(&bytes).ok());
    let Some(mut data) = parsed.filter(is_truthy) else {
        log(
            ctx,
            Prefix::Gog,
            Level::Error,
            &format!("Error reading {file_name}, could not complete operation"),
        );
        return None;
    };
    let has_build = data.get("buildId").is_some_and(is_truthy);
    if !has_build {
        let id_path = info_path
            .parent()
            .unwrap_or_else(|| Path::new(""))
            .join(format!("goggame-{app_name}.id"));
        if id_path.exists() {
            let id = std::fs::read(&id_path)
                .ok()
                .and_then(|bytes| json::parse(&bytes).ok());
            match id {
                Some(Json::Obj(fields)) => {
                    if let (Some(build_id), Json::Obj(target)) = (fields.get("buildId"), &mut data)
                    {
                        target.insert_js("buildId", build_id.clone());
                    }
                }
                _ => log(
                    ctx,
                    Prefix::Gog,
                    Level::Error,
                    &format!(
                        "Error reading goggame-{app_name}.id, not adding buildId to game metadata"
                    ),
                ),
            }
        }
    }
    Some(data)
}
