//! The one delete of this crate that can take a folder: every removal of a shortcut, a bundle or a grid file goes through
//! [`guarded_delete`], under a trust root and against the app's protected roots.
//!
//! These paths lie in folders the user or Steam owns (`~/Applications`, the Desktop, Steam's `grid`), so a stored
//! `defaultInstallPath` or `sharedWinePrefix` can lie at or below one of them. Proof that GameLib wrote an item says
//! nothing about what was put inside it since.

use std::path::Path;

use gamelib_safety::remove::remove_tree;
use gamelib_safety::safe_path::CaseMode;
use gamelib_safety::wire::{Outcome, Request, Target, TargetKind};
use gamelib_safety::{protected_roots_for, RootInputs};

use crate::ctx::ShortcutsCtx;

/// The folders no removal here may take or hold (`gamelib_engine::config::protected_roots`), read when asked so a changed
/// setting counts. With no user-data folder (headless) there are no stored settings to read: the list is then the home
/// folder's own entries.
pub(crate) fn protected_roots(ctx: &ShortcutsCtx) -> Vec<String> {
    match &ctx.user_data {
        Some(app_folder) => {
            gamelib_engine::config::protected_roots(&ctx.host, &ctx.paths.user_home, app_folder)
        }
        None => protected_roots_for(&RootInputs {
            user_home: ctx.paths.user_home.clone(),
            ..RootInputs::default()
        }),
    }
}

/// Deletes `path` through the safety library: strictly inside `trust_root`, never one of `protected` or a folder that
/// holds one, a link unlinked and never followed. `false` when it was refused or failed.
pub(crate) fn guarded_delete(path: &Path, trust_root: &Path, protected: &[String]) -> bool {
    let (Some(path), Some(root)) = (path.to_str(), trust_root.to_str()) else {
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
        protected_roots: protected.to_vec(),
    };
    remove_tree(&request, CaseMode::Auto).outcome == Outcome::Removed
}
