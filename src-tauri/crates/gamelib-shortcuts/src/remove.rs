//! `shortcuts_remove` (SVC-05, D-22, D-29): removes a game's desktop shortcut files, and only the ones
//! GameLib provably created.
//!
//! The TypeScript `removeShortcuts` deleted whatever stood at the shortcut paths, a user's own same-named
//! `.app` included. This is the one deliberate behaviour change of SVC-05: an item is deleted only when
//! [`crate::proof`] attributes it to GameLib, and an item the proof cannot attribute, or cannot read, is
//! left in place and reported in `refused` (refuse on unknown). The 94-07 removal goldens replay with their
//! recorded D-29 deltas applied.
//!
//! Every delete goes through `gamelib-safety`'s `remove_tree` with the folder the shortcut lives in as its
//! trust root (`<home>/Applications` for the bundle, `<home>/Desktop` for the Desktop item), which unlinks a
//! link instead of following it and refuses a target outside its root. This module calls no recursive delete
//! of its own.
//!
//! Before quick 261129-cn1 a title that sanitizes to nothing (`CON`, `...`) had its files written
//! stem-less (`<Desktop>/.desktop`, `<Start Menu>\.lnk`, `<home>/Applications/.app`). Such a game's
//! remove also looks at that legacy path ([`legacy_plan`]) and deletes the file only when the proof
//! attributes its launch URL to THIS game, app name and runner ([`remove_legacy_files`]): two such games
//! shared one file. A legacy file the proof cannot attribute is left, and reported in neither `removed` nor
//! `refused`, since it is not this game's shortcut; `exists_after` never counts one (quick 261204-nng).
//!
//! With `notify: true` (the renderer path) the op raises the notification the TS `removeShortcut` handler
//! raised, chosen by re-reading the disk after the work; with `notify: false` (the store managers' path)
//! nothing is shown.

use std::fs;
use std::path::{Path, PathBuf};

use gamelib_safety::remove::remove_tree;
use gamelib_safety::safe_path::CaseMode;
use gamelib_safety::wire::{Outcome, Request, Target, TargetKind};
use serde::{Deserialize, Serialize};

use crate::ctx::{Platform, ShortcutPaths, ShortcutsCtx};
use crate::exists::{judge, shortcut_proven, shortcuts_proven_at, windows_desktop_for, Verdict};
use crate::game::ShortcutGame;
use crate::notice;
use crate::paths::{legacy_stemless_files, shortcut_files};
use crate::proof::{
    bundle_names_game, desktop_file_names_game, is_gamelib_desktop_link, lnk_names_game,
};

/// The arguments of `shortcuts_remove`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RemoveArgs {
    pub game: ShortcutGame,
    /// Raise the TS handler's notification (the renderer path). `false` shows nothing.
    pub notify: bool,
}

/// What `shortcuts_remove` did. `removed` and `refused` are the shortcut paths; `refused` holds an item
/// that is still there because GameLib could not prove it wrote it (or could not delete it).
/// `exists_after` is the disk re-check the renderer sets its state from: whether a shortcut GameLib provably
/// wrote is still on disk (quick 261204-oyh). A same-named item GameLib did not write is not one, so a
/// Remove that leaves only such an item answers `false` while `refused` still lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveOutcome {
    pub removed: Vec<String>,
    pub refused: Vec<String>,
    pub exists_after: bool,
}

/// One shortcut file: where it is and the folder it must lie strictly inside to be deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shortcut {
    pub path: PathBuf,
    pub trust_root: PathBuf,
}

/// The Desktop item and the Applications or Start Menu item of one title. `None`: no such path on this
/// platform (a Windows Desktop the registry could not answer is never guessed).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Planned {
    pub desktop: Option<Shortcut>,
    pub menu: Option<Shortcut>,
}

/// Where `title`'s shortcut files live (named by `app_name` when the title sanitizes to nothing), each with
/// its trust root: the folder the shell supplied that the file name is joined under, never anything derived
/// from the file itself.
pub fn plan(
    platform: Platform,
    paths: &ShortcutPaths,
    title: &str,
    app_name: &str,
    windows_desktop: Option<&Path>,
) -> Planned {
    let (desktop, menu) = shortcut_files(platform, paths, title, app_name, windows_desktop);
    planned_under_roots(platform, paths, windows_desktop, desktop, menu)
}

/// The stem-less pair the code before quick 261129-cn1 wrote for `title` (see
/// [`legacy_stemless_files`]), under the same trust roots as [`plan`]. Empty unless `title` is non-empty and
/// sanitizes to nothing. Quick 261204-nng: only [`remove_legacy_files`] reads it.
pub fn legacy_plan(
    platform: Platform,
    paths: &ShortcutPaths,
    title: &str,
    windows_desktop: Option<&Path>,
) -> Planned {
    let (desktop, menu) = legacy_stemless_files(platform, paths, title, windows_desktop);
    planned_under_roots(platform, paths, windows_desktop, desktop, menu)
}

