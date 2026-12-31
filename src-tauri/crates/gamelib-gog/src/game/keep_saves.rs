//! `keepSaves.ts` (quick 261127-v8b): an uninstall keeps the save folders that lie inside the install folder.
//!
//! `unins000.exe /KEEPSAVES` keeps a game's saves, and the whole-tree delete that follows would remove them with the rest of
//! the install folder. [`plan_kept_saves`] works out which save folders to leave alone and the exact entries to delete around
//! them; the caller sends those entries through the same `gamelib-safety` guard, so nothing here deletes a file.
//!
//! Every path is folded component by component with `gamelib_safety::safe_path::fold_key` (NFC plus lowercase on a Windows or
//! macOS target, exact elsewhere; over-matching keeps more, which is the safe direction) and compared with
//! `is_strictly_inside`, never as text. Each function is a synchronous walk of the install folder: the caller runs it on the
//! blocking pool. Nothing here starts a timer, a task or a handle.

use std::path::{Path, PathBuf};

use gamelib_safety::safe_path::{
    fold_key, is_strictly_inside, lexical_check, lexical_reference_location, strip_verbatim_prefix,
};
use serde_json::Value;

use crate::saves::SaveLocation;

/// What an uninstall deletes, given the save folders it keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeptSavesPlan {
    /// Nothing to keep apart: delete the whole install folder. `root_save` is a save location that is the install folder
    /// itself, which cannot be kept apart from the game files.
    WholeTree { root_save: bool },
    /// Delete exactly `remove` (absolute entries under `root`), leaving every `kept` folder.
    Around {
        root: String,
        kept: Vec<String>,
        remove: Vec<String>,
    },
    /// A folder on a kept save's ancestor chain could not be listed; delete nothing more.
    Unreadable,
}

/// The `<?INSTALL?>` token of a GOG save template.
const INSTALL_TOKEN: &str = "<?INSTALL?>";

/// GOG's `<?INSTALL?>` save templates resolved against the install path. The templates are the library entry's cached
/// `gog_save_location`. `getSaveSyncLocation` is deliberately not used: it is a network fetch, slow or failing offline at
/// uninstall time. Every other variable (Saved Games, AppData, Documents, Application Support) resolves outside the install
/// folder, so it cannot change what is kept and is dropped here.
pub fn install_save_locations(install_path: &str, templates: &[SaveLocation]) -> Vec<SaveLocation> {
    let mut out = Vec::new();
    for SaveLocation { name, location } in templates {
        let Some(rest) = location.strip_prefix(INSTALL_TOKEN) else {
            continue;
        };
        if has_other_variable(rest) {
            continue;
        }
        let mut path = PathBuf::from(install_path);
        for segment in rest.split(['/', '\\']).filter(|s| !s.is_empty()) {
            path.push(segment);
        }
        out.push(SaveLocation {
            name: name.clone(),
            location: path.to_string_lossy().into_owned(),
        });
    }
    out
}

/// The save folders an uninstall keeps: the `gogSaves` of the game's `settings`, then the library entry's cached save
/// `templates` (`gog_save_location`) resolved under the install folder.
pub fn uninstall_save_locations(
    settings: &Value,
    templates: Option<&Value>,
    install_path: &str,
) -> Vec<SaveLocation> {
    let read = |value: Option<&Value>| -> Vec<SaveLocation> {
        let text = |item: &Value, key: &str| {
            item.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        value
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|item| SaveLocation {
                name: text(item, "name"),
                location: text(item, "location"),
            })
            .collect()
    };
    let mut locations = read(settings.get("gogSaves"));
    locations.extend(install_save_locations(install_path, &read(templates)));
    locations
}

/// Where `path` lies, there or not: resolved when it exists, else where the guard places an absent reference. `None` for
/// a relative path, and for an absent one with a `.` or `..` name.
fn placed(path: &str) -> Option<PathBuf> {
    if path.is_empty() || !is_absolute(path) {
        return None;
    }
    canonical(path).or_else(|| {
        let checked = lexical_check(path).ok()?;
        let lies = lexical_reference_location(&checked);
        Some(PathBuf::from(strip_verbatim_prefix(
            &lies.to_string_lossy(),
        )))
    })
}

/// `locations` as they lie in `copy`, a copy of the folder `install_path`: one that is the install folder, or in it,
/// becomes the same place in `copy`, whether or not anything is there any more. Every other one stays as it is.
pub fn locations_in_copy(
    install_path: &str,
    copy: &str,
    locations: &[SaveLocation],
    insensitive: bool,
) -> Vec<SaveLocation> {
    let Some(root) = placed(install_path) else {
        return locations.to_vec();
    };
    let folded_root = fold_key(&root, insensitive);
    let in_copy = |location: &str| -> Option<String> {
        let real = placed(location)?;
        let folded = fold_key(&real, insensitive);
        if folded != folded_root && !is_strictly_inside(&folded, &folded_root) {
            return None;
        }
        let mut path = PathBuf::from(copy);
        path.extend(real.components().skip(root.components().count()));
        Some(path.to_string_lossy().into_owned())
    };
    locations
        .iter()
        .map(|location| match in_copy(&location.location) {
            Some(moved) => SaveLocation {
                name: location.name.clone(),
                location: moved,
            },
            None => location.clone(),
        })
        .collect()
}

