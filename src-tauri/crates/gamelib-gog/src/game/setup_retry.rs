//! Settles the `installed_games` mark after the setup that a move or an update runs (WR-30): the move/update counterpart of
//! the mark rules of [`crate::launch::steps::prefix_updated_hook`].
//!
//! A game listed in a bottle's `installed_games` gets no setup at launch. A move or update whose setup failed in a way a later
//! run could get past therefore takes the game back out, so the next Play runs the setup again under the launch hook's
//! one-retry bound. [`GogCtx::failed_setups`] is neither read nor written here: the next Play's failure is that bound's first.

use std::path::{Path, PathBuf};

use gamelib_engine::bottles::paths::{bottle_dir, is_clean_bottle_name};
use gamelib_engine::game_engine::per_game_bottle_name;
use gamelib_launch::prepare::installed_games;
use gamelib_log::Level;
use serde_json::Value;

use super::install::log;
use crate::ctx::{GogCtx, Platform};
use crate::setup::SetupError;

/// Whether the setup is owed another run: it failed with an error a retry can cure, or it returned after shutdown began,
/// whatever it answered.
pub fn owes_rerun(error: Option<SetupError>, shutting_down: bool) -> bool {
    shutting_down || error.is_some_and(SetupError::retry_can_cure)
}

/// The folders whose `installed_games` may list the game: none on Windows (no mark is written there), the stored `winePrefix`,
/// and on macOS also the stored and the per-game CrossOver bottle folders. A launch marks only one of them; taking the mark
/// out of another costs at most one extra setup run on the next Play, which is the intended direction of error.
///
/// Pure: it never touches the filesystem and never runs CrossOver. A bottle outside CrossOver's default Bottles folder is not
/// covered.
pub fn mark_folders(
    platform: Platform,
    user_home: &Path,
    app: &str,
    settings: &Value,
) -> Vec<PathBuf> {
    if platform == Platform::Windows {
        return Vec::new();
    }
    let stored = |key: &str| {
        settings
            .get(key)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
    };
    let prefix = stored("winePrefix").map(PathBuf::from);
    let mut folders: Vec<PathBuf> = prefix.into_iter().collect();
    if platform == Platform::Mac {
        let stored_bottle = stored("wineCrossoverBottle")
            .filter(|name| is_clean_bottle_name(name))
            .map(str::to_string);
        for name in stored_bottle
            .into_iter()
            .chain(per_game_bottle_name("gog", app))
        {
            let folder = PathBuf::from(bottle_dir(user_home, &name));
            if !folders.contains(&folder) {
                folders.push(folder);
            }
        }
    }
    folders
}

/// Takes the game back out of its `installed_games` when the setup that just ran is owed another run ([`owes_rerun`]).
/// `settings` are the game's stored settings, `error` the setup's. A file that cannot be rewritten is one line with no path.
pub fn settle_setup_mark(ctx: &GogCtx, app: &str, settings: &Value, error: Option<SetupError>) {
    if !owes_rerun(error, ctx.shutdown().token().is_cancelled()) {
        return;
    }
    let mut failed = false;
    for folder in mark_folders(
        ctx.platform,
        &ctx.launch.engine.paths.user_home,
        app,
        settings,
    ) {
        failed |= installed_games::remove(&folder, app).is_err();
    }
    if failed {
        log(
            ctx,
            Level::Warning,
            &format!("Could not take {app} back out of the bottle after its setup failed"),
        );
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::elevation::ElevationError;

    const APP: &str = "1207658924";

    #[test]
    fn only_a_curable_error_or_a_shutdown_owes_a_rerun() {
        let curable = [
            SetupError::Step,
            SetupError::Read,
            SetupError::Elevation(ElevationError::Spawn),
        ];
        let incurable = [
            SetupError::Language,
            SetupError::Manifest,
            SetupError::Redist,
            SetupError::EmptyCommand,
        ];
        assert!(!owes_rerun(None, false));
        assert!(owes_rerun(None, true));
        for error in curable {
            assert!(owes_rerun(Some(error), false), "{error}");
            assert!(owes_rerun(Some(error), true), "{error}");
        }
        for error in incurable {
            assert!(!owes_rerun(Some(error), false), "{error}");
            assert!(owes_rerun(Some(error), true), "{error}");
        }
    }

    fn folders(platform: Platform, settings: Value) -> Vec<PathBuf> {
        mark_folders(platform, Path::new("/home/u"), APP, &settings)
    }

    fn bottle(name: &str) -> PathBuf {
        PathBuf::from(bottle_dir(Path::new("/home/u"), name))
    }

    fn per_game() -> PathBuf {
        bottle(&per_game_bottle_name("gog", APP).unwrap())
    }

    #[test]
    fn a_windows_host_has_no_mark_and_linux_has_the_prefix() {
        let settings = json!({ "winePrefix": "/p", "wineCrossoverBottle": "Stored" });
        assert!(folders(Platform::Windows, settings.clone()).is_empty());
        assert_eq!(
            folders(Platform::Linux, settings),
            vec![PathBuf::from("/p")]
        );
        assert!(folders(Platform::Linux, json!({ "winePrefix": "" })).is_empty());
        assert!(folders(Platform::Linux, json!({})).is_empty());
    }

    #[test]
    fn a_mac_has_the_prefix_and_both_bottles_once_each() {
        assert_eq!(
            folders(
                Platform::Mac,
                json!({ "winePrefix": "/p", "wineCrossoverBottle": "Stored" })
            ),
            vec![PathBuf::from("/p"), bottle("Stored"), per_game()]
        );
        let name = per_game_bottle_name("gog", APP).unwrap();
        assert_eq!(
            folders(Platform::Mac, json!({ "wineCrossoverBottle": name })),
            vec![per_game()]
        );
    }

    #[test]
    fn an_unclean_bottle_name_and_an_empty_prefix_are_skipped() {
        assert_eq!(
            folders(
                Platform::Mac,
                json!({ "winePrefix": "", "wineCrossoverBottle": "../x" })
            ),
            vec![per_game()]
        );
    }
}