/// Pairs a Desktop and a menu path with their trust roots: the folders the shell supplied that a file name
/// is joined under, never anything derived from the file itself.
fn planned_under_roots(
    platform: Platform,
    paths: &ShortcutPaths,
    windows_desktop: Option<&Path>,
    desktop: Option<PathBuf>,
    menu: Option<PathBuf>,
) -> Planned {
    let (desktop_root, menu_root) = trust_roots(platform, paths, windows_desktop);
    Planned {
        desktop: shortcut_under(desktop, desktop_root),
        menu: shortcut_under(menu, menu_root),
    }
}

fn shortcut_under(path: Option<PathBuf>, trust_root: Option<PathBuf>) -> Option<Shortcut> {
    path.zip(trust_root)
        .map(|(path, trust_root)| Shortcut { path, trust_root })
}

/// `(Desktop root, menu root)` per platform: the folders a shortcut's file name is joined under.
fn trust_roots(
    platform: Platform,
    paths: &ShortcutPaths,
    windows_desktop: Option<&Path>,
) -> (Option<PathBuf>, Option<PathBuf>) {
    match platform {
        Platform::Mac => (
            Some(paths.user_home.join("Desktop")),
            Some(paths.user_home.join("Applications")),
        ),
        Platform::Linux => (
            Some(paths.linux_desktop()),
            Some(paths.user_home.join(".local/share/applications")),
        ),
        Platform::Windows => (
            windows_desktop.map(Path::to_path_buf),
            paths.app_data.as_ref().map(|app_data| {
                PathBuf::from(format!(
                    "{}\\Microsoft\\Windows\\Start Menu\\Programs",
                    app_data.to_string_lossy()
                ))
            }),
        ),
    }
}

/// Deletes `item`, already proven GameLib's, through the safety library.
fn delete_proven(item: &Shortcut) -> bool {
    let (Some(path), Some(root)) = (item.path.to_str(), item.trust_root.to_str()) else {
        return false;
    };
    let request = Request {
        targets: vec![Target {
            id: "shortcut".to_string(),
            path: path.to_string(),
            kind: TargetKind::AppData,
            trust_root: Some(root.to_string()),
            executable: None,
        }],
        known_installs: Some(Vec::new()),
        self_key: None,
        protected_roots: Vec::new(),
    };
    remove_tree(&request, CaseMode::Auto).outcome == Outcome::Removed
}

/// What [`remove_shortcut_files`] did, as paths.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilesOutcome {
    pub removed: Vec<PathBuf>,
    pub refused: Vec<PathBuf>,
    /// The part of `refused` GameLib proved it wrote and could not delete (G-100-11). Only the log line
    /// tells them apart; the op's outcome does not.
    pub failed_delete: Vec<PathBuf>,
}

/// Removes the proven files of `planned`, the Desktop item first (a macOS Desktop link is judged against
/// the Applications bundle, so it must go before the bundle does). An absent item is neither removed nor
/// refused. Nothing here follows a link.
pub fn remove_shortcut_files(platform: Platform, planned: &Planned) -> FilesOutcome {
    let mut outcome = FilesOutcome::default();
    let bundle = planned.menu.as_ref().map(|menu| menu.path.as_path());
    for (item, link_target) in [(&planned.desktop, bundle), (&planned.menu, None)] {
        let Some(item) = item else {
            continue;
        };
        match judge(platform, &item.path, link_target) {
            Verdict::Absent => {}
            Verdict::Ours if delete_proven(item) => outcome.removed.push(item.path.clone()),
            Verdict::Ours => {
                outcome.refused.push(item.path.clone());
                outcome.failed_delete.push(item.path.clone());
            }
            Verdict::Unproven => outcome.refused.push(item.path.clone()),
        }
    }
    outcome
}

/// What [`remove_legacy_files`] did, as paths.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LegacyOutcome {
    /// Proven this game's shortcut and deleted.
    pub removed: Vec<PathBuf>,
    /// Proven this game's shortcut, and could not be deleted: still there.
    pub refused: Vec<PathBuf>,
    /// Present, and not attributable to this game (another game's, someone else's, or unreadable): kept,
    /// and not this game's shortcut, so reported in neither list of the op's outcome.
    pub left: Vec<PathBuf>,
}

/// What the attribution proof says about one legacy stem-less path. `bundle` is the legacy Applications
/// bundle a macOS Desktop link must point at.
fn judge_legacy(
    platform: Platform,
    path: &Path,
    bundle: Option<&Path>,
    app_name: &str,
    runner: &str,
) -> Verdict {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Verdict::Absent,
        Err(_) => return Verdict::Unproven,
    };
    let ours = match platform {
        // A stem-less Desktop link is this game's only when it targets exactly the stem-less bundle AND that
        // bundle names this game, judged before the bundle goes. A dangling one names nobody and stays.
        Platform::Mac if meta.file_type().is_symlink() => bundle.is_some_and(|bundle| {
            is_gamelib_desktop_link(path, bundle) && bundle_names_game(bundle, app_name, runner)
        }),
        Platform::Mac => bundle_names_game(path, app_name, runner),
        Platform::Linux => desktop_file_names_game(path, app_name, runner),
        Platform::Windows => lnk_names_game(path, app_name, runner),
    };
    if ours {
        Verdict::Ours
    } else {
        Verdict::Unproven
    }
}