/// `/<\?[A-Za-z_]+\?>/.test(rest)`: another `<?NAME?>` variable after the install token.
fn has_other_variable(rest: &str) -> bool {
    let bytes = rest.as_bytes();
    let mut at = 0;
    while let Some(start) = rest[at..].find("<?") {
        let name = at + start + 2;
        let letters = bytes[name..]
            .iter()
            .take_while(|b| b.is_ascii_alphabetic() || **b == b'_')
            .count();
        if letters > 0 && rest[name + letters..].starts_with("?>") {
            return true;
        }
        at = at + start + 1;
    }
    false
}

/// `realpathSync.native`: the resolved path, `None` when it does not exist or cannot be resolved.
fn canonical(path: &str) -> Option<PathBuf> {
    let real = std::fs::canonicalize(path).ok()?;
    Some(PathBuf::from(strip_verbatim_prefix(
        &real.to_string_lossy(),
    )))
}

/// `path.isAbsolute`: rooted (a bare `\dir` counts on Windows, as it does in Node).
fn is_absolute(path: &str) -> bool {
    Path::new(path).has_root()
}

/// A JavaScript default sort: by UTF-16 code units.
fn js_sorted(mut list: Vec<String>) -> Vec<String> {
    list.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    list
}

/// `planKeptSaves(installPath, locations)`. `insensitive` is whether the target platform folds case (Windows and macOS).
pub fn plan_kept_saves(
    install_path: &str,
    locations: &[SaveLocation],
    insensitive: bool,
) -> KeptSavesPlan {
    let Some(root) = canonical(install_path) else {
        return KeptSavesPlan::WholeTree { root_save: false };
    };
    let folded_root = fold_key(&root, insensitive);

    let mut root_save = false;
    // (folded components, the real path), in the order the locations first named them.
    let mut kept: Vec<(Vec<String>, PathBuf)> = Vec::new();
    for location in locations {
        let path = location.location.as_str();
        // Checked before any resolve, so a relative or %VAR% path is never resolved against the working folder.
        if path.is_empty() || !is_absolute(path) {
            continue;
        }
        let Some(real) = canonical(path) else {
            continue;
        };
        let folded = fold_key(&real, insensitive);
        if folded == folded_root {
            root_save = true;
            continue;
        }
        if !is_strictly_inside(&folded, &folded_root) {
            continue;
        }
        if !kept.iter().any(|(known, _)| *known == folded) {
            kept.push((folded, real));
        }
    }
    if kept.is_empty() {
        return KeptSavesPlan::WholeTree { root_save };
    }

    let folded_kept: Vec<&Vec<String>> = kept.iter().map(|(folded, _)| folded).collect();
    let mut remove: Vec<String> = Vec::new();
    if !walk(&root, &folded_kept, insensitive, &mut remove) {
        return KeptSavesPlan::Unreadable;
    }
    KeptSavesPlan::Around {
        root: root.to_string_lossy().into_owned(),
        kept: js_sorted(
            kept.iter()
                .map(|(_, real)| real.to_string_lossy().into_owned())
                .collect(),
        ),
        remove: js_sorted(remove),
    }
}

