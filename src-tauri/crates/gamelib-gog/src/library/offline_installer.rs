//! `checkForOfflineInstallerChanges` and `listInstalledProducts` (library.ts 481-550, 1470-1493): a game can be changed outside
//! GameLib (an offline installer run over it, DLC added, an update applied), and its `goggame-<id>.info` files are what says so.
//! The check brings the installed record (and the gogdl manifest beside it) back in line with the folder.
//!
//! It runs at the head of each installed game's load while online ([`super::load_local`]), and on demand
//! (`gog_check_offline_installer`, after a wine tool ran over a GOG game). It changes the in-memory installed record only; a
//! load persists the installed list afterwards, as the TS did, and a check run alone persists nothing.

use std::path::Path;

use gamelib_launch::runner::call_runner::RunnerHost;
use gamelib_log::{Level, Prefix};
use gamelib_store::json::{self, Json};

use super::info_file::{is_truthy, read_info_file};
use super::log;
use super::manifest::{create_missing_gogdl_manifest, manifest_path, write_manifest};
use super::overlay::object;
use crate::auth::credentials;
use crate::command::Secret;
use crate::ctx::GogCtx;

/// The product id of a file named `goggame-<digits>.info`: the first place in the name where that pattern matches, as the JS
/// `file.match(..)` of it finds it (unanchored; the digits are ASCII, a `.` before `info` is a literal dot).
fn product_id_of(file: &str) -> Option<&str> {
    const PREFIX: &str = "goggame-";
    let mut from = 0;
    while let Some(at) = file[from..].find(PREFIX) {
        let start = from + at + PREFIX.len();
        let rest = &file[start..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && rest[digits..].starts_with(".info") {
            return Some(&rest[..digits]);
        }
        from += at + 1;
    }
    None
}

/// `listInstalledProducts(appName)`: the product ids of the `goggame-<id>.info` files in the install (under
/// `Contents/Resources` for a macOS one), in directory order, with repeats as the files give them.
pub fn list_installed_products(ctx: &GogCtx, app_name: &str) -> Vec<String> {
    let Some(record) = ctx.library().lock().installed_games.get(app_name).cloned() else {
        return Vec::new();
    };
    let Some(install_path) = record.get("install_path").and_then(Json::as_str) else {
        return Vec::new();
    };
    let mut root = Path::new(install_path).to_path_buf();
    if record.get("platform").and_then(Json::as_str) == Some("osx") {
        root = root.join("Contents").join("Resources");
    }
    if !root.exists() {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            entry
                .file_name()
                .to_str()
                .and_then(product_id_of)
                .map(str::to_string)
        })
        .collect()
}

/// Replaces the installed record of `app_name` with `edit` applied to what the map holds now, and sets `changed`.
fn update_record(
    ctx: &GogCtx,
    app_name: &str,
    changed: &mut bool,
    edit: impl FnOnce(&mut json::Obj),
) {
    let mut state = ctx.library().lock();
    let Some(Json::Obj(mut record)) = state.installed_games.get(app_name).cloned() else {
        return;
    };
    edit(&mut record);
    state
        .installed_games
        .insert(app_name.to_string(), Json::Obj(record));
    *changed = true;
}

/// The DLC ids a record lists, as the strings they are.
fn installed_dlcs(record: &Json) -> Vec<String> {
    record
        .get("installedDLCs")
        .and_then(Json::as_array)
        .unwrap_or(&[])
        .iter()
        .filter_map(|dlc| dlc.as_str().map(str::to_string))
        .collect()
}

/// `HGLdlcs` of the gogdl manifest set to `dlcs`. A manifest that is not there is left alone; one that cannot be read or
/// written is one fixed warning (what the file holds and where it is are not the log's business).
fn rewrite_manifest_dlcs(ctx: &GogCtx, app_name: &str, dlcs: &[String]) {
    let Some(path) = manifest_path(ctx, app_name).filter(|p| p.exists()) else {
        return;
    };
    let rewritten = std::fs::read(&path)
        .ok()
        .and_then(|bytes| json::parse(&bytes).ok())
        .and_then(|manifest| match manifest {
            Json::Obj(mut fields) => {
                fields.insert_js(
                    "HGLdlcs",
                    Json::Arr(
                        dlcs.iter()
                            .map(|dlc| object(vec![("id", Json::Str(dlc.clone()))]))
                            .collect(),
                    ),
                );
                Some(Json::Obj(fields))
            }
            _ => None,
        })
        .is_some_and(|manifest| write_manifest(&path, &manifest).is_ok());
    if !rewritten {
        log(
            ctx,
            Prefix::Gog,
            Level::Warning,
            "Failed to update gogdl manifest",
        );
    }
}