/// Removes the stem-less files of `legacy` ([`legacy_plan`]) that the proof attributes to THIS game,
/// `app_name` on `runner`; the Desktop item first, judged against the legacy bundle before that goes. A file
/// the proof cannot attribute is left where it is, in `left`: before quick 261129-cn1 two such games shared
/// one stem-less file, and deleting another game's would bring back the defect cn1 fixed. Every delete is
/// [`delete_proven`]; nothing here follows a link.
pub fn remove_legacy_files(
    platform: Platform,
    legacy: &Planned,
    app_name: &str,
    runner: &str,
) -> LegacyOutcome {
    let mut outcome = LegacyOutcome::default();
    let bundle = legacy.menu.as_ref().map(|menu| menu.path.as_path());
    for (item, link_target) in [(&legacy.desktop, bundle), (&legacy.menu, None)] {
        let Some(item) = item else {
            continue;
        };
        match judge_legacy(platform, &item.path, link_target, app_name, runner) {
            Verdict::Absent => {}
            Verdict::Ours if delete_proven(item) => outcome.removed.push(item.path.clone()),
            Verdict::Ours => outcome.refused.push(item.path.clone()),
            Verdict::Unproven => outcome.left.push(item.path.clone()),
        }
    }
    outcome
}

fn display(paths: &[PathBuf]) -> Vec<String> {
    paths
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

/// The `shortcuts_remove` op body.
pub async fn shortcuts_remove(ctx: &ShortcutsCtx, args: RemoveArgs) -> RemoveOutcome {
    let title = args.game.title.as_str();
    let windows_desktop = windows_desktop_for(ctx).await;
    let app_name = args.game.app_name.as_str();
    let planned = plan(
        ctx.platform,
        &ctx.paths,
        title,
        app_name,
        windows_desktop.as_deref(),
    );
    // A game with no title is never looked up (260905-mv5): its title feeds a path. A DLC has no shortcut.
    let nothing_to_do = args.game.is_dlc || title.is_empty();
    // 261027-c4g: snapshot BEFORE removal, the notice follows what was on disk, not the setting. Quick
    // 261204-oyh: only a Desktop item GameLib wrote counts; a foreign one is left in place.
    let bundle = planned.menu.as_ref().map(|menu| menu.path.as_path());
    let had_desktop_item = ctx.platform == Platform::Mac
        && !nothing_to_do
        && planned
            .desktop
            .as_ref()
            .is_some_and(|desktop| shortcut_proven(ctx.platform, &desktop.path, bundle));

    let legacy = legacy_plan(ctx.platform, &ctx.paths, title, windows_desktop.as_deref());

    let mut files = if nothing_to_do {
        FilesOutcome::default()
    } else {
        if ctx.platform == Platform::Windows && planned.desktop.is_none() {
            ctx.note("shortcuts remove: no Windows Desktop folder, a Desktop shortcut (if any) was not looked for");
        }
        remove_shortcut_files(ctx.platform, &planned)
    };
    // Quick 261204-nng: the stem-less files from before quick 261129-cn1, this game's only.
    let old = if nothing_to_do {
        LegacyOutcome::default()
    } else {
        remove_legacy_files(ctx.platform, &legacy, app_name, args.game.runner.as_str())
    };
    if !old.left.is_empty() {
        ctx.note("shortcuts remove: a stem-less shortcut from before quick 261129-cn1 was left in place, it does not launch this game");
    }
    // Removing a stem-less Desktop link names the Desktop in the notice too.
    let had_desktop_item = had_desktop_item
        || (ctx.platform == Platform::Mac
            && legacy
                .desktop
                .as_ref()
                .is_some_and(|desktop| old.removed.contains(&desktop.path)));
    files.removed.extend(old.removed.iter().cloned());
    files.refused.extend(old.refused.iter().cloned());
    // A legacy file is refused only when it is this game's and would not delete.
    files.failed_delete.extend(old.refused.iter().cloned());
    if files
        .refused
        .iter()
        .any(|path| !files.failed_delete.contains(path))
    {
        ctx.note(
            "shortcuts remove: an item was left in place, it is not provably a GameLib shortcut",
        );
    }
    if !files.failed_delete.is_empty() {
        ctx.note(if ctx.platform == Platform::Mac {
            "shortcuts remove: GameLib's own shortcut could not be deleted and is still there, access can be allowed in System Settings → Privacy & Security → Files and Folders"
        } else {
            "shortcuts remove: GameLib's own shortcut could not be deleted and is still there"
        });
    }

    let exists_after = shortcuts_proven_at(
        ctx.platform,
        &ctx.paths,
        Some(title),
        app_name,
        windows_desktop.as_deref(),
    );
    notice::raise(
        ctx,
        args.notify,
        notice::remove_notice(ctx.platform, had_desktop_item, exists_after),
    );
    RemoveOutcome {
        removed: display(&files.removed),
        refused: display(&files.refused),
        exists_after,
    }
}