/// Lists `dir` and records every entry that is not kept and not on a kept save's ancestor chain. `false` when a folder on
/// that chain cannot be listed.
fn walk(dir: &Path, kept: &[&Vec<String>], insensitive: bool, remove: &mut Vec<String>) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in entries {
        let Ok(entry) = entry else {
            return false;
        };
        let path = dir.join(entry.file_name());
        let folded = fold_key(&path, insensitive);
        if kept.iter().any(|k| **k == folded) {
            continue;
        }
        if kept.iter().any(|k| is_strictly_inside(k, &folded)) {
            // An ancestor of a kept save: descend only into a real directory (a link is not followed).
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            if is_dir && !walk(&path, kept, insensitive, remove) {
                return false;
            }
            continue;
        }
        remove.push(path.to_string_lossy().into_owned());
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn location(path: &Path) -> SaveLocation {
        SaveLocation {
            name: "Saves".to_string(),
            location: path.to_string_lossy().into_owned(),
        }
    }

    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x").unwrap();
    }

    #[test]
    fn a_template_under_the_install_token_resolves_and_others_are_dropped() {
        let templates = vec![
            SaveLocation {
                name: "a".into(),
                location: "<?INSTALL?>/saves".into(),
            },
            SaveLocation {
                name: "b".into(),
                location: "<?INSTALL?>\\deep\\saves".into(),
            },
            SaveLocation {
                name: "c".into(),
                location: "<?INSTALL?>/<?DOCUMENTS?>/x".into(),
            },
            SaveLocation {
                name: "d".into(),
                location: "<?SAVED_GAMES?>/x".into(),
            },
        ];
        let got = install_save_locations("/g/game", &templates);
        let places: Vec<&str> = got.iter().map(|l| l.location.as_str()).collect();
        // Production joins with the host's separator, so the expectation is built the same way.
        let at = |rest: &[&str]| {
            rest.iter()
                .fold(PathBuf::from("/g/game"), |path, segment| path.join(segment))
                .to_string_lossy()
                .into_owned()
        };
        assert_eq!(places, [at(&["saves"]), at(&["deep", "saves"])]);
    }

    #[test]
    fn a_save_folder_inside_the_install_is_kept_and_the_rest_is_listed_around_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("game");
        touch(&root.join("Contents/Info.plist"));
        touch(&root.join("data/a.bin"));
        touch(&root.join("saves/slot1.sav"));
        let plan = plan_kept_saves(
            &root.to_string_lossy(),
            &[location(&root.join("saves"))],
            false,
        );
        let KeptSavesPlan::Around { kept, remove, .. } = plan else {
            panic!("not an around plan: {plan:?}");
        };
        assert_eq!(kept.len(), 1);
        assert!(kept[0].ends_with("saves"));
        assert_eq!(remove.len(), 2);
        assert!(remove[0].ends_with("Contents"));
        assert!(remove[1].ends_with("data"));
    }

    #[test]
    fn a_save_location_that_is_the_install_itself_is_the_whole_tree_with_the_flag() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("game");
        touch(&root.join("a"));
        let plan = plan_kept_saves(&root.to_string_lossy(), &[location(&root)], false);
        assert_eq!(plan, KeptSavesPlan::WholeTree { root_save: true });
    }

    #[test]
    fn a_relative_or_outside_or_missing_location_keeps_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("game");
        touch(&root.join("a"));
        let outside = dir.path().join("elsewhere");
        std::fs::create_dir_all(&outside).unwrap();
        let relative = SaveLocation {
            name: "r".into(),
            location: "saves".into(),
        };
        let missing = location(&root.join("nothing"));
        let plan = plan_kept_saves(
            &root.to_string_lossy(),
            &[relative, location(&outside), missing],
            false,
        );
        assert_eq!(plan, KeptSavesPlan::WholeTree { root_save: false });
    }

    #[test]
    fn locations_in_copy_maps_what_lies_in_the_install_folder_whether_or_not_it_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let base = canonical(&dir.path().to_string_lossy()).unwrap();
        let install = base.join("Games/Game");
        let copy = base.join("other/Game");
        touch(&install.join("Saves/slot1.sav"));
        std::fs::create_dir_all(&copy).unwrap();
        let locations = [
            location(&install.join("Saves")),
            location(&install.join("Never/Made")),
            location(&install),
        ];
        let mapped = |locations: &[SaveLocation]| -> Vec<PathBuf> {
            locations_in_copy(
                &install.to_string_lossy(),
                &copy.to_string_lossy(),
                locations,
                false,
            )
            .into_iter()
            .map(|location| PathBuf::from(location.location))
            .collect()
        };
        let expected = [copy.join("Saves"), copy.join("Never/Made"), copy.clone()];
        assert_eq!(mapped(&locations), expected);

        // GOG's own uninstall has taken the whole install folder.
        std::fs::remove_dir_all(&install).unwrap();
        assert_eq!(mapped(&locations), expected);
    }

    #[test]
    fn locations_in_copy_leaves_every_other_location_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let base = canonical(&dir.path().to_string_lossy()).unwrap();
        let install = base.join("Games/Game");
        let copy = base.join("other/Game");
        std::fs::create_dir_all(install.join("x")).unwrap();
        let others = [
            location(&base.join("Documents/Saves")),
            location(&base.join("Games/Game Saves")),
            location(&base.join("Games")),
            location(&copy.join("Saves")),
            SaveLocation {
                name: "relative".into(),
                location: "Saves".into(),
            },
            SaveLocation {
                name: "empty".into(),
                location: String::new(),
            },
            location(&base.join("Games/Game/gone/../../x")),
        ];
        let got = locations_in_copy(
            &install.to_string_lossy(),
            &copy.to_string_lossy(),
            &others,
            false,
        );
        assert_eq!(got, others);
    }

    #[test]
    fn locations_in_copy_keeps_the_spelling_of_the_names_when_case_does_not_count() {
        let dir = tempfile::tempdir().unwrap();
        let base = canonical(&dir.path().to_string_lossy()).unwrap();
        let got = locations_in_copy(
            &base.join("Game").to_string_lossy(),
            &base.join("copy").to_string_lossy(),
            &[location(&base.join("GAME/MySaves/Slot"))],
            true,
        );
        assert_eq!(
            PathBuf::from(&got[0].location),
            base.join("copy").join("MySaves").join("Slot")
        );
    }

    #[test]
    fn an_install_that_cannot_be_resolved_is_the_whole_tree() {
        let plan = plan_kept_saves("/no/such/install/folder", &[], false);
        assert_eq!(plan, KeptSavesPlan::WholeTree { root_save: false });
    }
}
