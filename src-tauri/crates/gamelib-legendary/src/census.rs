//! The Epic side of the cross-store census (92.2-21, HANDOFF [92-21] and [92-23]): the library entries the mirror carries,
//! read as [`CensusGame`]s. `getListOfGames` is `Array.from(library.values())`, so an installed game carries its
//! `install_path` on `install` (the store's installed list put it there when the install completed); an install in
//! progress has no folder yet and is outside the census, as in the TypeScript.

use gamelib_safety::census::{CensusGame, CensusSource};
use gamelib_store::json::Json;

use crate::ctx::LegendaryCtx;
use crate::library::games_list;

/// The runner key every Epic census key starts with.
pub const RUNNER: &str = "legendary";

/// The census view of a list of library entries, or the first malformed entry's `Err`.
pub fn census_games(entries: &[Json]) -> Result<Vec<CensusGame>, String> {
    let values: Vec<_> = entries.iter().map(Json::to_value).collect();
    CensusGame::from_entries(RUNNER, &values)
}

/// The Epic library as a census source. Borrows the context; reads the state under its lock and keeps nothing.
pub struct LegendaryCensus<'a>(pub &'a LegendaryCtx);

impl CensusSource for LegendaryCensus<'_> {
    fn runner(&self) -> &str {
        RUNNER
    }

    fn games(&self) -> Result<Vec<CensusGame>, String> {
        census_games(&games_list(self.0))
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
            json!({"app_name": "epicA", "title": "A", "is_installed": true,
                   "install": {"install_path": "/g/epicA"}}),
            json!({"app_name": "owned", "is_installed": false, "install": {}}),
            json!({"app_name": "stale", "is_installed": false,
                   "install": {"install_path": "/g/stale"}}),
        ]
        .into_iter()
        .map(Json::from)
        .collect();
        let source = Listed(census_games(&entries).unwrap());
        let known = collect_known_installs(&[&source], None).unwrap();
        let pairs: Vec<_> = known
            .iter()
            .map(|k| (k.key.as_str(), k.path.as_str()))
            .collect();
        assert_eq!(pairs, vec![("legendary:epicA", "/g/epicA")]);
    }

    #[test]
    fn an_entry_with_no_app_name_makes_the_list_unreadable() {
        let entries = vec![Json::from(json!({"is_installed": true}))];
        assert!(census_games(&entries).is_err());
    }
}