/// Whether a download into `install` was stopped: gogdl's list of finished files is there, or the patched gogdl's of
/// half-written ones (`meta/gogdl/`), which is the only one while no file is finished.
fn is_unfinished(install: &Path) -> bool {
    [".gogdl-resume", ".gogdl-resume.partial"]
        .iter()
        .any(|list| install.join(list).exists())
}

/// `checkForOfflineInstallerChanges`, into the pass's `changed`: the caller commits it.
pub(crate) async fn check_into(
    ctx: &GogCtx,
    host: &RunnerHost,
    app_name: &str,
    changed: &mut bool,
) {
    // Game could've been updated, DLC may've been installed.
    let Some(record) = ctx.library().lock().installed_games.get(app_name).cloned() else {
        return;
    };
    if record.get("platform").and_then(Json::as_str) == Some("linux") {
        return;
    }
    let Some(install_path) = record.get("install_path").and_then(Json::as_str) else {
        return;
    };
    let install = Path::new(install_path);
    if !install.exists() || is_unfinished(install) {
        return;
    }

    // Update installed DLCs.
    let mut dlcs: Vec<String> = list_installed_products(ctx, app_name)
        .into_iter()
        .filter(|product| product != app_name)
        .collect();
    dlcs.sort();
    let mut before = installed_dlcs(&record);
    let listed_order = before.clone();
    before.sort();
    let dlc_changed = before != dlcs;
    if dlc_changed {
        let new_list = dlcs.clone();
        update_record(ctx, app_name, changed, |fields| {
            fields.insert_js(
                "installedDLCs",
                Json::Arr(new_list.into_iter().map(Json::Str).collect()),
            );
        });
        // Update the gogdl manifest.
        rewrite_manifest_dlcs(ctx, app_name, &dlcs);
    } else if listed_order != before {
        // The TS sorted the list it was holding in place whether or not it changed.
        let sorted = before.clone();
        update_record(ctx, app_name, changed, |fields| {
            fields.insert_js(
                "installedDLCs",
                Json::Arr(sorted.into_iter().map(Json::Str).collect()),
            );
        });
    }

    // Check the build id.
    let Some(data) = read_info_file(ctx, app_name, None) else {
        return;
    };
    let Some(build_id) = data.get("buildId").filter(|id| is_truthy(id)).cloned() else {
        return;
    };
    let current = ctx
        .library()
        .lock()
        .installed_games
        .get(app_name)
        .and_then(|record| record.get("buildId").cloned());
    if current.as_ref() != Some(&build_id) {
        // The game was updated: remove the gogdl manifest and restore it.
        if let Some(path) = manifest_path(ctx, app_name).filter(|p| p.exists()) {
            let _ = std::fs::remove_file(path);
        }
        let credentials = credentials::get(ctx, host).await;
        let token = credentials
            .as_ref()
            .and_then(|c| c.access_token())
            .map(Secret::new);
        create_missing_gogdl_manifest(ctx, host, app_name, token.as_ref()).await;
        update_record(ctx, app_name, changed, |fields| {
            fields.insert_js("buildId", build_id);
        });
    }
}

/// `checkForOfflineInstallerChanges(appName)` on its own: the check, then the commit of what it moved.
pub async fn check_for_offline_installer_changes(ctx: &GogCtx, host: &RunnerHost, app_name: &str) {
    let mut changed = false;
    check_into(ctx, host, app_name, &mut changed).await;
    ctx.library().lock().commit(changed);
}

#[cfg(test)]
mod tests {
    use super::{is_unfinished, product_id_of};

    #[test]
    fn either_list_of_gogdl_says_that_a_download_is_unfinished() {
        let install = tempfile::tempdir().expect("a folder");
        assert!(!is_unfinished(install.path()));
        for list in [".gogdl-resume", ".gogdl-resume.partial"] {
            let file = install.path().join(list);
            std::fs::write(&file, "").expect("write the list");
            assert!(is_unfinished(install.path()), "{list}");
            std::fs::remove_file(&file).expect("remove the list");
        }
    }

    #[test]
    fn a_product_id_is_the_digits_between_goggame_dash_and_dot_info() {
        assert_eq!(product_id_of("goggame-1000000005.info"), Some("1000000005"));
        // Unanchored, as the JS `match` is: a prefix or a suffix around the name still matches.
        assert_eq!(product_id_of("xgoggame-12.infoz"), Some("12"));
        // A first candidate that fails does not hide a later one.
        assert_eq!(product_id_of("goggame-x-goggame-7.info"), Some("7"));
        assert_eq!(product_id_of("goggame-.info"), None);
        assert_eq!(product_id_of("goggame-12x.info"), None);
        assert_eq!(product_id_of("goggame-12.id"), None);
        // `.` is a literal dot.
        assert_eq!(product_id_of("goggame-12Xinfo"), None);
        assert_eq!(product_id_of("readme.txt"), None);
    }
}
