//! The GOG side of the cross-store census (92.2-21, HANDOFF [92-21] and [92-23]): the library the mirror carries, each game
//! with the installed overlay applied (the persisted list never stores install state; `GOGLibraryManager.getListOfGames`
//! applies `installed.json` to it), read as [`CensusGame`]s. A game with no installed record reads not installed, so its
//! stale `install_path` never counts.

use gamelib_safety::census::{CensusGame, CensusSource};
use gamelib_store::json::Json;

use crate::ctx::GogCtx;

/// The runner key every GOG census key starts with.
pub const RUNNER: &str = "gog";

/// The census view of a list of (overlaid) library entries, or the first malformed entry's `Err`.
pub fn census_games(entries: &[Json]) -> Result<Vec<CensusGame>, String> {
    let values: Vec<_> = entries.iter().map(Json::to_value).collect();
    CensusGame::from_entries(RUNNER, &values)
}

/// The GOG library as a census source. Borrows the context; copies the overlaid list under the library lock and keeps nothing.
pub struct GogCensus<'a>(pub &'a GogCtx);

impl CensusSource for GogCensus<'_> {
    fn runner(&self) -> &str {
        RUNNER
    }

    fn games(&self) -> Result<Vec<CensusGame>, String> {
        let games = self.0.library().lock().games_overlaid();
        census_games(&games)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gamelib_safety::census::collect_known_installs;
    use serde_json::json;

    struct Listed(Vec<CensusGame>);
    impl CensusSource for Listed {
        fn runner(&self) -> &str {
            RUNNER
        }
        fn games(&self) -> Result<Vec<CensusGame>, String> {
            Ok(self.0.clone())
        }
    }

    #[test]
    fn an_installed_entry_is_known_and_a_not_installed_entry_is_not() {
        let entries: Vec<Json> = [
            json!({"app_name": "gogA", "is_installed": true,
                   "install": {"install_path": "/g/gogA"}}),
            json!({"app_name": "owned", "is_installed": false, "install": {"is_dlc": false}}),
        ]
        .into_iter()
        .map(Json::from)
        .collect();
        let source = Listed(census_games(&entries).unwrap());
        let known = collect_known_installs(&[&source], Some("gog:other")).unwrap();
        let pairs: Vec<_> = known
            .iter()
            .map(|k| (k.key.as_str(), k.path.as_str()))
            .collect();
        assert_eq!(pairs, vec![("gog:gogA", "/g/gogA")]);
        let own = collect_known_installs(&[&source], Some("gog:gogA")).unwrap();
        assert!(own.is_empty(), "the caller's own entry is not a sibling");
    }

    #[test]
    fn an_entry_with_no_app_name_makes_the_list_unreadable() {
        let entries = vec![Json::from(json!({"is_installed": true}))];
        assert!(census_games(&entries).is_err());
    }
}
